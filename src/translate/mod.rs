//! Translation on request (docs/design.md §5.9).
//!
//! Nothing is translated unless a reader asks: one click sends the entry's title and the body the reader shows to
//! the configured service, in one request, and keeps the answer. Asking again returns what is kept until the
//! entry's text changes; then the kept one is stale (still shown, with a notice) until the reader asks once more.
//!
//! * Azure Translator takes the body as HTML. The AI services (OpenAI-compatible Chat Completions, Anthropic
//!   Messages) get only its text, in segments with numbered marks; the markup stays here ([`segment`]).
//! * Requests go through their own [`SafeHttp`] (`NANORSS_TRANSLATE_ALLOW_CIDRS`, `NANORSS_TRANSLATE_ALLOW_PORTS`),
//!   as POSTs that follow no redirect, over the global default network (a plain-http endpoint, which can only be an
//!   opened private address, is reached directly).
//! * A key is sealed with the keyring. An AI service's key is bound to the endpoint origin it was saved for (in its
//!   AAD too) and is sent only there, and only over https.
//! * What comes back is sanitised like feed content; code is never sent for translation.
//! * Public pages never cause a request (they only read what is kept).

mod ai;
mod anthropic;
mod azure;
mod html;
mod openai;
mod segment;

pub use ai::{ANTHROPIC_DEFAULT, MAX_ENDPOINT_LEN, OPENAI_DEFAULT, is_model};

use crate::feed::{self, sanitize};
use crate::fetch::Fetcher;
use crate::safehttp::{Fetched, Policy, Request, Route, SafeHttp};
use crate::secret::Keyring;
use crate::store::reading::{self, EntryDetail};
use crate::store::settings::Settings;
use crate::store::translations::{self, Key, Row, Usage};
use crate::store::{self, Store};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use tokio::sync::Semaphore;
use url::Url;
use zeroize::Zeroizing;

/// Target languages offered, as Azure (and BCP 47) name them.
pub const TARGETS: [&str; 14] =
    ["zh-Hans", "zh-Hant", "en", "ja", "ko", "fr", "de", "es", "pt", "it", "ru", "vi", "th", "id"];
pub const DEFAULT_TARGET: &str = "zh-Hans";
/// Requests to services at the same time; more clicks wait their turn.
const CONCURRENCY: usize = 2;
const MAX_KEY_LEN: usize = 256;
/// What the connection test sends.
const TEST_TEXT: &str = "Hello, world.";

/// The client of translation requests: a model may take minutes for a long article; the answer is JSON.
pub fn options() -> crate::safehttp::Options {
    crate::safehttp::Options { timeout: std::time::Duration::from_secs(180), max_body: 4 << 20, ..Default::default() }
}

pub fn is_target(t: &str) -> bool {
    TARGETS.contains(&t)
}

/// An Azure region name (`eastasia`, `westeurope`): it becomes a header value.
pub fn is_region(r: &str) -> bool {
    (1..=32).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// No translation: the reader shows no button.
    #[default]
    Off,
    Azure,
    /// An OpenAI-compatible Chat Completions service.
    Openai,
    /// The Anthropic Messages API, or a service compatible with it.
    Anthropic,
}

impl Provider {
    /// The services that translate (each has its own key).
    pub const SERVICES: [Self; 3] = [Self::Azure, Self::Openai, Self::Anthropic];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Azure => "azure",
            Self::Openai => "openai",
            Self::Anthropic => "anthropic",
        }
    }

    pub fn parse(s: &str) -> Self {
        Self::SERVICES.into_iter().find(|p| p.as_str() == s).unwrap_or(Self::Off)
    }

    pub fn is_ai(self) -> bool {
        matches!(self, Self::Openai | Self::Anthropic)
    }

    /// Its row in `translate_keys` (part of the key's AAD).
    fn key_id(self) -> Option<i64> {
        match self {
            Self::Off => None,
            Self::Azure => Some(1),
            Self::Openai => Some(2),
            Self::Anthropic => Some(3),
        }
    }
}

/// Which of an entry's bodies was translated: what the feed sent, or the article's own page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Body {
    #[default]
    Content,
    Full,
}

impl Body {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Content => "content",
            Self::Full => "full",
        }
    }
}

/// Why a translation did not happen, for the reader (`code`) and the person (`message`).
#[derive(Debug)]
pub struct Failure {
    pub code: &'static str,
    pub message: String,
}

impl Failure {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
    /// The service answered, and said no.
    fn rejected(message: String) -> Self {
        Self::new("translation_failed", message)
    }
    fn malformed(who: &str) -> Self {
        Self::new("translation_failed", format!("{who} answered with something that is not a translation"))
    }
    /// The model declined the text.
    fn refused(who: &str) -> Self {
        Self::new("translation_refused", format!("{who}: the model refused to translate this text"))
    }
    /// The answer reached its length limit.
    fn truncated(who: &str) -> Self {
        Self::new("translation_truncated", format!("{who}: the answer was cut off at its length limit"))
    }
    /// The answer did not keep the text's segments and marks.
    fn mismatch(who: &str) -> Self {
        Self::new("translation_mismatch", format!("{who}: the answer did not keep the structure of the text"))
    }
    /// The service could not be reached.
    fn unreachable(message: String) -> Self {
        Self::new("translation_unreachable", message)
    }
    fn off() -> Self {
        Self::new("translation_off", "translation is not set up")
    }
    fn no_key() -> Self {
        Self::new("no_key", "no API key is saved for this translation service")
    }
    pub fn is_conflict(&self) -> bool {
        matches!(self.code, "translation_off" | "no_key" | "no_model" | "key_origin" | "busy")
    }
}

/// The translation of an entry as the reader gets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct View {
    pub title: String,
    /// Sanitised. `None` when the entry has no body.
    pub html: Option<String>,
    pub target: String,
    pub provider: Provider,
    /// The model of an AI service.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub body: Body,
    /// The body was longer than the limit: its end is the original text.
    pub partial: bool,
    /// The entry changed after it was translated.
    pub stale: bool,
    /// Another model is set now: the reader may ask for its translation.
    pub model_changed: bool,
    pub created_at: i64,
}

/// The configured endpoint and model of an AI service.
fn ai_config(s: &Settings, p: Provider) -> Option<(&str, &str)> {
    match p {
        Provider::Openai => Some((&s.translate_openai_base, &s.translate_openai_model)),
        Provider::Anthropic => Some((&s.translate_anthropic_base, &s.translate_anthropic_model)),
        _ => None,
    }
}

/// The kept translation of `entry` for the configured target and service. `entry` is as stored (before any
/// Chinese conversion), or every translation would look stale.
pub fn view(conn: &Connection, entry: &EntryDetail, settings: &Settings) -> anyhow::Result<Option<View>> {
    let provider = settings.translate_provider;
    if provider == Provider::Off {
        return Ok(None);
    }
    let Some(row) = translations::get(conn, entry.summary.id, &settings.translate_target, provider)? else {
        return Ok(None);
    };
    let stale = row.source_key != source_key(&entry.summary.title, row.body, &source_html(entry, row.body));
    let model_changed = ai_config(settings, provider).is_some_and(|(_, m)| row.model.as_deref() != Some(m));
    Ok(Some(View {
        title: row.title,
        html: row.html,
        target: row.target,
        provider: row.provider,
        model: row.model,
        body: row.body,
        partial: row.partial,
        stale,
        model_changed,
        created_at: row.created_at,
    }))
}

/// The body as the reader shows it: the full text, what the feed sent, or else its summary.
fn source_html(entry: &EntryDetail, body: Body) -> String {
    let html = match body {
        Body::Full => entry.full_html.as_deref(),
        Body::Content => entry.content_html.as_deref(),
    };
    body_source(body, html, entry.summary.summary_text.as_deref())
}

/// The body that was sent: `html` (the full text or the feed's content, as `body` says), else for the feed's content
/// its summary.
fn body_source(body: Body, html: Option<&str>, summary: Option<&str>) -> String {
    match (html, summary) {
        (Some(h), _) => h.to_owned(),
        (None, Some(text)) if body == Body::Content => sanitize::text_to_html(text),
        _ => String::new(),
    }
}

/// Whether a kept translation (its `source_key` and `body`) still matches the entry as stored: `title`, and the body
/// `body` names
/// (`html`: the full text or the feed's content) with the summary. Public output uses fresh translations only.
pub fn is_fresh(key: &[u8], body: Body, title: &str, html: Option<&str>, summary: Option<&str>) -> bool {
    key == source_key(title, body, &body_source(body, html, summary))
}

/// Fingerprint of what is sent for one entry.
fn source_key(title: &str, body: Body, html: &str) -> Vec<u8> {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    for part in ["nanorss-translate-1", body.as_str(), title, html] {
        ctx.update(part.as_bytes());
        ctx.update(&[0]);
    }
    ctx.finish().as_ref()[..16].to_vec()
}

/// A key's AAD: its row, and for an AI service the endpoint origin it belongs to (a key moved to another origin
/// in the database does not open).
fn key_aad(id: i64, origin: Option<&str>) -> String {
    let aad = Keyring::aad("translate_keys", "key_enc", id);
    match origin {
        Some(o) => format!("{aad}|{o}"),
        None => aad,
    }
}

/// Where Azure lives (overridden in tests), and whether a key may go over plain http (tests only).
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub azure: Url,
    pub keys_over_http: bool,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self { azure: Url::parse(azure::DEFAULT_ENDPOINT).expect("constant URL"), keys_over_http: false }
    }
}

/// A saved key, as the settings page shows it.
#[derive(Debug, Clone, Serialize)]
pub struct KeyStatus {
    pub provider: Provider,
    pub last4: String,
    pub updated_at: i64,
    /// The endpoint origin an AI service's key is sent to.
    pub origin: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub keys: Vec<KeyStatus>,
    /// `YYYY-MM` (UTC), and what each service used in it.
    pub month: String,
    pub usage: Vec<Usage>,
    /// Translations kept.
    pub cached: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TestResult {
    pub text: String,
    pub elapsed_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub tokens_in: i64,
    pub tokens_out: i64,
}

/// What one request needs: the service, where it goes, and with which key.
struct Call {
    provider: Provider,
    /// An AI service's cleaned endpoint and model.
    endpoint: String,
    model: String,
    /// Azure's region.
    region: Option<String>,
    key: Option<Zeroizing<String>>,
}

/// What came back: one string per text sent (HTML for Azure, marked text for an AI service), and the tokens an AI
/// service reported (counted even when the answer cannot be used).
struct Answer {
    texts: Result<Vec<String>, Failure>,
    tokens: (i64, i64),
}

pub struct Translator {
    store: Store,
    http: Arc<SafeHttp>,
    fetcher: Arc<Fetcher>,
    keyring: Arc<Keyring>,
    endpoints: Endpoints,
    /// Entries being translated right now: a second click waits for nothing and is told so.
    busy: Mutex<HashSet<i64>>,
    permits: Semaphore,
}

struct BusyGuard<'a> {
    set: &'a Mutex<HashSet<i64>>,
    id: i64,
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.set.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.id);
    }
}

impl Translator {
    pub fn new(store: Store, http: Arc<SafeHttp>, fetcher: Arc<Fetcher>, endpoints: Endpoints) -> Arc<Self> {
        let keyring = fetcher.keyring().clone();
        Arc::new(Self {
            store,
            http,
            fetcher,
            keyring,
            endpoints,
            busy: Mutex::default(),
            permits: Semaphore::new(CONCURRENCY),
        })
    }

    fn policy(&self) -> &Policy {
        self.http.policy()
    }

    /// `raw` as the endpoint of `provider` would be used, or why it cannot be (for the settings API).
    pub fn check_endpoint(&self, provider: Provider, raw: &str) -> Result<String, String> {
        ai::clean_endpoint(provider, raw, self.policy())
    }

    /// Translate entry `id` as the reader shows it (`body`), unless what is kept still fits and `force` is off.
    /// `None`: no such entry.
    pub async fn translate(&self, id: i64, body: Body, force: bool) -> anyhow::Result<Option<Result<(), Failure>>> {
        if !self.busy.lock().unwrap_or_else(|e| e.into_inner()).insert(id) {
            return Ok(Some(Err(Failure::new("busy", "this entry is being translated"))));
        }
        let _guard = BusyGuard { set: &self.busy, id };
        let loaded = self
            .store
            .read(move |c| {
                let settings = Settings::load(c)?;
                let Some(entry) = reading::get(c, id)? else { return Ok(None) };
                let provider = settings.translate_provider;
                let kept = match provider {
                    Provider::Off => None,
                    p => translations::get(c, id, &settings.translate_target, p)?,
                };
                let key = provider.key_id().map(|k| translations::key(c, k)).transpose()?.flatten();
                Ok(Some((settings, entry, kept, key)))
            })
            .await?;
        let Some((settings, entry, kept, key)) = loaded else { return Ok(None) };
        if settings.translate_provider == Provider::Off {
            return Ok(Some(Err(Failure::off())));
        }
        // The full text is asked for only while it is shown, so it exists; if not, translate what is there.
        let body = if body == Body::Full && entry.full_html.is_none() { Body::Content } else { body };
        let source = source_html(&entry, body);
        let fingerprint = source_key(&entry.summary.title, body, &source);
        if !force && kept.is_some_and(|r| r.body == body && r.source_key == fingerprint) {
            return Ok(Some(Ok(())));
        }
        let call = match self.prepare(&settings, key) {
            Ok(c) => c,
            Err(f) => return Ok(Some(Err(f))),
        };

        let title = html::escape(&entry.summary.title);
        let budget = usize::try_from(settings.translate_max_chars).unwrap_or(0).saturating_sub(title.chars().count());
        let ai = call.provider.is_ai();
        let split = html::split(&if ai { source.clone() } else { html::protect(&source) }, budget);
        let segments = ai.then(|| segment::Segments::new(&split.head));
        let mut texts = vec![title.as_str()];
        match &segments {
            Some(s) => texts.extend(s.texts.iter().map(String::as_str)),
            None if !split.head.is_empty() => texts.push(&split.head),
            None => {}
        }
        let chars = texts.iter().map(|t| t.chars().count()).sum::<usize>();
        let answer = self.call(&call, &settings.translate_target, &texts, chars).await?;
        drop(call.key);
        let (tokens_in, tokens_out) = answer.tokens;
        let provider = call.provider;
        // What the answer says, as the title and the head of the body (HTML).
        let parts = answer.texts.and_then(|mut got| match &segments {
            None => {
                let head = (got.len() > 1).then(|| got.swap_remove(1));
                Ok((got.swap_remove(0), head.unwrap_or_default()))
            }
            Some(s) => {
                let who = if provider == Provider::Openai { "OpenAI-compatible service" } else { "Anthropic API" };
                let title = segment::plain(&got[0]).ok_or_else(|| Failure::mismatch(who))?;
                let head = s.fill(&got[1..]).ok_or_else(|| Failure::mismatch(who))?;
                Ok((title, head))
            }
        });
        let (t_title, head) = match parts {
            Ok(p) => p,
            Err(f) => {
                if tokens_in + tokens_out > 0 {
                    let now = store::now();
                    self.store
                        .write(move |tx| translations::add_usage(tx, provider, now, 0, tokens_in, tokens_out))
                        .await?;
                }
                return Ok(Some(Err(f)));
            }
        };

        let base = entry.summary.url.as_deref().and_then(|u| Url::parse(u).ok());
        let tail = split.tail;
        let partial = !tail.is_empty() && !source.is_empty();
        let has_body = !source.is_empty();
        let (t_title, t_html) = tokio::task::spawn_blocking(move || {
            let title = sanitize::text(&t_title, feed::TITLE_CHARS);
            let base = base.unwrap_or_else(|| Url::parse("about:blank").expect("constant URL"));
            // The tail is stored content (marked by `protect` for Azure): sanitising it again only drops the marks.
            let html = has_body.then(|| sanitize::html(&format!("{head}{tail}"), &base));
            (title, html)
        })
        .await?;
        let row = Row {
            entry_id: id,
            target: settings.translate_target.clone(),
            provider,
            body,
            source_key: fingerprint,
            title: t_title,
            html: t_html,
            partial,
            chars: i64::try_from(chars).unwrap_or(i64::MAX),
            created_at: store::now(),
            model: ai_config(&settings, provider).map(|(_, m)| m.to_owned()),
        };
        let stored = self
            .store
            .write(move |tx| {
                let stored = translations::put(tx, &row)?;
                if stored && tokens_in + tokens_out > 0 {
                    translations::add_usage(tx, provider, row.created_at, 0, tokens_in, tokens_out)?;
                }
                Ok(stored)
            })
            .await?;
        Ok(stored.then_some(Ok(())))
    }

    /// A short text through the configured service with the saved key.
    pub async fn test(&self) -> anyhow::Result<Result<TestResult, Failure>> {
        let (settings, key) = self
            .store
            .read(|c| {
                let settings = Settings::load(c)?;
                let key = settings.translate_provider.key_id().map(|k| translations::key(c, k)).transpose()?.flatten();
                Ok((settings, key))
            })
            .await?;
        if settings.translate_provider == Provider::Off {
            return Ok(Err(Failure::off()));
        }
        let call = match self.prepare(&settings, key) {
            Ok(c) => c,
            Err(f) => return Ok(Err(f)),
        };
        let started = std::time::Instant::now();
        let answer = self.call(&call, &settings.translate_target, &[TEST_TEXT], TEST_TEXT.len()).await?;
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let (tokens_in, tokens_out) = answer.tokens;
        let provider = call.provider;
        if tokens_in + tokens_out > 0 {
            let now = store::now();
            self.store.write(move |tx| translations::add_usage(tx, provider, now, 0, tokens_in, tokens_out)).await?;
        }
        let ai = provider.is_ai();
        let model = ai.then(|| call.model.clone());
        Ok(answer.texts.and_then(|mut t| {
            let text = t.swap_remove(0);
            let text = if ai { segment::plain(&text).ok_or_else(|| Failure::mismatch("the service"))? } else { text };
            Ok(TestResult { text: sanitize::text(&text, 200), elapsed_ms, model, tokens_in, tokens_out })
        }))
    }

    /// The service, endpoint, model and key a request uses, or why there is none.
    fn prepare(&self, s: &Settings, key: Option<Key>) -> Result<Call, Failure> {
        let provider = s.translate_provider;
        let id = provider.key_id().ok_or_else(Failure::off)?;
        let Some((raw, model)) = ai_config(s, provider) else {
            let key = self.open_key(id, key).ok_or_else(Failure::no_key)?;
            let region = s.translate_region.clone();
            return Ok(Call { provider, endpoint: String::new(), model: String::new(), region, key: Some(key) });
        };
        if model.is_empty() {
            return Err(Failure::new("no_model", "no model is set for this translation service"));
        }
        let endpoint =
            ai::clean_endpoint(provider, raw, self.policy()).map_err(|e| Failure::new("invalid_endpoint", e))?;
        let origin = ai::origin(&endpoint);
        let key = match key {
            Some(k) if k.origin.as_deref() != Some(origin.as_str()) => {
                return Err(Failure::new(
                    "key_origin",
                    "the key was saved for another endpoint; save it again for this one",
                ));
            }
            Some(k) => Some(self.open_key(id, Some(k)).ok_or_else(Failure::no_key)?),
            None if provider == Provider::Anthropic => return Err(Failure::no_key()),
            None => None,
        };
        if key.is_some() && !ai::is_secure(&endpoint) && !self.endpoints.keys_over_http {
            return Err(Failure::new("insecure_endpoint", "a key is only sent over https"));
        }
        Ok(Call { provider, endpoint, model: model.to_owned(), region: None, key })
    }

    fn open_key(&self, id: i64, key: Option<Key>) -> Option<Zeroizing<String>> {
        let key = key?;
        match self.keyring.open_string(&key_aad(id, key.origin.as_deref()), &key.key_enc) {
            Ok(secret) => Some(secret),
            Err(e) => {
                tracing::warn!(error = %e, "translation key cannot be decrypted; save it again");
                None
            }
        }
    }

    /// One request to the service, over the global default network (a plain-http endpoint directly).
    async fn call(&self, call: &Call, target: &str, texts: &[&str], chars: usize) -> anyhow::Result<Answer> {
        let key = call.key.as_deref().map(String::as_str);
        let (who, req) = match call.provider {
            Provider::Off => return Ok(Answer { texts: Err(Failure::off()), tokens: (0, 0) }),
            Provider::Azure => {
                let key = key.unwrap_or_default();
                let region = call.region.as_deref();
                ("Azure Translator", azure::request(&self.endpoints.azure, key, region, target, texts)?)
            }
            Provider::Openai => (
                "OpenAI-compatible service",
                openai::request(&call.endpoint, key, &call.model, &ai::system(target), &ai::user(texts))?,
            ),
            Provider::Anthropic => (
                "Anthropic API",
                anthropic::request(
                    &call.endpoint,
                    key.unwrap_or_default(),
                    &call.model,
                    &ai::system(target),
                    &ai::user(texts),
                    anthropic::max_tokens(chars),
                )?,
            ),
        };
        let got = match self.send(call, req).await? {
            Ok(got) => got,
            Err(e) => return Ok(Answer { texts: Err(Failure::unreachable(format!("{who}: {e}"))), tokens: (0, 0) }),
        };
        let status = got.status.as_u16();
        Ok(match call.provider {
            Provider::Openai | Provider::Anthropic => {
                let reply = if call.provider == Provider::Openai {
                    openai::parse(status, &got.body, key)
                } else {
                    anthropic::parse(status, &got.body, key.unwrap_or_default())
                };
                let tokens = (reply.tokens_in, reply.tokens_out);
                let texts =
                    reply.text.and_then(|t| ai::parse_array(&t, texts.len()).ok_or_else(|| Failure::mismatch(who)));
                Answer { texts, tokens }
            }
            _ => Answer { texts: azure::parse(status, &got.body, texts.len()), tokens: (0, 0) },
        })
    }

    async fn send(&self, call: &Call, req: Request) -> anyhow::Result<Result<Fetched, String>> {
        let local = call.provider.is_ai() && !ai::is_secure(&call.endpoint);
        let spec = if local {
            None
        } else {
            match self.fetcher.default_proxy().await? {
                Ok(spec) => spec,
                Err(e) => return Ok(Err(e)),
            }
        };
        let route = spec.as_ref().map_or(Route::Direct, Route::Proxy);
        let _permit = self.permits.acquire().await?;
        Ok(self.http.send(route, req).await.map_err(|e| ai::translate_env(&e.to_string())))
    }

    pub async fn status(&self) -> anyhow::Result<Status> {
        let now = store::now();
        self.store
            .read(move |c| {
                let mut keys = Vec::new();
                for p in Provider::SERVICES {
                    if let Some(id) = p.key_id()
                        && let Some(k) = translations::key(c, id)?
                    {
                        keys.push(KeyStatus {
                            provider: p,
                            last4: k.last4,
                            updated_at: k.updated_at,
                            origin: k.origin,
                        });
                    }
                }
                Ok(Status {
                    keys,
                    month: translations::month(now),
                    usage: translations::usage(c, now)?,
                    cached: translations::count(c)?,
                })
            })
            .await
    }

    /// Seal and keep `key` for `provider`; an AI service's key for the endpoint configured now. It is checked only
    /// for shape: the connection test sends it.
    pub async fn set_key(&self, provider: Provider, key: Zeroizing<String>) -> anyhow::Result<Result<(), Failure>> {
        let Some(id) = provider.key_id() else { return Ok(Err(Failure::new("invalid_provider", "no such service"))) };
        let key = key.trim();
        if key.is_empty() || key.len() > MAX_KEY_LEN || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Ok(Err(Failure::new("invalid_key", "the key is empty or malformed")));
        }
        let origin = if provider.is_ai() {
            let settings = self.store.read(Settings::load).await?;
            let (raw, _) = ai_config(&settings, provider).unwrap_or_default();
            let endpoint = match ai::clean_endpoint(provider, raw, self.policy()) {
                Ok(e) => e,
                Err(e) => return Ok(Err(Failure::new("invalid_endpoint", e))),
            };
            if !ai::is_secure(&endpoint) && !self.endpoints.keys_over_http {
                return Ok(Err(Failure::new("insecure_endpoint", "a key is only sent over https")));
            }
            Some(ai::origin(&endpoint))
        } else {
            None
        };
        let last4: String = key.chars().skip(key.chars().count().saturating_sub(4)).collect();
        let sealed = Key {
            key_enc: self.keyring.seal(&key_aad(id, origin.as_deref()), key.as_bytes()),
            last4,
            updated_at: store::now(),
            origin,
        };
        self.store.write(move |tx| translations::set_key(tx, id, &sealed)).await?;
        Ok(Ok(()))
    }

    pub async fn delete_key(&self, provider: Provider) -> anyhow::Result<()> {
        if let Some(id) = provider.key_id() {
            self.store.write(move |tx| translations::delete_key(tx, id)).await?;
        }
        Ok(())
    }
}
