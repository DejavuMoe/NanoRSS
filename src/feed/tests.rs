use super::*;

fn url() -> Url {
    Url::parse("https://blog.example/feed.xml").unwrap()
}

const RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel>
  <title>Example &amp; Co</title><link>https://blog.example/</link><description>Desc</description><ttl>90</ttl>
  <item>
    <title>With guid</title><link>https://blog.example/a?utm_source=x&amp;b=2&amp;a=1#top</link>
    <guid isPermaLink="false">tag:blog.example,2026:a</guid>
    <description>&lt;p&gt;Hello &lt;script&gt;x()&lt;/script&gt;&lt;a href="/rel"&gt;rel&lt;/a&gt;&lt;/p&gt;</description>
    <pubDate>Mon, 30 Nov 2026 08:00:00 GMT</pubDate>
    <enclosure url="https://cdn.example/ep.mp3" type="audio/mpeg" length="1234"/>
  </item>
  <item>
    <title>No guid</title><link>https://Blog.Example/b?z=1&amp;utm_medium=y&amp;a=2#frag</link>
    <description>plain</description>
  </item>
  <item><description>Only a description here</description></item>
</channel></rss>"#;

#[test]
fn rss2() {
    let p = parse(RSS.as_bytes(), &url()).unwrap();
    assert_eq!(p.meta.title.as_deref(), Some("Example & Co"));
    assert_eq!(p.meta.site_url.as_deref(), Some("https://blog.example/"));
    assert_eq!(p.meta.rss_ttl, Some(90 * 60));
    assert_eq!(p.entries.len(), 3);

    let a = &p.entries[0];
    assert_eq!(a.dedupe_key, "id:tag:blog.example,2026:a");
    assert_eq!(a.title, "With guid");
    assert_eq!(a.published_at, Some(1_796_025_600));
    let html = a.content_html.as_deref().unwrap();
    assert!(!html.contains("script"), "{html}");
    assert!(html.contains(r#"href="https://blog.example/rel""#), "{html}");
    assert_eq!(a.summary_text.as_deref(), Some("Hello rel"));
    let enc: serde_json::Value = serde_json::from_str(a.enclosures.as_deref().unwrap()).unwrap();
    assert_eq!(enc[0]["url"], "https://cdn.example/ep.mp3");
    assert_eq!(enc[0]["length"], 1234);

    // No guid: normalised link (fragment, tracking params dropped; query sorted).
    assert_eq!(p.entries[1].dedupe_key, "url:https://blog.example/b?a=2&z=1");

    // Neither guid nor link: hash of title + date; title falls back to the text.
    let c = &p.entries[2];
    assert!(c.dedupe_key.starts_with("hash:"), "{}", c.dedupe_key);
    assert_eq!(c.title, "Only a description here");
}

#[test]
fn atom_with_relative_links() {
    let atom = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:base="https://site.example/blog/">
  <title type="html">A &lt;b&gt;bold&lt;/b&gt; feed</title>
  <link rel="self" href="https://site.example/atom.xml"/><link rel="alternate" href="/"/>
  <id>urn:feed</id><updated>2026-11-01T00:00:00Z</updated>
  <entry>
    <title>Post</title><id>urn:post:1</id>
    <link rel="alternate" href="posts/1"/>
    <updated>2026-11-02T00:00:00Z</updated><published>2026-11-01T12:00:00Z</published>
    <author><name> Ann </name></author>
    <content type="html">&lt;img src="pic.png"&gt;&lt;p onclick="x"&gt;Body&lt;/p&gt;</content>
  </entry>
</feed>"#;
    let p = parse(atom.as_bytes(), &Url::parse("https://site.example/atom.xml").unwrap()).unwrap();
    assert_eq!(p.meta.title.as_deref(), Some("A bold feed"));
    let e = &p.entries[0];
    assert_eq!(e.dedupe_key, "id:urn:post:1");
    assert_eq!(e.author.as_deref(), Some("Ann"));
    assert_eq!(e.published_at, Some(1_793_534_400));
    assert_eq!(e.updated_at, Some(1_793_577_600));
    assert!(e.url.as_deref().unwrap().starts_with("https://site.example/"), "{:?}", e.url);
    let html = e.content_html.as_deref().unwrap();
    assert!(html.contains("https://site.example/"), "{html}");
    assert!(!html.contains("onclick"), "{html}");
}

/// An `xml:base` that is not a plain http(s) URL (a script or data URL, another scheme, or one carrying
/// credentials) is ignored: relative links resolve against the feed URL and never take that scheme or user name.
#[test]
fn hostile_xml_base_is_ignored() {
    let feed_url = Url::parse("https://site.example/atom.xml").unwrap();
    for base in [
        "javascript:alert(1)//",
        "data:text/html;base64,PHNjcmlwdD4=/",
        "file:///etc/",
        "ftp://files.example/",
        "https://user:secret@site.example/blog/",
    ] {
        let atom = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom"><title>F</title><id>urn:feed</id><updated>2026-11-01T00:00:00Z</updated>
  <entry xml:base="{base}">
    <title>Post</title><id>urn:post:1</id><link rel="alternate" href="posts/1"/>
    <updated>2026-11-02T00:00:00Z</updated>
    <content type="html">&lt;a href="next"&gt;n&lt;/a&gt;&lt;img src="pic.png"&gt;</content>
  </entry>
</feed>"#
        );
        let p = parse(atom.as_bytes(), &feed_url).unwrap();
        let e = &p.entries[0];
        let html = e.content_html.as_deref().unwrap();
        for leak in ["javascript", "data:", "file:", "ftp:", "secret", "user"] {
            assert!(!html.contains(leak), "{base}: {leak} in {html}");
            assert!(!e.url.as_deref().unwrap_or_default().contains(leak), "{base}: {leak} in {:?}", e.url);
        }
        assert!(html.contains(r#"href="https://site.example/next""#), "{base}: {html}");
        assert!(html.contains(r#"src="https://site.example/pic.png""#), "{base}: {html}");
        // feed-rs resolves `<link href>` against `xml:base` itself: a link it turned into `file:` or `ftp:` is
        // dropped (http(s) only), any other is the feed site's, without credentials.
        if let Some(link) = e.url.as_deref().map(|u| Url::parse(u).unwrap()) {
            assert!(link.scheme() == "https" && link.host_str() == Some("site.example"), "{base}: {link}");
            assert!(link.username().is_empty() && link.password().is_none(), "{base}: {link}");
        } else {
            assert!(base.starts_with("file:") || base.starts_with("ftp:"), "{base}: no link");
        }
    }
}

#[test]
fn json_feed() {
    let json = r#"{"version":"https://jsonfeed.org/version/1.1","title":"J","items":[
        {"id":"1","url":"https://j.example/1","content_text":"Hi\n\nthere","date_published":"2026-11-30T00:00:00Z"}]}"#;
    let p = parse(json.as_bytes(), &url()).unwrap();
    assert_eq!(p.entries[0].dedupe_key, "id:1");
    assert_eq!(p.entries[0].url.as_deref(), Some("https://j.example/1"));
    assert_eq!(p.entries[0].content_html.as_deref(), Some("<p>Hi</p><p>there</p>"));
}

#[test]
fn hashes_track_content_changes() {
    let a = parse(RSS.as_bytes(), &url()).unwrap();
    let b = parse(RSS.replace("Hello", "Hello again").as_bytes(), &url()).unwrap();
    assert_ne!(a.entries[0].content_hash, b.entries[0].content_hash);
    assert_eq!(a.entries[1].content_hash, b.entries[1].content_hash);
    assert_eq!(a.entries[0].dedupe_key, b.entries[0].dedupe_key);
}

#[test]
fn rejects_entity_declarations_but_accepts_plain_doctype() {
    let bomb = r#"<?xml version="1.0"?><!DOCTYPE rss [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;&a;">]>
        <rss version="2.0"><channel><title>&b;</title></channel></rss>"#;
    assert!(matches!(parse(bomb.as_bytes(), &url()), Err(ParseError::Dtd)));
    let xxe = r#"<?xml version="1.0"?><!DOCTYPE r SYSTEM "x"><!ENTITY x SYSTEM "file:///etc/passwd"><rss/>"#;
    assert!(matches!(parse(xxe.as_bytes(), &url()), Err(ParseError::Dtd)));
    let legacy = r#"<?xml version="1.0"?>
<!DOCTYPE rss PUBLIC "-//Netscape Communications//DTD RSS 0.91//EN" "http://my.netscape.com/publish/formats/rss-0.91.dtd">
<rss version="0.91"><channel><title>Old</title><link>https://old.example/</link><description>d</description>
<item><title>t</title><link>https://old.example/1</link></item></channel></rss>"#;
    assert_eq!(parse(legacy.as_bytes(), &url()).unwrap().entries.len(), 1);
}

#[test]
fn caps_entries_and_rejects_garbage() {
    let items: String = (0..MAX_ENTRIES + 50)
        .map(|i| format!("<item><title>{i}</title><link>https://x.example/{i}</link></item>"))
        .collect();
    let doc = format!(r#"<rss version="2.0"><channel><title>Big</title>{items}</channel></rss>"#);
    assert_eq!(parse(doc.as_bytes(), &url()).unwrap().entries.len(), MAX_ENTRIES);
    assert!(matches!(parse(b"<html><body>nope</body></html>", &url()), Err(ParseError::Invalid(_))));
}

#[test]
fn link_normalisation() {
    let n = |s: &str| normalize_link(&Url::parse(s).unwrap());
    assert_eq!(n("HTTPS://Example.COM/a?utm_campaign=1#x"), "https://example.com/a");
    assert_eq!(n("https://e.x/a?b=2&a=1&fbclid=z"), "https://e.x/a?a=1&b=2");
}

/// GitHub's `tags.atom` carries an empty `<content></content>` in every entry,
/// which feed-rs rejects; found while testing v0.1.0 against rust-lang/rust.
const GITHUB_TAGS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:media="http://search.yahoo.com/mrss/" xml:lang="en-US">
  <id>tag:github.com,2008:https://github.com/o/r/releases</id>
  <link type="text/html" rel="alternate" href="https://github.com/o/r/releases"/>
  <title>Tags from r</title>
  <updated>2026-11-27T19:31:34Z</updated>
  <entry>
    <id>tag:github.com,2008:Repository/1/1.0.1</id>
    <updated>2026-11-27T19:31:41Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/o/r/releases/tag/1.0.1"/>
    <title>1.0.1</title>
    <content></content>
    <author><name>bot</name></author>
    <media:thumbnail height="30" width="30" url="https://avatars.example/u/1"/>
  </entry>
  <entry>
    <id>tag:github.com,2008:Repository/1/1.0.0</id>
    <updated>2026-11-12T18:19:42Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/o/r/releases/tag/1.0.0"/>
    <title>1.0.0</title>
    <content type="html">
    </content>
    <summary/>
  </entry>
</feed>"#;

#[test]
fn empty_atom_text_constructs_are_accepted() {
    let p = parse(GITHUB_TAGS.as_bytes(), &url()).unwrap();
    assert_eq!(p.meta.title.as_deref(), Some("Tags from r"));
    assert_eq!(p.entries.len(), 2);
    assert_eq!(p.entries[0].title, "1.0.1");
    assert_eq!(p.entries[0].content_html, None);
    assert_eq!(p.entries[1].title, "1.0.0");
}

#[test]
fn empty_construct_scrub_is_targeted() {
    let keep = |s: &str| assert_eq!(&drop_empty_text_constructs(s.as_bytes())[..], s.as_bytes(), "{s}");
    let drop = |s: &str, want: &str| assert_eq!(&drop_empty_text_constructs(s.as_bytes())[..], want.as_bytes(), "{s}");
    drop("<e><content></content></e>", "<e></e>");
    drop("<e><atom:summary type='text' /></e>", "<e></e>");
    drop("<e><title>\n </title><x/></e>", "<e><x/></e>");
    // Out-of-line content, namespaced media elements, real text and CDATA stay.
    keep(r#"<e><content type="image/png" src="https://x.example/a.png"></content></e>"#);
    keep(r#"<content src="pic" type="image">real text</content>"#);
    keep(r#"<media:content src="pic" type="image"/>"#);
    keep(r#"<content type="xhtml"><div><content src="pic" type="image"/></div></content>"#);
    drop(r#"<atom:content type="image" src="pic"> <!-- thumbnail --> </atom:content>"#, "");
    keep(r#"<e><media:content url="https://x.example/v.mp4"/><media:title></media:title></e>"#);
    keep("<e><content>hi</content><contents></contents></e>");
    keep("<e><![CDATA[<content></content>]]><!-- <summary/> --></e>");
    keep(r#"<e><title a=">">x</title><title a="/">x</title></e>"#);
    keep(r#"{"version":"https://jsonfeed.org/version/1.1","items":[]}"#);
    keep("\u{feff}{\"items\":[{\"content_html\":\"<title></title>\"}]}");
    // Empty CDATA and comments count as empty text; CDATA with text does not.
    drop("<e><summary type='html'><![CDATA[]]></summary></e>", "<e></e>");
    drop("<e><content> <!-- none --> <![CDATA[ \n ]]> </content></e>", "<e></e>");
    keep("<e><summary><![CDATA[ x ]]></summary><content><!-- a -->b</content></e>");
}

#[test]
fn empty_cdata_summary_is_accepted() {
    let doc = GITHUB_TAGS.replace("<summary/>", "<summary type=\"html\"><![CDATA[]]></summary>");
    let p = parse(doc.as_bytes(), &url()).unwrap();
    assert_eq!(p.entries.len(), 2);
}

#[test]
fn well_formed_feeds_are_not_scrubbed() {
    // Parsed as is: an empty <summary> inside inline XHTML is the entry's
    // markup, not an Atom text construct, and must not be cut out.
    let doc = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>t</title><entry><id>1</id><title>x</title>
<content type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml"><p>a</p><summary></summary></div></content></entry></feed>"#;
    let p = parse(doc.as_bytes(), &url()).unwrap();
    assert_eq!(p.entries.len(), 1);
}

#[test]
fn empty_construct_scrub_is_linear() {
    // Every `<title` sits inside one quoted attribute value; a scanner that
    // restarts after each tag would be quadratic (hours at the body cap).
    let n = 400_000;
    let mut hostile = b"<title a=\"".to_vec();
    hostile.extend(b"<title ".repeat(n));
    hostile.extend(b"\">\">");
    let mut many = Vec::new();
    many.extend(b"<content><![CDATA[x]]><title></title ".repeat(n));
    for body in [hostile, many] {
        let started = std::time::Instant::now();
        let _ = drop_empty_text_constructs(&body);
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "{:?}", started.elapsed());
    }
}

#[test]
fn entity_declarations_anywhere_in_the_prolog_are_rejected() {
    // Regression: only the first 64 KiB used to be scanned.
    let pad = format!("<!--{}-->", "x".repeat(70_000));
    let doc = format!(r#"<?xml version="1.0"?>{pad}<!DOCTYPE rss [<!ENTITY a "b">]><rss version="2.0"/>"#);
    assert!(matches!(parse(doc.as_bytes(), &url()), Err(ParseError::Dtd)));
    // Markup that merely looks like a declaration inside the content is fine.
    let ok = RSS.replace(
        "<description>plain</description>",
        "<description><![CDATA[<!DOCTYPE x [<!ENTITY a \"b\">]>]]></description>",
    );
    assert!(parse(ok.as_bytes(), &url()).is_ok());
}

/// Property tests: each one generalises a bug fixed before (docs/testing.md).
mod props {
    use super::*;
    use proptest::prelude::*;

    /// One Atom text construct: (inner markup, its real text if any).
    type Text = (String, Option<String>);
    type Entry = (Text, Text, Text, bool);

    fn text_value() -> impl Strategy<Value = Text> {
        ("[a-zA-Z0-9]{1,12}", 0..7u8).prop_map(|(word, kind)| match kind {
            0 => (String::new(), None),
            1 => (" \n\t ".to_owned(), None),
            2 => ("<![CDATA[]]>".to_owned(), None),
            3 => ("<!-- c -->".to_owned(), None),
            4 => ("<![CDATA[ \n ]]> <!-- c -->".to_owned(), None),
            5 => (word.clone(), Some(word)),
            _ => (format!("<![CDATA[{word}]]>"), Some(word)),
        })
    }

    fn element(name: &str, (inner, _): &Text, self_close: bool, ty: &str) -> String {
        if inner.is_empty() && self_close { format!("<{name}{ty}/>") } else { format!("<{name}{ty}>{inner}</{name}>") }
    }

    fn atom() -> impl Strategy<Value = (String, Vec<Entry>)> {
        let entry = (text_value(), text_value(), text_value(), any::<bool>());
        ((text_value(), text_value(), any::<bool>()), prop::collection::vec(entry, 0..5)).prop_map(
            |((title, subtitle, sc), entries)| {
                let mut doc = String::from(r#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom">"#);
                doc += "<id>urn:feed</id><updated>2026-01-01T00:00:00Z</updated>";
                doc += &element("title", &title, sc, "");
                doc += &element("subtitle", &subtitle, !sc, "");
                for (i, (t, s, c, sc)) in entries.iter().enumerate() {
                    doc += &format!("<entry><id>urn:e:{i}</id><updated>2026-01-01T00:00:00Z</updated>");
                    doc += &element("title", t, *sc, "");
                    doc += &element("summary", s, !*sc, r#" type="text""#);
                    doc += &element("content", c, *sc, r#" type="html""#);
                    doc += "</entry>";
                }
                doc += "</feed>";
                (doc, entries)
            },
        )
    }

    proptest! {
        /// fa3182a: an empty Atom text construct must not reject the document.
        #[test]
        fn blank_text_constructs_never_reject_a_feed((doc, entries) in atom()) {
            let p = parse(doc.as_bytes(), &url()).map_err(|e| TestCaseError::fail(format!("{e}\n{doc}")))?;
            prop_assert_eq!(p.entries.len(), entries.len());
            for (got, (title, _, content, _)) in p.entries.iter().zip(&entries) {
                if let Some(word) = &title.1 {
                    prop_assert_eq!(&got.title, word);
                }
                if let Some(word) = &content.1 {
                    prop_assert!(got.content_html.as_deref().is_some_and(|h| h.contains(word.as_str())));
                }
            }
        }

        /// The scrub keeps every real text and is idempotent.
        #[test]
        fn scrub_keeps_text_and_is_idempotent((doc, entries) in atom()) {
            let once = drop_empty_text_constructs(doc.as_bytes()).into_owned();
            let twice = drop_empty_text_constructs(&once).into_owned();
            prop_assert_eq!(&once, &twice);
            let text = String::from_utf8(once).unwrap();
            for (t, s, c, _) in &entries {
                for word in [&t.1, &s.1, &c.1].into_iter().flatten() {
                    prop_assert!(text.contains(word.as_str()));
                }
            }
        }

        /// da440d0: hostile token soup never panics and never grows.
        #[test]
        fn scrub_survives_token_soup(tokens in prop::collection::vec(prop::sample::select(vec![
            "<", ">", "/", "\"", "'", "!", "[", "]", "-", "?", " ", "x", "=", "title", "content", "summary",
            "atom:", "src", "<![CDATA[", "]]>", "<!--", "-->", "<?", "?>", "{",
        ]), 0..300)) {
            let input = tokens.concat();
            let out = drop_empty_text_constructs(input.as_bytes());
            prop_assert!(out.len() <= input.len());
        }

        /// An internal DTD subset anywhere in the prolog is refused, whatever
        /// precedes it and however it is spelt.
        #[test]
        fn internal_subsets_are_refused(
            prolog in prop::collection::vec(prop::sample::select(vec![
                "<?xml version=\"1.0\"?>", "<!-- note -->", " ", "\n", "<?pi data?>",
            ]), 0..6),
            pad in 0usize..80_000,
            keyword in prop::sample::select(vec!["DOCTYPE", "doctype", "DocType"]),
            entity in prop::sample::select(vec!["<!ENTITY a \"b\">", "<!entity % p SYSTEM \"x\">", ""]),
        ) {
            let doc = format!(
                "\u{feff}{}<!--{}--><!{keyword} rss [{entity}]><rss version=\"2.0\"><channel><title>t</title></channel></rss>",
                prolog.concat(),
                "p".repeat(pad)
            );
            prop_assert!(matches!(parse(doc.as_bytes(), &url()), Err(ParseError::Dtd)));
        }
    }
}

/// The hashes are stored (`content_hash`) and are part of dedupe keys: streaming them must not change one bit.
#[test]
fn sha256_framing_is_stable() {
    assert_eq!(
        crate::hex(&sha256(&[b"title", b"https://x/", b""])),
        "4395d2e5a1e9fbe267c933605125a9178a93ed8c3c77285c0ec6eaa5be030c06"
    );
}

proptest::proptest! {
    /// The streamed hash is the hash of the length-prefixed parts laid end to end, as it was when they were copied
    /// into one buffer first.
    #[test]
    fn sha256_streams_the_framed_parts(parts in proptest::collection::vec(proptest::collection::vec(proptest::num::u8::ANY, 0..80), 0..6)) {
        let mut buf = Vec::new();
        for p in &parts {
            buf.extend_from_slice(&(p.len() as u64).to_le_bytes());
            buf.extend_from_slice(p);
        }
        let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
        let expected = ring::digest::digest(&ring::digest::SHA256, &buf);
        proptest::prop_assert_eq!(&sha256(&refs)[..], expected.as_ref());
    }

    /// `truncate` stops reading early but cuts exactly where collapsing the whole text first cut.
    #[test]
    fn truncate_matches_collapsing_everything(text in "[a-zé中 \t\n]{0,80}", max in 1usize..40) {
        let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let expected = if collapsed.chars().count() > max {
            let mut s: String = collapsed.chars().take(max - 1).collect();
            s.truncate(s.trim_end().len());
            s.push('…');
            s
        } else {
            collapsed
        };
        proptest::prop_assert_eq!(truncate(&text, max), expected);
    }
}

// ---- Skipping unchanged entries (`Known`, `source_hash`) ----

mod skip {
    use super::*;
    use crate::store::entries::{self, UpsertStats};
    use proptest::prelude::*;
    use rusqlite::Connection;

    /// One item of a generated RSS document. `key`: 0 a guid, 1 only a link, 2 neither (keyed by title hash).
    #[derive(Debug, Clone)]
    struct Item {
        n: u8,
        key: u8,
        body: String,
    }

    fn doc(items: &[Item]) -> String {
        let mut out = String::from(r#"<?xml version="1.0"?><rss version="2.0"><channel><title>T</title>"#);
        for it in items {
            out.push_str("<item>");
            let _ = write_item(&mut out, it);
            out.push_str("</item>");
        }
        out.push_str("</channel></rss>");
        out
    }

    fn write_item(out: &mut String, it: &Item) -> std::fmt::Result {
        use std::fmt::Write as _;
        write!(out, "<title>Item {}</title>", it.n)?;
        match it.key {
            0 => write!(out, "<guid isPermaLink=\"false\">g{}</guid><link>/p/{}</link>", it.n, it.n)?,
            1 => write!(out, "<link>/p/{}?utm_source=x</link>", it.n)?,
            _ => {}
        }
        write!(out, "<description>{}</description>", quick_xml::escape::escape(it.body.as_str()))
    }

    /// A database holding feed 1.
    fn db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let c = crate::store::Store::open(dir.path()).unwrap().connect().unwrap();
        c.execute(
            "INSERT INTO feeds (id, kind, url, title, next_fetch_at, created_at, updated_at)
             VALUES (1, 'feed', 'https://blog.example/feed.xml', 'T', 0, 0, 0)",
            [],
        )
        .unwrap();
        (dir, c)
    }

    const NOW: i64 = 1_800_000_000;

    fn store_full(c: &Connection, xml: &str) -> UpsertStats {
        let p = parse(xml.as_bytes(), &url()).unwrap();
        assert!(p.unchanged.is_empty());
        entries::upsert(c, 1, &p.entries, NOW, 0).unwrap()
    }

    /// The fetch path: stored source hashes first, then convert only what changed.
    fn store_skipping(c: &Connection, xml: &str, version: &str) -> (UpsertStats, Parsed) {
        let known = entries::source_hashes(c, 1).unwrap();
        let p = convert(document(xml.as_bytes(), &url()).unwrap(), &url(), &known, version);
        let mut stats = entries::upsert(c, 1, &p.entries, NOW, 0).unwrap();
        assert!(entries::confirm_unchanged(c, 1, &p.unchanged, 0, &mut stats).unwrap());
        (stats, p)
    }

    /// Key, title, content, summary and content hash of every stored entry.
    type Row = (String, String, Option<String>, Option<String>, Vec<u8>);

    fn rows(c: &Connection) -> Vec<Row> {
        c.prepare("SELECT dedupe_key, title, content_html, summary_text, content_hash FROM entries ORDER BY dedupe_key")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn items(bodies: &[&str]) -> Vec<Item> {
        bodies.iter().enumerate().map(|(n, b)| Item { n: n as u8, key: 0, body: (*b).to_owned() }).collect()
    }

    #[test]
    fn unchanged_entries_are_not_converted_again() {
        let (_d, c) = db();
        let first = doc(&items(&["<p>a</p>", "<p>b <img src=/i.png></p>", "<p>c</p>"]));
        assert_eq!(store_full(&c, &first).inserted, 3);

        // The same document: nothing is converted, everything is unchanged.
        let (stats, p) = store_skipping(&c, &first, crate::VERSION);
        assert!(p.entries.is_empty(), "{:?}", p.entries);
        assert_eq!(p.unchanged.len(), 3);
        assert_eq!(stats, UpsertStats { unchanged: 3, ..Default::default() });

        // One body changes and one item is new: only those two are converted.
        let mut next = items(&["<p>a</p>", "<p>b, edited <img src=/i.png></p>", "<p>c</p>"]);
        next.push(Item { n: 3, key: 0, body: "<p>d</p>".into() });
        let (stats, p) = store_skipping(&c, &doc(&next), crate::VERSION);
        let converted: Vec<&str> = p.entries.iter().map(|e| e.dedupe_key.as_str()).collect();
        assert_eq!(converted, ["id:g1", "id:g3"]);
        assert_eq!(stats, UpsertStats { inserted: 1, updated: 1, unchanged: 2, skipped: 0 });
        let edited = p.entries[0].content_html.as_deref().unwrap();
        assert!(edited.contains("edited") && edited.contains(r#"referrerpolicy="no-referrer""#), "{edited}");
    }

    #[test]
    fn a_new_version_converts_everything_once() {
        let (_d, c) = db();
        let xml = doc(&items(&["<p>a</p>", "<p>b</p>"]));
        store_full(&c, &xml);
        let (stats, p) = store_skipping(&c, &xml, "9.9.9-other");
        assert_eq!(p.entries.len(), 2, "a different binary may sanitise differently");
        assert!(p.unchanged.is_empty());
        assert_eq!(stats, UpsertStats { unchanged: 2, ..Default::default() });
        // Its hashes are stored now: the next fetch by that binary skips them.
        let (_, p) = store_skipping(&c, &xml, "9.9.9-other");
        assert_eq!((p.entries.len(), p.unchanged.len()), (0, 2));
    }

    #[test]
    fn a_row_that_changed_meanwhile_is_reported() {
        let (_d, c) = db();
        let xml = doc(&items(&["<p>a</p>"]));
        store_full(&c, &xml);
        let known = entries::source_hashes(&c, 1).unwrap();
        let p = convert(document(xml.as_bytes(), &url()).unwrap(), &url(), &known, crate::VERSION);
        assert_eq!(p.unchanged.len(), 1);
        c.execute("DELETE FROM entries", []).unwrap();
        let mut stats = UpsertStats::default();
        assert!(!entries::confirm_unchanged(&c, 1, &p.unchanged, 0, &mut stats).unwrap());
        // Tombstoned and expired entries are skipped either way, as upsert skips them.
        c.execute("INSERT INTO entry_tombstones (feed_id, dedupe_key, deleted_at) VALUES (1, 'id:g0', 0)", []).unwrap();
        assert!(entries::confirm_unchanged(&c, 1, &p.unchanged, 0, &mut stats).unwrap());
        assert_eq!(stats, UpsertStats { skipped: 1, ..Default::default() });
    }

    fn item() -> impl Strategy<Value = Item> {
        (0u8..6, 0u8..3, proptest::sample::select(vec!["<p>a</p>", "<p>b <img src=/x.png></p>", "plain", "<b>c</b>"]))
            .prop_map(|(n, key, body)| Item { n, key, body: body.to_owned() })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(48))]

        /// Whatever changes between two documents (bodies, keys, repeats, removals, additions), skipping gives the
        /// counts and the stored rows that converting every entry gives.
        #[test]
        fn skipping_changes_nothing_observable(
            before in prop::collection::vec(item(), 0..8),
            after in prop::collection::vec(item(), 0..8),
        ) {
            let (_a, full) = db();
            let (_b, skipping) = db();
            let (first, second) = (doc(&before), doc(&after));
            prop_assert_eq!(store_full(&full, &first), store_full(&skipping, &first));
            let want = store_full(&full, &second);
            let (got, _) = store_skipping(&skipping, &second, crate::VERSION);
            prop_assert_eq!(got, want);
            prop_assert_eq!(rows(&skipping), rows(&full));
        }
    }
}

/// An empty construct is kept only for a real `src` attribute: the same letters inside another attribute's value
/// used to keep it, and feed-rs then rejected the whole document.
#[test]
fn src_is_read_as_an_attribute() {
    let drop = |s: &str, want: &str| assert_eq!(&drop_empty_text_constructs(s.as_bytes())[..], want.as_bytes(), "{s}");
    let keep = |s: &str| assert_eq!(&drop_empty_text_constructs(s.as_bytes())[..], s.as_bytes(), "{s}");
    drop(r#"<e><content title="see src=x"></content></e>"#, "<e></e>");
    drop(r#"<e><content data-src="x"></content></e>"#, "<e></e>");
    keep(r#"<e><content src = "https://x.example/a"></content></e>"#);
    keep(
        r#"<e><content type='text'
        src='https://x.example/a'/></e>"#,
    );
}

/// Markup inside XHTML content is the entry's own: a `<summary>` or `<title>` there is never scrubbed, even when
/// another construct of the document is.
#[test]
fn xhtml_content_is_left_whole() {
    let doc = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>t</title><entry><id>1</id><title>x</title><summary/>
<content type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml"><details><summary></summary>a</details><title></title></div></content></entry></feed>"#;
    let scrubbed = drop_empty_text_constructs(doc.as_bytes());
    let scrubbed = std::str::from_utf8(&scrubbed).unwrap();
    assert!(!scrubbed.contains("<summary/>"), "{scrubbed}");
    assert!(scrubbed.contains("<details><summary></summary>a</details><title></title>"), "{scrubbed}");
    let p = parse(doc.as_bytes(), &url()).unwrap();
    assert_eq!(p.entries.len(), 1);
    assert!(p.entries[0].content_html.as_deref().unwrap_or_default().contains("<summary>"), "{:?}", p.entries[0]);
}

/// Every field an update writes takes part in the content hash: an author-only or date-only change used to hash
/// the same, so it was never stored.
#[test]
fn author_and_updated_changes_are_updates() {
    let base = parse(RSS.as_bytes(), &url()).unwrap().entries.remove(0);
    let mut author = base.clone();
    author.author = Some("Someone else".into());
    let mut updated = base.clone();
    updated.updated_at = Some(1_800_000_000);
    for changed in [author, updated] {
        assert_ne!(content_hash(&changed), content_hash(&base), "{changed:?}");
    }
    assert_eq!(content_hash(&base.clone()), content_hash(&base));
}

/// One huge word is cut without being copied whole first.
#[test]
fn truncating_a_huge_word_is_bounded() {
    let word = "x".repeat(4 << 20);
    let started = std::time::Instant::now();
    let out = truncate(&word, TITLE_CHARS);
    assert_eq!(out.chars().count(), TITLE_CHARS);
    assert!(out.ends_with('…'));
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert_eq!(truncate("  a   b  ", 10), "a b");
    assert_eq!(truncate("abc def", 3), "ab…");
    assert_eq!(truncate("abc def", 7), "abc def");
}

proptest::proptest! {
    /// Truncation gives at most `max` characters, and the collapsed text itself whenever it fits.
    #[test]
    fn truncate_is_bounded(text in ".{0,200}", max in 1usize..64) {
        let out = truncate(&text, max);
        let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        proptest::prop_assert!(out.chars().count() <= max);
        if collapsed.chars().count() <= max {
            proptest::prop_assert_eq!(out, collapsed);
        }
    }
}

#[test]
fn atom_out_of_line_image_content_with_bare_type_is_ignored() {
    let body = br#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Blog</title>
  <link href="https://blog.example/"/>
  <updated>2025-06-15T03:07:21Z</updated>
  <id>https://blog.example/</id>
  <entry>
    <title>With picture</title>
    <link href="https://blog.example/a"/>
    <id>https://blog.example/a</id>
    <updated>2025-06-15T03:07:21Z</updated>
    <summary type="html">&lt;p&gt;Hello&lt;/p&gt;</summary>
    <content src="https://cdn.example/pic.webp" type="image"/>
  </entry>
  <entry>
    <title>Second</title>
    <link href="https://blog.example/b"/>
    <id>https://blog.example/b</id>
    <updated>2025-06-15T03:07:21Z</updated>
    <content type="html">&lt;p&gt;Body&lt;/p&gt;</content>
    <content src="https://cdn.example/b.png" type="image"></content>
  </entry>
</feed>"#;
    let parsed = parse(body, &url()).expect("bare type on out-of-line content must not fail the feed");
    assert_eq!(parsed.entries.len(), 2);
    assert!(parsed.entries[0].summary_text.as_deref().unwrap_or("").contains("Hello"));
    assert!(parsed.entries[1].content_html.as_deref().unwrap().contains("Body"));
}

#[test]
fn atom_empty_summary_and_bare_image_are_handled_in_either_order() {
    let image = r#"<content src="pic" type="image"/>"#;
    for pair in [format!("<summary/>{image}"), format!("{image}<summary/>")] {
        let doc = GITHUB_TAGS.replace("<content></content>", &pair);
        assert_eq!(parse(doc.as_bytes(), &url()).unwrap().entries.len(), 2);
    }
}

#[test]
fn atom_out_of_line_content_with_mime_type_still_parses() {
    let body = br#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Blog</title><id>https://blog.example/</id><updated>2025-06-15T03:07:21Z</updated>
  <entry>
    <title>Mime</title><id>https://blog.example/c</id><updated>2025-06-15T03:07:21Z</updated>
    <summary>Sum</summary>
    <content src="https://cdn.example/pic.webp" type="image/webp"/>
  </entry>
</feed>"#;
    let parsed = parse(body, &url()).unwrap();
    assert_eq!(parsed.entries.len(), 1);
}
