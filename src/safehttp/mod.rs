//! Hardened outbound HTTP for feed fetching (docs/design.md §5.4).
//!
//! * Every URL — the initial one and each redirect hop — passes
//!   [`Policy::check_url`].
//! * Host names are resolved by [`resolver::GuardedResolver`]: every address
//!   is checked before it is dialled (direct route) or handed to a `socks5`
//!   proxy, so the checked address is the used address.
//! * `http`, `https` and `socks5h` proxies resolve target names themselves;
//!   for those routes only URL-level checks apply and the proxy is the
//!   private-network boundary (the UI says so).
//! * A failing proxy is an error. There is never a silent direct fallback.
//! * Redirects are followed manually (at most [`MAX_REDIRECTS`]), within one
//!   deadline for the whole chain; request headers but `Accept` and
//!   `User-Agent` are dropped once a hop leaves the original origin. The
//!   decompressed body is capped while streaming.
//! * A request with a body (a translation API's POST) follows no redirect at
//!   all: its body and credentials reach the checked URL or nothing.

mod addr;
mod resolver;
#[cfg(test)]
mod tests;
pub mod ua;

pub use addr::{Cidr, DEFAULT_PORTS, Denied, MAX_URL_LEN, Policy};

use reqwest::header::{self, HeaderMap, HeaderValue};
use reqwest::{Client, Method, StatusCode};
use resolver::{GuardedResolver, Lookup};
use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use url::Url;

pub const MAX_REDIRECTS: usize = 3;
/// Body kept of an error response (not 2xx): enough for a message, never enough to hide its status behind
/// [`Error::BodyTooLarge`].
const ERROR_BODY: usize = 64 << 10;
/// Most memory reserved up front from a `Content-Length`, which the server may not honour.
const INITIAL_CAPACITY: usize = 64 << 10;

#[derive(Debug, Clone)]
pub struct Options {
    pub connect_timeout: Duration,
    /// Whole request, body included.
    pub timeout: Duration,
    /// Limit on the decompressed body.
    pub max_body: usize,
    /// Sent unless the request names its own (`Request::user_agent`).
    pub user_agent: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(10),
            timeout: Duration::from_secs(20),
            max_body: 15 << 20,
            user_agent: ua::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyScheme {
    Http,
    Https,
    Socks5,
    Socks5h,
}

impl ProxyScheme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5 => "socks5",
            Self::Socks5h => "socks5h",
        }
    }
}

impl FromStr for ProxyScheme {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s {
            "http" => Self::Http,
            "https" => Self::Https,
            "socks5" => Self::Socks5,
            "socks5h" => Self::Socks5h,
            other => return Err(format!("unknown proxy scheme `{other}`")),
        })
    }
}

/// A named proxy (row of the `proxies` table, password already decrypted).
#[derive(Clone)]
pub struct ProxySpec {
    pub id: i64,
    /// Cache key together with `id`: editing a proxy rebuilds its client.
    pub updated_at: i64,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl fmt::Debug for ProxySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProxySpec")
            .field("id", &self.id)
            .field("scheme", &self.scheme)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Route<'a> {
    Direct,
    Proxy(&'a ProxySpec),
}

#[derive(Debug, Clone, Copy)]
enum BodyCap {
    Default,
    RejectOver(usize),
    Prefix(usize),
}

#[derive(Debug, Clone)]
pub struct Request {
    pub url: Url,
    method: Method,
    /// Sent with a POST. A request with a body never follows a redirect: the body (and its credentials) go to
    /// the URL that was checked, or nowhere.
    body: Option<Vec<u8>>,
    /// Extra headers (conditional GET, Accept, Authorization, ...). All of
    /// them but `Accept` are dropped as soon as a redirect leaves the original
    /// origin.
    pub headers: HeaderMap,
    /// Sent instead of the default `User-Agent`. Unlike `headers` it is kept
    /// across origins: it says who is asking and is no secret.
    pub user_agent: Option<HeaderValue>,
    cap: BodyCap,
}

impl Request {
    pub fn get(url: Url) -> Self {
        Self {
            url,
            method: Method::GET,
            body: None,
            headers: HeaderMap::new(),
            user_agent: None,
            cap: BodyCap::Default,
        }
    }

    /// A POST of `body` as JSON. A redirect in answer is [`Error::RedirectRefused`].
    pub fn post_json(url: Url, body: Vec<u8>) -> Self {
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8"));
        Self { url, method: Method::POST, body: Some(body), headers, user_agent: None, cap: BodyCap::Default }
    }

    /// What a POST sends.
    #[cfg(test)]
    pub fn body(&self) -> Option<&[u8]> {
        self.body.as_deref()
    }

    /// Use this `User-Agent`. `None`, or a value no header can carry, keeps
    /// what is already chosen.
    pub fn with_user_agent(mut self, ua: Option<&str>) -> Self {
        if let Some(value) = ua.and_then(|u| HeaderValue::from_str(u).ok()) {
            self.user_agent = Some(value);
        }
        self
    }

    /// Fail once the body is longer than `limit` bytes.
    pub fn with_max_body(mut self, limit: usize) -> Self {
        self.cap = BodyCap::RejectOver(limit);
        self
    }

    /// Read at most `limit` bytes of the body and stop there.
    pub fn truncated_at(mut self, limit: usize) -> Self {
        self.cap = BodyCap::Prefix(limit);
        self
    }
}

#[derive(Debug)]
pub struct Fetched {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// URL of the final response, after redirects.
    pub url: Url,
    /// At least one redirect was followed and every hop was 301/308.
    pub permanent_redirect: bool,
    pub body: Vec<u8>,
}

#[derive(Debug)]
pub enum Error {
    Denied(Denied),
    TooManyRedirects,
    BadRedirect,
    /// A request with a body was answered with a redirect, which is never followed.
    RedirectRefused,
    BodyTooLarge {
        limit: usize,
    },
    Timeout,
    Proxy(String),
    /// Transport error; the message never contains the request URL.
    Http(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Denied(d) => write!(f, "blocked: {d}"),
            Self::TooManyRedirects => write!(f, "more than {MAX_REDIRECTS} redirects"),
            Self::BadRedirect => f.write_str("redirect without a valid Location"),
            Self::RedirectRefused => f.write_str("answered with a redirect, which is not followed for this request"),
            Self::BodyTooLarge { limit } => write!(f, "response body larger than {limit} bytes"),
            Self::Timeout => f.write_str("timed out"),
            Self::Proxy(m) => write!(f, "proxy configuration: {m}"),
            Self::Http(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for Error {}

pub struct SafeHttp {
    policy: Arc<Policy>,
    opts: Options,
    lookup: Lookup,
    direct: Client,
    /// proxy id -> (updated_at, client)
    proxied: Mutex<HashMap<i64, (i64, Client)>>,
}

impl SafeHttp {
    pub fn new(policy: Policy, opts: Options) -> Result<Self, Error> {
        Self::with_lookup(policy, opts, Lookup::System)
    }

    fn with_lookup(policy: Policy, opts: Options, lookup: Lookup) -> Result<Self, Error> {
        // reqwest is built with `rustls-no-provider`; ring keeps the binary small.
        // Err only means a provider is already installed.
        // rustls 0.23.48 deprecates the ring provider because it has no post-quantum key
        // exchange; aws-lc-rs would add one at a large cost in binary size and memory
        // (docs/design.md §13). The provider itself is unchanged.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let policy = Arc::new(policy);
        let direct = build_client(&policy, &opts, &lookup, None)?;
        Ok(Self { policy, opts, lookup, direct, proxied: Mutex::default() })
    }

    /// Client with static DNS (`("host", "ip[,ip...]")`) for tests.
    #[cfg(test)]
    pub fn for_tests(policy: Policy, opts: Options, hosts: &[(&str, &str)]) -> Self {
        Self::with_lookup(policy, opts, Lookup::from_pairs(hosts)).unwrap()
    }

    /// Static policy check (scheme, port, literal addresses); hostnames are
    /// checked again after DNS resolution on every request.
    /// The address rules this client follows.
    pub fn policy(&self) -> &Policy {
        &self.policy
    }

    pub fn check_url(&self, url: &Url) -> Result<(), Denied> {
        self.policy.check_url(url)
    }

    /// Drop the cached client of a deleted proxy.
    pub fn forget_proxy(&self, id: i64) {
        self.proxied.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    }

    fn client(&self, route: Route<'_>) -> Result<Client, Error> {
        let Route::Proxy(spec) = route else { return Ok(self.direct.clone()) };
        let mut cache = self.proxied.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((version, client)) = cache.get(&spec.id)
            && *version == spec.updated_at
        {
            return Ok(client.clone());
        }
        let client = build_client(&self.policy, &self.opts, &self.lookup, Some(spec))?;
        cache.insert(spec.id, (spec.updated_at, client.clone()));
        Ok(client)
    }

    /// One request and its redirects (a GET's; a POST follows none), all within [`Options::timeout`].
    pub async fn send(&self, route: Route<'_>, req: Request) -> Result<Fetched, Error> {
        let deadline = tokio::time::Instant::now() + self.opts.timeout;
        tokio::time::timeout_at(deadline, self.follow(route, req)).await.map_err(|_| Error::Timeout)?
    }

    async fn follow(&self, route: Route<'_>, req: Request) -> Result<Fetched, Error> {
        let client = self.client(route)?;
        let origin = req.url.origin();
        let mut url = req.url;
        let mut extra = req.headers;
        // A `User-Agent` on the request replaces the client's default one.
        let user_agent = req.user_agent;
        if let Some(ua) = &user_agent {
            extra.insert(header::USER_AGENT, ua.clone());
        }
        let mut hops = 0;
        let mut permanent = true;
        loop {
            self.policy.check_url(&url).map_err(Error::Denied)?;
            // The proxy's own name skips the address policy (it may live on a
            // private network), so it must never be a target, not even after
            // a redirect.
            if let Route::Proxy(spec) = route
                && url.host_str().is_some_and(|h| resolver::normalize(h) == resolver::normalize(&spec.host))
            {
                return Err(Error::Denied(Denied::ProxyHost));
            }
            let mut builder = client.request(req.method.clone(), url.clone()).headers(extra.clone());
            if let Some(body) = &req.body {
                builder = builder.body(body.clone());
            }
            let resp = builder.send().await.map_err(classify)?;
            let status = resp.status();
            if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
                if req.body.is_some() {
                    return Err(Error::RedirectRefused);
                }
                if hops == MAX_REDIRECTS {
                    return Err(Error::TooManyRedirects);
                }
                let mut next = resp
                    .headers()
                    .get(header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|loc| url.join(loc).ok())
                    .ok_or(Error::BadRedirect)?;
                // A fragment is the client's business: never sent, and never part of a URL we store.
                next.set_fragment(None);
                permanent &= matches!(status.as_u16(), 301 | 308);
                if next.origin() != origin {
                    // Credentials, validators and cookies belong to the first origin. What we accept and who is
                    // asking are no secret, and the same on every hop.
                    let accept = extra.remove(header::ACCEPT);
                    extra.clear();
                    if let Some(a) = accept {
                        extra.insert(header::ACCEPT, a);
                    }
                    if let Some(ua) = &user_agent {
                        extra.insert(header::USER_AGENT, ua.clone());
                    }
                }
                url = next;
                hops += 1;
                continue;
            }
            let headers = resp.headers().clone();
            let body = read_capped(resp, self.opts.max_body, req.cap).await?;
            return Ok(Fetched { status, headers, url, permanent_redirect: hops > 0 && permanent, body });
        }
    }
}

fn build_client(
    policy: &Arc<Policy>,
    opts: &Options,
    lookup: &Lookup,
    proxy: Option<&ProxySpec>,
) -> Result<Client, Error> {
    let resolver = GuardedResolver::new(policy.clone(), lookup.clone(), proxy.map(|p| p.host.as_str()));
    // `no_proxy` first: it clears system/env proxies; `proxy` below re-adds ours.
    let mut builder = Client::builder()
        .no_proxy()
        .dns_resolver(resolver)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(opts.connect_timeout)
        .timeout(opts.timeout)
        .user_agent(opts.user_agent.clone())
        .http1_only()
        // No idle connections: a feed's next fetch is minutes away, and a pooled connection keeps its buffers
        // (about 3 MiB over 40 hosts in the load test).
        .pool_max_idle_per_host(0);
    if let Some(p) = proxy {
        let host = if p.host.contains(':') { format!("[{}]", p.host) } else { p.host.clone() };
        let mut px = reqwest::Proxy::all(format!("{}://{host}:{}", p.scheme.as_str(), p.port))
            .map_err(|e| Error::Proxy(error_chain(&e)))?;
        // A password alone is still a credential (an empty user name).
        if p.username.is_some() || p.password.is_some() {
            px = px.basic_auth(p.username.as_deref().unwrap_or_default(), p.password.as_deref().unwrap_or_default());
        }
        builder = builder.proxy(px);
    }
    builder.build().map_err(|e| Error::Http(error_chain(&e)))
}

/// A request can tighten the global byte budget or opt into a bounded prefix.
async fn read_capped(mut resp: reqwest::Response, max: usize, cap: BodyCap) -> Result<Vec<u8>, Error> {
    let limit = match cap {
        BodyCap::Default => max,
        BodyCap::RejectOver(n) | BodyCap::Prefix(n) => n.min(max),
    };
    // A long error page must still report its original HTTP status.
    let (limit, truncate) = if resp.status().is_success() {
        (limit, matches!(cap, BodyCap::Prefix(_)))
    } else {
        (limit.min(ERROR_BODY), true)
    };
    let too_large = Error::BodyTooLarge { limit };
    let declared = resp.content_length().unwrap_or(0);
    if declared > limit as u64 && !truncate {
        return Err(too_large);
    }
    let mut body = Vec::with_capacity(declared.min(limit.min(INITIAL_CAPACITY) as u64) as usize);
    while let Some(chunk) = resp.chunk().await.map_err(classify)? {
        let room = limit - body.len();
        if chunk.len() > room {
            if !truncate {
                return Err(too_large);
            }
            body.extend_from_slice(&chunk[..room]);
            break;
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Map a reqwest error, surfacing a policy refusal from the resolver.
fn classify(err: reqwest::Error) -> Error {
    let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(&err);
    while let Some(e) = cur {
        if let Some(denied) = e.downcast_ref::<Denied>() {
            return Error::Denied(denied.clone());
        }
        cur = e.source();
    }
    if err.is_timeout() {
        return Error::Timeout;
    }
    Error::Http(error_chain(&err.without_url()))
}

fn error_chain(err: &dyn std::error::Error) -> String {
    let mut out = err.to_string();
    let mut cur = err.source();
    while let Some(e) = cur {
        let msg = e.to_string();
        if !out.contains(&msg) {
            out.push_str(": ");
            out.push_str(&msg);
        }
        cur = e.source();
    }
    out
}

const SECRET_QUERY_KEYS: &[&str] = &["token", "key", "secret", "password", "passwd", "sig", "code", "auth"];

/// URL for logs: no userinfo or fragment; secret-looking query values masked.
pub fn redact(url: &Url) -> String {
    let mut u = url.clone();
    let _ = u.set_username("");
    let _ = u.set_password(None);
    u.set_fragment(None);
    if u.query().is_some() {
        let pairs: Vec<(String, String)> = u
            .query_pairs()
            .map(|(k, v)| {
                let lower = k.to_ascii_lowercase();
                let secret = SECRET_QUERY_KEYS.iter().any(|s| lower.contains(s));
                (k.into_owned(), if secret { "REDACTED".to_owned() } else { v.into_owned() })
            })
            .collect();
        u.query_pairs_mut().clear().extend_pairs(pairs);
    }
    u.into()
}
