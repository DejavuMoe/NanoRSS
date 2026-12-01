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
    let html = String::from_utf8_lossy(page);
    let config = dom_smoothie::Config { max_elements_to_parse: MAX_ELEMENTS, ..Default::default() };
    let article = dom_smoothie::Readability::new(html.as_ref(), Some(url.as_str()), Some(config))
        .and_then(|mut r| r.parse())
        .map_err(|_| Failure("no article text was found on the page".into()))?;
    if article.text_content.trim().chars().count() < MIN_CHARS {
        return Err(Failure("no article text was found on the page".into()));
    }
    let mut clean = sanitize::html(&article.content, url);
    if clean.len() > feed::MAX_CONTENT_BYTES {
        clean = sanitize::text_to_html(&sanitize::text(&clean, feed::MAX_CONTENT_BYTES / 4));
    }
    Ok(clean)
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
        let html = result.as_ref().ok().cloned();
        self.store.write(move |tx| entries::set_fulltext(tx, entry_id, html.as_deref(), now)).await?;
        Ok(result.map(|_| true))
    }

    async fn fulltext_of(&self, job: &entries::FulltextJob) -> anyhow::Result<Result<String, Failure>> {
        let url = match job.url.as_deref().map(Url::parse) {
            Some(Ok(u)) if matches!(u.scheme(), "http" | "https") => u,
            _ => return Ok(Err(Failure("this article has no link to fetch".into()))),
        };
        let mut req = Request::get(url).with_user_agent(job.user_agent.as_deref());
        req.headers.insert(ACCEPT, HeaderValue::from_static(ACCEPT_HTML));
        let page = match self.get_via(req, job.proxy_mode, job.proxy_id).await? {
            Ok(p) => p,
            Err(e) => return Ok(Err(Failure(e))),
        };
        if !page.status.is_success() {
            return Ok(Err(Failure(format!("the article page answered HTTP {}", page.status))));
        }
        let (body, final_url) = (page.body, page.url);
        Ok(tokio::task::spawn_blocking(move || extract(&body, &final_url)).await?)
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
    fn a_page_without_an_article_is_a_failure() {
        let url = Url::parse("https://blog.test/posts/1").unwrap();
        assert!(extract(page("<p>Please enable cookies.</p>").as_bytes(), &url).is_err());
        assert!(extract(b"", &url).is_err());
        assert!(extract(b"\xff\xfe not html at all", &url).is_err());
    }
}
