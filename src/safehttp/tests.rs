//! End-to-end tests against in-process HTTP and SOCKS5 servers.
//!
//! Includes the M1 spike: reqwest's `socks5` route must resolve names with
//! our guarded resolver and send only the checked IP to the proxy.

use super::*;
use std::io::Write as _;
use std::net::{IpAddr, SocketAddr};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

fn url(s: &str) -> Url {
    Url::parse(s).unwrap()
}

/// Static DNS: `("host", "ip[,ip...]")`.
fn lookup(pairs: &[(&str, &str)]) -> Lookup {
    let map = pairs
        .iter()
        .map(|(host, ips)| (host.to_string(), ips.split(',').map(|ip| ip.parse::<IpAddr>().unwrap()).collect()))
        .collect();
    Lookup::Static(Arc::new(map))
}

fn opts() -> Options {
    Options {
        connect_timeout: Duration::from_secs(2),
        timeout: Duration::from_secs(3),
        max_body: 1024,
        ..Default::default()
    }
}

async fn read_head(s: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut chunk).await.unwrap();
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn resp(status: &str, extra: &str, body: &[u8]) -> Vec<u8> {
    let mut r =
        format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n", body.len()).into_bytes();
    r.extend_from_slice(body);
    r
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

/// Minimal HTTP/1.1 server. The handler gets the request head; `None`
/// means "never answer" (for timeout tests).
async fn http_server(handler: impl Fn(&str) -> Option<Vec<u8>> + Send + Sync + 'static) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handler = Arc::new(handler);
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            let handler = handler.clone();
            tokio::spawn(async move {
                let head = read_head(&mut s).await;
                match handler(&head) {
                    Some(out) => {
                        let _ = s.write_all(&out).await;
                        let _ = s.shutdown().await;
                    }
                    None => tokio::time::sleep(Duration::from_secs(30)).await,
                }
            });
        }
    });
    addr
}

#[derive(Debug, PartialEq)]
enum Target {
    Ip(SocketAddr),
    Domain(String, u16),
}

/// Fake SOCKS5 proxy (no auth): records each CONNECT target, then answers
/// the tunnelled HTTP request with `ok`.
async fn socks5_server() -> (SocketAddr, mpsc::UnboundedReceiver<Target>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut greet = [0u8; 2];
                s.read_exact(&mut greet).await.unwrap();
                let mut methods = vec![0u8; greet[1] as usize];
                s.read_exact(&mut methods).await.unwrap();
                s.write_all(&[5, 0]).await.unwrap();

                let mut req = [0u8; 4];
                s.read_exact(&mut req).await.unwrap();
                let target = match req[3] {
                    1 => {
                        let mut a = [0u8; 6];
                        s.read_exact(&mut a).await.unwrap();
                        let ip = IpAddr::from([a[0], a[1], a[2], a[3]]);
                        Target::Ip(SocketAddr::new(ip, u16::from_be_bytes([a[4], a[5]])))
                    }
                    3 => {
                        let mut len = [0u8; 1];
                        s.read_exact(&mut len).await.unwrap();
                        let mut d = vec![0u8; len[0] as usize + 2];
                        s.read_exact(&mut d).await.unwrap();
                        let port = u16::from_be_bytes([d[d.len() - 2], d[d.len() - 1]]);
                        d.truncate(d.len() - 2);
                        Target::Domain(String::from_utf8(d).unwrap(), port)
                    }
                    4 => {
                        let mut a = [0u8; 18];
                        s.read_exact(&mut a).await.unwrap();
                        let ip: [u8; 16] = a[..16].try_into().unwrap();
                        Target::Ip(SocketAddr::new(IpAddr::from(ip), u16::from_be_bytes([a[16], a[17]])))
                    }
                    other => panic!("bad ATYP {other}"),
                };
                tx.send(target).unwrap();
                s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
                read_head(&mut s).await;
                let _ = s.write_all(&resp("200 OK", "", b"ok")).await;
            });
        }
    });
    (addr, rx)
}

fn socks_proxy(scheme: ProxyScheme, addr: SocketAddr) -> ProxySpec {
    // Host name on purpose: proves the proxy's own name is exempt from the
    // private-address policy while targets are not.
    ProxySpec {
        id: 1,
        updated_at: 0,
        scheme,
        host: "localhost".into(),
        port: addr.port(),
        username: None,
        password: None,
    }
}

// ---- M1 spike / acceptance -------------------------------------------------

#[tokio::test]
async fn socks5_resolves_locally_and_sends_only_the_checked_ip() {
    let (proxy, mut seen) = socks5_server().await;
    let http = SafeHttp::with_lookup(
        Policy::default(),
        opts(),
        lookup(&[("localhost", "127.0.0.1"), ("feed.test", "93.184.215.14")]),
    )
    .unwrap();
    let spec = socks_proxy(ProxyScheme::Socks5, proxy);
    let got = http.get(Route::Proxy(&spec), Request::get(url("http://feed.test/rss"))).await.unwrap();
    assert_eq!(got.status, StatusCode::OK);
    assert_eq!(got.body, b"ok");
    assert_eq!(seen.recv().await.unwrap(), Target::Ip("93.184.215.14:80".parse().unwrap()));
}

#[tokio::test]
async fn socks5_refuses_names_resolving_to_private_addresses() {
    let (proxy, mut seen) = socks5_server().await;
    let http = SafeHttp::with_lookup(
        Policy::default(),
        opts(),
        lookup(&[("localhost", "127.0.0.1"), ("evil.test", "127.0.0.1"), ("mixed.test", "93.184.215.14,10.0.0.1")]),
    )
    .unwrap();
    let spec = socks_proxy(ProxyScheme::Socks5, proxy);
    for target in ["http://evil.test/", "http://mixed.test/", "http://127.0.0.1/", "http://[::1]/"] {
        let err = http.get(Route::Proxy(&spec), Request::get(url(target))).await.unwrap_err();
        assert!(matches!(err, Error::Denied(_)), "{target}: {err:?}");
    }
    assert!(seen.try_recv().is_err(), "no CONNECT may reach the proxy");
}

#[tokio::test]
async fn socks5h_leaves_resolution_to_the_proxy() {
    let (proxy, mut seen) = socks5_server().await;
    let http = SafeHttp::with_lookup(
        Policy::default(),
        opts(),
        lookup(&[("localhost", "127.0.0.1"), ("evil.test", "127.0.0.1")]),
    )
    .unwrap();
    let spec = socks_proxy(ProxyScheme::Socks5h, proxy);
    let got = http.get(Route::Proxy(&spec), Request::get(url("http://evil.test/"))).await.unwrap();
    assert_eq!(got.body, b"ok");
    assert_eq!(seen.recv().await.unwrap(), Target::Domain("evil.test".into(), 80));
    // URL-level checks still apply on remote-DNS routes.
    let err = http.get(Route::Proxy(&spec), Request::get(url("http://127.0.0.1/"))).await.unwrap_err();
    assert!(matches!(err, Error::Denied(_)), "{err:?}");
}

#[tokio::test]
async fn proxy_failure_is_an_error_not_a_direct_fallback() {
    // Bind and drop to get a port with nothing listening.
    let dead = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
    let http = SafeHttp::with_lookup(
        Policy::default(),
        opts(),
        lookup(&[("localhost", "127.0.0.1"), ("feed.test", "93.184.215.14")]),
    )
    .unwrap();
    let spec = socks_proxy(ProxyScheme::Socks5, dead);
    let err = http.get(Route::Proxy(&spec), Request::get(url("http://feed.test/"))).await.unwrap_err();
    assert!(matches!(err, Error::Http(_)), "{err:?}");
}

// ---- direct route ------------------------------------------------------------

#[tokio::test]
async fn direct_refuses_private_destinations() {
    let http = SafeHttp::with_lookup(
        Policy::default(),
        opts(),
        lookup(&[("evil.test", "10.0.0.1"), ("mixed.test", "93.184.215.14,127.0.0.1"), ("v6.test", "fe80::1")]),
    )
    .unwrap();
    for target in [
        "http://evil.test/",
        "http://mixed.test/",
        "http://v6.test/",
        "http://127.0.0.1/",
        "http://[::ffff:10.0.0.1]/",
        "http://localhost/",
        "http://169.254.169.254/latest/meta-data/",
    ] {
        let err = http.get(Route::Direct, Request::get(url(target))).await.unwrap_err();
        assert!(matches!(err, Error::Denied(_)), "{target}: {err:?}");
    }
}

/// Local test server reachable only because the policy re-opens loopback.
async fn local() -> (SafeHttp, u16) {
    let addr = http_server(|head| {
        let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
        let host = header(head, "host").unwrap_or_default().to_owned();
        Some(match path.as_str() {
            "/feed" => resp("200 OK", "ETag: \"v1\"\r\n", b"<rss/>"),
            "/old" => resp("301 Moved Permanently", "Location: /feed\r\n", b""),
            "/old2" => resp("308 Permanent Redirect", "Location: /old\r\n", b""),
            "/temp" => resp("302 Found", "Location: /old\r\n", b""),
            "/loop" => resp("301 Moved Permanently", "Location: /loop\r\n", b""),
            "/nolocation" => resp("302 Found", "", b""),
            "/escape" => resp("302 Found", "Location: http://169.254.169.254/\r\n", b""),
            "/cross" => {
                let other = host.replace("a.test", "b.test");
                resp("302 Found", &format!("Location: http://{other}/echo\r\n"), b"")
            }
            "/echo" => {
                let auth = header(head, "authorization").is_some();
                resp("200 OK", "", format!("auth={auth}").as_bytes())
            }
            "/big" => resp("200 OK", "", &[b'x'; 4096]),
            "/bomb" => {
                let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
                gz.write_all(&[0u8; 64 * 1024]).unwrap();
                resp("200 OK", "Content-Encoding: gzip\r\n", &gz.finish().unwrap())
            }
            "/slow" => return None,
            _ => resp("404 Not Found", "", b""),
        })
    })
    .await;
    let policy = Policy { allow_cidrs: vec!["127.0.0.0/8".parse().unwrap()], allow_ports: vec![addr.port()] };
    let http =
        SafeHttp::with_lookup(policy, opts(), lookup(&[("a.test", "127.0.0.1"), ("b.test", "127.0.0.1")])).unwrap();
    (http, addr.port())
}

#[tokio::test]
async fn fetches_and_follows_redirects() {
    let (http, port) = local().await;
    let base = format!("http://a.test:{port}");

    let got = http.get(Route::Direct, Request::get(url(&format!("{base}/feed")))).await.unwrap();
    assert_eq!(got.status, StatusCode::OK);
    assert_eq!(got.body, b"<rss/>");
    assert_eq!(got.headers.get("etag").unwrap(), "\"v1\"");
    assert!(!got.permanent_redirect);

    let got = http.get(Route::Direct, Request::get(url(&format!("{base}/old2")))).await.unwrap();
    assert_eq!(got.url.path(), "/feed");
    assert!(got.permanent_redirect, "308 then 301 are both permanent");

    let got = http.get(Route::Direct, Request::get(url(&format!("{base}/temp")))).await.unwrap();
    assert_eq!(got.url.path(), "/feed");
    assert!(!got.permanent_redirect, "a 302 in the chain makes it temporary");

    let err = http.get(Route::Direct, Request::get(url(&format!("{base}/loop")))).await.unwrap_err();
    assert!(matches!(err, Error::TooManyRedirects), "{err:?}");

    let err = http.get(Route::Direct, Request::get(url(&format!("{base}/nolocation")))).await.unwrap_err();
    assert!(matches!(err, Error::BadRedirect), "{err:?}");

    let err = http.get(Route::Direct, Request::get(url(&format!("{base}/escape")))).await.unwrap_err();
    assert!(matches!(err, Error::Denied(_)), "redirect hops are re-checked: {err:?}");
}

#[tokio::test]
async fn headers_are_dropped_on_cross_origin_redirects() {
    let (http, port) = local().await;
    let with_auth = |path: &str| {
        let mut req = Request::get(url(&format!("http://a.test:{port}{path}")));
        req.headers.insert(header::AUTHORIZATION, "Bearer secret".parse().unwrap());
        req
    };
    let same = http.get(Route::Direct, with_auth("/echo")).await.unwrap();
    assert_eq!(same.body, b"auth=true");
    let cross = http.get(Route::Direct, with_auth("/cross")).await.unwrap();
    assert_eq!(cross.url.host_str(), Some("b.test"));
    assert_eq!(cross.body, b"auth=false");
}

#[tokio::test]
async fn body_limits_apply_after_decompression() {
    let (http, port) = local().await;
    for path in ["/big", "/bomb"] {
        let err = http.get(Route::Direct, Request::get(url(&format!("http://a.test:{port}{path}")))).await.unwrap_err();
        assert!(matches!(err, Error::BodyTooLarge { limit: 1024 }), "{path}: {err:?}");
    }
}

#[tokio::test]
async fn slow_servers_time_out() {
    let (http, port) = local().await;
    let err = http.get(Route::Direct, Request::get(url(&format!("http://a.test:{port}/slow")))).await.unwrap_err();
    assert!(matches!(err, Error::Timeout), "{err:?}");
}

#[tokio::test]
async fn proxy_clients_are_cached_per_version() {
    let http = SafeHttp::with_lookup(Policy::default(), opts(), lookup(&[])).unwrap();
    let mut spec = socks_proxy(ProxyScheme::Socks5, "127.0.0.1:1080".parse().unwrap());
    let cached = |h: &SafeHttp| h.proxied.lock().unwrap().get(&1).map(|(v, _)| *v);
    http.client(Route::Proxy(&spec)).unwrap();
    assert_eq!(cached(&http), Some(0));
    spec.updated_at = 7;
    http.client(Route::Proxy(&spec)).unwrap();
    assert_eq!(cached(&http), Some(7), "editing a proxy rebuilds its client");
    http.forget_proxy(1);
    assert_eq!(cached(&http), None);
}

// ---- misc ----------------------------------------------------------------------

#[test]
fn redaction() {
    let u = url("https://user:pw@example.com/f?access_token=abc&page=2&API_KEY=x&sig=1#frag");
    assert_eq!(redact(&u), "https://example.com/f?access_token=REDACTED&page=2&API_KEY=REDACTED&sig=REDACTED");
    let spec = ProxySpec {
        password: Some("hunter2".into()),
        ..socks_proxy(ProxyScheme::Socks5, "127.0.0.1:1".parse().unwrap())
    };
    assert!(!format!("{spec:?}").contains("hunter2"));
}

#[test]
fn proxy_scheme_round_trip() {
    for s in ["http", "https", "socks5", "socks5h"] {
        assert_eq!(s.parse::<ProxyScheme>().unwrap().as_str(), s);
    }
    assert!("socks4".parse::<ProxyScheme>().is_err());
    assert!(!ProxyScheme::Socks5.resolves_remotely());
    assert!(ProxyScheme::Socks5h.resolves_remotely());
}
