//! Full text: the article's own page, fetched over the feed's route, reduced
//! to its readable part and sanitised like feed content.
//!
//! Feeds that only send summaries are the reason. It runs on request (the
//! reader's "full text" button) and, for feeds that ask for it, for each new
//! entry after a fetch. What the feed sent is kept next to it, untouched.

use super::Fetcher;
use crate::feed::{self, sanitize};
use crate::safehttp::Request;
use crate::store::{self, entries};
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderValue};
use std::borrow::Cow;
use url::Url;

/// A page larger than this is not read.
const MAX_PAGE: usize = 4 << 20;
/// Fewer characters than this is a cookie wall or an error page, not an article.
const MIN_CHARS: usize = 200;
/// DOM nodes the extractor will walk before giving up.
const MAX_ELEMENTS: usize = 30_000;
/// How many new entries of one feed are fetched after one feed update.
const AUTO_BATCH: usize = 20;

const ACCEPT_HTML: &str = "text/html, application/xhtml+xml;q=0.9, */*;q=0.5";

/// Why a page gave no full text; shown to the user as is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure(pub String);

use crate::feed::sanitize::strip_inert;

/// Media types worth handing to the extractor; anything else (PDF, images, JSON) is refused before it is parsed.
fn is_page_type(mime: &str) -> bool {
    mime.starts_with("text/") || mime == "application/xhtml+xml"
}

/// The media type and charset of a `Content-Type` value, lower-cased.
fn content_type(value: &str) -> (String, Option<String>) {
    let mut parts = value.split(';');
    let mime = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
    let charset = parts.find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.trim().eq_ignore_ascii_case("charset").then(|| v.trim().trim_matches('"').to_ascii_lowercase())
    });
    (mime, charset)
}

/// Windows-1252 code points of the bytes 0x80..=0x9f (C1 controls in ISO-8859-1); undefined bytes stay as they are.
const CP1252_HIGH: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{2c6}', '\u{2030}',
    '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}',
    '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}',
    '\u{17e}', '\u{178}',
];

/// The page as text: UTF-8 (borrowing zero-copy when valid; BOM dropped, invalid sequences replaced), or the
/// single-byte charsets that are still common on old sites when the server names them. Other charsets are read as
/// UTF-8.
pub fn decode<'a>(page: &'a [u8], charset: Option<&str>) -> Cow<'a, str> {
    match charset {
        Some("iso-8859-1" | "latin1" | "l1" | "us-ascii" | "ascii") => {
            Cow::Owned(page.iter().map(|&b| char::from(b)).collect())
        }
        Some("windows-1252" | "cp1252" | "x-cp1252") => Cow::Owned(
            page.iter()
                .map(|&b| if (0x80..0xa0).contains(&b) { CP1252_HIGH[usize::from(b - 0x80)] } else { char::from(b) })
                .collect(),
        ),
        _ => String::from_utf8_lossy(page.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(page)),
    }
}

/// The readable part of `page`, sanitised. `content_type` is the response's `Content-Type`, if it had one: a type
/// that is not a page is refused, and its charset is honoured. `Err` says why there is no text.
#[cfg(test)]
pub fn extract(page: &[u8], content_type_header: Option<&str>, url: &Url) -> Result<String, Failure> {
    let html = prepare_html(page, content_type_header)?;
    extract_stripped(html, url)
}

/// Same as [`extract`], freeing the raw response bytes before Readability builds the DOM.
fn extract_owned(page: Vec<u8>, content_type_header: Option<&str>, url: &Url) -> Result<String, Failure> {
    let html = prepare_html(&page, content_type_header)?;
    drop(page);
    extract_stripped(html, url)
}

fn prepare_html(page: &[u8], content_type_header: Option<&str>) -> Result<String, Failure> {
    if page.len() > MAX_PAGE {
        return Err(Failure("the page is too large".into()));
    }
    let (mime, charset) = content_type_header.map(content_type).unwrap_or_default();
    if !mime.is_empty() && !is_page_type(&mime) {
        return Err(Failure(format!("the article link is not a web page ({mime})")));
    }
    Ok(strip_inert(&decode(page, charset.as_deref())))
}

fn extract_stripped(html: String, url: &Url) -> Result<String, Failure> {
    // The metadata (JSON-LD among it) is never used, only the article.
    let config =
        dom_smoothie::Config { max_elements_to_parse: MAX_ELEMENTS, disable_json_ld: true, ..Default::default() };
    let mut reader = dom_smoothie::Readability::new(html.as_str(), Some(url.as_str()), Some(config))
        .map_err(|_| Failure("no article text was found on the page".into()))?;
    drop(html);
    let article = reader.parse().map_err(|_| Failure("no article text was found on the page".into()))?;
    let clean = sanitize::html(&article.content, url);
    let text = sanitize::text_unbounded(&clean, feed::MAX_CONTENT_BYTES);
    if text.trim().chars().count() < MIN_CHARS {
        return Err(Failure("no article text was found on the page".into()));
    }
    if clean.len() <= feed::MAX_CONTENT_BYTES {
        return Ok(clean);
    }
    Ok(bounded_text_html(&text, feed::MAX_CONTENT_BYTES))
}

/// `text` as HTML paragraphs of at most `max` bytes: escaping can make the HTML several times longer than the text,
/// so the text is cut by bytes until its HTML fits.
fn bounded_text_html(text: &str, max: usize) -> String {
    let mut budget = text.len().min(max);
    loop {
        let html = sanitize::text_to_html(sanitize::prefix(text, budget));
        if html.len() <= max || budget == 0 {
            return html;
        }
        budget = (budget as u128 * max as u128 / html.len() as u128) as usize;
        budget = budget.saturating_sub(1);
    }
}

impl Fetcher {
    /// Fetch and store the full text of one entry. `Ok(Err(_))`: the page
    /// could not be fetched or holds no article; `Ok(Ok(false))`: no such
    /// entry. `Err` only for storage problems.
    pub async fn fulltext(&self, entry_id: i64) -> anyhow::Result<Result<bool, Failure>> {
        // The reader's button and the background pass may ask for the same entry: the page is fetched once.
        if !super::lock(&self.fulltext_busy).insert(entry_id) {
            return Ok(Err(Failure("the full text of this article is being fetched right now".into())));
        }
        let _busy = super::InflightGuard { set: &self.fulltext_busy, id: entry_id };
        let Some(job) = self.store.read(move |c| entries::fulltext_job(c, entry_id)).await? else {
            return Ok(Ok(false));
        };
        let result = self.fulltext_of(&job).await?;
        let now = store::now();
        let (html, result) = match result {
            Ok(html) => (Some(html), Ok(true)),
            Err(e) => (None, Err(e)),
        };
        let written =
            self.store.write(move |tx| entries::set_fulltext(tx, entry_id, &job, html.as_deref(), now)).await?;
        Ok(if written { result } else { Ok(false) })
    }

    async fn fulltext_of(&self, job: &entries::FulltextJob) -> anyhow::Result<Result<String, Failure>> {
        let url = match job.url.as_deref().map(Url::parse) {
            Some(Ok(u)) if matches!(u.scheme(), "http" | "https") => u,
            _ => return Ok(Err(Failure("this article has no link to fetch".into()))),
        };
        // A longer page is refused anyway: stop reading there.
        let mut req = Request::get(url).with_user_agent(job.user_agent.as_deref()).with_max_body(MAX_PAGE);
        req.headers.insert(ACCEPT, HeaderValue::from_static(ACCEPT_HTML));
        let page = match self.get_via(req, job.proxy).await? {
            Ok(p) => p,
            Err(e) => return Ok(Err(Failure(e))),
        };
        if !page.status.is_success() {
            return Ok(Err(Failure(format!("the article page answered HTTP {}", page.status))));
        }
        let ty = page.headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(str::to_owned);
        if let Some((mime, _)) = ty.as_deref().map(content_type)
            && !mime.is_empty()
            && !is_page_type(&mime)
        {
            // Refused before the heavy queue: a PDF or an image is never worth a turn there.
            return Ok(Err(Failure(format!("the article link is not a web page ({mime})"))));
        }
        let (body, final_url) = (page.body, page.url);
        crate::heavy(move || extract_owned(body, ty.as_deref(), &final_url)).await
    }

    /// After a feed update: full text for the newest entries of a feed that
    /// asks for it and that have not been tried yet. Each entry is tried once.
    pub async fn fulltext_backlog(&self, feed_id: i64) -> anyhow::Result<()> {
        let ids = self.store.read(move |c| entries::fulltext_backlog(c, feed_id, AUTO_BATCH)).await?;
        for id in ids {
            // Drain concurrent feed fetches before pulling a multi-megabyte article page in the background, so
            // feed bodies and Readability DOMs never stack in memory at the same time.
            let _permits = self.global.acquire_many(self.concurrency).await?;
            if let Err(Failure(why)) = self.fulltext(id).await? {
                tracing::debug!(entry = id, why, "no full text");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(body: &str) -> String {
        format!(
            "<!doctype html><html><head><title>A post</title></head><body>
             <nav><a href='/'>Home</a> <a href='/about'>About</a> <a href='/tags'>Tags</a></nav>
             <article><h1>A post</h1>{body}</article>
             <footer><p>Copyright</p><script>track()</script></footer></body></html>"
        )
    }

    #[test]
    fn keeps_the_article_and_sanitises_it() {
        let para = "The quick brown fox jumps over the lazy dog, again and again, until the page is long enough. ";
        let body = format!(
            "<p>{}</p><p onclick='x()'>{}<a href='/more' style='color:red'>more</a></p>
             <p>{}<img src='pic.png' onerror='x()'></p><script>alert(1)</script>",
            para.repeat(4),
            para.repeat(4),
            para.repeat(4)
        );
        let url = Url::parse("https://blog.test/posts/1").unwrap();
        let html = extract(page(&body).as_bytes(), None, &url).unwrap();
        assert!(html.contains("quick brown fox"));
        assert!(html.contains("href=\"https://blog.test/more\""), "{html}");
        assert!(html.contains("src=\"https://blog.test/posts/pic.png\""), "{html}");
        for gone in ["<script", "onclick", "onerror", "style=", "track()", "alert(1)", "Copyright", ">Home<"] {
            assert!(!html.contains(gone), "{gone} survived: {html}");
        }
    }

    #[test]
    fn inert_markup_is_dropped_before_parsing() {
        let page = "<p>keep 1</p><SCRIPT type=x>if (a < b) { s = '</p>' }</Script ><p>keep 2</p>\
                    <style>p > a { }</style><!-- a <script> in a comment --><svg viewBox='0 0 1 1'><path d='M0'/></svg>\
                    <svg class='icon'/><p>keep 3 · 中文</p><scripts>stays</scripts><svgx>stays</svgx>";
        assert_eq!(
            strip_inert(page),
            "<p>keep 1</p><p>keep 2</p><p>keep 3 · 中文</p><scripts>stays</scripts><svgx>stays</svgx>"
        );
        // unterminated: the rest is what a parser would have swallowed
        assert_eq!(strip_inert("<p>a</p><script>never ends"), "<p>a</p>");
        assert_eq!(strip_inert("<p>a</p><!-- open"), "<p>a</p>");
        assert_eq!(strip_inert("a < b <"), "a < b <");
    }

    proptest::proptest! {
        /// For any text, stripping never panics, never grows it, and leaves text without markup alone.
        #[test]
        fn stripping_is_safe_on_any_text(s in ".*", plain in "[^<]*") {
            proptest::prop_assert!(strip_inert(&s).len() <= s.len());
            proptest::prop_assert_eq!(strip_inert(&plain), plain);
        }
    }

    #[test]
    fn text_removed_by_sanitization_is_not_an_article() {
        let url = Url::parse("https://blog.test/posts/1").unwrap();
        let page = format!("<article><p><math>{}</math></p></article>", "An entire paragraph of text. ".repeat(50));
        assert!(extract(page.as_bytes(), None, &url).is_err());
    }

    #[test]
    fn a_page_without_an_article_is_a_failure() {
        let url = Url::parse("https://blog.test/posts/1").unwrap();
        assert!(extract(page("<p>Please enable cookies.</p>").as_bytes(), None, &url).is_err());
        assert!(extract(b"", None, &url).is_err());
        assert!(extract(b"\xff\xfe not html at all", None, &url).is_err());
    }

    fn article() -> String {
        let para = "The quick brown fox jumps over the lazy dog, again and again, until the page is long enough. ";
        page(&format!("<p>{}</p><p>{}</p>", para.repeat(4), para.repeat(4)))
    }

    /// A link to a PDF, an image or JSON is refused by its type, before the extractor sees a byte of it.
    #[test]
    fn only_pages_are_extracted() {
        let url = Url::parse("https://blog.test/posts/1").unwrap();
        let body = article();
        for ty in ["application/pdf", "image/png", "application/json; charset=utf-8", "application/octet-stream"] {
            let err = extract(body.as_bytes(), Some(ty), &url).unwrap_err();
            assert!(err.0.contains("not a web page"), "{ty}: {err:?}");
        }
        for ty in ["text/html", "TEXT/HTML; charset=UTF-8", "application/xhtml+xml", "text/plain"] {
            assert!(extract(body.as_bytes(), Some(ty), &url).is_ok(), "{ty}");
        }
    }

    /// A Latin-1 or Windows-1252 page is read in its charset, not as broken UTF-8.
    #[test]
    fn single_byte_charsets_are_decoded() {
        assert_eq!(decode(b"caf\xe9", Some("iso-8859-1")), "café");
        assert_eq!(decode(b"\x93quoted\x94 \x80", Some("windows-1252")), "\u{201c}quoted\u{201d} €");
        assert_eq!(decode("\u{feff}naïve".as_bytes(), Some("utf-8")), "naïve");
        assert_eq!(decode(b"caf\xe9", None), "caf\u{fffd}");
        let url = Url::parse("https://blog.test/posts/1").unwrap();
        let latin1: Vec<u8> = article().replace("lazy dog", "lazy d\u{f6}g").chars().map(|c| c as u8).collect();
        let html = extract(&latin1, Some("text/html; charset=ISO-8859-1"), &url).unwrap();
        assert!(html.contains("lazy dög"), "{html}");
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

        /// Whatever text has to be cut, the HTML made of it never exceeds the byte limit (escaping included): the
        /// fallback used to cut by characters, so text heavy in `&` or CJK came out far larger.
        #[test]
        fn the_text_fallback_fits_the_byte_limit(
            unit in proptest::sample::select(vec!["&", "\"", "中文", "a b ", "<>", "😀\n\n"]),
            reps in 1usize..4000,
            max in 64usize..4096,
        ) {
            let text = unit.repeat(reps);
            let html = bounded_text_html(&text, max);
            proptest::prop_assert!(html.len() <= max, "{} > {}", html.len(), max);
        }
    }
}
