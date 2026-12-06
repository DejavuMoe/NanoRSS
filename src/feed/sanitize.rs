//! HTML sanitising (docs/design.md §5.5) and plain-text extraction.

use ammonia::{Builder, UrlRelative};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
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
    SANITIZER.with(|s| s.borrow_mut().html(input, base))
}

thread_local! {
    /// One configuration per thread, built on its first use: building one costs a dozen hash sets, and the few
    /// blocking threads that sanitise are long-lived.
    static SANITIZER: RefCell<Sanitizer> = RefCell::new(Sanitizer::new());
}

/// Whether relative URLs may be resolved against `base`: an http(s) URL without credentials. Anything else (an
/// `xml:base` of `javascript:`, `data:` or `file:`, or one carrying a user name) could turn every relative link of
/// an entry into a link of that kind, so relative URLs are dropped instead.
pub fn usable_base(base: &Url) -> bool {
    matches!(base.scheme(), "http" | "https") && base.username().is_empty() && base.password().is_none()
}

/// The ammonia configuration of [`html`], built once and reused: building it costs a few hash sets per call.
pub struct Sanitizer {
    builder: Builder<'static>,
    /// The base relative URLs are resolved against now (`None`: none yet, or one that is not [`usable_base`]).
    base: Option<Url>,
}

impl Sanitizer {
    pub fn new() -> Self {
        let tag_attributes: HashMap<&str, HashSet<&str>> =
            TAG_ATTRIBUTES.iter().map(|(tag, attrs)| (*tag, attrs.iter().copied().collect())).collect();
        let mut builder = Builder::empty();
        builder
            .tags(TAGS.iter().copied().collect())
            .clean_content_tags(DROP_WITH_CONTENT.iter().copied().collect())
            .tag_attributes(tag_attributes)
            .generic_attributes(HashSet::new())
            .url_schemes(["http", "https", "mailto"].into_iter().collect())
            .url_relative(UrlRelative::Deny)
            .link_rel(Some("noopener noreferrer nofollow"))
            .set_tag_attribute_value("a", "target", "_blank")
            .set_tag_attribute_value("img", "loading", "lazy")
            .set_tag_attribute_value("img", "referrerpolicy", "no-referrer")
            .attribute_filter(|element, attribute, value| {
                let mailto = value.trim_start().get(..7).is_some_and(|p| p.eq_ignore_ascii_case("mailto:"));
                if mailto && !(element == "a" && attribute == "href") { None } else { Some(Cow::Borrowed(value)) }
            })
            .strip_comments(true);
        Self { builder, base: None }
    }

    /// [`html`] with this configuration.
    pub fn html(&mut self, input: &str, base: &Url) -> String {
        // Entries of one feed share a base: the builder is reconfigured only when it changes.
        let usable = usable_base(base);
        if self.base.as_ref() != usable.then_some(base) {
            self.base = usable.then(|| base.clone());
            self.builder.url_relative(match &self.base {
                Some(b) => UrlRelative::RewriteWithBase(b.clone()),
                None => UrlRelative::Deny,
            });
        }
        let out = self.builder.clean(input).to_string();
        if out.contains(IMG_SET_SWAPPED) { out.replace(IMG_SET_SWAPPED, IMG_SET) } else { out }
    }
}

impl Default for Sanitizer {
    fn default() -> Self {
        Self::new()
    }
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

/// How much HTML [`text`] reads. A summary keeps 500 characters; parsing a 15 MiB body or title whole to find them
/// built a DOM several times that size. 64 KiB holds the first 500 words of any real summary.
pub const TEXT_INPUT_BYTES: usize = 64 << 10;

/// Configuration of [`text`]: it does not depend on the input, so one serves every call.
static TEXT: LazyLock<Builder<'static>> = LazyLock::new(|| {
    let mut b = Builder::empty();
    // Block tags survive cleaning (without attributes) only to become spaces.
    b.tags(BLOCK_TAGS.iter().copied().collect()).clean_content_tags(DROP_WITH_CONTENT.iter().copied().collect());
    b
});

/// Plain text of an HTML fragment, whitespace collapsed, at most `max` chars. Only the first [`TEXT_INPUT_BYTES`]
/// of `html` are read.
pub fn text(html: &str, max: usize) -> String {
    text_unbounded(prefix(html, TEXT_INPUT_BYTES), max)
}

/// [`text`] over the whole input, for a caller that keeps far more than a summary and has bounded the input itself.
pub fn text_unbounded(html: &str, max: usize) -> String {
    let cleaned = TEXT.clean(html).to_string();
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
    let mut chars = 0;
    for word in decoded.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
            chars += 1;
        }
        out.push_str(word);
        chars += word.chars().count();
        if chars > max {
            break;
        }
    }
    if chars > max {
        out = out.chars().take(max.saturating_sub(1)).collect::<String>().trim_end().to_owned();
        out.push('…');
    }
    out
}

/// The longest prefix of `s` that is at most `max` bytes and ends on a character boundary.
pub fn prefix(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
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

    /// A base that is not a plain http(s) URL (an `xml:base` of `javascript:` or `data:`, or one with credentials)
    /// never becomes the prefix of a relative link: relative URLs are dropped, absolute http(s) ones stay.
    #[test]
    fn unusable_bases_resolve_nothing() {
        let input = r#"<a href="x">rel</a><img src="/i.png"><a href="https://ok.example/a">abs</a>"#;
        for bad in [
            "javascript:alert(1)//",
            "data:text/html,<script>alert(1)</script>/",
            "file:///etc/",
            "ftp://files.example/",
            "https://user:pass@blog.example/",
            "https://user@blog.example/",
        ] {
            let base = Url::parse(bad).unwrap();
            assert!(!usable_base(&base), "{bad}");
            let out = html(input, &base);
            for leak in ["javascript", "data:", "file:", "ftp:", "user", "pass", "/i.png", "href=\"x\""] {
                assert!(!out.contains(leak), "{bad}: {leak} in {out}");
            }
            assert!(out.contains(r#"href="https://ok.example/a""#), "{bad}: {out}");
        }
        // A good base after a bad one (and the other way round) on the same thread's sanitiser.
        let out = html(input, &base());
        assert!(out.contains(r#"href="https://blog.example/posts/x""#), "{out}");
        assert!(out.contains(r#"src="https://blog.example/i.png""#), "{out}");
        assert!(!html(input, &Url::parse("javascript:x//").unwrap()).contains("blog.example"));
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

    #[test]
    fn text_reads_a_bounded_prefix() {
        // A 15 MiB title or body (the fetch limit) is read only as far as the cap: the summary is the one its first
        // paragraphs give, and the parser never sees the rest.
        let para = "<p>Grüße, <b>wörld</b> &amp; 中文</p>";
        let huge = para.repeat((15 << 20) / para.len());
        let small = para.repeat(200);
        let out = text(&huge, SUMMARY);
        assert_eq!(out, text(&small, SUMMARY));
        assert!(out.chars().count() <= SUMMARY && out.chars().count() > SUMMARY - 10, "{out}");
        assert!(out.starts_with("Grüße, wörld & 中文 Grüße"), "{out}");
        assert!(out.ends_with('…'), "{out}");
        // The full-text fallback keeps its whole input.
        let long = text_unbounded(prefix(&huge, 2 * TEXT_INPUT_BYTES), usize::MAX);
        assert!(long.len() > TEXT_INPUT_BYTES, "{}", long.len());
    }

    #[test]
    fn prefix_ends_on_a_char_boundary() {
        let s = "aé中😀";
        for max in 0..=s.len() + 2 {
            let p = prefix(s, max);
            assert!(p.len() <= max && s.starts_with(p));
            assert!(s[p.len()..].chars().next().is_none_or(|c| p.len() + c.len_utf8() > max), "{max}: {p}");
        }
    }

    const SUMMARY: usize = 500;

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(32))]

        /// Whatever HTML is longer than the cap, wherever the cut falls (inside a tag, an entity or a multi-byte
        /// character), the text is at most `max` chars and is the text of the capped input.
        #[test]
        fn long_html_gives_bounded_text(
            pad in 0usize..4,
            tokens in proptest::collection::vec(proptest::sample::select(vec![
                "<p>", "</p>", "word", "é", "中文", "😀", "&amp;", "&lt;", " ", "<b class=\"x\">", "</b>",
                "<script>", "</script>", "<br>", "<!-- c -->", "<a href=\"/x\">", "</a>", "&#x4e2d;",
            ]), 1..32),
        ) {
            let unit = tokens.concat();
            let html = "x".repeat(pad) + &unit.repeat(TEXT_INPUT_BYTES / unit.len() + 2);
            proptest::prop_assert!(html.len() > TEXT_INPUT_BYTES);
            let out = text(&html, SUMMARY);
            proptest::prop_assert!(out.chars().count() <= SUMMARY, "{}", out.chars().count());
            proptest::prop_assert_eq!(&out, &text_unbounded(prefix(&html, TEXT_INPUT_BYTES), SUMMARY));
        }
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
