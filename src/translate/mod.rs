//! Translation on request (docs/design.md §5.9).
//!
//! Nothing is translated unless a reader asks: one click sends the entry's title and the body the reader shows to
//! the configured provider, in one request, and keeps the answer. Asking again returns what is kept until the
//! entry's text changes; then the kept one is stale (still shown, with a notice) until the reader asks once more.
//!
//! * Requests go through their own [`SafeHttp`] (`NANORSS_TRANSLATE_ALLOW_CIDRS`), as POSTs that follow no
//!   redirect, over the global default proxy.
//! * The API key is sealed with the keyring and only ever sent to the provider's endpoint.
//! * What comes back is sanitised like feed content; code blocks are not sent for translation.
//! * Public pages never cause a request (they only read what is kept).

mod azure;
mod html;

use crate::feed::{self, sanitize};
use crate::fetch::Fetcher;
use crate::safehttp::{Route, SafeHttp};
use crate::secret::Keyring;
use crate::store::reading::{self, EntryDetail};
use crate::store::settings::Settings;
use crate::store::translations::{self, Key, Row};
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
/// Requests to providers at the same time; more clicks wait their turn.
const CONCURRENCY: usize = 2;
const MAX_KEY_LEN: usize = 256;
/// What the connection test sends.
const TEST_TEXT: &str = "Hello, world.";

/// The client of translation requests: a provider (an AI one later) may take long; its answer is JSON, not a feed.
pub fn options() -> crate::safehttp::Options {
    crate::safehttp::Options { timeout: std::time::Duration::from_secs(60), max_body: 4 << 20, ..Default::default() }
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
}

impl Provider {
    /// The services that translate (each has its own key).
    pub const SERVICES: [Self; 1] = [Self::Azure];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Azure => "azure",
        }
    }

    /// Its row in `translate_keys` (part of the key's AAD).
    fn key_id(self) -> Option<i64> {
        match self {
            Self::Off => None,
            Self::Azure => Some(1),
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
    /// The provider answered, and said no.
    fn rejected(message: String) -> Self {
        Self::new("translation_failed", message)
    }
    fn malformed(who: &str) -> Self {
        Self::new("translation_failed", format!("{who} answered with something that is not a translation"))
    }
    /// The provider could not be reached.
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
        matches!(self.code, "translation_off" | "no_key" | "busy")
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
    pub body: Body,
    /// The body was longer than the limit: its end is the original text.
    pub partial: bool,
    /// The entry changed after it was translated.
    pub stale: bool,
    pub created_at: i64,
}

/// The kept translation of `entry` for the configured target and provider. `entry` is as stored (before any
/// Chinese conversion), or every translation would look stale.
pub fn view(conn: &Connection, entry: &EntryDetail, settings: &Settings) -> anyhow::Result<Option<View>> {
    if settings.translate_provider == Provider::Off {
        return Ok(None);
    }
    let Some(row) = translations::get(conn, entry.summary.id, &settings.translate_target, settings.translate_provider)?
    else {
        return Ok(None);
    };
    let stale = row.source_key != source_key(&entry.summary.title, row.body, &source_html(entry, row.body));
    Ok(Some(View {
        title: row.title,
        html: row.html,
        target: row.target,
        provider: row.provider,
        body: row.body,
        partial: row.partial,
        stale,
        created_at: row.created_at,
    }))
}

/// The body as the reader shows it: the full text, what the feed sent, or else its summary.
fn source_html(entry: &EntryDetail, body: Body) -> String {
    let html = match body {
        Body::Full => entry.full_html.as_deref(),
        Body::Content => entry.content_html.as_deref(),
    };
    match (html, &entry.summary.summary_text) {
        (Some(h), _) => h.to_owned(),
        (None, Some(text)) if body == Body::Content => sanitize::text_to_html(text),
        _ => String::new(),
    }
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

fn key_aad(id: i64) -> String {
    Keyring::aad("translate_keys", "key_enc", id)
}

/// Where the providers live (overridden in tests).
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub azure: Url,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self { azure: Url::parse(azure::DEFAULT_ENDPOINT).expect("constant URL") }
    }
}

/// A saved key, as the settings page shows it.
#[derive(Debug, Clone, Serialize)]
pub struct KeyStatus {
    pub provider: Provider,
    pub last4: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub keys: Vec<KeyStatus>,
    /// `YYYY-MM` (UTC) and the characters sent in it.
    pub month: String,
    pub month_chars: i64,
    /// Translations kept.
    pub cached: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TestResult {
    pub text: String,
    pub elapsed_ms: u64,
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

    /// Translate entry `id` as the reader shows it (`body`), unless what is kept still fits. `None`: no such entry.
    pub async fn translate(&self, id: i64, body: Body) -> anyhow::Result<Option<Result<(), Failure>>> {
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
        let Some(key_id) = settings.translate_provider.key_id() else { return Ok(Some(Err(Failure::off()))) };
        // The full text is asked for only while it is shown, so it exists; if not, translate what is there.
        let body = if body == Body::Full && entry.full_html.is_none() { Body::Content } else { body };
        let source = source_html(&entry, body);
        let fingerprint = source_key(&entry.summary.title, body, &source);
        if kept.is_some_and(|r| r.body == body && r.source_key == fingerprint) {
            return Ok(Some(Ok(())));
        }
        let Some(secret) = self.open_key(key_id, key) else { return Ok(Some(Err(Failure::no_key()))) };

        let title = html::escape(&entry.summary.title);
        let budget = usize::try_from(settings.translate_max_chars).unwrap_or(0).saturating_sub(title.chars().count());
        let split = html::split(&html::protect(&source), budget);
        let chars = title.chars().count() + split.head.chars().count();
        let mut texts = vec![title.as_str()];
        if !split.head.is_empty() {
            texts.push(&split.head);
        }
        let answer = match self.call(&secret, &settings, &texts).await? {
            Ok(t) => t,
            Err(f) => return Ok(Some(Err(f))),
        };
        drop(secret);

        let base = entry.summary.url.as_deref().and_then(|u| Url::parse(u).ok());
        let tail = split.tail;
        let partial = !tail.is_empty() && !source.is_empty();
        let has_body = !source.is_empty();
        let (t_title, t_html) = tokio::task::spawn_blocking(move || {
            let mut answer = answer.into_iter();
            let title = sanitize::text(&answer.next().unwrap_or_default(), feed::TITLE_CHARS);
            let base = base.unwrap_or_else(|| Url::parse("about:blank").expect("constant URL"));
            // The tail is stored content, marked by `protect`: sanitising it again only drops the marks.
            let html = has_body.then(|| sanitize::html(&format!("{}{tail}", answer.next().unwrap_or_default()), &base));
            (title, html)
        })
        .await?;
        let row = Row {
            entry_id: id,
            target: settings.translate_target,
            provider: settings.translate_provider,
            body,
            source_key: fingerprint,
            title: t_title,
            html: t_html,
            partial,
            chars: i64::try_from(chars).unwrap_or(i64::MAX),
            created_at: store::now(),
        };
        let stored = self.store.write(move |tx| translations::put(tx, &row)).await?;
        Ok(stored.then_some(Ok(())))
    }

    /// A short text through the configured provider with the saved key.
    pub async fn test(&self) -> anyhow::Result<Result<TestResult, Failure>> {
        let (settings, key) = self
            .store
            .read(|c| {
                let settings = Settings::load(c)?;
                let key = settings.translate_provider.key_id().map(|k| translations::key(c, k)).transpose()?.flatten();
                Ok((settings, key))
            })
            .await?;
        let Some(key_id) = settings.translate_provider.key_id() else { return Ok(Err(Failure::off())) };
        let Some(secret) = self.open_key(key_id, key) else { return Ok(Err(Failure::no_key())) };
        let started = std::time::Instant::now();
        let answer = self.call(&secret, &settings, &[TEST_TEXT]).await?;
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Ok(answer.map(|mut t| TestResult { text: sanitize::text(&t.swap_remove(0), 200), elapsed_ms }))
    }

    fn open_key(&self, id: i64, key: Option<Key>) -> Option<Zeroizing<String>> {
        let key = key?;
        match self.keyring.open_string(&key_aad(id), &key.key_enc) {
            Ok(secret) => Some(secret),
            Err(e) => {
                tracing::warn!(error = %e, "translation key cannot be decrypted; save it again");
                None
            }
        }
    }

    /// One request to the configured provider, over the global default proxy.
    async fn call(
        &self,
        key: &str,
        settings: &Settings,
        texts: &[&str],
    ) -> anyhow::Result<Result<Vec<String>, Failure>> {
        let req = match settings.translate_provider {
            Provider::Off => return Ok(Err(Failure::off())),
            Provider::Azure => azure::request(
                &self.endpoints.azure,
                key,
                settings.translate_region.as_deref(),
                &settings.translate_target,
                texts,
            )?,
        };
        let spec = match self.fetcher.default_proxy().await? {
            Ok(spec) => spec,
            Err(e) => return Ok(Err(Failure::unreachable(e))),
        };
        let route = spec.as_ref().map_or(Route::Direct, Route::Proxy);
        let _permit = self.permits.acquire().await?;
        match self.http.send(route, req).await {
            Ok(answer) => Ok(azure::parse(answer.status.as_u16(), &answer.body, texts.len())),
            Err(e) => Ok(Err(Failure::unreachable(format!("Azure Translator: {e}")))),
        }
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
                        keys.push(KeyStatus { provider: p, last4: k.last4, updated_at: k.updated_at });
                    }
                }
                Ok(Status {
                    keys,
                    month: translations::month(now),
                    month_chars: translations::usage(c, now)?,
                    cached: translations::count(c)?,
                })
            })
            .await
    }

    /// Seal and keep `key` for `provider`. It is checked only for shape: the connection test sends it.
    pub async fn set_key(&self, provider: Provider, key: Zeroizing<String>) -> anyhow::Result<Result<(), Failure>> {
        let Some(id) = provider.key_id() else { return Ok(Err(Failure::new("invalid_provider", "no such service"))) };
        let key = key.trim();
        if key.is_empty() || key.len() > MAX_KEY_LEN || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Ok(Err(Failure::new("invalid_key", "the key is empty or malformed")));
        }
        let last4: String = key.chars().skip(key.chars().count().saturating_sub(4)).collect();
        let sealed = Key { key_enc: self.keyring.seal(&key_aad(id), key.as_bytes()), last4, updated_at: store::now() };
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
