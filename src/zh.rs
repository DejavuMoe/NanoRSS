//! Simplified/Traditional Chinese conversion at read time (docs/design.md §5.8).
//!
//! The stored entry never changes: titles, summaries and sanitised bodies are converted as they are read, with
//! OpenCC's tables. In HTML only text between tags is converted; tag names, attributes (links, image addresses) and
//! the text of `code`, `pre`, `kbd` and `samp` stay as they are.
//!
//! A table's conversion chain costs about 1 MiB of heap and a few milliseconds to build, so each one is built the
//! first time a setting uses it and then kept; an instance that never turns conversion on never builds any.

use ferrous_opencc::OpenCC;
use ferrous_opencc::config::BuiltinConfig;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::OnceLock;

/// Which conversion: the stored value of the global setting and of a feed's own one (a feed also has "follow the
/// global setting", stored as NULL).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Zh {
    #[default]
    Off,
    /// Simplified to Traditional.
    S2t,
    /// Simplified to Traditional (Taiwan standard characters).
    S2tw,
    /// Simplified to Traditional (Taiwan), with Taiwanese phrasing (软件 → 軟體).
    S2twp,
    /// Simplified to Traditional (Hong Kong standard characters).
    S2hk,
    /// Traditional to Simplified.
    T2s,
    /// Traditional (Taiwan) to Simplified, with mainland phrasing (軟體 → 软件).
    Tw2sp,
}

/// The conversions, in the order of [`Zh::slot`].
const TABLES: [BuiltinConfig; 6] = [
    BuiltinConfig::S2t,
    BuiltinConfig::S2tw,
    BuiltinConfig::S2twp,
    BuiltinConfig::S2hk,
    BuiltinConfig::T2s,
    BuiltinConfig::Tw2sp,
];

/// Elements whose text is code or literal input, never prose.
pub(crate) const VERBATIM: [&str; 4] = ["code", "pre", "kbd", "samp"];

impl Zh {
    pub const ALL: [Self; 7] = [Self::Off, Self::S2t, Self::S2tw, Self::S2twp, Self::S2hk, Self::T2s, Self::Tw2sp];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::S2t => "s2t",
            Self::S2tw => "s2tw",
            Self::S2twp => "s2twp",
            Self::S2hk => "s2hk",
            Self::T2s => "t2s",
            Self::Tw2sp => "tw2sp",
        }
    }

    /// The stored spelling; anything else is `None`.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|z| z.as_str() == s)
    }

    fn slot(self) -> Option<usize> {
        match self {
            Self::Off => None,
            Self::S2t => Some(0),
            Self::S2tw => Some(1),
            Self::S2twp => Some(2),
            Self::S2hk => Some(3),
            Self::T2s => Some(4),
            Self::Tw2sp => Some(5),
        }
    }

    /// The converter, built on first use. `None` for `Off`, or when a table cannot be built (it is embedded, so
    /// that would be a packaging bug: logged once, and the text is shown unconverted).
    fn converter(self) -> Option<&'static OpenCC> {
        static BUILT: [OnceLock<Option<OpenCC>>; 6] = [const { OnceLock::new() }; 6];
        let slot = self.slot()?;
        BUILT[slot]
            .get_or_init(|| match OpenCC::from_config(TABLES[slot]) {
                Ok(cc) => Some(cc),
                Err(e) => {
                    tracing::error!(table = self.as_str(), error = %e, "cannot build the Chinese conversion table");
                    None
                }
            })
            .as_ref()
    }

    /// Plain text (a title, a summary). ASCII-only text is returned as it is without building anything.
    pub fn text(self, s: &str) -> Cow<'_, str> {
        if self == Self::Off || s.is_ascii() {
            return Cow::Borrowed(s);
        }
        match self.converter() {
            Some(cc) => Cow::Owned(cc.convert(s)),
            None => Cow::Borrowed(s),
        }
    }

    /// Sanitised HTML (`content_html`, `full_html`): only the text between tags is converted, outside
    /// [`VERBATIM`] elements. The markup itself is copied byte for byte.
    pub fn html(self, s: &str) -> Cow<'_, str> {
        if self == Self::Off || s.is_ascii() {
            return Cow::Borrowed(s);
        }
        let Some(cc) = self.converter() else { return Cow::Borrowed(s) };
        let mut out = String::with_capacity(s.len() + s.len() / 16);
        // How many verbatim elements are open around the current text.
        let mut verbatim = 0usize;
        let mut rest = s;
        while !rest.is_empty() {
            let Some(lt) = rest.find('<') else {
                push_text(&mut out, rest, verbatim, cc);
                break;
            };
            push_text(&mut out, &rest[..lt], verbatim, cc);
            let tag = &rest[lt..lt + tag_len(&rest[lt..])];
            match tag_name(tag) {
                Some((name, closing)) if VERBATIM.iter().any(|v| name.eq_ignore_ascii_case(v)) => {
                    if closing {
                        verbatim = verbatim.saturating_sub(1);
                    } else if !tag.ends_with("/>") {
                        verbatim += 1;
                    }
                }
                _ => {}
            }
            out.push_str(tag);
            rest = &rest[lt + tag.len()..];
        }
        Cow::Owned(out)
    }
}

fn push_text(out: &mut String, text: &str, verbatim: usize, cc: &OpenCC) {
    if verbatim > 0 || text.is_ascii() {
        out.push_str(text);
    } else {
        out.push_str(&cc.convert(text));
    }
}

/// Length of the markup starting at `s[0] == '<'`: a comment up to its `-->`, a tag up to the `>` that is not
/// inside a quoted attribute value. Unterminated markup runs to the end (and is copied, not converted).
pub(crate) fn tag_len(s: &str) -> usize {
    if s.starts_with("<!--") {
        return s.find("-->").map_or(s.len(), |end| end + 3);
    }
    let mut quote: Option<u8> = None;
    for (i, b) in s.bytes().enumerate().skip(1) {
        match (quote, b) {
            (Some(q), _) if b == q => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'>') => return i + 1,
            (None, _) => {}
        }
    }
    s.len()
}

/// The element name of a tag and whether it closes one; `None` for comments, doctypes and stray `<`.
pub(crate) fn tag_name(tag: &str) -> Option<(&str, bool)> {
    let body = tag.strip_prefix('<')?;
    let (body, closing) = match body.strip_prefix('/') {
        Some(rest) => (rest, true),
        None => (body, false),
    };
    let end = body.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(body.len());
    (end > 0).then(|| (&body[..end], closing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_round_trip() {
        for z in Zh::ALL {
            assert_eq!(Zh::parse(z.as_str()), Some(z));
            assert_eq!(serde_json::to_string(&z).unwrap(), format!("\"{}\"", z.as_str()));
        }
        assert_eq!(Zh::parse("S2T"), None);
        assert_eq!(Zh::parse("jp2t"), None);
    }

    #[test]
    fn converts_text_with_phrases() {
        assert_eq!(Zh::S2t.text("简体中文"), "簡體中文");
        // The Taiwan table with phrasing changes words, not only characters.
        assert_eq!(Zh::S2twp.text("软件和数据库"), "軟體和資料庫");
        assert_eq!(Zh::T2s.text("繁體中文"), "繁体中文");
        assert_eq!(Zh::Tw2sp.text("軟體"), "软件");
        assert_eq!(Zh::Off.text("简体"), "简体");
        // ASCII is never touched (and never builds a table).
        assert!(matches!(Zh::S2t.text("Formatter#start"), Cow::Borrowed(_)));
    }

    #[test]
    fn html_converts_text_only() {
        let html = r#"<p title="软件">软件<a href="https://zh.wikipedia.org/wiki/软件">软件</a></p>"#;
        assert_eq!(
            Zh::S2twp.html(html),
            r#"<p title="软件">軟體<a href="https://zh.wikipedia.org/wiki/软件">軟體</a></p>"#
        );
        // A `>` inside a quoted value does not end the tag.
        let html = r#"<img alt="a>软件" src="x.png">软件"#;
        assert_eq!(Zh::S2twp.html(html), r#"<img alt="a>软件" src="x.png">軟體"#);
        let html = "<img alt='软件>' src=x.png>简体";
        assert_eq!(Zh::S2t.html(html), "<img alt='软件>' src=x.png>簡體");
    }

    #[test]
    fn html_keeps_code_verbatim() {
        let html = "<p>简体<code>简体</code>简体</p><pre><code>简体\n</code>简体</pre><kbd>简体</kbd><p>简体</p>";
        assert_eq!(
            Zh::S2t.html(html),
            "<p>簡體<code>简体</code>簡體</p><pre><code>简体\n</code>简体</pre><kbd>简体</kbd><p>簡體</p>"
        );
        // Case and attributes do not hide the element; `<codex>` is not `<code>`.
        assert_eq!(Zh::S2t.html(r#"<CODE class="x">简体</CODE>简体"#), r#"<CODE class="x">简体</CODE>簡體"#);
        assert_eq!(Zh::S2t.html("<codex>简体</codex>"), "<codex>簡體</codex>");
        // A stray closing tag cannot make the count negative and freeze conversion.
        assert_eq!(Zh::S2t.html("</code>简体"), "</code>簡體");
    }

    #[test]
    fn html_markup_is_copied_byte_for_byte() {
        assert_eq!(Zh::S2t.html("<!-- 简体 -->简体"), "<!-- 简体 -->簡體");
        assert_eq!(Zh::S2t.html("a &lt; 简体 &amp; b"), "a &lt; 簡體 &amp; b");
        // Unterminated markup is kept as it is.
        assert_eq!(Zh::S2t.html("简体<a href=\"x"), "簡體<a href=\"x");
        assert!(matches!(Zh::S2t.html("<p>plain</p>"), Cow::Borrowed(_)));
        assert_eq!(Zh::Off.html("<p>简体</p>"), "<p>简体</p>");
    }

    #[test]
    fn tag_scanning() {
        assert_eq!(tag_len("<p>x"), 3);
        assert_eq!(tag_len(r#"<a title='>'>"#), 13);
        assert_eq!(tag_len("<!-- > -->x"), 10);
        assert_eq!(tag_len("<p"), 2);
        assert_eq!(tag_name("<pre class=x>"), Some(("pre", false)));
        assert_eq!(tag_name("</Pre>"), Some(("Pre", true)));
        assert_eq!(tag_name("<br/>"), Some(("br", false)));
        assert_eq!(tag_name("<!doctype html>"), None);
        assert_eq!(tag_name("< p>"), None);
    }
}
