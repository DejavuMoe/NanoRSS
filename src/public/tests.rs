use super::*;
use crate::store::collections::Settings;

fn collection(show: ShowContent, hide_source_urls: bool) -> Collection {
    Collection {
        id: 7,
        slug: "my-reads".into(),
        settings: Settings {
            title: "Reads <&>".into(),
            description: Some("Things \"worth\" reading".into()),
            enabled: true,
            show_content: show,
            hide_source_urls,
            noindex: true,
            publish_opml: true,
            max_items: 50,
        },
        feed_ids: vec![1],
        folder_ids: vec![],
        created_at: 1_700_000_000,
        updated_at: 1_700_000_000,
    }
}

fn entries() -> Vec<PublicEntry> {
    let source = PublicFeed {
        title: "Example & Co".into(),
        url: "https://example.com/feed.xml?token=secret".into(),
        site_url: Some("https://example.com/".into()),
    };
    vec![
        PublicEntry {
            identity: "00112233445566778899aabbccddeeff".into(),
            url: Some("https://example.com/a?x=1&y=2".into()),
            title: "First <script>alert(1)</script>".into(),
            author: Some("Ann".into()),
            summary_text: Some("Plain summary <b>not bold</b>".into()),
            content_html: Some("<p>Full <em>content</em></p>".into()),
            published_at: Some(1_700_000_100),
            updated_at: Some(1_700_000_200),
            sort_at: 1_700_000_100,
            source: source.clone(),
        },
        PublicEntry {
            identity: "ffeeddccbbaa99887766554433221100".into(),
            url: Some("javascript:alert(1)".into()),
            title: "Second".into(),
            author: None,
            summary_text: None,
            content_html: None,
            published_at: None,
            updated_at: None,
            sort_at: 1_699_999_000,
            source,
        },
    ]
}

fn view<'a>(c: &'a Collection, e: &'a [PublicEntry]) -> View<'a> {
    View { collection: c, base: "https://rss.example.org", entries: e, next: None }
}

#[test]
fn time_formats() {
    assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
    assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(rfc3339(1_700_000_000), "2023-11-14T22:13:20Z");
    assert_eq!(rfc3339(-1), "1969-12-31T23:59:59Z");
    assert_eq!(rfc822(1_700_000_000), "Tue, 14 Nov 2023 22:13:20 GMT");
}

#[test]
fn cursors_roundtrip() {
    let e = entries();
    let c = cursor(&e[0]);
    assert_eq!(parse_cursor(&c), Some((1_700_000_100, "00112233445566778899aabbccddeeff")));
    for bad in ["", "1", "x.00112233445566778899aabbccddeeff", "1.0011", "1.00112233445566778899AABBCCDDEEFF"] {
        assert_eq!(parse_cursor(bad), None, "{bad}");
    }
}

#[test]
fn slugs() {
    for _ in 0..50 {
        let s = random_slug();
        assert_eq!(s.len(), 26);
        assert!(s.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7')), "{s}");
        assert_eq!(slug_problem(&s), None);
    }
    assert_ne!(random_slug(), random_slug());
    for ok in ["abc", "my-reads", "2026"] {
        assert_eq!(slug_problem(ok), None, "{ok}");
    }
    for bad in ["ab", "-abc", "abc-", "ABC", "a.b", "a/b", "style", "api", &"a".repeat(65)] {
        assert!(slug_problem(bad).is_some(), "{bad}");
    }
}

#[test]
fn html_escapes_and_hides() {
    let (c, e) = (collection(ShowContent::Full, true), entries());
    let html = html(&View { next: Some(cursor(&e[1])), ..view(&c, &e) });
    assert!(html.contains("<title>Reads &lt;&amp;&gt;</title>"));
    assert!(html.contains("First &lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!html.contains("<script"), "no scripts at all");
    assert!(html.contains("href=\"https://example.com/a?x=1&amp;y=2\""));
    assert!(!html.contains("javascript:"), "only web links");
    assert!(html.contains("<div class=\"content\"><p>Full <em>content</em></p></div>"));
    assert!(html.contains("<meta name=\"robots\" content=\"noindex, nofollow\">"));
    assert!(html.contains("?before=1699999000.ffeeddccbbaa99887766554433221100"));
    assert!(html.contains("subscriptions.opml"));
    assert!(!html.contains("example.com/feed.xml") && !html.contains("href=\"https://example.com/\""));
}

#[test]
fn html_show_modes() {
    let e = entries();
    let c = collection(ShowContent::Title, false);
    let html_title = html(&view(&c, &e));
    assert!(!html_title.contains("Plain summary") && !html_title.contains("Full <em>"));
    assert!(html_title.contains("href=\"https://example.com/\""), "site link when not hidden");
    let c = collection(ShowContent::Summary, false);
    let html_summary = html(&view(&c, &e));
    assert!(html_summary.contains("Plain summary &lt;b&gt;not bold&lt;/b&gt;"));
    assert!(!html_summary.contains("Full <em>"));
}

#[test]
fn rss_parses_back() {
    let (c, e) = (collection(ShowContent::Full, true), entries());
    let xml = rss(&view(&c, &e));
    assert!(!xml.contains("secret") && !xml.contains("<source"));
    let feed = feed_rs::parser::parse(xml.as_bytes()).unwrap();
    assert_eq!(feed.title.unwrap().content, "Reads <&>");
    assert_eq!(feed.entries.len(), 2);
    let first = &feed.entries[0];
    assert_eq!(first.id, "tag:nanorss,2026:00112233445566778899aabbccddeeff");
    assert_eq!(first.title.as_ref().unwrap().content, "First <script>alert(1)</script>");
    assert_eq!(first.links[0].href, "https://example.com/a?x=1&y=2");
    assert_eq!(first.summary.as_ref().unwrap().content, "<p>Full <em>content</em></p>");
    assert_eq!(first.published.as_ref().unwrap().timestamp().as_second(), 1_700_000_100);
    assert!(feed.entries[1].links.is_empty());

    let c = collection(ShowContent::Summary, false);
    let xml = rss(&view(&c, &e));
    assert!(xml.contains("<source url=\"https://example.com/\">Example &amp; Co</source>"));
}

#[test]
fn atom_parses_back() {
    let (c, e) = (collection(ShowContent::Full, true), entries());
    let xml = atom(&view(&c, &e));
    assert!(!xml.contains("secret"));
    let feed = feed_rs::parser::parse(xml.as_bytes()).unwrap();
    assert_eq!(feed.id, "https://rss.example.org/p/my-reads");
    assert_eq!(feed.updated.unwrap().timestamp().as_second(), 1_700_000_200);
    let first = &feed.entries[0];
    assert_eq!(first.content.as_ref().unwrap().body.as_deref(), Some("<p>Full <em>content</em></p>"));
    assert_eq!(first.authors[0].name.as_deref(), Some("Ann"));
    assert_eq!(first.updated.as_ref().unwrap().timestamp().as_second(), 1_700_000_200);
    let second = &feed.entries[1];
    assert_eq!(second.updated.as_ref().unwrap().timestamp().as_second(), 1_699_999_000);
}

#[test]
fn json_feed_parses_back() {
    let (c, e) = (collection(ShowContent::Summary, true), entries());
    let text = json(&view(&c, &e));
    assert!(!text.contains("secret") && !text.contains("example.com/\""));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["version"], "https://jsonfeed.org/version/1.1");
    assert_eq!(v["feed_url"], "https://rss.example.org/p/my-reads/feed.json");
    assert_eq!(v["items"][0]["content_text"], "Plain summary <b>not bold</b>");
    assert_eq!(v["items"][0]["date_published"], "2023-11-14T22:15:00Z");
    assert_eq!(v["items"][1]["content_text"], "Second", "one content field is required");
    assert!(v["items"][1].get("url").is_none());
    assert_eq!(v["items"][0]["_nanorss"]["source"]["title"], "Example & Co");
    let feed = feed_rs::parser::parse(text.as_bytes()).unwrap();
    assert_eq!(feed.entries.len(), 2);
}

#[test]
fn opml_lists_feed_urls() {
    let (c, e) = (collection(ShowContent::Summary, true), entries());
    let feeds = vec![e[0].source.clone()];
    let xml = opml(&view(&c, &e), &feeds);
    assert!(xml.contains("xmlUrl=\"https://example.com/feed.xml?token=secret\""));
    let parsed = crate::opml::parse(xml.as_bytes()).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].title.as_deref(), Some("Example & Co"));
}
