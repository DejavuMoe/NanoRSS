//! The parts an entry's (sanitised) HTML is translated in, and how code in them is marked.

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

/// Characters of text to translate in the first part (it is waited for) and in every later one.
const FIRST: usize = 1_500;
const LATER: usize = 4_000;
/// Most characters of HTML in a part of several blocks: Azure takes 50,000 in a request, title included.
const RAW: usize = 40_000;
/// Version of the rules in [`split`]: parts cut by other rules do not fit together. Raise it with any change that
/// moves a cut.
pub const SPLIT_VERSION: i64 = 1;

/// One part of a body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// Whole blocks: elements still open at a cut are closed here and opened again in the next part.
    pub html: String,
    /// Characters of text to translate (code is not): 0 when there is nothing to send.
    pub chars: usize,
}

impl Part {
    /// Too much for one request: a single block nothing could be cut out of.
    pub fn too_long(&self) -> bool {
        self.html.chars().count() > RAW
    }
}

/// An element open at some point of the body.
#[derive(Debug, Clone)]
struct Open<'a> {
    name: &'a str,
    tag: &'a str,
    /// For a list: how many of its items ended.
    items: usize,
}

impl Open<'_> {
    /// Its start tag again, in the next part. A numbered list goes on counting.
    fn reopen(&self) -> String {
        if self.name != "ol" || self.items == 0 {
            return self.tag.to_owned();
        }
        let first = start_of(self.tag);
        format!("<ol start=\"{}\">", first.saturating_add(i64::try_from(self.items).unwrap_or(0)))
    }
}

/// The `start` of an `<ol>` tag ([`Open::reopen`] wrote it: the sanitiser keeps none).
fn start_of(tag: &str) -> i64 {
    tag.split_once(" start=\"").and_then(|(_, v)| v.split('"').next()).and_then(|v| v.trim().parse().ok()).unwrap_or(1)
}

/// A place where a part may end.
#[derive(Clone)]
struct Cut<'a> {
    at: usize,
    open: Vec<Open<'a>>,
    /// Text and HTML characters of the part that ends here.
    chars: usize,
    raw: usize,
}

/// Cut `html` into the parts it is translated in: a short first one, longer ones after it. A cut follows a block,
/// an outer one rather than an inner one where that still fills half of the part; a block that is too long by
/// itself is cut inside, and one that cannot be is a part of its own. The same HTML is always cut the same way.
pub fn split(html: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut rest = html.to_owned();
    while !rest.is_empty() {
        let budget = if parts.is_empty() { FIRST } else { LATER };
        let (part, tail) = cut(&rest, budget, RAW);
        // a cut always leaves less than there was: at least one block went into the part
        parts.push(part);
        rest = tail;
    }
    parts
}

/// The first part of `html`, and what is left.
fn cut(html: &str, budget: usize, max_raw: usize) -> (Part, String) {
    let mut open: Vec<Open<'_>> = Vec::new();
    let (mut chars, mut raw, mut code) = (0, 0, 0usize);
    let mut cuts: Vec<Cut<'_>> = Vec::new();
    let mut at = 0;
    // text after the last tag belongs to the last part
    let mut over = false;
    while at < html.len() {
        let text = html[at..].find('<').unwrap_or(html.len() - at);
        let n = html[at..at + text].chars().count();
        raw += n;
        if code == 0 && !html[at..at + text].trim().is_empty() {
            chars += n;
        }
        at += text;
        if at < html.len() {
            let tag = &html[at..at + tag_len(&html[at..])];
            raw += tag.chars().count();
            at += tag.len();
            let Some((name, closing)) = tag_name(tag) else { continue };
            let void = VOID.contains(&name) || tag.ends_with("/>");
            if closing {
                if let Some(i) = open.iter().rposition(|o| o.name == name) {
                    open.truncate(i);
                    if name == "li"
                        && let Some(list) = open.last_mut()
                    {
                        list.items += 1;
                    }
                }
            } else if !void {
                open.push(Open { name, tag, items: 0 });
            }
            if VERBATIM.contains(&name) && !void {
                code = if closing { code.saturating_sub(1) } else { code + 1 };
                // room for the mark `protect` adds
                raw += if closing { 0 } else { r#" class="notranslate""#.len() };
            }
            // not after a line break or a rule inside code, and not where nothing would be left
            if code == 0 && BLOCK.contains(&name) && (closing || void) && at < html.len() {
                let closers: usize = open.iter().map(|o| o.name.len() + 3).sum();
                cuts.push(Cut { at, open: open.clone(), chars, raw: raw + closers });
            }
        }
        // a little over is not worth another part
        over = chars > budget + budget / 4 || raw > max_raw;
        if over && !cuts.is_empty() {
            break;
        }
    }
    let whole = |html: &str| (Part { html: html.to_owned(), chars }, String::new());
    if !over {
        return whole(html);
    }
    let fits = |c: &&Cut<'_>| c.chars <= budget && c.raw <= max_raw;
    let best = cuts
        .iter()
        .filter(fits)
        .filter(|c| c.chars >= budget / 2)
        .min_by_key(|c| (c.open.len(), std::cmp::Reverse(c.at)))
        .or_else(|| cuts.iter().rfind(fits))
        // one block is more than a part: it goes alone
        .or_else(|| cuts.first());
    let Some(cut) = best else { return whole(html) };
    let mut head = html[..cut.at].to_owned();
    for o in cut.open.iter().rev() {
        head.push_str("</");
        head.push_str(o.name);
        head.push('>');
    }
    let mut tail: String = cut.open.iter().map(Open::reopen).collect();
    tail.push_str(&html[cut.at..]);
    (Part { html: head, chars: cut.chars }, tail)
}

/// `clean` (the sanitised translation of `part`) with the numbers of the lists [`split`] opened again. Only a number
/// is added, and only when both have the same lists.
pub fn renumber(clean: &str, part: &str) -> String {
    let lists: Vec<&str> = part.match_indices("<ol").map(|(i, _)| &part[i..i + tag_len(&part[i..])]).collect();
    if !lists.iter().any(|t| t.contains(" start=")) || clean.matches("<ol>").count() != lists.len() {
        return clean.to_owned();
    }
    let mut out = String::with_capacity(clean.len() + 16);
    let mut rest = clean;
    for tag in lists {
        let Some((before, after)) = rest.split_once("<ol>") else { break };
        out.push_str(before);
        match start_of(tag) {
            1 => out.push_str("<ol>"),
            n => out.push_str(&format!("<ol start=\"{n}\">")),
        }
        rest = after;
    }
    out.push_str(rest);
    out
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

    /// A paragraph of `n` characters.
    fn p(c: char, n: usize) -> String {
        format!("<p>{}</p>", c.to_string().repeat(n))
    }

    #[test]
    fn short_bodies_are_one_part() {
        assert_eq!(split(""), []);
        let html = "<p>one <b>two</b></p><pre>not counted</pre>";
        assert_eq!(split(html), [Part { html: html.into(), chars: 7 }]);
        let html = p('a', 1_800);
        assert_eq!(split(&html).len(), 1, "a little over the first part's size is not worth a second one");
    }

    #[test]
    fn long_bodies_are_a_short_part_and_longer_ones() {
        let html: String = (0..30).map(|_| p('a', 500)).collect();
        let parts = split(&html);
        assert_eq!(parts.iter().map(|p| p.chars).collect::<Vec<_>>(), [1_500, 4_000, 4_000, 4_000, 1_500]);
        assert_eq!(parts.iter().map(|p| p.html.as_str()).collect::<String>(), html);
        assert_eq!(split(&html), parts, "always cut the same way");
    }

    #[test]
    fn a_cut_prefers_the_outer_block() {
        let html = format!("{}<ul><li>{}</li><li>{}</li></ul>", p('a', 900), "b".repeat(500), "c".repeat(900));
        assert_eq!(cut(&html, 1_500, RAW).0.html, p('a', 900), "the list stays whole");
        // Too little before it: cut inside.
        let html = format!("<p>a</p><ul><li>{}</li><li>{}</li></ul>", "b".repeat(1_200), "c".repeat(900));
        let (head, tail) = cut(&html, 1_500, RAW);
        assert_eq!(head.html, format!("<p>a</p><ul><li>{}</li></ul>", "b".repeat(1_200)));
        assert_eq!(tail, format!("<ul><li>{}</li></ul>", "c".repeat(900)));
    }

    #[test]
    fn wrappers_are_closed_and_opened_again() {
        let html = r#"<div dir="rtl"><p>o</p><ol start="4"><li>aa</li><li>bb</li><li>cc</li></ol></div>"#;
        let (head, tail) = cut(html, 5, RAW);
        assert_eq!(head.html, r#"<div dir="rtl"><p>o</p><ol start="4"><li>aa</li><li>bb</li></ol></div>"#);
        assert_eq!((head.chars, tail.as_str()), (5, r#"<div dir="rtl"><ol start="6"><li>cc</li></ol></div>"#));
        // The sanitiser keeps no `start`: the numbers are put back, lists of the article itself left alone.
        let part = format!("{tail}<ol><li>x</li></ol>");
        let clean = crate::feed::sanitize::html(&part, &url::Url::parse("https://a.test/").unwrap());
        assert!(!clean.contains("start"));
        assert_eq!(renumber(&clean, &part), r#"<ol start="6"><li>cc</li></ol><ol><li>x</li></ol>"#);
        assert_eq!(renumber("<ol><li>one list less</li></ol>", &part), "<ol><li>one list less</li></ol>");
    }

    #[test]
    fn a_block_too_long_goes_alone_and_code_is_not_cut() {
        let html = format!("{}{}", p('a', 9_000), p('b', 10));
        let parts = split(&html);
        assert_eq!(parts.iter().map(|p| p.chars).collect::<Vec<_>>(), [9_000, 10]);
        // Code counts for the size of a request, not as text; it is never cut.
        let code = format!("<pre>{}<br>x</pre>", "c".repeat(30_000));
        let parts = split(&format!("{}{code}{code}{}", p('a', 10), p('b', 10)));
        assert_eq!(parts.iter().map(|p| p.chars).collect::<Vec<_>>(), [10, 10]);
        assert!(parts.iter().all(|p| !p.too_long()));
        let parts = split(&format!("{}{}", "<pre>".to_owned() + &"c".repeat(41_000) + "</pre>", p('b', 10)));
        assert_eq!((parts[0].chars, parts[0].too_long(), parts[1].chars), (0, true, 10));
    }

    #[test]
    fn odd_markup_ends() {
        for html in ["text only", "<p>never closed", "</p></div>", "<!-- c -->", "<br><br><br>"] {
            assert_eq!(split(html).iter().map(|p| p.html.as_str()).collect::<String>(), html);
        }
        let html = "x".repeat(5_000) + "<p>";
        assert_eq!(split(&html).len(), 1, "no block to cut after");
        assert!(split(&"<br>".repeat(20_000)).len() > 1);
    }

    #[test]
    fn titles_are_escaped() {
        assert_eq!(escape("A < B & C"), "A &lt; B &amp; C");
    }
}
