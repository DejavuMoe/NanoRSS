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
    assert_eq!(p.ttl, Some(90 * 60));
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
