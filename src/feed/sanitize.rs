//! HTML sanitising (docs/design.md §5.5) and plain-text extraction.

use ammonia::{Builder, UrlRelative};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use url::Url;

const TAGS: &[&str] = &[
    "p",
    "br",
    "hr",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "pre",
    "code",
    "em",
    "strong",
    "b",
    "i",
    "u",
    "s",
    "sub",
    "sup",
    "small",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "a",
    "img",
    "figure",
    "figcaption",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "th",
    "td",
    "caption",
    "picture",
    "source",
    "video",
    "audio",
    "details",
    "summary",
    "abbr",
    "cite",
    "q",
    "time",
    "mark",
    "del",
    "ins",
];

/// Elements removed together with their content.
const DROP_WITH_CONTENT: &[&str] = &["script", "style", "template", "noscript", "iframe", "object", "svg", "math"];

const TAG_ATTRIBUTES: &[(&str, &[&str])] = &[
    ("a", &["href", "title"]),
    ("img", &["src", "alt", "title", "width", "height"]),
    // srcset is dropped in v0.1 (every candidate URL would need checking).
    ("source", &["src", "type", "media"]),
    ("video", &["src", "controls", "poster"]),
    ("audio", &["src", "controls"]),
    ("td", &["colspan", "rowspan"]),
    ("th", &["colspan", "rowspan"]),
    ("time", &["datetime"]),
    ("abbr", &["title"]),
    ("q", &["cite"]),
];

/// Sanitise untrusted feed HTML. Relative URLs are resolved against `base`;
/// only http(s) URLs survive (plus `mailto:` on links).
pub fn html(input: &str, base: &Url) -> String {
    let tag_attributes: HashMap<&str, HashSet<&str>> =
        TAG_ATTRIBUTES.iter().map(|(tag, attrs)| (*tag, attrs.iter().copied().collect())).collect();
    let out = Builder::empty()
        .tags(TAGS.iter().copied().collect())
        .clean_content_tags(DROP_WITH_CONTENT.iter().copied().collect())
        .tag_attributes(tag_attributes)
        .generic_attributes(HashSet::new())
        .url_schemes(["http", "https", "mailto"].into_iter().collect())
        .url_relative(UrlRelative::RewriteWithBase(base.clone()))
        .link_rel(Some("noopener noreferrer nofollow"))
        .set_tag_attribute_value("a", "target", "_blank")
        .set_tag_attribute_value("img", "loading", "lazy")
        .set_tag_attribute_value("img", "referrerpolicy", "no-referrer")
        .attribute_filter(|element, attribute, value| {
            let mailto = value.trim_start().get(..7).is_some_and(|p| p.eq_ignore_ascii_case("mailto:"));
            if mailto && !(element == "a" && attribute == "href") { None } else { Some(Cow::Borrowed(value)) }
        })
        .strip_comments(true)
        .clean(input)
        .to_string();
    if out.contains(IMG_SET_SWAPPED) { out.replace(IMG_SET_SWAPPED, IMG_SET) } else { out }
}

/// How every image ends: the two attributes `html` sets on it, in one order.
const IMG_SET: &str = r#" loading="lazy" referrerpolicy="no-referrer">"#;
/// The other order. ammonia appends the attributes it sets in the order of a `HashMap` that each `Builder` seeds
/// anew, so the same image came out either way. The content hash then changed at random, and an entry was rewritten
/// as updated whenever its feed changed. Only the end of a start tag can match: in text `>` is written `&gt;`, in an
/// attribute value `"` is `&quot;`. Swapping two attributes changes nothing else.
const IMG_SET_SWAPPED: &str = r#" referrerpolicy="no-referrer" loading="lazy">"#;

/// Escape plain text for embedding in HTML, keeping paragraph breaks.
pub fn text_to_html(text: &str) -> String {
    let escaped = escape(text.trim());
    escaped
        .split("\n\n")
        .filter(|p| !p.trim().is_empty())
        .map(|p| format!("<p>{}</p>", p.trim().replace('\n', "<br>")))
        .collect()
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Elements that separate words in plain text: `<p>a</p><p>b</p>` reads "a b".
#[rustfmt::skip]
const BLOCK_TAGS: &[&str] = &[
    "address", "article", "aside", "blockquote", "br", "dd", "div", "dl", "dt", "figcaption", "figure", "footer", "h1",
    "h2", "h3", "h4", "h5", "h6", "header", "hr", "li", "main", "ol", "p", "pre", "section", "table", "td", "th", "tr",
    "ul",
];

/// Plain text of an HTML fragment, whitespace collapsed, at most `max` chars.
pub fn text(html: &str, max: usize) -> String {
    // Block tags survive cleaning (without attributes) only to become spaces.
    let cleaned = Builder::empty()
        .tags(BLOCK_TAGS.iter().copied().collect())
        .clean_content_tags(DROP_WITH_CONTENT.iter().copied().collect())
        .clean(html)
        .to_string();
    // Text is entity-escaped by the serializer, so every `<...>` left is one of those tags.
    let mut spaced = String::with_capacity(cleaned.len());
    let mut in_tag = false;
    for c in cleaned.chars() {
        match c {
            '<' => {
                in_tag = true;
                spaced.push(' ');
            }
            '>' if in_tag => in_tag = false,
            c if !in_tag => spaced.push(c),
            _ => {}
        }
    }
    let decoded = decode_entities(&spaced);
    let mut out = String::new();
    for word in decoded.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        if out.chars().count() > max {
            break;
        }
    }
    if out.chars().count() > max {
        out = out.chars().take(max.saturating_sub(1)).collect::<String>().trim_end().to_owned();
        out.push('…');
    }
    out
}

/// ammonia's serializer escapes only these entities in text nodes.
fn decode_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://blog.example/posts/1").unwrap()
    }

    #[test]
    fn strips_active_content() {
        let dirty = r#"<p onclick="x()">Hi<script>alert(1)</script><style>p{}</style></p>
            <iframe src="https://evil.example"></iframe><svg><script>1</script></svg>
            <a href="javascript:alert(1)">js</a><img src="data:image/png;base64,AAAA">
            <form><input></form><p style="color:red" class="c" id="i" data-x="1">ok</p><!-- c -->"#;
        let out = html(dirty, &base());
        for bad in [
            "script",
            "style",
            "iframe",
            "svg",
            "onclick",
            "javascript",
            "data:",
            "form",
            "input",
            "class=",
            "id=",
            "data-x",
            "<!--",
        ] {
            assert!(!out.contains(bad), "{bad} survived: {out}");
        }
        assert!(out.contains("<p>Hi</p>"), "{out}");
        assert!(out.contains("<p>ok</p>"), "{out}");
    }

    #[test]
    fn rewrites_links_and_images() {
        let out = html(r#"<a href="../2">next</a> <img src="/i.png" alt="x"> <a href="mailto:a@b.c">m</a>"#, &base());
        assert!(out.contains(r#"href="https://blog.example/2""#), "{out}");
        assert!(out.contains(r#"rel="noopener noreferrer nofollow""#), "{out}");
        assert!(out.contains(r#"target="_blank""#), "{out}");
        assert!(out.contains(r#"src="https://blog.example/i.png""#), "{out}");
        assert!(out.contains(r#"loading="lazy""#) && out.contains(r#"referrerpolicy="no-referrer""#), "{out}");
        assert!(out.contains(r#"href="mailto:a@b.c""#), "{out}");
        let img = html(r#"<img src="mailto:a@b.c">"#, &base());
        assert!(!img.contains("mailto"), "{img}");
        let srcset = html(r#"<picture><source srcset="https://x/a.png 2x"></picture>"#, &base());
        assert!(!srcset.contains("srcset"), "{srcset}");
    }

    #[test]
    fn an_image_comes_out_the_same_every_time() {
        let input = r#"<p><img src="/a.png" alt="a"> and <img src="/b.png"></p>"#;
        let first = html(input, &base());
        assert_eq!(first.matches(r#" loading="lazy" referrerpolicy="no-referrer">"#).count(), 2, "{first}");
        // Every call seeds ammonia's map anew; the order was a coin toss each time.
        for _ in 0..64 {
            assert_eq!(html(input, &base()), first);
        }
        // The same words in text are text, and stay as they were written.
        let text = html(r#"<pre>&lt;img referrerpolicy="no-referrer" loading="lazy"&gt;</pre>"#, &base());
        assert!(text.contains(r#"referrerpolicy="no-referrer" loading="lazy"&gt;"#), "{text}");
    }

    #[test]
    fn plain_text() {
        assert_eq!(
            text("<p>Hello&nbsp;<b>world</b> &amp; <i>more</i></p><script>x</script>", 100),
            "Hello world & more"
        );
        // Blocks separate words even without whitespace between them; inline tags do not.
        assert_eq!(
            text("<p>One.</p><p>Two</p><ul><li>a</li><li>b</li></ul>c<br>d<h2>e</h2>f", 100),
            "One. Two a b c d e f"
        );
        assert_eq!(text("<table><tr><td>a</td><td>b</td></tr><tr><th>c</th></tr></table>", 100), "a b c");
        assert_eq!(text("H<sub>2</sub>O is <b>wa</b>ter, 1 &lt; 2 &gt; 0", 100), "H2O is water, 1 < 2 > 0");
        assert_eq!(text("<p>a b c d e f</p>", 5), "a b…");
        assert_eq!(text("<p>a b c</p>", 5), "a b c");
        assert_eq!(text_to_html("a < b\n\nsecond\nline"), "<p>a &lt; b</p><p>second<br>line</p>");
    }

    proptest::proptest! {
        /// Paragraphs written without whitespace between them never merge
        /// their words (summaries read "there.Next" before).
        #[test]
        fn blocks_keep_words_apart(
            words in proptest::collection::vec("[a-z]{1,8}", 1..12),
            tag in proptest::sample::select(vec!["p", "div", "li", "h2", "blockquote", "pre"]),
        ) {
            let html: String = words.iter().map(|w| format!("<{tag}>{w}</{tag}>")).collect();
            proptest::prop_assert_eq!(text(&html, 1000), words.join(" "));
        }

        /// Whatever the feed sends, no script, event handler, frame, style or
        /// `javascript:` URL survives sanitising.
        #[test]
        fn no_active_content_survives(tokens in proptest::collection::vec(proptest::sample::select(vec![
            "<script>", "</script>", "alert(1)", "<img src=x onerror=alert(1)>", "<a href=\"javascript:alert(1)\">",
            "<a href=\"JaVaScRiPt:x\">", "<svg onload=x>", "<iframe src=//x>", "<style>", "</style>", "<p>", "</p>",
            "<b onclick=x>", "text", "&lt;script&gt;", "<a href=\"/rel\">", "</a>", "<!--", "-->", "<math>",
            "<object data=x>", "<form action=x>", "<input>", "<base href=//x>", "<meta http-equiv=refresh>",
        ]), 0..40)) {
            let base = Url::parse("https://blog.example/feed.xml").unwrap();
            let out = html(&tokens.concat(), &base).to_ascii_lowercase();
            for bad in ["<script", "javascript:", "<iframe", "<style", "<svg", "<object", "<form", "<input", "<base", "<meta"] {
                proptest::prop_assert!(!out.contains(bad), "{} in {}", bad, out);
            }
            proptest::prop_assert!(!out.split('<').any(|tag| tag.split_whitespace().skip(1).any(|a| a.starts_with("on"))), "{}", out);
        }

        /// The output depends on the input alone, or the content hash of an unchanged entry changes and the entry
        /// is rewritten as updated.
        #[test]
        fn the_same_input_gives_the_same_output(tokens in proptest::collection::vec(proptest::sample::select(vec![
            "<img src=/a.png>", "<img src=\"https://x.example/b.png\" alt=\"b\" loading=eager referrerpolicy=origin>",
            "<a href=/x>", "</a>", "<p>", "</p>", "<pre>", "</pre>", "text", "\"quoted\"", ">",
            " referrerpolicy=\"no-referrer\" loading=\"lazy\">", "<picture><source src=/c.webp></picture>",
            "<video src=/v.mp4 controls>", "</video>",
        ]), 0..24)) {
            let base = Url::parse("https://blog.example/feed.xml").unwrap();
            let input = tokens.concat();
            proptest::prop_assert_eq!(html(&input, &base), html(&input, &base));
        }
    }
}
