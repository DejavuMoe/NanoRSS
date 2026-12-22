//! Translation on request (docs/design.md §5.9).
//!
//! Nothing is translated unless a reader asks. The body the reader shows is cut into parts ([`html::split`]): one
//! click sends the entry's title and the part being looked at to the configured service; the reader asks for the
//! others as they are about to be read. Every part is kept, and the whole once it is complete. Asking again returns
//! what is kept until the entry's text changes; then a complete one is stale (still shown, with a notice) until the
//! reader asks once more, and an incomplete one is not shown.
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
/// How many of them may be for parts nobody waits for yet: a click always finds a free one, or one it waits for.
const AHEAD: usize = 1;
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
    /// Seconds the service asked to wait.
    pub retry_after: Option<i64>,
}

impl Failure {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), retry_after: None }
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
    /// The service takes no more requests for now (HTTP 429). The reader waits, not a request here.
    fn limited(self, retry_after: Option<i64>) -> Self {
        Self { code: "translation_rate_limited", retry_after, ..self }
    }
    /// The entry, or its translation, is not what the reader has.
    fn stale() -> Self {
        Self::new("stale", "the article or its translation changed")
    }
    fn busy() -> Self {
        Self::new("busy", "this entry is being translated")
    }
    fn off() -> Self {
        Self::new("translation_off", "translation is not set up")
    }
    fn no_key() -> Self {
        Self::new("no_key", "no API key is saved for this translation service")
    }
    pub fn is_conflict(&self) -> bool {
        matches!(self.code, "translation_off" | "no_key" | "no_model" | "key_origin" | "busy" | "stale")
    }
}

/// A piece of the body as the reader gets it: translated, or the original it still is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartView {
    /// Sanitised.
    pub html: String,
    pub translated: bool,
    /// Characters of text left to translate in it.
    pub chars: usize,
}

/// The translation of an entry as the reader gets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct View {
    pub title: String,
    /// The body in order; a complete one is a single part. Empty when the entry has no body, and when what is
    /// kept is incomplete and no longer fits the entry (`stale`): there is nothing to show then.
    pub parts: Vec<PartView>,
    /// How many of them are not translated yet.
    pub pending: i64,
    pub target: String,
    pub provider: Provider,
    /// The model of an AI service.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub body: Body,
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
    let source = source_html(entry, row.body);
    let mut stale = row.source_key != source_key(&entry.summary.title, row.body, &source);
    let parts = if row.pending > 0 {
        stale |= row.split != html::SPLIT_VERSION;
        if stale {
            Vec::new()
        } else {
            let mut done = translations::parts(conn, row.entry_id, &row.target, provider)?;
            (0..)
                .zip(html::split(&source))
                .map(|(i, p)| match done.remove(&i) {
                    Some(html) => PartView { html, translated: true, chars: 0 },
                    None => PartView { html: p.html, translated: false, chars: p.chars },
                })
                .collect()
        }
    } else {
        row.html.into_iter().map(|html| PartView { html, translated: true, chars: 0 }).collect()
    };
    let model_changed = ai_config(settings, provider).is_some_and(|(_, m)| row.model.as_deref() != Some(m));
    Ok(Some(View {
        title: row.title,
        parts,
        pending: row.pending,
        target: row.target,
        provider: row.provider,
        model: row.model,
        body: row.body,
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

/// The part at fraction `at` of the text (0: the start).
fn part_at(parts: &[html::Part], at: f64) -> usize {
    let total: usize = parts.iter().map(|p| p.chars).sum();
    let mut before = 0;
    let last = parts.len().saturating_sub(1);
    let found = parts.iter().position(|p| {
        before += p.chars;
        p.chars > 0 && before as f64 > at * total as f64
    });
    found.unwrap_or(if at > 0.0 { last } else { 0 })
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
    /// How long the service took, without waiting for a turn.
    elapsed_ms: u64,
}

impl Answer {
    fn none(f: Failure) -> Self {
        Self { texts: Err(f), tokens: (0, 0), elapsed_ms: 0 }
    }
}

/// What a reader asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ask {
    /// The title and the part at this fraction of the body, or what is kept when it still fits. `force`: anew
    /// (another model, a poor answer).
    Start { at: f64, force: bool },
    /// One more part of what is kept. `ahead`: nobody waits for it yet.
    Part { idx: usize, ahead: bool },
}

/// What was done.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
    /// The part asked for, by [`Ask::Part`].
    pub part: Option<(usize, String)>,
    /// How long the service took; `None` when nothing was sent.
    pub elapsed_ms: Option<u64>,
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
    ahead: Semaphore,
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
            ahead: Semaphore::new(AHEAD),
        })
    }

    fn policy(&self) -> &Policy {
        self.http.policy()
    }

    /// `raw` as the endpoint of `provider` would be used, or why it cannot be (for the settings API).
    pub fn check_endpoint(&self, provider: Provider, raw: &str) -> Result<String, String> {
        ai::clean_endpoint(provider, raw, self.policy())
    }

    /// Translate entry `id`, or a part of it, as the reader shows it (`body`). `None`: no such entry.
    pub async fn translate(&self, id: i64, body: Body, ask: Ask) -> anyhow::Result<Option<Result<Done, Failure>>> {
        if !self.busy.lock().unwrap_or_else(|e| e.into_inner()).insert(id) {
            return Ok(Some(Err(Failure::busy())));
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
                let done = match &kept {
                    Some(r) if r.pending > 0 => translations::parts(c, id, &r.target, provider)?,
                    _ => Default::default(),
                };
                let key = provider.key_id().map(|k| translations::key(c, k)).transpose()?.flatten();
                Ok(Some((settings, entry, kept, done, key)))
            })
            .await?;
        let Some((settings, entry, kept, mut done, key)) = loaded else { return Ok(None) };
        if settings.translate_provider == Provider::Off {
            return Ok(Some(Err(Failure::off())));
        }
        // The full text is asked for only while it is shown, so it exists; if not, translate what is there.
        let body = if body == Body::Full && entry.full_html.is_none() { Body::Content } else { body };
        let source = source_html(&entry, body);
        let fingerprint = source_key(&entry.summary.title, body, &source);
        let kept = kept.filter(|r| {
            r.body == body && r.source_key == fingerprint && (r.pending == 0 || r.split == html::SPLIT_VERSION)
        });
        let parts = html::split(&source);
        // The row to add to, if there is one, and the part to send.
        let (kept, idx, ahead) = match (ask, kept) {
            (Ask::Start { force: false, .. }, Some(_)) => return Ok(Some(Ok(Done::default()))),
            (Ask::Start { at, .. }, _) => (None, part_at(&parts, at), false),
            (Ask::Part { .. }, None) => return Ok(Some(Err(Failure::stale()))),
            (Ask::Part { idx, .. }, Some(_)) if idx >= parts.len() => {
                return Ok(Some(Err(Failure::new("invalid_part", "the article has no such part"))));
            }
            // complete meanwhile: the reader gets the whole
            (Ask::Part { .. }, Some(r)) if r.pending == 0 => return Ok(Some(Ok(Done::default()))),
            (Ask::Part { idx, ahead }, Some(r)) => {
                if let Some(html) = done.remove(&i64::try_from(idx)?) {
                    return Ok(Some(Ok(Done { part: Some((idx, html)), elapsed_ms: None })));
                }
                (Some(r), idx, ahead)
            }
        };
        let call = match self.prepare(&settings, key) {
            Ok(c) => c,
            Err(f) => return Ok(Some(Err(f))),
        };
        let provider = call.provider;
        let part = parts.get(idx).filter(|p| p.chars > 0);
        if part.is_some_and(html::Part::too_long) && !provider.is_ai() {
            return Ok(Some(Err(Failure::new("translation_too_long", "this part is too long for one request"))));
        }
        // One at a time; the next one is asked for again.
        let _ahead = match ahead.then(|| self.ahead.try_acquire()) {
            Some(Err(_)) => return Ok(Some(Err(Failure::busy()))),
            permit => permit,
        };

        let title = html::escape(&entry.summary.title);
        let segments = part.filter(|_| provider.is_ai()).map(|p| segment::Segments::new(&p.html));
        let marked = part.filter(|_| !provider.is_ai()).map(|p| html::protect(&p.html));
        let with_title = kept.is_none();
        let mut texts = Vec::new();
        if with_title {
            texts.push(title.as_str());
        }
        texts.extend(segments.iter().flat_map(|s| &s.texts).chain(&marked).map(String::as_str));
        // The title and its translation go along with a later part, so that it uses the same words.
        let about = kept.as_ref().map(|r| (entry.summary.title.as_str(), r.title.as_str()));
        let chars = texts.iter().map(|t| t.chars().count()).sum::<usize>();
        let answer = self.call(&call, &settings.translate_target, about, &texts, chars).await?;
        drop(call.key);
        let (tokens_in, tokens_out) = answer.tokens;
        // What the answer says, as the title (when it was sent) and the part (HTML).
        let answered = answer.texts.and_then(|mut got| {
            let who = if provider == Provider::Openai { "OpenAI-compatible service" } else { "Anthropic API" };
            let t = with_title.then(|| got.remove(0));
            Ok(match &segments {
                None if provider.is_ai() => {
                    (t.map(|t| segment::plain(&t).ok_or_else(|| Failure::mismatch(who))).transpose()?, None)
                }
                None => (t, got.pop()),
                Some(s) => (
                    t.map(|t| segment::plain(&t).ok_or_else(|| Failure::mismatch(who))).transpose()?,
                    Some(s.fill(&got).ok_or_else(|| Failure::mismatch(who))?),
                ),
            })
        });
        let (t_title, t_html) = match answered {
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
        let original = parts.get(idx).map(|p| p.html.clone()).unwrap_or_default();
        let (t_title, t_html) = tokio::task::spawn_blocking(move || {
            let title = t_title.map(|t| sanitize::text(&t, feed::TITLE_CHARS));
            let base = base.unwrap_or_else(|| Url::parse("about:blank").expect("constant URL"));
            (title, t_html.map(|h| html::renumber(&sanitize::html(&h, &base), &original)))
        })
        .await?;
        let model = ai_config(&settings, provider).map(|(_, m)| m.to_owned());
        let chars = i64::try_from(chars).unwrap_or(i64::MAX);
        let now = store::now();
        let elapsed_ms = Some(answer.elapsed_ms);
        let usage = move |tx: &Connection| match tokens_in + tokens_out {
            0 => Ok(()),
            _ => translations::add_usage(tx, provider, now, 0, tokens_in, tokens_out),
        };
        if let Some(kept) = kept {
            let html = t_html.unwrap_or_default();
            let row = Row { model, ..kept };
            let (at, add) = (i64::try_from(idx)?, html.clone());
            let stored = self
                .store
                .write(move |tx| {
                    usage(tx)?;
                    translations::add(tx, &row, at, &add, chars, now)
                })
                .await?;
            return Ok(Some(if stored {
                Ok(Done { part: Some((idx, html)), elapsed_ms })
            } else {
                Err(Failure::stale())
            }));
        }
        let row = Row {
            entry_id: id,
            target: settings.translate_target.clone(),
            provider,
            body,
            source_key: fingerprint,
            title: t_title.unwrap_or_default(),
            html: None,
            parts: i64::try_from(parts.len())?,
            pending: 0,
            split: html::SPLIT_VERSION,
            chars,
            created_at: now,
            model,
        };
        // Parts with nothing to translate (images, code) are done as they are.
        let done: Vec<(i64, String)> = (0..)
            .zip(parts)
            .filter_map(|(i, p)| match &t_html {
                Some(html) if usize::try_from(i) == Ok(idx) => Some((i, html.clone())),
                _ => (p.chars == 0).then_some((i, p.html)),
            })
            .collect();
        let stored = self
            .store
            .write(move |tx| {
                usage(tx)?;
                translations::begin(tx, &row, &done)
            })
            .await?;
        Ok(stored.then_some(Ok(Done { part: None, elapsed_ms })))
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
        let answer = self.call(&call, &settings.translate_target, None, &[TEST_TEXT], TEST_TEXT.len()).await?;
        let elapsed_ms = answer.elapsed_ms;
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

    /// One request to the service, over the global default network (a plain-http endpoint directly). `about`: the
    /// article's title and its translation, for an AI service to keep to.
    async fn call(
        &self,
        call: &Call,
        target: &str,
        about: Option<(&str, &str)>,
        texts: &[&str],
        chars: usize,
    ) -> anyhow::Result<Answer> {
        let key = call.key.as_deref().map(String::as_str);
        let (who, req) = match call.provider {
            Provider::Off => return Ok(Answer::none(Failure::off())),
            Provider::Azure => {
                let key = key.unwrap_or_default();
                let region = call.region.as_deref();
                ("Azure Translator", azure::request(&self.endpoints.azure, key, region, target, texts)?)
            }
            Provider::Openai => (
                "OpenAI-compatible service",
                openai::request(&call.endpoint, key, &call.model, &ai::system(target), &ai::user(about, texts))?,
            ),
            Provider::Anthropic => (
                "Anthropic API",
                anthropic::request(
                    &call.endpoint,
                    key.unwrap_or_default(),
                    &call.model,
                    &ai::system(target),
                    &ai::user(about, texts),
                    anthropic::max_tokens(chars),
                )?,
            ),
        };
        let (got, elapsed_ms) = match self.send(call, req).await? {
            Ok(got) => got,
            Err(e) => return Ok(Answer::none(Failure::unreachable(format!("{who}: {e}")))),
        };
        let status = got.status.as_u16();
        let mut answer = match call.provider {
            Provider::Openai | Provider::Anthropic => {
                let reply = if call.provider == Provider::Openai {
                    openai::parse(status, &got.body, key)
                } else {
                    anthropic::parse(status, &got.body, key.unwrap_or_default())
                };
                let tokens = (reply.tokens_in, reply.tokens_out);
                let texts =
                    reply.text.and_then(|t| ai::parse_array(&t, texts.len()).ok_or_else(|| Failure::mismatch(who)));
                Answer { texts, tokens, elapsed_ms }
            }
            _ => Answer { texts: azure::parse(status, &got.body, texts.len()), tokens: (0, 0), elapsed_ms },
        };
        if status == 429 {
            let wait = got.headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok()?.trim().parse().ok());
            answer.texts = answer.texts.map_err(|f| f.limited(wait));
        }
        Ok(answer)
    }

    /// The answer, and how long the service took to give it.
    async fn send(&self, call: &Call, req: Request) -> anyhow::Result<Result<(Fetched, u64), String>> {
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
        let started = std::time::Instant::now();
        let got = self.http.send(route, req).await.map_err(|e| ai::translate_env(&e.to_string()));
        Ok(got.map(|got| (got, u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX))))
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
