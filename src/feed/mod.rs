//! Feed documents → normalised, sanitised entries (docs/design.md §4.3, §5.3).

pub mod discover;
pub mod sanitize;

use crate::store::entries::NewEntry;
use crate::store::feeds::FeedMeta;
use feed_rs::model;
use ring::digest::{SHA256, digest};
use std::fmt;
use url::Url;

pub const MAX_ENTRIES: usize = 1000;
/// Larger bodies are not stored as HTML; only the text summary is kept.
pub const MAX_CONTENT_BYTES: usize = 1 << 20;
pub const SUMMARY_CHARS: usize = 500;
pub const TITLE_CHARS: usize = 300;

/// Returned by our feed-rs id generator so we can tell real ids from
/// synthesised ones (the NUL byte cannot occur in XML text).
const GENERATED_ID: &str = "\0nanorss-generated";

/// Query parameters dropped when a link is used as a dedupe key.
const TRACKING_PARAMS: &[&str] =
    &["fbclid", "gclid", "dclid", "msclkid", "mc_cid", "mc_eid", "igshid", "yclid", "_hsenc", "_hsmi"];

#[derive(Debug)]
pub enum ParseError {
    /// DOCTYPE with an internal subset / ENTITY declarations (entity expansion attacks).
    Dtd,
    Invalid(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dtd => f.write_str("document type declarations with entities are not accepted"),
            Self::Invalid(m) => write!(f, "not a valid feed: {m}"),
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug)]
pub struct Parsed {
    pub meta: FeedMeta,
    /// RSS `<ttl>` in seconds.
    pub ttl: Option<i64>,
    pub entries: Vec<NewEntry>,
}

/// Parse RSS 0.9x/1.0/2.0, Atom or JSON Feed. `feed_url` is the final URL
/// of the response and the base for relative links.
pub fn parse(body: &[u8], feed_url: &Url) -> Result<Parsed, ParseError> {
    Ok(convert(document(body, feed_url)?, feed_url))
}

/// [`parse`], freeing the body as soon as it has been read: a large feed's bytes, its parsed form and its sanitised
/// entries are not all in memory at once.
pub fn parse_owned(body: Vec<u8>, feed_url: &Url) -> Result<Parsed, ParseError> {
    let feed = document(&body, feed_url)?;
    drop(body);
    Ok(convert(feed, feed_url))
}

fn document(body: &[u8], feed_url: &Url) -> Result<model::Feed, ParseError> {
    reject_entity_declarations(body)?;
    let parser = feed_rs::parser::Builder::new()
        .base_uri(Some(feed_url.as_str()))
        .id_generator(|_, _, _| GENERATED_ID.to_owned())
        .build();
    // Parse as is first; only a document feed-rs rejects for an empty text
    // element is scrubbed and parsed again, so well-formed feeds never pay
    // for (or are altered by) the scrub.
    match parser.parse(body) {
        Err(feed_rs::parser::ParseFeedError::ParseError(feed_rs::parser::ParseErrorKind::MissingContent {
            ..
        })) => match drop_empty_text_constructs(body) {
            std::borrow::Cow::Owned(scrubbed) => parser.parse(&scrubbed[..]),
            std::borrow::Cow::Borrowed(_) => parser.parse(body),
        },
        other => other,
    }
    .map_err(|e| ParseError::Invalid(e.to_string()))
}

fn convert(feed: model::Feed, feed_url: &Url) -> Parsed {
    let site_url = pick_link(&feed.links, feed_url);
    let meta = FeedMeta {
        title: feed.title.as_ref().map(|t| text_of(t, TITLE_CHARS)).filter(|t| !t.is_empty()),
        site_url,
        description: feed.description.as_ref().map(|t| text_of(t, SUMMARY_CHARS)).filter(|t| !t.is_empty()),
    };
    let ttl = feed.ttl.map(|minutes| i64::from(minutes) * 60);
    // Each parsed entry is dropped once it is converted, for the same reason.
    let entries = feed.entries.into_iter().take(MAX_ENTRIES).map(|e| entry(&e, feed_url)).collect();
    Parsed { meta, ttl, entries }
}

fn entry(e: &model::Entry, feed_url: &Url) -> NewEntry {
    let base = e.base.as_deref().and_then(|b| feed_url.join(b).ok()).unwrap_or_else(|| feed_url.clone());
    let url = pick_link(&e.links, &base);
    let published_at = e.published.as_ref().or(e.updated.as_ref()).map(|t| t.timestamp().as_second());
    let updated_at = e.updated.as_ref().map(|t| t.timestamp().as_second());

    // (raw, is_html)
    let body = e.content.as_ref().and_then(|c| {
        let raw = c.body.as_deref().filter(|b| !b.trim().is_empty())?;
        Some((raw, c.content_type.to_string().contains("html")))
    });
    let summary = e.summary.as_ref().filter(|s| !s.content.trim().is_empty());
    let render = |raw: &str, html: bool| if html { sanitize::html(raw, &base) } else { sanitize::text_to_html(raw) };
    let content_html = match (body, summary) {
        (Some((raw, html)), _) if raw.len() <= MAX_CONTENT_BYTES => Some(render(raw, html)),
        (Some(_), _) => None,
        (None, Some(s)) if s.content.len() <= MAX_CONTENT_BYTES => Some(render(&s.content, is_html(s))),
        (None, _) => None,
    }
    .filter(|h| !h.trim().is_empty());
    let summary_text = summary
        .map(|s| text_of(s, SUMMARY_CHARS))
        .or_else(|| {
            body.map(|(raw, html)| if html { sanitize::text(raw, SUMMARY_CHARS) } else { truncate(raw, SUMMARY_CHARS) })
        })
        .filter(|s| !s.is_empty());

    let title = e
        .title
        .as_ref()
        .map(|t| text_of(t, TITLE_CHARS))
        .filter(|t| !t.is_empty())
        .or_else(|| summary_text.as_ref().map(|s| s.chars().take(80).collect()))
        .or_else(|| url.clone())
        .unwrap_or_else(|| "(untitled)".to_owned());
    let author = e.authors.iter().find_map(|p| p.name.as_deref()).map(str::trim).filter(|a| !a.is_empty());

    let enclosures: Vec<serde_json::Value> = e
        .media
        .iter()
        .flat_map(|m| &m.content)
        .filter_map(|c| {
            let u = c.url.as_ref().filter(|u| matches!(u.scheme(), "http" | "https"))?;
            Some(serde_json::json!({
                "url": u.as_str(),
                "type": c.content_type.as_ref().map(|t| t.to_string()),
                "length": c.size,
            }))
        })
        .collect();
    let enclosures = (!enclosures.is_empty()).then(|| serde_json::Value::Array(enclosures).to_string());

    let dedupe_key = if !e.id.is_empty() && e.id != GENERATED_ID {
        format!("id:{}", e.id)
    } else if let Some(u) = url.as_deref().and_then(|u| Url::parse(u).ok()) {
        format!("url:{}", normalize_link(&u))
    } else {
        format!("hash:{}", hex(&sha256(&[title.as_bytes(), published_at.unwrap_or(0).to_string().as_bytes()])))
    };

    let mut e = NewEntry {
        dedupe_key,
        url,
        title,
        author: author.map(String::from),
        content_html,
        summary_text,
        enclosures,
        content_hash: [0; 32],
        published_at,
        updated_at,
    };
    e.content_hash = content_hash(&e);
    e
}

/// Hash over the fields whose change makes an entry "updated".
pub fn content_hash(e: &NewEntry) -> [u8; 32] {
    sha256(&[
        e.title.as_bytes(),
        e.url.as_deref().unwrap_or_default().as_bytes(),
        e.content_html.as_deref().unwrap_or_default().as_bytes(),
        e.summary_text.as_deref().unwrap_or_default().as_bytes(),
        e.enclosures.as_deref().unwrap_or_default().as_bytes(),
    ])
}

/// Preferred human-facing link (`alternate` or no rel), resolved against
/// `base`, http(s) only.
fn pick_link(links: &[model::Link], base: &Url) -> Option<String> {
    let resolve = |l: &model::Link| base.join(&l.href).ok().filter(|u| matches!(u.scheme(), "http" | "https"));
    links
        .iter()
        .filter(|l| l.rel.as_deref().is_none_or(|r| r == "alternate"))
        .find_map(resolve)
        .or_else(|| links.iter().find_map(resolve))
        .map(String::from)
}

fn is_html(t: &model::Text) -> bool {
    t.content_type.to_string().contains("html")
}

fn text_of(t: &model::Text, max: usize) -> String {
    if is_html(t) {
        sanitize::text(&t.content, max)
    } else {
        // Plain text may still contain markup-looking characters; it is
        // stored as text and escaped by whoever renders it.
        truncate(&t.content, max)
    }
}

/// Collapse whitespace and cut to `max` chars with an ellipsis.
pub fn truncate(text: &str, max: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > max {
        let mut s: String = collapsed.chars().take(max.saturating_sub(1)).collect();
        s.truncate(s.trim_end().len());
        s.push('…');
        s
    } else {
        collapsed
    }
}

/// Lower-case scheme/host (done by `Url`), no fragment, tracking parameters
/// removed, remaining query parameters sorted.
pub fn normalize_link(url: &Url) -> String {
    let mut u = url.clone();
    u.set_fragment(None);
    if u.query().is_some() {
        let mut pairs: Vec<(String, String)> = u
            .query_pairs()
            .filter(|(k, _)| {
                let k = k.to_ascii_lowercase();
                !k.starts_with("utm_") && !TRACKING_PARAMS.contains(&k.as_str())
            })
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        pairs.sort();
        if pairs.is_empty() {
            u.set_query(None);
        } else {
            u.query_pairs_mut().clear().extend_pairs(pairs);
        }
    }
    u.into()
}

/// Refuse documents that declare entities (billion laughs, XXE). A plain
/// `<!DOCTYPE rss PUBLIC ...>` without an internal subset is accepted.
///
/// Declarations can only live in the prolog, so the whole prolog is walked
/// (XML declaration, comments, processing instructions, whitespace) up to the
/// root element, however long it is; the body after it is never scanned.
/// feed-rs does not expand custom entities either; this is defence in depth.
fn reject_entity_declarations(body: &[u8]) -> Result<(), ParseError> {
    let mut rest = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body);
    loop {
        rest = &rest[rest.iter().take_while(|b| b.is_ascii_whitespace()).count()..];
        if rest.len() >= 9 && rest[..9].eq_ignore_ascii_case(b"<!doctype") {
            let end = rest.iter().position(|&b| b == b'>').unwrap_or(rest.len());
            if rest[..end].contains(&b'[') {
                return Err(ParseError::Dtd);
            }
            rest = &rest[(end + 1).min(rest.len())..];
        } else if rest.len() >= 8 && rest[..8].eq_ignore_ascii_case(b"<!entity") {
            return Err(ParseError::Dtd);
        } else if let Some(len) =
            skip_non_element(rest).filter(|_| rest.starts_with(b"<!--") || rest.starts_with(b"<?"))
        {
            rest = &rest[len..];
        } else {
            return Ok(());
        }
    }
}

/// Atom text constructs that feed-rs rejects when empty ("missing text").
const TEXT_CONSTRUCTS: &[&[u8]] = &[b"content", b"summary", b"title", b"subtitle", b"rights"];

/// Remove empty Atom text constructs (`<content></content>`, `<summary/>`,
/// whitespace, comments or empty CDATA only) so feed-rs does not reject the
/// whole document; GitHub's tags feeds, for one, always carry an empty
/// `<content>`. Only unprefixed or `atom:` elements are touched (never
/// `media:content`), an element with a `src` attribute (out-of-line content)
/// is kept, and comments, CDATA and processing instructions are skipped.
/// JSON Feed passes through unchanged.
///
/// Runs in linear time: the cursor only moves forward past every construct
/// it inspects, so hostile input cannot make it rescan the body.
fn drop_empty_text_constructs(body: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    use std::borrow::Cow;
    let text = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body);
    if text.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{') {
        return Cow::Borrowed(body);
    }
    let mut drops: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while let Some(off) = body[i..].iter().position(|&b| b == b'<') {
        let start = i + off;
        let rest = &body[start..];
        if let Some(len) = skip_non_element(rest) {
            i = start + len;
            continue;
        }
        let name_len = rest[1..]
            .iter()
            .position(|&b| !(b.is_ascii_alphanumeric() || matches!(b, b':' | b'_' | b'-' | b'.')))
            .unwrap_or(rest.len() - 1);
        let name = &rest[1..1 + name_len];
        let local = name.strip_prefix(b"atom:").unwrap_or(name);
        if name.is_empty() || !TEXT_CONSTRUCTS.contains(&local) {
            i = start + 1 + name_len;
            continue;
        }
        // Find the end of the start tag, honouring quoted attribute values.
        let mut quote = None;
        let Some(gt) = rest.iter().enumerate().skip(1 + name_len).find_map(|(k, &b)| {
            match (quote, b) {
                (None, b'"' | b'\'') => quote = Some(b),
                (Some(q), _) if b == q => quote = None,
                (None, b'>') => return Some(k),
                _ => {}
            }
            None
        }) else {
            break;
        };
        i = start + gt + 1;
        let attrs = &rest[1 + name_len..gt];
        if attrs.split(|b| b.is_ascii_whitespace()).any(|a| a.starts_with(b"src=") || a == b"src") {
            continue;
        }
        if attrs.ends_with(b"/") {
            drops.push((start, i));
            continue;
        }
        let blank = blank_prefix(&rest[gt + 1..]);
        let close = &rest[gt + 1 + blank..];
        if close.starts_with(b"</") && close[2..].starts_with(name) {
            let tail = &close[2 + name.len()..];
            let tws = tail.iter().take_while(|b| b.is_ascii_whitespace()).count();
            if tail.get(tws) == Some(&b'>') {
                i = start + gt + 1 + blank + 2 + name.len() + tws + 1;
                drops.push((start, i));
            }
        }
    }
    if drops.is_empty() {
        return Cow::Borrowed(body);
    }
    let mut out = Vec::with_capacity(body.len());
    let mut last = 0;
    for (s, e) in drops {
        out.extend_from_slice(&body[last..s]);
        last = e;
    }
    out.extend_from_slice(&body[last..]);
    Cow::Owned(out)
}

/// Length of the comment, CDATA section, processing instruction or
/// declaration `rest` starts with (to the end of input if unterminated).
fn skip_non_element(rest: &[u8]) -> Option<usize> {
    let (open, close) = [(&b"<!--"[..], &b"-->"[..]), (b"<![CDATA[", b"]]>"), (b"<?", b"?>"), (b"<!", b">")]
        .into_iter()
        .find(|(open, _)| rest.starts_with(open))?;
    Some(find(&rest[open.len()..], close).map_or(rest.len(), |p| open.len() + p + close.len()))
}

/// Length of the leading run of whitespace, comments and whitespace-only
/// CDATA sections: content feed-rs reads as empty text.
fn blank_prefix(s: &[u8]) -> usize {
    let mut n = 0;
    loop {
        let rest = &s[n..];
        let ws = rest.iter().take_while(|b| b.is_ascii_whitespace()).count();
        if ws > 0 {
            n += ws;
            continue;
        }
        let (open, close): (&[u8], &[u8]) = if rest.starts_with(b"<!--") {
            (b"<!--", b"-->")
        } else if rest.starts_with(b"<![CDATA[") {
            (b"<![CDATA[", b"]]>")
        } else {
            return n;
        };
        let Some(p) = find(&rest[open.len()..], close) else { return n };
        let inner = &rest[open.len()..open.len() + p];
        if open == b"<![CDATA[" && !inner.iter().all(u8::is_ascii_whitespace) {
            return n;
        }
        n += open.len() + p + close.len();
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut buf = Vec::new();
    for p in parts {
        buf.extend_from_slice(&(p.len() as u64).to_le_bytes());
        buf.extend_from_slice(p);
    }
    digest(&SHA256, &buf).as_ref().try_into().expect("SHA-256 is 32 bytes")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests;
