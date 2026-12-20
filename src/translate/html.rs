//! What part of an entry's (sanitised) HTML is sent, and how it is marked.

use crate::zh::{VERBATIM, tag_len, tag_name};

/// Elements that end a block: a cut may follow them.
const BLOCK: [&str; 27] = [
    "p",
    "div",
    "li",
    "ul",
    "ol",
    "dl",
    "dt",
    "dd",
    "blockquote",
    "pre",
    "table",
    "tr",
    "thead",
    "tbody",
    "tfoot",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "figure",
    "figcaption",
    "section",
    "article",
    "hr",
    "br",
];
const VOID: [&str; 13] =
    ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];

/// Code, preformatted text and keyboard input are sent marked `notranslate` (Azure leaves such elements as they
/// are). The class never survives: what comes back is sanitised, and the sanitiser keeps no `class`.
pub fn protect(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + 64);
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        let tag = &rest[lt..lt + tag_len(&rest[lt..])];
        match tag_name(tag) {
            Some((name, false)) if VERBATIM.contains(&name) => {
                out.push('<');
                out.push_str(name);
                out.push_str(r#" class="notranslate""#);
                out.push_str(&tag[1 + name.len()..]);
            }
            _ => out.push_str(tag),
        }
        rest = &rest[lt + tag.len()..];
    }
    out.push_str(rest);
    out
}

/// `html` cut to at most `budget` characters.
#[derive(Debug, PartialEq, Eq)]
pub struct Split {
    /// What is sent: whole blocks, with the elements still open at the cut closed.
    pub head: String,
    /// What stays as it is: those elements opened again, then the rest.
    pub tail: String,
}

/// The longest prefix of `html` that ends after a block and fits `budget` characters with the closing tags it
/// needs. Nothing fits: the head is empty and everything stays original.
pub fn split(html: &str, budget: usize) -> Split {
    if html.chars().count() <= budget {
        return Split { head: html.to_owned(), tail: String::new() };
    }
    let mut open: Vec<(&str, &str)> = Vec::new();
    let mut chars = 0;
    let mut best: Option<(usize, Vec<(&str, &str)>)> = None;
    let mut at = 0;
    while let Some(lt) = html[at..].find('<') {
        chars += html[at..at + lt].chars().count();
        at += lt;
        let tag = &html[at..at + tag_len(&html[at..])];
        chars += tag.chars().count();
        at += tag.len();
        let Some((name, closing)) = tag_name(tag) else { continue };
        let void = VOID.contains(&name) || tag.ends_with("/>");
        if closing {
            if let Some(i) = open.iter().rposition(|(n, _)| *n == name) {
                open.truncate(i);
            }
        } else if !void {
            open.push((name, tag));
        }
        if BLOCK.contains(&name) && (closing || void) {
            let closers: usize = open.iter().map(|(n, _)| n.len() + 3).sum();
            if chars + closers > budget {
                break;
            }
            best = Some((at, open.clone()));
        }
    }
    let Some((cut, open)) = best else { return Split { head: String::new(), tail: html.to_owned() } };
    let mut head = html[..cut].to_owned();
    for (name, _) in open.iter().rev() {
        head.push_str("</");
        head.push_str(name);
        head.push('>');
    }
    let mut tail: String = open.iter().map(|(_, tag)| *tag).collect();
    tail.push_str(&html[cut..]);
    Split { head, tail }
}

/// Plain text as HTML text (the title is sent in the same HTML request as the body).
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_is_marked_not_to_translate() {
        assert_eq!(
            protect(r#"<p>Run <code>ls</code></p><pre><code>a &lt; b</code></pre><p title="<code>">x</p>"#),
            r#"<p>Run <code class="notranslate">ls</code></p><pre class="notranslate"><code class="notranslate">a &lt; b</code></pre><p title="<code>">x</p>"#
        );
    }

    #[test]
    fn short_bodies_are_sent_whole() {
        let s = split("<p>one</p><p>two</p>", 100);
        assert_eq!((s.head.as_str(), s.tail.as_str()), ("<p>one</p><p>two</p>", ""));
    }

    #[test]
    fn long_bodies_are_cut_between_blocks() {
        let html = "<p>one</p><p>two</p><p>three</p>";
        let s = split(html, 22);
        assert_eq!((s.head.as_str(), s.tail.as_str()), ("<p>one</p><p>two</p>", "<p>three</p>"));
        assert_eq!(format!("{}{}", s.head, s.tail), html);
    }

    #[test]
    fn a_cut_inside_a_wrapper_closes_and_reopens_it() {
        let html = r#"<div class="x"><p>one</p><ul><li>a</li><li>b</li></ul></div>"#;
        let s = split(html, 50);
        assert_eq!(s.head, r#"<div class="x"><p>one</p><ul><li>a</li></ul></div>"#);
        assert_eq!(s.tail, r#"<div class="x"><ul><li>b</li></ul></div>"#);
        assert!(s.head.chars().count() <= 50);
    }

    #[test]
    fn nothing_fits() {
        let s = split("<p>a long first paragraph</p>", 10);
        assert_eq!((s.head.as_str(), s.tail.as_str()), ("", "<p>a long first paragraph</p>"));
    }

    #[test]
    fn titles_are_escaped() {
        assert_eq!(escape("A < B & C"), "A &lt; B &amp; C");
    }
}
