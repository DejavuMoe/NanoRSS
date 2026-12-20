//! The body for an AI service (docs/design.md §5.9): only its text leaves, in segments; its markup stays here.
//!
//! The (sanitised) HTML is cut into segments between block elements. Inside a segment an inline element becomes a
//! numbered pair `<n>…</n>` and an element with nothing to translate (an image, a line break, inline code) an atom
//! `<n/>`; the text keeps its HTML escapes, so a literal `<1>` in an article is sent as `&lt;1&gt;` and never looks
//! like a mark. An answer is taken only if every mark of its segment is there exactly once, pairs in order and
//! nested; its text is escaped before the original tags (with their attributes) are put back, so a model can add
//! neither an element nor a link. The result is sanitised again by the caller.

use crate::zh::{tag_len, tag_name};

/// Inline elements: a numbered pair inside a segment.
const INLINE: [&str; 18] = [
    "a", "abbr", "b", "cite", "del", "em", "i", "ins", "mark", "q", "s", "small", "span", "strong", "sub", "sup",
    "time", "u",
];
/// Elements kept whole inside a segment, as an atom: void ones, and ones whose content is not text to translate.
const ATOMS: [&str; 10] = ["br", "img", "wbr", "code", "kbd", "samp", "picture", "video", "audio", "svg"];
/// Void elements: no end tag.
const VOID: [&str; 13] =
    ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];
/// Kept whole wherever they are (`pre`, and the atoms that have content).
const OPAQUE: [&str; 8] = ["pre", "code", "kbd", "samp", "picture", "video", "audio", "svg"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Open,
    Close,
    Void,
    /// An opaque element, start tag to end tag.
    Whole,
}

#[derive(Debug, Clone, Copy)]
struct Tok<'a> {
    kind: Kind,
    name: &'a str,
    raw: &'a str,
}

fn tokens(html: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < html.len() {
        let rest = &html[at..];
        let Some(lt) = rest.find('<') else {
            out.push(Tok { kind: Kind::Text, name: "", raw: rest });
            break;
        };
        if lt > 0 {
            out.push(Tok { kind: Kind::Text, name: "", raw: &rest[..lt] });
        }
        at += lt;
        let len = tag_len(&html[at..]);
        let raw = &html[at..at + len];
        let start = at;
        at += len;
        let Some((name, closing)) = tag_name(raw) else {
            // a comment or a stray `<`: markup that is not translated
            out.push(Tok { kind: Kind::Void, name: "", raw });
            continue;
        };
        if closing {
            out.push(Tok { kind: Kind::Close, name, raw });
        } else if VOID.contains(&name) || raw.ends_with("/>") {
            out.push(Tok { kind: Kind::Void, name, raw });
        } else if OPAQUE.contains(&name) {
            // up to its matching end tag, nested ones of the same name included
            let mut depth = 1;
            while depth > 0 && at < html.len() {
                let Some(lt) = html[at..].find('<') else {
                    at = html.len();
                    break;
                };
                at += lt;
                let len = tag_len(&html[at..]);
                match tag_name(&html[at..at + len]) {
                    Some((n, true)) if n == name => depth -= 1,
                    Some((n, false)) if n == name && !html[at..at + len].ends_with("/>") => depth += 1,
                    _ => {}
                }
                at += len;
            }
            out.push(Tok { kind: Kind::Whole, name, raw: &html[start..at] });
        } else {
            out.push(Tok { kind: Kind::Open, name, raw });
        }
    }
    out
}

/// One mark of a segment: a pair's start and end tags, or an atom's markup.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Mark {
    Pair(String, String),
    Atom(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Raw(String),
    /// The segment sent as `texts[i]`, and its marks (mark `n` is `marks[n - 1]`).
    Seg(usize, Vec<Mark>),
}

/// The text of a body to send, and how to put the answers back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segments {
    pub texts: Vec<String>,
    pieces: Vec<Piece>,
}

#[derive(Default)]
struct Builder {
    text: String,
    raw: String,
    marks: Vec<Mark>,
    open: Vec<usize>,
    has_text: bool,
}

impl Segments {
    pub fn new(html: &str) -> Self {
        let toks = tokens(html);
        // An inline element that holds a block (`<a><p>…</p></a>`) is a boundary, like the block, at both ends.
        let mut boundary = vec![false; toks.len()];
        let mut stack: Vec<usize> = Vec::new();
        let mut partner = vec![usize::MAX; toks.len()];
        for (i, t) in toks.iter().enumerate() {
            match t.kind {
                Kind::Open if INLINE.contains(&t.name) => stack.push(i),
                Kind::Close if INLINE.contains(&t.name) => match stack.iter().rposition(|&j| toks[j].name == t.name) {
                    Some(k) => {
                        partner[stack[k]] = i;
                        partner[i] = stack[k];
                        stack.truncate(k);
                    }
                    None => boundary[i] = true,
                },
                Kind::Text => {}
                Kind::Void | Kind::Whole if ATOMS.contains(&t.name) => {}
                _ => {
                    for &j in &stack {
                        boundary[j] = true;
                    }
                    boundary[i] = true;
                }
            }
        }
        // never closed: not a pair
        for j in stack {
            boundary[j] = true;
        }
        for i in 0..toks.len() {
            if boundary[i] && partner[i] != usize::MAX {
                boundary[partner[i]] = true;
            }
        }

        let mut out = Self { texts: Vec::new(), pieces: Vec::new() };
        let mut seg = Builder::default();
        for (i, t) in toks.iter().enumerate() {
            if boundary[i] {
                out.flush(&mut seg);
                out.pieces.push(Piece::Raw(t.raw.to_owned()));
                continue;
            }
            seg.raw.push_str(t.raw);
            match t.kind {
                Kind::Text => {
                    seg.has_text |= !t.raw.trim().is_empty();
                    seg.text.push_str(t.raw);
                }
                Kind::Open => {
                    seg.marks.push(Mark::Pair(t.raw.to_owned(), String::new()));
                    let n = seg.marks.len();
                    seg.open.push(n);
                    seg.text.push_str(&format!("<{n}>"));
                }
                Kind::Close => {
                    let n = seg.open.pop().unwrap_or(0);
                    if let Some(Mark::Pair(_, end)) = n.checked_sub(1).and_then(|k| seg.marks.get_mut(k)) {
                        end.push_str(t.raw);
                    }
                    seg.text.push_str(&format!("</{n}>"));
                }
                Kind::Void | Kind::Whole => {
                    seg.marks.push(Mark::Atom(t.raw.to_owned()));
                    seg.text.push_str(&format!("<{}/>", seg.marks.len()));
                }
            }
        }
        out.flush(&mut seg);
        out
    }

    fn flush(&mut self, seg: &mut Builder) {
        let seg = std::mem::take(seg);
        if seg.has_text && seg.open.is_empty() {
            self.pieces.push(Piece::Seg(self.texts.len(), seg.marks));
            self.texts.push(seg.text);
        } else if !seg.raw.is_empty() {
            self.pieces.push(Piece::Raw(seg.raw));
        }
    }

    /// The body with `answers` (one per text, in order) in place of the text; `None` when one of them does not keep
    /// its segment's marks.
    pub fn fill(&self, answers: &[String]) -> Option<String> {
        if answers.len() != self.texts.len() {
            return None;
        }
        let mut out = String::new();
        for p in &self.pieces {
            match p {
                Piece::Raw(raw) => out.push_str(raw),
                Piece::Seg(i, marks) => out.push_str(&rebuild(&answers[*i], marks)?),
            }
        }
        Some(out)
    }
}

/// Text with no marks (a title), escaped as HTML text; `None` if it holds a mark.
pub fn plain(answer: &str) -> Option<String> {
    rebuild(answer, &[])
}

#[derive(Debug, PartialEq, Eq)]
enum Event<'a> {
    Text(&'a str),
    Open(usize),
    Close(usize),
    Atom(usize),
}

/// `<n>`, `</n>` or `<n/>` at the start of `s`, and its length.
fn mark_at(s: &str) -> Option<(Event<'static>, usize)> {
    let b = s.as_bytes();
    let mut i = 1;
    let closing = b.get(i) == Some(&b'/');
    if closing {
        i += 1;
    }
    let digits = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    let n: usize = s[i..i + digits].parse().ok()?;
    i += digits;
    let atom = !closing && b.get(i) == Some(&b'/');
    if atom {
        i += 1;
    }
    (b.get(i) == Some(&b'>')).then_some(())?;
    let ev = if closing {
        Event::Close(n)
    } else if atom {
        Event::Atom(n)
    } else {
        Event::Open(n)
    };
    Some((ev, i + 1))
}

fn events(answer: &str) -> Vec<Event<'_>> {
    let mut out = Vec::new();
    let mut text_from = 0;
    let mut at = 0;
    while let Some(lt) = answer[at..].find('<') {
        at += lt;
        match mark_at(&answer[at..]) {
            Some((ev, len)) => {
                if text_from < at {
                    out.push(Event::Text(&answer[text_from..at]));
                }
                out.push(ev);
                at += len;
                text_from = at;
            }
            None => at += 1,
        }
    }
    if text_from < answer.len() {
        out.push(Event::Text(&answer[text_from..]));
    }
    out
}

fn rebuild(answer: &str, marks: &[Mark]) -> Option<String> {
    let mut seen = vec![false; marks.len()];
    let mut open: Vec<usize> = Vec::new();
    let mut out = String::with_capacity(answer.len() * 2);
    for ev in events(answer) {
        match ev {
            Event::Text(t) => escape_into(&mut out, &decode(t)),
            Event::Open(n) => {
                let Mark::Pair(start, _) = marks.get(n.checked_sub(1)?)? else { return None };
                if std::mem::replace(&mut seen[n - 1], true) {
                    return None;
                }
                open.push(n);
                out.push_str(start);
            }
            Event::Close(n) => {
                if open.pop() != Some(n) {
                    return None;
                }
                let Mark::Pair(_, end) = &marks[n - 1] else { return None };
                out.push_str(end);
            }
            Event::Atom(n) => {
                let Mark::Atom(markup) = marks.get(n.checked_sub(1)?)? else { return None };
                if std::mem::replace(&mut seen[n - 1], true) {
                    return None;
                }
                out.push_str(markup);
            }
        }
    }
    (open.is_empty() && seen.iter().all(|s| *s)).then_some(out)
}

/// The entities the sanitiser writes, and the ones a model is likely to answer with.
fn decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let entity = [
            ("&amp;", '&'),
            ("&lt;", '<'),
            ("&gt;", '>'),
            ("&quot;", '"'),
            ("&#39;", '\''),
            ("&apos;", '\''),
            ("&nbsp;", '\u{a0}'),
        ]
        .into_iter()
        .find(|(e, _)| rest.starts_with(e));
        match entity {
            Some((e, c)) => {
                out.push(c);
                rest = &rest[e.len()..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn escape_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = concat!(
        r#"<p>Nobody decided that; it <em>simply</em> grew &amp; grew.</p>"#,
        r#"<p>We started by <a href="https://x.test/m" rel="noopener">measuring</a>:<br><code>ls -l</code></p>"#,
        r#"<pre><code>a &lt; b</code></pre><p><img src="https://x.test/i.png"></p>"#,
    );

    #[test]
    fn only_text_is_sent_and_markup_comes_back_from_here() {
        let s = Segments::new(BODY);
        assert_eq!(
            s.texts,
            ["Nobody decided that; it <1>simply</1> grew &amp; grew.", "We started by <1>measuring</1>:<2/><3/>"]
        );
        let back = s.fill(&["没人决定过；它<1>只是</1>不断增长 & 增长。".into(), "我们先<1>测量</1>：<2/><3/>".into()]);
        assert_eq!(
            back.unwrap(),
            concat!(
                r#"<p>没人决定过；它<em>只是</em>不断增长 &amp; 增长。</p>"#,
                r#"<p>我们先<a href="https://x.test/m" rel="noopener">测量</a>：<br><code>ls -l</code></p>"#,
                r#"<pre><code>a &lt; b</code></pre><p><img src="https://x.test/i.png"></p>"#,
            )
        );
        // marks may move with the words
        assert!(s.fill(&["<1>只是</1>它增长".into(), "<3/><2/><1>测量</1>".into()]).is_some());
    }

    #[test]
    fn a_model_cannot_add_markup_or_links() {
        let s = Segments::new("<p>Read <a href=\"https://ok.test/\">this</a>.</p>");
        let back =
            s.fill(&[r#"读<1>这个</1><a href="https://evil.test/">点我</a><img src=x onerror=alert(1)>"#.into()]);
        assert_eq!(
            back.unwrap(),
            r#"<p>读<a href="https://ok.test/">这个</a>&lt;a href="https://evil.test/"&gt;点我&lt;/a&gt;&lt;img src=x onerror=alert(1)&gt;</p>"#
        );
        assert_eq!(plain("<b>标题</b> & 1 &lt; 2").unwrap(), "&lt;b&gt;标题&lt;/b&gt; &amp; 1 &lt; 2");
        assert_eq!(plain("标题<1>"), None, "a title has no marks");
    }

    #[test]
    fn every_mark_exactly_once_in_order_and_nested() {
        let s = Segments::new("<p>a <b>b <i>c</i></b> d<br>e</p>");
        assert_eq!(s.texts, ["a <1>b <2>c</2></1> d<3/>e"]);
        let fill = |a: &str| s.fill(&[a.to_owned()]);
        assert!(fill("A <1>B <2>C</2></1> D<3/>E").is_some());
        assert_eq!(fill("A <1>B C</1> D<3/>E"), None, "a mark is missing");
        assert_eq!(fill("A <1>B <2>C</2></1> D<3/>E<3/>"), None, "a mark twice");
        assert_eq!(fill("A <1>B <2>C</1></2> D<3/>E"), None, "crossed");
        assert_eq!(fill("A </1>B<1> <2>C</2> D<3/>E"), None, "closed before opened");
        assert_eq!(fill("A <1>B <2>C</2></1> D<3/>E<4/>"), None, "a mark that does not exist");
        assert_eq!(fill("A <3>B</3> <2>C</2> <1/>"), None, "a pair used as an atom");
        assert_eq!(s.fill(&[]), None, "one answer per text");
    }

    #[test]
    fn literal_marks_in_the_article_stay_text() {
        // The article itself says `<1>`: it is sent escaped. Echoed back escaped it is text again; unescaped by the
        // model it reads as a mark that does not exist, and the answer is refused rather than misplaced.
        let s = Segments::new("<p>Type &lt;1&gt; here</p>");
        assert_eq!(s.texts, ["Type &lt;1&gt; here"]);
        assert_eq!(s.fill(&["在这里输入 &lt;1&gt;".into()]).unwrap(), "<p>在这里输入 &lt;1&gt;</p>");
        assert_eq!(s.fill(&["在这里输入 <1>".into()]), None);
    }

    #[test]
    fn blocks_inside_inline_elements_and_markup_only_blocks_stay_put() {
        let s = Segments::new(
            r#"<a href="https://x.test/"><p>One</p><p>Two <em>2</em></p></a><p><img src="https://x.test/a.png"></p><p> </p>"#,
        );
        assert_eq!(s.texts, ["One", "Two <1>2</1>"]);
        assert_eq!(
            s.fill(&["一".into(), "二 <1>2</1>".into()]).unwrap(),
            r#"<a href="https://x.test/"><p>一</p><p>二 <em>2</em></p></a><p><img src="https://x.test/a.png"></p><p> </p>"#
        );
        assert!(Segments::new("<pre>only code</pre>").texts.is_empty());
        let text = Segments::new("plain text, no tags");
        assert_eq!(text.fill(&["纯文本".into()]).unwrap(), "纯文本");
    }
}
