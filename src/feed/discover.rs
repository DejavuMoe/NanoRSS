//! Feed autodiscovery: `<link rel="alternate" type="…feed type…">` in HTML.
//!
//! A small tag scanner instead of a full HTML parser: we only need the
//! attributes of `<link>` elements, and every result is re-validated as a
//! URL (and later fetched through `safehttp`) anyway.

use serde::Serialize;
use url::Url;

pub const MAX_CANDIDATES: usize = 20;

const FEED_TYPES: &[&str] = &[
    "application/rss+xml",
    "application/atom+xml",
    "application/feed+json",
    "application/json",
    "application/rdf+xml",
    "application/xml",
    "text/xml",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Candidate {
    pub url: String,
    pub title: Option<String>,
}

/// Feed links declared by an HTML page, resolved against `base`.
pub fn links(html: &str, base: &Url) -> Vec<Candidate> {
    // ASCII lowercasing keeps byte offsets (and char boundaries) intact.
    let lower = html.to_ascii_lowercase();
    let base = base_href(html, &lower).and_then(|h| base.join(&h).ok()).unwrap_or_else(|| base.clone());
    let mut out: Vec<Candidate> = Vec::new();
    for attrs in tags(html, &lower, "link") {
        let get = |name: &str| attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
        let rel_ok =
            get("rel").is_some_and(|r| r.split_ascii_whitespace().any(|t| t.eq_ignore_ascii_case("alternate")));
        let type_ok = get("type").is_some_and(|t| {
            let t = t.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
            FEED_TYPES.contains(&t.as_str())
        });
        let Some(href) = get("href").filter(|_| rel_ok && type_ok) else { continue };
        let Ok(mut url) = base.join(href.trim()) else { continue };
        if !matches!(url.scheme(), "http" | "https") {
            continue;
        }
        url.set_fragment(None);
        let url = url.to_string();
        if out.iter().any(|c| c.url == url) {
            continue;
        }
        let title = get("title").map(str::trim).filter(|t| !t.is_empty()).map(|t| t.chars().take(300).collect());
        out.push(Candidate { url, title });
        if out.len() == MAX_CANDIDATES {
            break;
        }
    }
    out
}

/// How many icon links of one page are worth trying.
const MAX_ICONS: usize = 3;

/// Icon links declared by an HTML page, resolved against `base`: `rel="icon"`
/// first, then touch icons. SVG is left out (see `fetch::icon::sniff`).
pub fn icons(html: &str, base: &Url) -> Vec<Url> {
    let lower = html.to_ascii_lowercase();
    let base = base_href(html, &lower).and_then(|h| base.join(&h).ok()).unwrap_or_else(|| base.clone());
    let mut plain = Vec::new();
    let mut touch = Vec::new();
    for attrs in tags(html, &lower, "link") {
        let get = |name: &str| attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
        let rel =
            |want: &str| get("rel").is_some_and(|r| r.split_ascii_whitespace().any(|t| t.eq_ignore_ascii_case(want)));
        let list = if rel("icon") {
            &mut plain
        } else if rel("apple-touch-icon") || rel("apple-touch-icon-precomposed") {
            &mut touch
        } else {
            continue;
        };
        if get("type").is_some_and(|t| t.trim().eq_ignore_ascii_case("image/svg+xml")) {
            continue;
        }
        let Some(Ok(mut url)) = get("href").map(|h| base.join(h.trim())) else { continue };
        if !matches!(url.scheme(), "http" | "https") || url.path().to_ascii_lowercase().ends_with(".svg") {
            continue;
        }
        url.set_fragment(None);
        if !list.contains(&url) {
            list.push(url);
        }
    }
    for url in touch {
        if !plain.contains(&url) {
            plain.push(url);
        }
    }
    plain.truncate(MAX_ICONS);
    plain
}

fn base_href(html: &str, lower: &str) -> Option<String> {
    let attrs = tags(html, lower, "base").next()?;
    attrs.into_iter().find(|(k, _)| k == "href").map(|(_, v)| v)
}

/// Attribute lists of every `<name …>` start tag, outside comments.
fn tags<'a>(html: &'a str, lower: &'a str, name: &'a str) -> impl Iterator<Item = Vec<(String, String)>> + 'a {
    let open = format!("<{name}");
    let mut pos = 0;
    std::iter::from_fn(move || {
        loop {
            let rest = &lower[pos..];
            let tag = rest.find(&open)?;
            if let Some(comment) = rest.find("<!--").filter(|c| *c < tag) {
                pos += comment + rest[comment..].find("-->").map_or(rest.len() - comment, |e| e + 3);
                continue;
            }
            let start = pos + tag + open.len();
            let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
            pos = end;
            if lower[start..].starts_with(|c: char| c.is_ascii_whitespace() || c == '/') {
                return Some(attributes(&html[start..end]));
            }
        }
    })
}

/// `name=value` pairs; names lowercased, values entity-decoded.
fn attributes(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_ascii_whitespace() || *c == '/').is_some() {}
        let mut name = String::new();
        while let Some(c) = chars.next_if(|c| !c.is_ascii_whitespace() && !matches!(c, '=' | '/' | '>')) {
            name.push(c.to_ascii_lowercase());
        }
        if name.is_empty() {
            if chars.next().is_none() {
                return out;
            }
            continue;
        }
        while chars.next_if(char::is_ascii_whitespace).is_some() {}
        let mut value = String::new();
        if chars.next_if_eq(&'=').is_some() {
            while chars.next_if(char::is_ascii_whitespace).is_some() {}
            match chars.next_if(|c| *c == '"' || *c == '\'') {
                Some(q) => value.extend(chars.by_ref().take_while(|c| *c != q)),
                None => {
                    while let Some(c) = chars.next_if(|c| !c.is_ascii_whitespace()) {
                        value.push(c);
                    }
                }
            }
        }
        out.push((name, decode_entities(&value)));
    }
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_feed_links() {
        let base = Url::parse("https://blog.test/posts/1").unwrap();
        let html = r#"<!doctype html><html><head>
            <!-- <link rel="alternate" type="application/rss+xml" href="/commented"> -->
            <LINK REL="alternate stylesheet" TYPE="application/rss+xml" HREF="/feed.xml" title=" Main ">
            <link rel=alternate type='application/atom+xml; charset=utf-8' href=atom.xml>
            <link rel="alternate" type="application/feed+json" href="https://cdn.test/f.json?a=1&amp;b=2#x"/>
            <link rel="alternate" type="text/html" href="/other-lang">
            <link rel="stylesheet" type="application/rss+xml" href="/nope">
            <link rel="alternate" type="application/rss+xml" href="javascript:alert(1)">
            <link rel="alternate" type="application/rss+xml" href="/feed.xml">
            <linkfoo rel="alternate" type="application/rss+xml" href="/linkfoo">
            </head></html>"#;
        let got = links(html, &base);
        let urls: Vec<&str> = got.iter().map(|c| c.url.as_str()).collect();
        assert_eq!(
            urls,
            ["https://blog.test/feed.xml", "https://blog.test/posts/atom.xml", "https://cdn.test/f.json?a=1&b=2"]
        );
        assert_eq!(got[0].title.as_deref(), Some("Main"));
        assert_eq!(got[1].title, None);
    }

    #[test]
    fn finds_icon_links() {
        let base = Url::parse("https://blog.test/posts/1").unwrap();
        let html = r#"<head>
            <link rel="apple-touch-icon" href="/touch.png">
            <link rel="icon" type="image/svg+xml" href="/icon.svg">
            <link rel="mask-icon" href="/mask.svg">
            <link rel="SHORTCUT ICON" href="favicon.ico#x">
            <link rel="icon" href="/logo.svg">
            <link rel="icon" href="data:image/png;base64,AAAA">
            <link rel="icon" sizes="32x32" href="https://cdn.test/32.png">
            <link rel="stylesheet" href="/icon.css">
            </head>"#;
        let got: Vec<String> = icons(html, &base).into_iter().map(String::from).collect();
        assert_eq!(
            got,
            ["https://blog.test/posts/favicon.ico", "https://cdn.test/32.png", "https://blog.test/touch.png"]
        );
        assert!(icons("<html>none", &base).is_empty());
    }

    #[test]
    fn honours_base_href() {
        let base = Url::parse("https://site.test/a/b").unwrap();
        let html = r#"<base href="https://other.test/x/"><link rel="alternate" type="application/rss+xml" href="rss">"#;
        assert_eq!(links(html, &base)[0].url, "https://other.test/x/rss");
        assert!(links("<html>no links", &base).is_empty());
        assert!(links("<link", &base).is_empty());
    }

    #[test]
    fn stops_at_the_caps() {
        let base = Url::parse("https://site.test/").unwrap();
        let html: String = (0..MAX_CANDIDATES + 5)
            .map(|i| {
                format!(
                    "<link rel=alternate type=application/rss+xml href=/f{i}><link rel=icon href=/i{i}.png>\
                     <link rel=apple-touch-icon href=/t{i}.png>"
                )
            })
            .collect();
        let got = links(&html, &base);
        assert_eq!(got.len(), MAX_CANDIDATES);
        assert_eq!(got[MAX_CANDIDATES - 1].url, format!("https://site.test/f{}", MAX_CANDIDATES - 1));
        let icons: Vec<String> = icons(&html, &base).into_iter().map(String::from).collect();
        assert_eq!(icons, ["https://site.test/i0.png", "https://site.test/i1.png", "https://site.test/i2.png"]);
    }

    /// Pieces of real head markup, so generated pages reach every branch of the scanner.
    const PIECES: &[&str] = &[
        "<link",
        "<LINK",
        "<linkx",
        "<base",
        " href=",
        " HREF=",
        " rel=",
        " type=",
        " title=",
        "\"",
        "'",
        ">",
        "/>",
        " ",
        "\t",
        "=",
        "alternate",
        "icon",
        "apple-touch-icon",
        "stylesheet",
        "application/rss+xml",
        "application/atom+xml; charset=utf-8",
        "image/svg+xml",
        "/feed.xml",
        "https://x.test/a#f",
        "//cdn.test/i.png",
        "javascript:alert(1)",
        "data:image/png;base64,AA",
        "mailto:a@b",
        "../up",
        "x.svg",
        "&amp;",
        "&quot;",
        "&#39;",
        "<!--",
        "-->",
        "é",
        "中",
        "😀",
        "\u{0}",
    ];

    proptest::proptest! {
        /// Whatever a page holds: no panic, at most 20 feed candidates and 3 icons, each an absolute http(s) URL
        /// without a fragment, none twice, titles within 300 characters, and the same answer every time.
        #[test]
        fn arbitrary_pages_give_bounded_absolute_results(
            tokens in proptest::collection::vec(proptest::sample::select(PIECES), 0..200),
            noise in ".{0,40}",
        ) {
            let base = Url::parse("https://site.test/dir/page").unwrap();
            let html = tokens.concat() + &noise;
            let found = links(&html, &base);
            proptest::prop_assert!(found.len() <= MAX_CANDIDATES);
            for (i, c) in found.iter().enumerate() {
                let u = Url::parse(&c.url).unwrap();
                proptest::prop_assert!(matches!(u.scheme(), "http" | "https") && u.fragment().is_none(), "{}", c.url);
                proptest::prop_assert!(c.title.as_ref().is_none_or(|t| !t.is_empty() && t.chars().count() <= 300));
                proptest::prop_assert!(found[..i].iter().all(|d| d.url != c.url));
            }
            proptest::prop_assert_eq!(&found, &links(&html, &base));

            let icons = icons(&html, &base);
            proptest::prop_assert!(icons.len() <= MAX_ICONS);
            for (i, u) in icons.iter().enumerate() {
                proptest::prop_assert!(matches!(u.scheme(), "http" | "https") && u.fragment().is_none(), "{}", u);
                proptest::prop_assert!(!u.path().to_ascii_lowercase().ends_with(".svg"), "{}", u);
                proptest::prop_assert!(!icons[..i].contains(u));
            }
        }
    }
}
