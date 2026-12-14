//! Site icons: fetched through the same route as the feed itself (its proxy
//! included), stored in the database and served from our own origin, so the
//! browser never contacts the source site for them.
//!
//! Best effort and off the fetch path: a failure here is never a feed error.

use super::Fetcher;
use crate::feed::discover;
use crate::safehttp::Request;
use crate::store::{self, icons};
use url::Url;

/// Larger files are not icons worth keeping.
const MAX_BYTES: usize = 128 * 1024;
/// How much of the site's page is searched for `<link rel="icon">`.
const MAX_PAGE: usize = 256 * 1024;
const MAX_CANDIDATES: usize = 4;

/// The image type of `body`, from its first bytes. Only raster formats: an
/// SVG served from our origin could carry script.
pub fn sniff(body: &[u8]) -> Option<&'static str> {
    match body {
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("image/gif"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0, 0, 1, 0, n, 0, ..] if *n > 0 => Some("image/x-icon"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

impl Fetcher {
    /// Look for the icon of feed `id` if it is time to. `Ok(true)`: an icon
    /// was stored. `Err` only for storage problems.
    pub async fn refresh_icon(&self, id: i64) -> anyhow::Result<bool> {
        let now = store::now();
        let Some(job) = self.store.read(move |c| icons::job(c, id, now)).await? else { return Ok(false) };
        let found = self.find_icon(&job).await;
        let stored = found.is_some();
        let rev = job.config_rev;
        let written = self
            .store
            .write(move |tx| icons::put(tx, id, rev, found.as_ref().map(|(mime, data)| (*mime, data.as_slice())), now))
            .await?;
        Ok(stored && written)
    }

    /// The site's page says where its icon is; `/favicon.ico` is the fallback.
    async fn find_icon(&self, job: &icons::Job) -> Option<(&'static str, Vec<u8>)> {
        let http = |u: &Url| matches!(u.scheme(), "http" | "https");
        let site = job.site_url.as_deref().and_then(|s| Url::parse(s).ok()).filter(http);
        let site = site.or_else(|| Url::parse(&job.url).ok().and_then(|u| u.join("/").ok()).filter(http))?;
        let get =
            |req: Request| self.get_via(req.with_user_agent(job.user_agent.as_deref()), job.proxy_mode, job.proxy_id);

        let mut candidates = Vec::new();
        // Where the site's page really is, after its redirects: the fallback lives on that host.
        let mut home = site;
        if let Ok(Ok(page)) = get(Request::get(home.clone()).truncated_at(MAX_PAGE)).await
            && page.status.is_success()
        {
            // Up to 256 KiB of markup: scanned on a blocking thread, not the one runtime thread that serves requests.
            home = page.url;
            let (body, url) = (page.body, home.clone());
            candidates = crate::blocking(move || discover::icons(&String::from_utf8_lossy(&body), &url))
                .await
                .unwrap_or_default();
        }
        if let Ok(fallback) = home.join("/favicon.ico")
            && !candidates.contains(&fallback)
        {
            candidates.push(fallback);
        }
        for url in candidates.into_iter().take(MAX_CANDIDATES) {
            let Ok(Ok(res)) = get(Request::get(url).with_max_body(MAX_BYTES)).await else { continue };
            if res.status.is_success()
                && let Some(mime) = sniff(&res.body)
            {
                return Some((mime, res.body));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::sniff;

    #[test]
    fn only_raster_images_are_icons() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), Some("image/png"));
        assert_eq!(sniff(b"GIF89a\x01\0"), Some("image/gif"));
        assert_eq!(sniff(b"\xff\xd8\xff\xe0\0\x10JFIF"), Some("image/jpeg"));
        assert_eq!(sniff(b"\0\0\x01\0\x02\0\x10\x10"), Some("image/x-icon"));
        assert_eq!(sniff(b"RIFF\x24\0\0\0WEBPVP8 "), Some("image/webp"));
        for not in
            [&b"<svg xmlns=\"http://www.w3.org/2000/svg\">"[..], b"<!doctype html>", b"", b"\0\0\x01\0\0\0", b"GIF"]
        {
            assert_eq!(sniff(not), None, "{not:?}");
        }
    }
}
