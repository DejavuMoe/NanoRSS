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
use reqwest::header::{ACCEPT, HeaderValue};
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

/// The readable part of `page`, sanitised. `Err` says why there is none.
pub fn extract(page: &[u8], url: &Url) -> Result<String, Failure> {
    if page.len() > MAX_PAGE {
        return Err(Failure("the page is too large".into()));
    }
    let html = strip_inert(&String::from_utf8_lossy(page));
    // The metadata (JSON-LD among it) is never used, only the article.
    let config =
        dom_smoothie::Config { max_elements_to_parse: MAX_ELEMENTS, disable_json_ld: true, ..Default::default() };
    let article = dom_smoothie::Readability::new(html.as_str(), Some(url.as_str()), Some(config))
        .and_then(|mut r| r.parse())
        .map_err(|_| Failure("no article text was found on the page".into()))?;
    if article.text_content.trim().chars().count() < MIN_CHARS {
        return Err(Failure("no article text was found on the page".into()));
    }
    let mut clean = sanitize::html(&article.content, url);
    if clean.len() > feed::MAX_CONTENT_BYTES {
        clean = sanitize::text_to_html(&sanitize::text_unbounded(&clean, feed::MAX_CONTENT_BYTES / 4));
    }
    Ok(clean)
}

/// Elements whose content the extractor throws away unread. `svg` is not raw text, but nothing in it is article text.
const INERT: [&str; 3] = ["script", "style", "svg"];

/// `html` without comments, scripts, styles and inline SVG. The extractor drops them anyway, but only after they
/// became part of a DOM that it copies two or three times while it works; on real pages they are often most of the
/// bytes. Like an HTML parser, a script or style ends at the first matching end tag, whatever is in between.
pub fn strip_inert(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut copied = 0;
    let mut at = 0;
    while let Some(found) = html[at..].find('<') {
        let start = at + found;
        let rest = &html[start..];
        let end = if let Some(comment) = rest.strip_prefix("<!--") {
            comment.find("-->").map_or(html.len(), |i| start + 4 + i + 3)
        } else if let Some(name) = INERT.iter().find(|n| opens(rest, n)) {
            let open_end = rest.find('>').map_or(html.len(), |i| start + i + 1);
            if *name == "svg" && html[..open_end].ends_with("/>") {
                open_end
            } else {
                closing(html, open_end, name).unwrap_or(html.len())
            }
        } else {
            at = start + 1;
            continue;
        };
        out.push_str(&html[copied..start]);
        copied = end;
        at = end;
    }
    out.push_str(&html[copied..]);
    out
}

/// Does `rest` start with the start tag `<name` (any case), followed by the end of the name?
fn opens(rest: &str, name: &str) -> bool {
    let b = rest.as_bytes();
    b.len() > name.len() + 1
        && b[1..=name.len()].eq_ignore_ascii_case(name.as_bytes())
        && matches!(b[name.len() + 1], b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r' | b'\x0c')
}

/// Just after the first end tag `</name ...>` (any case) at or after `from`.
fn closing(html: &str, from: usize, name: &str) -> Option<usize> {
    let mut at = from;
    while let Some(found) = html[at..].find("</") {
        let start = at + found;
        let b = &html.as_bytes()[start + 2..];
        if b.len() >= name.len()
            && b[..name.len()].eq_ignore_ascii_case(name.as_bytes())
            && b.get(name.len()).is_none_or(|c| !c.is_ascii_alphanumeric())
        {
            return Some(html[start..].find('>').map_or(html.len(), |i| start + i + 1));
        }
        at = start + 2;
    }
    None
}

impl Fetcher {
    /// Fetch and store the full text of one entry. `Ok(Err(_))`: the page
    /// could not be fetched or holds no article; `Ok(Ok(false))`: no such
    /// entry. `Err` only for storage problems.
    pub async fn fulltext(&self, entry_id: i64) -> anyhow::Result<Result<bool, Failure>> {
        let Some(job) = self.store.read(move |c| entries::fulltext_job(c, entry_id)).await? else {
            return Ok(Ok(false));
        };
        let result = self.fulltext_of(&job).await?;
        let now = store::now();
        let (html, result) = match result {
            Ok(html) => (Some(html), Ok(true)),
            Err(e) => (None, Err(e)),
        };
        self.store.write(move |tx| entries::set_fulltext(tx, entry_id, html.as_deref(), now)).await?;
        Ok(result)
    }

    async fn fulltext_of(&self, job: &entries::FulltextJob) -> anyhow::Result<Result<String, Failure>> {
        let url = match job.url.as_deref().map(Url::parse) {
            Some(Ok(u)) if matches!(u.scheme(), "http" | "https") => u,
            _ => return Ok(Err(Failure("this article has no link to fetch".into()))),
        };
        // A longer page is refused anyway: stop reading there.
        let mut req = Request::get(url).with_user_agent(job.user_agent.as_deref()).with_max_body(MAX_PAGE);
        req.headers.insert(ACCEPT, HeaderValue::from_static(ACCEPT_HTML));
        let page = match self.get_via(req, job.proxy_mode, job.proxy_id).await? {
            Ok(p) => p,
            Err(e) => return Ok(Err(Failure(e))),
        };
        if !page.status.is_success() {
            return Ok(Err(Failure(format!("the article page answered HTTP {}", page.status))));
        }
        let (body, final_url) = (page.body, page.url);
        crate::heavy(move || extract(&body, &final_url)).await
    }

    /// After a feed update: full text for the newest entries of a feed that
    /// asks for it and that have not been tried yet. Each entry is tried once.
    pub async fn fulltext_backlog(&self, feed_id: i64) -> anyhow::Result<()> {
        let ids = self.store.read(move |c| entries::fulltext_backlog(c, feed_id, AUTO_BATCH)).await?;
        for id in ids {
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
        let html = extract(page(&body).as_bytes(), &url).unwrap();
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
    fn a_page_without_an_article_is_a_failure() {
        let url = Url::parse("https://blog.test/posts/1").unwrap();
        assert!(extract(page("<p>Please enable cookies.</p>").as_bytes(), &url).is_err());
        assert!(extract(b"", &url).is_err());
        assert!(extract(b"\xff\xfe not html at all", &url).is_err());
    }
}
