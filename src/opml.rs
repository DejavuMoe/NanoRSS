//! OPML 2.0 subscription lists: export, parse and import (one folder level).

use crate::store::feeds::{self, FeedInfo, NewFeed, ProxyMode};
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

/// One subscription found in an OPML document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outline {
    pub url: String,
    pub title: Option<String>,
    /// Name of the nearest enclosing category outline.
    pub folder: Option<String>,
}

pub fn export(folders: &[Folder], feeds: &[FeedInfo], created: i64) -> String {
    let date = httpdate::fmt_http_date(std::time::UNIX_EPOCH + std::time::Duration::from_secs(created.max(0) as u64));
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n<head>\n");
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
}

fn outline(e: &BytesStart<'_>) -> Result<RawOutline, String> {
    let (mut url, mut title, mut text) = (None, None, None);
    for attr in e.attributes() {
        let attr = attr.map_err(|e| format!("invalid XML attribute: {e}"))?;
        let key = attr.key.local_name();
        let key = key.as_ref();
        let slot = if key.eq_ignore_ascii_case("xmlUrl") {
            &mut url
        } else if key == "title" {
            &mut title
        } else if key == "text" {
            &mut text
        } else {
            continue;
        };
        let value =
            attr.normalized_value(XmlVersion::Implicit1_0).map_err(|e| format!("invalid XML attribute: {e}"))?;
        let value = value.trim();
        if !value.is_empty() {
            *slot = Some(value.chars().take(TITLE_CHARS).collect::<String>());
        }
    }
    Ok(RawOutline { url, label: title.or(text) })
}

fn push_feed(out: &mut Vec<Outline>, o: RawOutline, parents: &[Option<String>]) -> Result<(), String> {
    let Some(url) = o.url else { return Ok(()) };
    if out.len() >= MAX_OUTLINES {
        return Err(format!("more than {MAX_OUTLINES} subscriptions"));
    }
    let folder = parents.iter().rev().find_map(Clone::clone);
    out.push(Outline { url, title: o.label, folder });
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
        let folder_id = match o.folder.as_deref().and_then(folders::clean_name) {
            Some(name) => Some(folders::find_or_create(conn, &name, now)?),
            None => None,
        };
        let title = o.title.clone().unwrap_or_else(|| url.clone());
        let feed = NewFeed { url: url.clone(), title, folder_id, proxy_mode: ProxyMode::Inherit, proxy_id: None };
        feeds::insert(conn, &feed, now)?;
        stats.imported += 1;
    }
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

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
                    let o =
                        Outline { url: (*url).into(), title: Some((*title).into()), folder: folder.map(Into::into) };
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
}
