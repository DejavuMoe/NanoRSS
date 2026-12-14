//! OPML 2.0 subscription lists: export, parse and import (one folder level).

use crate::safehttp::MAX_URL_LEN;
use crate::store::feeds::{self, Changes, FeedInfo, NewFeed, ProxyMode};
use crate::store::folders::{self, Folder};
use quick_xml::XmlVersion;
use quick_xml::escape::escape;
use quick_xml::events::{BytesStart, Event};
use rusqlite::Connection;
use serde::Serialize;
use std::fmt::Write as _;

pub const MAX_BYTES: usize = 2 << 20;
pub const MAX_OUTLINES: usize = 5000;
const TITLE_CHARS: usize = 300;
/// Namespace of our own outline attribute `nanorss:userTitle="1"`: the title is the owner's, not the feed's.
pub const NAMESPACE: &str = "https://github.com/DejavuMoe/NanoRSS";

/// One subscription found in an OPML document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outline {
    /// Whole, up to [`MAX_URL_LEN`]; a longer one is kept one character longer than that, so validation rejects it
    /// instead of subscribing to a cut-off address.
    pub url: String,
    pub title: Option<String>,
    /// Name of the nearest enclosing category outline.
    pub folder: Option<String>,
    /// The title was set by the owner (`nanorss:userTitle="1"`): keep it as the feed's own title changes.
    pub user_title: bool,
}

pub fn export(folders: &[Folder], feeds: &[FeedInfo], created: i64) -> String {
    let date = httpdate::fmt_http_date(std::time::UNIX_EPOCH + std::time::Duration::from_secs(created.max(0) as u64));
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\" xmlns:nanorss=\"{NAMESPACE}\">\n<head>\n"
    );
    let _ =
        writeln!(out, "  <title>NanoRSS subscriptions</title>\n  <dateCreated>{date}</dateCreated>\n</head>\n<body>");
    let feed_line = |out: &mut String, f: &FeedInfo, indent: &str| {
        let title = escape(f.title.as_str());
        let _ = write!(
            out,
            "{indent}<outline type=\"rss\" text=\"{title}\" title=\"{title}\" xmlUrl=\"{}\"",
            escape(f.url.as_str())
        );
        if let Some(site) = &f.site_url {
            let _ = write!(out, " htmlUrl=\"{}\"", escape(site.as_str()));
        }
        if f.user_title.is_some() {
            out.push_str(" nanorss:userTitle=\"1\"");
        }
        out.push_str("/>\n");
    };
    for folder in folders {
        let name = escape(folder.name.as_str());
        let _ = writeln!(out, "  <outline text=\"{name}\" title=\"{name}\">");
        for f in feeds.iter().filter(|f| f.folder_id == Some(folder.id)) {
            feed_line(&mut out, f, "    ");
        }
        out.push_str("  </outline>\n");
    }
    for f in feeds.iter().filter(|f| f.folder_id.is_none_or(|id| !folders.iter().any(|d| d.id == id))) {
        feed_line(&mut out, f, "  ");
    }
    out.push_str("</body>\n</opml>\n");
    out
}

/// Subscriptions in document order. Rejects DTDs with internal subsets.
pub fn parse(body: &[u8]) -> Result<Vec<Outline>, String> {
    let body = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body);
    let text = std::str::from_utf8(body).map_err(|_| "OPML must be UTF-8".to_owned())?;
    let mut reader = quick_xml::Reader::from_str(text);
    // Category outline names (None for non-category outlines with children).
    let mut stack: Vec<Option<String>> = Vec::new();
    let mut out = Vec::new();
    let mut seen_root = false;
    loop {
        let event = reader.read_event().map_err(|e| format!("invalid XML: {e}"))?;
        match event {
            Event::DocType(d) => {
                let d = d.to_ascii_uppercase();
                if d.contains('[') || d.contains("ENTITY") {
                    return Err("document type declarations are not accepted".into());
                }
            }
            Event::Start(e) | Event::Empty(e) if !seen_root => {
                if e.local_name().as_ref() != "opml" {
                    return Err("not an OPML document".into());
                }
                seen_root = true;
            }
            Event::Start(e) if e.local_name().as_ref() == "outline" => {
                let o = outline(&e)?;
                stack.push(if o.url.is_none() { o.label.clone() } else { None });
                push_feed(&mut out, o, &stack[..stack.len() - 1])?;
            }
            Event::Empty(e) if e.local_name().as_ref() == "outline" => {
                push_feed(&mut out, outline(&e)?, &stack)?;
            }
            Event::End(e) if e.local_name().as_ref() == "outline" => {
                stack.pop();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !seen_root {
        return Err("not an OPML document".into());
    }
    Ok(out)
}

struct RawOutline {
    url: Option<String>,
    label: Option<String>,
    user_title: bool,
}

fn outline(e: &BytesStart<'_>) -> Result<RawOutline, String> {
    let (mut url, mut title, mut text, mut user_title) = (None, None, None, false);
    for attr in e.attributes() {
        let attr = attr.map_err(|e| format!("invalid XML attribute: {e}"))?;
        let key = attr.key.local_name();
        let key = key.as_ref();
        let prefixed = attr.key.prefix().is_some();
        let (slot, limit) = if key.eq_ignore_ascii_case("xmlUrl") && !prefixed {
            (&mut url, MAX_URL_LEN + 1)
        } else if key == "title" && !prefixed {
            (&mut title, TITLE_CHARS)
        } else if key == "text" && !prefixed {
            (&mut text, TITLE_CHARS)
        } else if key == "userTitle" && prefixed {
            user_title = attr.value.as_ref() == "1";
            continue;
        } else {
            continue;
        };
        let value =
            attr.normalized_value(XmlVersion::Implicit1_0).map_err(|e| format!("invalid XML attribute: {e}"))?;
        let value = value.trim();
        if !value.is_empty() {
            *slot = Some(value.chars().take(limit).collect::<String>());
        }
    }
    Ok(RawOutline { url, label: title.or(text), user_title })
}

fn push_feed(out: &mut Vec<Outline>, o: RawOutline, parents: &[Option<String>]) -> Result<(), String> {
    let Some(url) = o.url else { return Ok(()) };
    if out.len() >= MAX_OUTLINES {
        return Err(format!("more than {MAX_OUTLINES} subscriptions"));
    }
    let folder = parents.iter().rev().find_map(Clone::clone);
    let user_title = o.user_title && o.label.is_some();
    out.push(Outline { url, title: o.label, folder, user_title });
    Ok(())
}

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct ImportStats {
    pub imported: usize,
    /// Already subscribed (or repeated within the file).
    pub existing: usize,
    pub failed: Vec<ImportFailure>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ImportFailure {
    pub url: String,
    pub error: String,
}

/// Insert validated subscriptions (URLs already normalised and checked),
/// creating folders by name. New feeds inherit the default proxy and are
/// due immediately.
pub fn import(conn: &Connection, items: &[(String, Outline)], now: i64) -> anyhow::Result<ImportStats> {
    let mut stats = ImportStats::default();
    for (url, o) in items {
        if feeds::id_by_url(conn, url)?.is_some() {
            stats.existing += 1;
            continue;
        }
        let folder_id = match o.folder.as_deref().and_then(folder_name) {
            Some(name) => Some(folders::find_or_create(conn, &name, now)?),
            None => None,
        };
        let title = o.title.clone().unwrap_or_else(|| fallback_title(url));
        let feed = NewFeed {
            url: url.clone(),
            title: title.clone(),
            folder_id,
            proxy_mode: ProxyMode::Inherit,
            proxy_id: None,
        };
        let id = feeds::insert(conn, &feed, now)?;
        if o.user_title && o.title.is_some() {
            feeds::update(conn, id, &Changes { user_title: Some(Some(title)), ..Default::default() }, now)?;
        }
        stats.imported += 1;
    }
    Ok(stats)
}

/// Title of an outline that has none: the host of its URL. Never the URL itself, whose user name, password, path
/// or query (a private feed's token) would show wherever the title does, public collections included.
fn fallback_title(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches('[').trim_end_matches(']').to_owned()))
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "(untitled)".to_owned())
}

/// A category label as a folder name: control characters dropped, cut to the longest name a folder may have.
/// Another reader's long or odd label still files its feeds together rather than not at all.
fn folder_name(label: &str) -> Option<String> {
    let clean: String = label.chars().filter(|c| !c.is_control()).collect();
    let cut: String = clean.trim().chars().take(folders::MAX_NAME_CHARS).collect();
    folders::clean_name(&cut)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use proptest::strategy::Strategy;

    #[test]
    fn parse_nested_and_hostile_documents() {
        let doc = br#"<?xml version="1.0"?>
            <opml version="2.0"><head><title>x</title></head><body>
              <outline text="Tech &amp; News">
                <outline text="A" xmlUrl="https://a.test/feed"/>
                <outline text="Group"><outline title="B" xmlUrl="https://b.test/rss"/></outline>
              </outline>
              <outline type="rss" text="C" xmlurl=" https://c.test/atom "/>
              <outline text="empty category"/>
            </body></opml>"#;
        let got = parse(doc).unwrap();
        let o = |url: &str, title: &str, folder: Option<&str>| Outline {
            url: url.into(),
            title: Some(title.into()),
            folder: folder.map(Into::into),
            user_title: false,
        };
        assert_eq!(
            got,
            vec![
                o("https://a.test/feed", "A", Some("Tech & News")),
                o("https://b.test/rss", "B", Some("Group")),
                o("https://c.test/atom", "C", None),
            ]
        );

        let bomb = br#"<?xml version="1.0"?><!DOCTYPE opml [<!ENTITY a "aaaa">]><opml><body/></opml>"#;
        assert!(parse(bomb).unwrap_err().contains("document type"));
        assert!(parse(b"<rss/>").is_err());
        assert!(parse(b"<opml><body><outline xmlUrl=\"&undefined;\"/></body></opml>").is_err());
        assert!(parse(b"\xff\xfe").is_err());
        assert_eq!(parse(b"<opml/>").unwrap(), vec![]);
    }

    #[test]
    fn export_import_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        let items = |pairs: &[(&str, &str, Option<&str>)]| -> Vec<(String, Outline)> {
            pairs
                .iter()
                .map(|(url, title, folder)| {
                    let o = Outline {
                        url: (*url).into(),
                        title: Some((*title).into()),
                        folder: folder.map(Into::into),
                        user_title: false,
                    };
                    ((*url).to_owned(), o)
                })
                .collect()
        };
        let original = items(&[
            ("https://a.test/feed?x=1&y=<2>", "A \"quoted\" & <b>", Some("News")),
            ("https://b.test/rss", "B", Some("Blogs")),
            ("https://c.test/atom", "C", None),
            ("https://d.test/rss", "D", Some("News")),
        ]);
        let stats = import(&c, &original, 10).unwrap();
        assert_eq!((stats.imported, stats.existing), (4, 0));
        // Re-importing the same list changes nothing.
        assert_eq!(import(&c, &original, 11).unwrap().existing, 4);

        let xml = export(&folders::list(&c).unwrap(), &feeds::list(&c).unwrap(), 12);
        let parsed = parse(xml.as_bytes()).unwrap();
        let mut want: Vec<Outline> = original.into_iter().map(|(_, o)| o).collect();
        let mut got = parsed.clone();
        want.sort_by(|a, b| a.url.cmp(&b.url));
        got.sort_by(|a, b| a.url.cmp(&b.url));
        assert_eq!(got, want);

        // Into a fresh database: same feeds, titles and folders.
        let dir2 = tempfile::tempdir().unwrap();
        let store2 = Store::open(dir2.path()).unwrap();
        let c2 = store2.connect().unwrap();
        let again: Vec<(String, Outline)> = parsed.into_iter().map(|o| (o.url.clone(), o)).collect();
        assert_eq!(import(&c2, &again, 20).unwrap().imported, 4);
        let snapshot = |c: &Connection| {
            let names: Vec<String> = folders::list(c).unwrap().into_iter().map(|f| f.name).collect();
            let mut feeds: Vec<(String, String, Option<String>)> = feeds::list(c)
                .unwrap()
                .into_iter()
                .map(|f| {
                    let folder = f.folder_id.and_then(|id| folders::get(c, id).unwrap()).map(|d| d.name);
                    (f.url, f.title, folder)
                })
                .collect();
            feeds.sort();
            (names.len(), feeds)
        };
        assert_eq!(snapshot(&c), snapshot(&c2));
    }

    /// An outline without a title or text is named after its host alone: no credentials, path or query of its URL
    /// end up in the title (which public collections show).
    #[test]
    fn untitled_outlines_are_named_after_their_host() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        let untitled =
            |url: &str| (url.to_owned(), Outline { url: url.into(), title: None, folder: None, user_title: false });
        let items = [
            untitled("https://user:secret@private.example/feed?token=abc123#frag"),
            untitled("https://plain.example/rss.xml"),
            untitled("http://[2001:db8::1]:8080/feed"),
        ];
        assert_eq!(import(&c, &items, 1).unwrap().imported, 3);
        let mut titles: Vec<(String, String)> =
            feeds::list(&c).unwrap().into_iter().map(|f| (f.url, f.title)).collect();
        titles.sort();
        let titles: Vec<&str> = titles.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(titles, ["2001:db8::1", "plain.example", "private.example"]);
        for t in titles {
            assert!(!t.contains("secret") && !t.contains("user") && !t.contains("token") && !t.contains('/'), "{t}");
        }
        assert_eq!(fallback_title("not a url"), "(untitled)");
    }

    fn with_outlines(n: usize) -> String {
        let mut doc = String::from("<opml version=\"2.0\"><body><outline text=\"Folder\">");
        for i in 0..n {
            let _ = write!(doc, "<outline text=\"F{i}\" xmlUrl=\"https://f{i}.example/feed\"/>");
        }
        doc.push_str("</outline></body></opml>");
        doc
    }

    #[test]
    fn outline_cap_boundary() {
        for n in [MAX_OUTLINES - 1, MAX_OUTLINES] {
            let got = parse(with_outlines(n).as_bytes()).unwrap();
            assert_eq!(got.len(), n);
            assert_eq!(got[n - 1].url, format!("https://f{}.example/feed", n - 1));
        }
        let err = parse(with_outlines(MAX_OUTLINES + 1).as_bytes()).unwrap_err();
        assert!(err.contains(&MAX_OUTLINES.to_string()), "{err}");
        // Category outlines (no xmlUrl) do not count.
        let doc = with_outlines(MAX_OUTLINES).replace("<body>", "<body><outline text=\"a\"/><outline text=\"b\"/>");
        assert_eq!(parse(doc.as_bytes()).unwrap().len(), MAX_OUTLINES);
    }

    proptest::proptest! {
        /// Untrusted uploads: any bytes give a list or an error, never a panic, and never more than the cap.
        #[test]
        fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(proptest::num::u8::ANY, 0..512)) {
            if let Ok(list) = parse(&bytes) {
                proptest::prop_assert!(list.len() <= MAX_OUTLINES);
            }
        }

        /// The same for documents built from OPML-shaped pieces, which get past the first few checks; every
        /// subscription found has a non-blank URL of bounded length.
        #[test]
        fn opml_shaped_input_never_panics(tokens in proptest::collection::vec(proptest::sample::select(vec![
            "<opml>", "</opml>", "<body>", "</body>", "<outline", " xmlUrl=\"https://x.example/f\"", " XMLURL='u'",
            " text=\"T &amp; U\"", " title=\"\"", " xmlUrl=\"   \"", "/>", ">", "</outline>", "<![CDATA[x]]>",
            "<!-- c -->", "<!DOCTYPE opml>", "<!DOCTYPE x [", "&undefined;", "\u{feff}", "<?pi x?>", "\"", "<",
        ]), 0..40)) {
            if let Ok(list) = parse(tokens.concat().as_bytes()) {
                for o in list {
                    proptest::prop_assert!(!o.url.trim().is_empty() && o.url.chars().count() <= MAX_URL_LEN + 1);
                }
            }
        }
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(32))]

        /// Importing a list twice adds nothing the second time, whatever its URLs, titles and folder names
        /// (repeats within the list included).
        #[test]
        fn import_is_idempotent(items in proptest::collection::vec((
            proptest::prop_oneof![
                proptest::sample::select(vec!["https://a.example/f", "https://b.example/f"]).prop_map(String::from),
                ".{1,40}",
            ],
            proptest::option::of(".{0,40}"),
            proptest::option::of(".{0,40}"),
        ), 0..12)) {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(dir.path()).unwrap();
            let c = store.connect().unwrap();
            let items: Vec<(String, Outline)> = items
                .into_iter()
                .map(|(url, title, folder)| (url.clone(), Outline { url, title, folder, user_title: false }))
                .collect();
            let first = import(&c, &items, 1).unwrap();
            let distinct: std::collections::HashSet<&str> = items.iter().map(|(u, _)| u.as_str()).collect();
            proptest::prop_assert_eq!(first.imported, distinct.len());
            proptest::prop_assert_eq!(first.imported + first.existing, items.len());
            let snapshot = |c: &Connection| (feeds::list(c).unwrap().len(), folders::list(c).unwrap().len());
            let before = snapshot(&c);
            let second = import(&c, &items, 2).unwrap();
            proptest::prop_assert_eq!(second, ImportStats { imported: 0, existing: items.len(), failed: vec![] });
            proptest::prop_assert_eq!(snapshot(&c), before);
        }
    }

    #[test]
    fn long_urls_are_kept_whole_or_refused() {
        let long = format!("https://a.test/{}", "x".repeat(400));
        let huge = format!("https://a.test/{}", "x".repeat(MAX_URL_LEN));
        let doc = format!(
            "<opml><body><outline text=\"L\" xmlUrl=\"{long}\"/><outline text=\"H\" xmlUrl=\"{huge}\"/></body></opml>"
        );
        let got = parse(doc.as_bytes()).unwrap();
        assert_eq!(got[0].url, long, "a long address is not cut into another one");
        assert_eq!(got[1].url.len(), MAX_URL_LEN + 1, "an over-long one stays too long to be accepted");
    }

    #[test]
    fn odd_category_names_still_make_folders() {
        assert_eq!(folder_name(&"n".repeat(150)), Some("n".repeat(folders::MAX_NAME_CHARS)));
        assert_eq!(folder_name(" Tech\u{7}\tNews "), Some("TechNews".into()));
        assert_eq!(folder_name("\u{1}\u{2}"), None);
        assert_eq!(folder_name("   "), None);
    }

    #[tokio::test]
    async fn user_titles_survive_a_roundtrip_and_later_fetches() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        let feed = |url: &str| NewFeed {
            url: url.into(),
            title: "Theirs".into(),
            folder_id: None,
            proxy_mode: ProxyMode::Inherit,
            proxy_id: None,
        };
        let mine = feeds::insert(&c, &feed("https://a.test/feed"), 1).unwrap();
        feeds::insert(&c, &feed("https://b.test/feed"), 1).unwrap();
        feeds::update(&c, mine, &Changes { user_title: Some(Some("Mine".into())), ..Default::default() }, 2).unwrap();
        let xml = export(&folders::list(&c).unwrap(), &feeds::list(&c).unwrap(), 3);
        assert!(xml.contains(&format!("xmlns:nanorss=\"{NAMESPACE}\"")));
        assert_eq!(xml.matches("nanorss:userTitle=\"1\"").count(), 1);
        let parsed = parse(xml.as_bytes()).unwrap();
        assert_eq!(parsed.iter().filter(|o| o.user_title).count(), 1);

        let dir2 = tempfile::tempdir().unwrap();
        let store2 = Store::open(dir2.path()).unwrap();
        let c2 = store2.connect().unwrap();
        let items: Vec<(String, Outline)> = parsed.into_iter().map(|o| (o.url.clone(), o)).collect();
        import(&c2, &items, 4).unwrap();
        // The feed later calls itself something else: only the title that was not the owner's follows.
        for f in feeds::list(&c2).unwrap() {
            let state = feeds::fetch_state(&c2, f.id).unwrap().unwrap();
            let ok = feeds::Success {
                result: feeds::FetchSuccess::Updated {
                    meta: feeds::FeedMeta { title: Some("Renamed".into()), ..Default::default() },
                    validators: feeds::Validators::default(),
                    body_hash: vec![1],
                },
                next_fetch_at: 10,
                ..Default::default()
            };
            assert!(feeds::record_success(&c2, &state, &ok, 5).unwrap());
        }
        let titles: Vec<(String, String)> = feeds::list(&c2).unwrap().into_iter().map(|f| (f.url, f.title)).collect();
        assert!(titles.contains(&("https://a.test/feed".into(), "Mine".into())), "{titles:?}");
        assert!(titles.contains(&("https://b.test/feed".into(), "Renamed".into())), "{titles:?}");
    }
}
