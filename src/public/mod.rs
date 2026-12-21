//! Public collection renderers (docs/design.md §7): HTML (no scripts),
//! RSS 2.0, Atom 1.0, JSON Feed 1.1 and OPML.
//!
//! Everything here works on [`PublicEntry`] / [`PublicFeed`] projections, so
//! read state, stars, internal ids, errors and proxy settings cannot leak.

#[cfg(test)]
mod tests;

use crate::store::collections::{Collection, PublicEntry, PublicFeed, PublicTranslation, ShowContent, TrMode};
use quick_xml::escape::escape;
use std::borrow::Cow;
use std::fmt::Write as _;

/// Entries per HTML page.
pub const HTML_PAGE: usize = 30;

/// The stylesheet of the HTML page, served at `/p/style.css`.
pub const STYLE: &str = include_str!("style.css");

/// One rendered view of a collection.
pub struct View<'a> {
    pub collection: &'a Collection,
    /// `BASE_URL` without a trailing slash.
    pub base: &'a str,
    pub entries: &'a [PublicEntry],
    /// Cursor of the following (older) page, HTML only.
    pub next: Option<String>,
    /// Language of the HTML page chrome (never of the owner's content).
    pub lang: Lang,
}

const EN_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Language of the page chrome: dates, labels and pagination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    ZhCn,
    En,
}

impl Lang {
    /// From `Accept-Language`: the highest-weighted Chinese or English tag
    /// wins (the first on a tie); anything else, or no header, is English.
    pub fn negotiate(header: Option<&str>) -> Self {
        let mut best: Option<(f32, Self)> = None;
        for part in header.unwrap_or_default().split(',') {
            let mut fields = part.split(';');
            let tag = fields.next().unwrap_or_default().trim();
            let primary = tag.split('-').next().unwrap_or_default();
            let lang = if primary.eq_ignore_ascii_case("zh") {
                Self::ZhCn
            } else if primary.eq_ignore_ascii_case("en") {
                Self::En
            } else {
                continue;
            };
            // `q` is case-insensitive and may have whitespace around `=`; a weight that is not a number from 0 to
            // 1 makes the whole tag invalid, and it is ignored.
            let weight = fields.find_map(|f| {
                let (k, v) = f.split_once('=')?;
                k.trim().eq_ignore_ascii_case("q").then(|| v.trim())
            });
            let q = match weight.map(str::parse::<f32>) {
                None => 1.0,
                Some(Ok(q)) if (0.0..=1.0).contains(&q) => q,
                Some(_) => continue,
            };
            if q > 0.0 && best.is_none_or(|(b, _)| q > b) {
                best = Some((q, lang));
            }
        }
        best.map_or(Self::En, |(_, l)| l)
    }

    fn tag(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::En => "en",
        }
    }

    /// `[subscribe, pagination, older, untitled, empty, formats]` chrome
    /// strings; `formats` is the visible label in front of the feed formats.
    fn text(self) -> [&'static str; 6] {
        match self {
            Self::ZhCn => {
                ["订阅这个页面", "分页", "更早的文章", "（无标题）", "还没有文章。新文章抓取后会出现在这里。", "订阅"]
            }
            Self::En => [
                "Subscribe to this page",
                "Pagination",
                "Older articles",
                "(untitled)",
                "No articles yet. New articles appear here after they\u{2019}re fetched.",
                "Subscribe",
            ],
        }
    }

    /// `[navigation, previous, next, none]` of an entry's own page.
    fn entry_text(self) -> [&'static str; 4] {
        match self {
            Self::ZhCn => ["文章导航", "上一篇", "下一篇", "没有了"],
            Self::En => ["Article navigation", "Previous", "Next", "No more"],
        }
    }

    /// `[marker, label, partial]`: the word that says an entry is a machine translation, the label over a
    /// translated body set after the original, and the note after a translated body that stops short of the end.
    fn tr_text(self) -> [&'static str; 3] {
        match self {
            Self::ZhCn => ["机器翻译", "译文 · 机器翻译", "篇幅较长，后半部分保留原文。"],
            Self::En => [
                "Machine translated",
                "Translation \u{b7} machine translated",
                "A long article: the rest is left in the original.",
            ],
        }
    }

    /// Full date and time of an entry's own page, in UTC and saying so.
    fn stamp(self, secs: i64) -> String {
        let (y, m, d) = civil(secs.div_euclid(86_400));
        let rem = secs.rem_euclid(86_400);
        let (hh, mm) = (rem / 3600, rem / 60 % 60);
        match self {
            Self::ZhCn => format!("{y}年{m}月{d}日 {hh:02}:{mm:02} UTC"),
            Self::En => format!("{} {d}, {y}, {hh:02}:{mm:02} UTC", EN_MONTHS[(m - 1) as usize]),
        }
    }

    /// Day heading: the date, then in a `<span>` the weekday and the time
    /// zone that cuts the days and states the times under them (UTC: the
    /// instance has no zone of its own). The year only appears when it is not
    /// `this_year`.
    fn day(self, (y, m, d): (i64, i64, i64), weekday: usize, this_year: i64) -> String {
        const ZH_DAYS: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];
        const EN_DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        match self {
            Self::ZhCn => {
                let year = if y == this_year { String::new() } else { format!("{y}年") };
                format!("{year}{m}月{d}日<span>星期{} · UTC</span>", ZH_DAYS[weekday])
            }
            Self::En => {
                let year = if y == this_year { String::new() } else { format!(", {y}") };
                format!("{} {d}{year}<span>{} · UTC</span>", EN_MONTHS[(m - 1) as usize], EN_DAYS[weekday])
            }
        }
    }
}

impl View<'_> {
    fn home(&self) -> String {
        format!("{}/p/{}", self.base, self.collection.slug)
    }

    fn show(&self) -> ShowContent {
        self.collection.settings.show_content
    }

    /// Newest change: the latest entry, else the collection's own update. Never later than now: a feed that
    /// dates its entries in the future must not make the collection look updated ahead of time.
    fn updated(&self) -> i64 {
        let newest = self.entries.iter().map(entry_updated).max().unwrap_or(self.collection.updated_at);
        newest.min(crate::store::now())
    }

    fn site_url<'f>(&self, f: &'f PublicFeed) -> Option<&'f str> {
        if self.collection.settings.hide_source_urls { None } else { f.site_url.as_deref().filter(|u| is_web(u)) }
    }
}

/// Room for a document listing `v.entries`: its chrome and markup, plus each entry's text and the body it shows,
/// times `escaped` (in percent) for documents that escape bodies again. A page of full articles no longer regrows
/// (and copies) its buffer several times on the way.
fn capacity(v: &View<'_>, escaped: usize) -> usize {
    let show = v.show();
    let per_entry: usize = v
        .entries
        .iter()
        .map(|e| {
            let text = e.title.len() + e.source.title.len() + e.url.as_ref().map_or(0, String::len);
            let body = match show {
                ShowContent::Title => 0,
                ShowContent::Summary => e.summary_text.as_ref().map_or(0, String::len),
                ShowContent::Full => body_len(e) * escaped / 100,
            };
            // A translation shown next to the original, at most as long again.
            let tr = e.translation.as_ref().map_or(0, |t| {
                t.title.as_ref().map_or(0, String::len) + t.html.as_ref().or(t.summary.as_ref()).map_or(0, String::len)
            });
            ENTRY_MARKUP + text + body + tr
        })
        .sum();
    PAGE_MARKUP + per_entry
}

/// Length of the body a full view shows: the content, else the summary.
fn body_len(e: &PublicEntry) -> usize {
    e.content_html.as_ref().or(e.summary_text.as_ref()).map_or(0, String::len)
}

/// Markup around the entries of a page or feed, and around one entry, in bytes (a little over what they take).
const PAGE_MARKUP: usize = 6 * 1024;
const ENTRY_MARKUP: usize = 768;

/// A body as an output shows it.
#[derive(Clone, Copy)]
enum Shown<'a> {
    /// Sanitised HTML.
    Html(&'a str),
    /// Plain text (a summary).
    Text(&'a str),
}

impl<'a> Shown<'a> {
    fn as_str(self) -> &'a str {
        match self {
            Self::Html(s) | Self::Text(s) => s,
        }
    }

    /// As HTML: text is escaped into a paragraph.
    fn html(self) -> Cow<'a, str> {
        match self {
            Self::Html(h) => Cow::Borrowed(h),
            Self::Text(t) => Cow::Owned(format!("<p>{}</p>", escape(t))),
        }
    }
}

/// The original body `show` asks for: the content in full mode (else the summary), the summary in summary mode.
fn body(show: ShowContent, e: &PublicEntry) -> Option<Shown<'_>> {
    match show {
        ShowContent::Title => None,
        ShowContent::Summary => e.summary_text.as_deref().map(Shown::Text),
        ShowContent::Full => {
            e.content_html.as_deref().map(Shown::Html).or_else(|| e.summary_text.as_deref().map(Shown::Text))
        }
    }
}

/// The translated body in the place of [`body`], when the entry has one.
fn tr_body(show: ShowContent, e: &PublicEntry) -> Option<(Shown<'_>, &PublicTranslation)> {
    let t = e.translation.as_ref()?;
    let shown = match show {
        ShowContent::Title => None,
        ShowContent::Full if e.content_html.is_some() => t.html.as_deref().map(Shown::Html),
        _ => t.summary.as_deref().map(Shown::Text),
    }?;
    Some((shown, t))
}

/// The translated title, when the entry has one.
fn tr_title(e: &PublicEntry) -> Option<(&str, &PublicTranslation)> {
    let t = e.translation.as_ref()?;
    Some((t.title.as_deref()?, t))
}

/// A feed's text, with the language to mark it with where it is the translation's.
type Part<'a> = (Cow<'a, str>, Option<&'a str>);

/// An entry's title and body in a feed (the body as HTML or not), each with the language of the translation where
/// it is one. Bilingual: the title is "original / translation" (a feed title is one plain string), the body the
/// original, a rule and the translation in its language (as text: the two, a blank line apart).
fn feed_parts<'a>(mode: TrMode, show: ShowContent, e: &'a PublicEntry) -> (Part<'a>, Option<(bool, Part<'a>)>) {
    let title = match (mode, tr_title(e)) {
        (TrMode::Replace, Some((t, tr))) => (Cow::Borrowed(t), Some(tr.lang.as_str())),
        (TrMode::Bilingual, Some((t, _))) if !e.title.trim().is_empty() => {
            (Cow::Owned(format!("{} / {t}", e.title)), None)
        }
        (TrMode::Bilingual, Some((t, tr))) => (Cow::Borrowed(t), Some(tr.lang.as_str())),
        _ => (Cow::Borrowed(e.title.as_str()), None),
    };
    let original = body(show, e);
    let body = match (mode, tr_body(show, e), original) {
        (TrMode::Replace, Some((b, tr)), _) => {
            Some((matches!(b, Shown::Html(_)), (Cow::Borrowed(b.as_str()), Some(tr.lang.as_str()))))
        }
        (TrMode::Bilingual, Some((Shown::Text(t), _)), Some(Shown::Text(o))) => {
            Some((false, (Cow::Owned(format!("{o}\n\n{t}")), None)))
        }
        (TrMode::Bilingual, Some((b, tr)), Some(o)) => {
            let lang = escape(tr.lang.as_str());
            Some((
                true,
                (Cow::Owned(format!("<div>{}</div>\n<hr>\n<div lang=\"{lang}\">{}</div>", o.html(), b.html())), None),
            ))
        }
        (_, _, o) => o.map(|o| (matches!(o, Shown::Html(_)), (Cow::Borrowed(o.as_str()), None))),
    };
    (title, body)
}

fn entry_updated(e: &PublicEntry) -> i64 {
    e.updated_at.or(e.published_at).unwrap_or(e.sort_at)
}

fn is_web(url: &str) -> bool {
    let lower = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// Link of an entry, only if it is a plain web URL.
fn link(e: &PublicEntry) -> Option<&str> {
    e.url.as_deref().filter(|u| is_web(u))
}

/// Stable, opaque item id.
fn item_id(e: &PublicEntry) -> String {
    format!("tag:nanorss,2026:{}", e.identity)
}

// ---- slugs ----

/// Words that would read like site sections rather than collections.
const RESERVED: &[&str] = &[
    "admin", "api", "assets", "atom", "feed", "feeds", "json", "login", "new", "opml", "rss", "settings", "static",
    "style",
];

/// Default slug: 128 random bits, lowercase base32 without padding (26 chars).
pub fn random_slug() -> String {
    const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let bytes = crate::secret::random_bytes::<16>();
    let (mut out, mut acc, mut bits) = (String::with_capacity(26), 0u32, 0u32);
    for b in bytes {
        acc = (acc << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(ALPHABET[((acc >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        out.push(char::from(ALPHABET[((acc << (5 - bits)) & 31) as usize]));
    }
    out
}

/// `[a-z0-9-]{3,64}`, not starting or ending with `-`, not reserved.
pub fn slug_problem(slug: &str) -> Option<&'static str> {
    if !(3..=64).contains(&slug.len()) {
        return Some("the slug must be 3-64 characters long");
    }
    if !slug.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-')) {
        return Some("the slug may only contain a-z, 0-9 and -");
    }
    if slug.starts_with('-') || slug.ends_with('-') {
        return Some("the slug must not start or end with -");
    }
    if RESERVED.contains(&slug) {
        return Some("this slug is reserved");
    }
    None
}

// ---- cursors ----

/// `before` cursor of the page that follows `last`.
pub fn cursor(last: &PublicEntry) -> String {
    format!("{}.{}", last.sort_at, last.identity)
}

pub fn parse_cursor(s: &str) -> Option<(i64, &str)> {
    let (at, ident) = s.split_once('.')?;
    let ok = ident.len() == 32 && ident.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    ok.then_some(())?;
    Some((at.parse().ok()?, ident))
}

// ---- time ----

/// `(year, month, day)` of a day number since 1970-01-01 (Howard Hinnant's
/// civil-from-days algorithm).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Largest time with a four-digit year: 9999-12-31T23:59:59Z.
const MAX_RFC3339: i64 = 253_402_300_799;

/// `YYYY-MM-DDTHH:MM:SSZ`, clamped to 1970-01-01 .. 9999-12-31 so the year always has the four digits the format
/// requires (a feed may claim any date at all).
pub fn rfc3339(secs: i64) -> String {
    let secs = secs.clamp(0, MAX_RFC3339);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (y, m, d) = civil(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem / 60 % 60, rem % 60)
}

fn rfc822(secs: i64) -> String {
    httpdate::fmt_http_date(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs.clamp(0, MAX_RFC3339) as u64))
}

// ---- HTML ----

/// Lucide icons (ISC License, https://lucide.dev) and the NanoRSS mark,
/// inline: the page loads nothing but its stylesheet.
const ICON_RSS: &str = "<svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
<path d=\"M4 11a9 9 0 0 1 9 9\"/><path d=\"M4 4A16 16 0 0 1 20 20\"/><circle cx=\"5\" cy=\"19\" r=\"1\"/></svg>";
const ICON_DOWN: &str = "<svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
<path d=\"M12 5v14\"/><path d=\"m19 12-7 7-7-7\"/></svg>";
const ICON_BACK: &str = "<svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
<path d=\"m15 18-6-6 6-6\"/></svg>";
const ICON_LEFT: &str = "<svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
<path d=\"m12 19-7-7 7-7\"/><path d=\"M19 12H5\"/></svg>";
const ICON_RIGHT: &str = "<svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
<path d=\"M5 12h14\"/><path d=\"m12 5 7 7-7 7\"/></svg>";
const ICON_EXTERNAL: &str = "<svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
<path d=\"M15 3h6v6\"/><path d=\"M10 14 21 3\"/>\
<path d=\"M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6\"/></svg>";
const ICON_LOGO: &str = "<svg class=\"icon credit__mark\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
<path d=\"M6 6v13.5\"/><path d=\"M6 12a6 6 0 0 1 12 0v7.5\"/>\
<circle cx=\"12\" cy=\"17.25\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\"/></svg>";

/// Attributes of every link that leaves NanoRSS: a new tab, no referrer.
const OUT: &str = "target=\"_blank\" rel=\"noopener noreferrer nofollow\"";

/// Characters that alone in a small square read as a control rather than a
/// letter: a minus (一), an equals sign (二), a menu (三), a plus (十), a bar,
/// a dot or a slash (丨 丶 丿), a hook (乙 亅 乚 乛).
const SYMBOL_LIKE: &[char] = &['一', '二', '三', '十', '丨', '丶', '丿', '乙', '亅', '乚', '乛'];

/// First letter or digit of a feed title, a quiet stand-in for a favicon.
/// A character from [`SYMBOL_LIKE`] is skipped for the next one; a title with
/// nothing else gets the neutral `#`.
fn monogram(title: &str) -> String {
    title
        .chars()
        .find(|c| c.is_alphanumeric() && !SYMBOL_LIKE.contains(c))
        .map_or_else(|| "#".to_owned(), |c| c.to_uppercase().collect())
}

/// From this width on (see [`title_width`]) an article title takes the
/// smaller of its two sizes, so the text still starts on the first screen.
const LONG_TITLE: usize = 120;

/// Rough width of a title in Latin letters: wide (CJK) characters count twice.
fn title_width(title: &str) -> usize {
    title.chars().map(|c| if u32::from(c) >= 0x1100 { 2 } else { 1 }).sum()
}

/// Path segment of an entry's own page: `{sort_at}-{identity}`.
pub fn entry_key(e: &PublicEntry) -> String {
    format!("{}-{}", e.sort_at, e.identity)
}

pub fn parse_entry_key(s: &str) -> Option<(i64, &str)> {
    let (at, ident) = s.rsplit_once('-')?;
    let ok = ident.len() == 32 && ident.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    ok.then_some(())?;
    Some((at.parse().ok()?, ident))
}

impl View<'_> {
    /// Entries have a page of their own unless the collection shows titles only.
    fn entry_url(&self, e: &PublicEntry) -> Option<String> {
        (self.show() != ShowContent::Title).then(|| format!("{}/{}", self.home(), entry_key(e)))
    }

    /// `<!doctype html>` up to the opening `<div class="pub">`.
    fn open(&self, out: &mut String, title: &str) {
        let c = &self.collection.settings;
        let home = escape(self.home());
        let _ = write!(out, "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n", self.lang.tag());
        out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
        out.push_str("<meta name=\"color-scheme\" content=\"light dark\">\n");
        out.push_str("<meta name=\"referrer\" content=\"no-referrer\">\n");
        if c.noindex {
            out.push_str("<meta name=\"robots\" content=\"noindex, nofollow\">\n");
        }
        let _ = writeln!(out, "<title>{title}</title>");
        if let Some(d) = &c.description {
            let _ = writeln!(out, "<meta name=\"description\" content=\"{}\">", escape(d.as_str()));
        }
        let _ = writeln!(out, "<link rel=\"stylesheet\" href=\"{}/p/style.css\">", escape(self.base));
        if c.publish_feeds {
            let name = escape(c.title.as_str());
            for (ty, file) in [
                ("application/rss+xml", "feed.xml"),
                ("application/atom+xml", "feed.atom"),
                ("application/feed+json", "feed.json"),
            ] {
                let _ = writeln!(out, "<link rel=\"alternate\" type=\"{ty}\" title=\"{name}\" href=\"{home}/{file}\">");
            }
        }
        out.push_str("</head>\n<body>\n<div class=\"pub\">\n");
    }

    /// The feed formats, when there is anything to subscribe to.
    fn formats(&self, out: &mut String) {
        let c = &self.collection.settings;
        let home = escape(self.home());
        if !(c.publish_feeds || c.publish_opml) {
            return;
        }
        let [subscribe, .., label] = self.lang.text();
        // The label and the feed icon name the whole group; the formats follow, set apart by dots.
        let _ = write!(
            out,
            "<nav class=\"pub__formats\" aria-label=\"{subscribe}\">\
             <span class=\"pub__formats-label\">{ICON_RSS}{label}</span>"
        );
        let mut links = Vec::with_capacity(4);
        if c.publish_feeds {
            links.extend([("feed.xml", "RSS"), ("feed.atom", "Atom"), ("feed.json", "JSON Feed")]);
        }
        if c.publish_opml {
            links.push(("subscriptions.opml", "OPML"));
        }
        for (i, (file, name)) in links.into_iter().enumerate() {
            if i > 0 {
                out.push_str("<span class=\"pub__sep\" aria-hidden=\"true\">·</span>");
            }
            let _ = write!(out, "<a href=\"{home}/{file}\">{name}</a>");
        }
        out.push_str("</nav>\n");
    }

    /// The product credit, then the end of the document.
    fn close(out: &mut String) {
        let _ = write!(
            out,
            "<footer class=\"pub__foot\"><p class=\"credit\">Powered by<a class=\"credit__brand\" \
             href=\"https://github.com/DejavuMoe/NanoRSS\" target=\"_blank\" rel=\"noopener noreferrer\">\
             {ICON_LOGO}NanoRSS</a></p></footer>\n</div>\n</body>\n</html>\n"
        );
    }
}

/// The page: a header row, then entries grouped by UTC day (the heading says
/// so), each with its time in a column of its own. Only the chrome follows
/// `v.lang`.
pub fn html(v: &View<'_>) -> String {
    let c = &v.collection.settings;
    let title = escape(c.title.as_str());
    let home = escape(v.home());
    let [_, pagination, older, untitled, empty, _] = v.lang.text();
    let mut out = String::with_capacity(capacity(v, 100));
    v.open(&mut out, &title);
    out.push_str("<header class=\"pub__head\">\n<div class=\"pub__brand\">\n");
    let _ = writeln!(out, "<h1 dir=\"auto\"><a href=\"{home}\">{title}</a></h1>");
    if let Some(d) = &c.description {
        let _ = writeln!(out, "<p dir=\"auto\">{}</p>", escape(d.as_str()));
    }
    out.push_str("</div>\n");
    // With the feeds off (and no OPML) there is nothing to subscribe to: the header is the title alone.
    v.formats(&mut out);
    out.push_str("</header>\n<main class=\"pub__main\">\n");
    if v.entries.is_empty() {
        let _ = writeln!(out, "<p class=\"pub__empty\">{empty}</p>");
    }
    let this_year = civil(crate::store::now().div_euclid(86_400)).0;
    let mut day = None;
    for e in v.entries {
        let days = e.sort_at.clamp(0, MAX_RFC3339).div_euclid(86_400);
        if day != Some(days) {
            if day.is_some() {
                out.push_str("</ol>\n</section>\n");
            }
            day = Some(days);
            // 1970-01-01 was a Thursday; 0 is Sunday.
            let weekday = (days + 4).rem_euclid(7) as usize;
            let label = v.lang.day(civil(days), weekday, this_year);
            let _ = write!(
                out,
                "<section class=\"day\" aria-labelledby=\"d{days}\">\n\
                 <h2 class=\"day__label\" id=\"d{days}\">{label}</h2>\n<ol class=\"rows\">\n"
            );
        }
        row(&mut out, v, e, untitled);
    }
    if day.is_some() {
        out.push_str("</ol>\n</section>\n");
    }
    if let Some(next) = &v.next {
        let _ = writeln!(
            out,
            "<nav class=\"pub__more\" aria-label=\"{pagination}\"><a href=\"{home}?before={}\">{ICON_DOWN}{older}</a></nav>",
            escape(next.as_str())
        );
    }
    out.push_str("</main>\n");
    View::close(&mut out);
    out
}

/// The source of an entry: its mark, then its name, linked to the site
/// unless source URLs are hidden.
fn source(out: &mut String, v: &View<'_>, e: &PublicEntry, class: &str) {
    let _ = write!(out, "<span class=\"mark\" aria-hidden=\"true\">{}</span>", escape(monogram(&e.source.title)));
    let src = escape(e.source.title.as_str());
    match v.site_url(&e.source) {
        Some(u) => {
            let _ = write!(out, "<a class=\"{class}\" dir=\"auto\" href=\"{}\" {OUT}>{src}</a>", escape(u));
        }
        None => {
            let _ = write!(out, "<span class=\"{class}\" dir=\"auto\">{src}</span>");
        }
    }
}

/// ` lang="{tag}"` of a translated part, or nothing.
fn lang_attr(lang: Option<&str>) -> String {
    lang.map(|l| format!(" lang=\"{}\"", escape(l))).unwrap_or_default()
}

/// A list row's body: a summary, or (full mode) the content. `class` is added to the element's own class.
fn row_body(out: &mut String, shown: Shown<'_>, lang: Option<&str>, class: &str) {
    let lang = lang_attr(lang);
    // HTML here was sanitized with ammonia before storage (docs/design.md §5.4); text is escaped.
    let _ = match shown {
        Shown::Text(t) => writeln!(out, "<p class=\"row__sum{class}\" dir=\"auto\"{lang}>{}</p>", escape(t)),
        Shown::Html(h) => writeln!(out, "<div class=\"row__content{class}\" dir=\"auto\"{lang}>{h}</div>"),
    };
}

/// The note after a translated body that stops short of the end (in the page's language, not the translation's).
fn partial_note(out: &mut String, v: &View<'_>, tr: &PublicTranslation, class: &str) {
    if tr.partial {
        let _ = writeln!(out, "<p class=\"tr-note {class}\">{}</p>", v.lang.tr_text()[2]);
    }
}

/// One entry: time column, then source and author, title, and the summary or
/// content `show_content` asks for. The title opens the entry's own page, or
/// (titles only) the original in a new tab. With translations (docs/design.md §7.3): replaced, or the original and
/// then the translation; either way the source line says it is a machine translation.
fn row(out: &mut String, v: &View<'_>, e: &PublicEntry, untitled: &str) {
    let mode = v.collection.settings.translate_page;
    let (tt, tb) = (tr_title(e), tr_body(v.show(), e));
    let replace = mode == TrMode::Replace;
    let stamp = rfc3339(e.sort_at);
    let _ = write!(
        out,
        "<li class=\"row\">\n<time class=\"row__time\" datetime=\"{stamp}\">{}</time>\n<div class=\"row__body\">\n\
         <p class=\"row__src\">",
        &stamp[11..16],
    );
    source(out, v, e, "row__feed");
    if let Some(a) = &e.author {
        let _ = write!(out, "<span class=\"row__by\" dir=\"auto\">{}</span>", escape(a.as_str()));
    }
    if tt.is_some() || tb.is_some() {
        let _ = write!(out, "<span class=\"mt\">{}</span>", v.lang.tr_text()[0]);
    }
    out.push_str("</p>\n");
    let (title, lang) = match tt {
        Some((t, tr)) if replace => (t, Some(tr.lang.as_str())),
        _ => (e.title.as_str(), None),
    };
    let blank = title.trim().is_empty();
    let et = if blank { untitled.into() } else { escape(title) };
    if blank {
        out.push_str("<h3 class=\"row__title row__title--none\">");
    } else {
        let _ = write!(out, "<h3 class=\"row__title\" dir=\"auto\"{}>", lang_attr(lang));
    }
    match (v.entry_url(e), link(e)) {
        (Some(own), _) => {
            let _ = write!(out, "<a href=\"{}\">{et}</a>", escape(own));
        }
        (None, Some(u)) => {
            let _ = write!(out, "<a href=\"{}\" {OUT}>{et}</a>", escape(u));
        }
        (None, None) => out.push_str(&et),
    }
    out.push_str("</h3>\n");
    if mode == TrMode::Bilingual
        && let Some((t, tr)) = tt
    {
        let _ = writeln!(out, "<p class=\"row__tr\" dir=\"auto\"{}>{}</p>", lang_attr(Some(&tr.lang)), escape(t));
    }
    match (tb, body(v.show(), e)) {
        (Some((b, tr)), _) if replace => {
            row_body(out, b, Some(&tr.lang), "");
            partial_note(out, v, tr, "row__note");
        }
        (tb, original) => {
            if let Some(o) = original {
                row_body(out, o, None, "");
            }
            if let Some((b, tr)) = tb {
                row_body(out, b, Some(&tr.lang), " tr-block");
                partial_note(out, v, tr, "row__note");
            }
        }
    }
    out.push_str("</div>\n</li>\n");
}

/// One entry on a page of its own (`/p/{slug}/{sort_at}-{identity}`): source,
/// title, meta and content, then the newer and older neighbours, as in the
/// app's reader.
pub fn entry_html(v: &View<'_>, e: &PublicEntry, newer: Option<&PublicEntry>, older: Option<&PublicEntry>) -> String {
    let c = &v.collection.settings;
    let name = escape(c.title.as_str());
    let home = escape(v.home());
    let [_, _, _, untitled, ..] = v.lang.text();
    let [nav_label, prev_label, next_label, none_label] = v.lang.entry_text();
    let [mt, tr_label, _] = v.lang.tr_text();
    let mode = c.translate_page;
    let replace = mode == TrMode::Replace;
    let (tt, tb) = (tr_title(e), tr_body(v.show(), e));
    // Replaced: the translated title stands for the entry (its heading, the page title, the pager).
    let shown_title = |e: &PublicEntry| match tr_title(e) {
        Some((t, tr)) if replace => (t.to_owned(), Some(tr.lang.clone())),
        _ => (e.title.clone(), None),
    };
    let (title, lang) = shown_title(e);
    let blank = title.trim().is_empty();
    let et = if blank { untitled.into() } else { escape(title.as_str()) };
    let mut out = String::with_capacity(PAGE_MARKUP + 2 * ENTRY_MARKUP + 2 * e.title.len() + 2 * body_len(e));
    v.open(&mut out, &format!("{et} · {name}"));
    let _ = writeln!(
        out,
        "<header class=\"pub__head pub__head--entry\">\n\
         <a class=\"pub__back\" href=\"{home}\">{ICON_BACK}<span dir=\"auto\">{name}</span></a>"
    );
    v.formats(&mut out);
    out.push_str("</header>\n<main class=\"pub__main\">\n<article class=\"entry\">\n<header class=\"entry__head\">\n");
    out.push_str("<p class=\"entry__src\">");
    source(&mut out, v, e, "entry__feed");
    out.push_str("</p>\n");
    let lang = lang_attr(lang.as_deref());
    if blank {
        out.push_str("<h1 class=\"entry__title entry__title--none\">");
    } else if title_width(&title) >= LONG_TITLE {
        let _ = write!(out, "<h1 class=\"entry__title entry__title--long\" dir=\"auto\"{lang}>");
    } else {
        let _ = write!(out, "<h1 class=\"entry__title\" dir=\"auto\"{lang}>");
    }
    match link(e) {
        Some(u) => {
            let _ = write!(out, "<a href=\"{}\" {OUT}>{et}</a>", escape(u));
        }
        None => out.push_str(&et),
    }
    out.push_str("</h1>\n");
    if mode == TrMode::Bilingual
        && let Some((t, tr)) = tt
    {
        let _ = writeln!(out, "<p class=\"entry__tr\" dir=\"auto\"{}>{}</p>", lang_attr(Some(&tr.lang)), escape(t));
    }
    out.push_str("<p class=\"entry__meta\">");
    if let Some(a) = &e.author {
        let _ = write!(out, "<span dir=\"auto\">{}</span>", escape(a.as_str()));
    }
    let at = e.published_at.unwrap_or(e.sort_at).clamp(0, MAX_RFC3339);
    let _ = write!(out, "<time datetime=\"{}\">{}</time>", rfc3339(at), v.lang.stamp(at));
    // A translated body set after the original carries its own label; anything else translated is said here.
    if (replace && (tt.is_some() || tb.is_some())) || (mode == TrMode::Bilingual && tt.is_some() && tb.is_none()) {
        let _ = write!(out, "<span class=\"mt\">{mt}</span>");
    }
    if let Some(u) = link(e)
        && let Some(host) = url::Url::parse(u).ok().and_then(|p| p.host_str().map(str::to_owned))
    {
        let _ =
            write!(out, "<a class=\"entry__orig\" href=\"{}\" {OUT}>{}{ICON_EXTERNAL}</a>", escape(u), escape(&host));
    }
    out.push_str("</p>\n</header>\n");
    // Sanitized with ammonia before storage (docs/design.md §5.4); text is escaped.
    match (tb, body(v.show(), e)) {
        (Some((b, tr)), _) if replace => {
            let _ = writeln!(out, "<div class=\"prose\" dir=\"auto\"{}>{}</div>", lang_attr(Some(&tr.lang)), b.html());
            partial_note(&mut out, v, tr, "entry__note");
        }
        (tb, original) => {
            if let Some(o) = original {
                let _ = writeln!(out, "<div class=\"prose\" dir=\"auto\">{}</div>", o.html());
            }
            if let Some((b, tr)) = tb {
                let _ = writeln!(
                    out,
                    "<section class=\"prose tr-block\" dir=\"auto\"{} aria-labelledby=\"tr\">\
                     <span class=\"tr-label\" id=\"tr\">{tr_label}</span>{}</section>",
                    lang_attr(Some(&tr.lang)),
                    b.html()
                );
                partial_note(&mut out, v, tr, "entry__note");
            }
        }
    }
    let _ = writeln!(out, "<nav class=\"pager\" aria-label=\"{nav_label}\">");
    for (n, dir, label) in [(newer, "prev", prev_label), (older, "next", next_label)] {
        let label = if dir == "prev" { format!("{ICON_LEFT}{label}") } else { format!("{label}{ICON_RIGHT}") };
        match n {
            Some(n) => {
                let (nt, nl) = shown_title(n);
                let t = if nt.trim().is_empty() { untitled.into() } else { escape(nt.as_str()) };
                let _ = writeln!(
                    out,
                    "<a class=\"pager__link pager__link--{dir}\" href=\"{home}/{}\"><span class=\"pager__label\">{label}</span>\
                     <span class=\"pager__title\" dir=\"auto\"{}>{t}</span></a>",
                    entry_key(n),
                    lang_attr(nl.as_deref())
                );
            }
            None => {
                let _ = writeln!(
                    out,
                    "<span class=\"pager__link pager__link--{dir}\" aria-disabled=\"true\"><span class=\"pager__label\">{label}</span>\
                     <span class=\"pager__title\">{none_label}</span></span>"
                );
            }
        }
    }
    out.push_str("</nav>\n</article>\n</main>\n");
    View::close(&mut out);
    out
}

// ---- XML ----

/// Characters XML 1.0 cannot carry at all, escaped or not: C0 controls but tab, LF and CR, and U+FFFE / U+FFFF.
fn xml_illegal(c: char) -> bool {
    matches!(c, '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' | '\u{FFFE}' | '\u{FFFF}')
}

/// Escaped XML text without the characters XML cannot carry: one of them would make a strict reader reject the
/// whole document.
pub(crate) fn xml(s: &str) -> Cow<'_, str> {
    if s.contains(xml_illegal) {
        let clean: String = s.chars().filter(|&c| !xml_illegal(c)).collect();
        Cow::Owned(escape(clean.as_str()).into_owned())
    } else {
        escape(s)
    }
}

// ---- RSS 2.0 ----

pub fn rss(v: &View<'_>) -> String {
    let c = &v.collection.settings;
    let home = escape(v.home());
    let mut out = String::with_capacity(capacity(v, 125));
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<rss version=\"2.0\" xmlns:atom=\"http://www.w3.org/2005/Atom\">\n<channel>\n");
    let _ = writeln!(out, "<title>{}</title>", xml(c.title.as_str()));
    let _ = writeln!(out, "<link>{home}</link>");
    let _ = writeln!(out, "<atom:link href=\"{home}/feed.xml\" rel=\"self\" type=\"application/rss+xml\"/>");
    let _ = writeln!(out, "<description>{}</description>", xml(c.description.as_deref().unwrap_or(&c.title)));
    let _ = writeln!(out, "<lastBuildDate>{}</lastBuildDate>", rfc822(v.updated()));
    out.push_str("<generator>NanoRSS</generator>\n");
    let mode = c.translate_feeds;
    for e in v.entries {
        // RSS 2.0 has no per-item language: a translation is only in the text.
        let ((title, _), body) = feed_parts(mode, v.show(), e);
        out.push_str("<item>\n");
        let _ = writeln!(out, "<title>{}</title>", xml(&title));
        if let Some(u) = link(e) {
            let _ = writeln!(out, "<link>{}</link>", xml(u));
        }
        let _ = writeln!(out, "<guid isPermaLink=\"false\">{}</guid>", item_id(e));
        if let Some(at) = e.published_at {
            let _ = writeln!(out, "<pubDate>{}</pubDate>", rfc822(at));
        }
        if let Some((_, (text, _))) = &body {
            let _ = writeln!(out, "<description>{}</description>", xml(text));
        }
        if let Some(site) = v.site_url(&e.source) {
            let _ = writeln!(out, "<source url=\"{}\">{}</source>", xml(site), xml(e.source.title.as_str()));
        }
        out.push_str("</item>\n");
    }
    out.push_str("</channel>\n</rss>\n");
    out
}

// ---- Atom 1.0 ----

pub fn atom(v: &View<'_>) -> String {
    let c = &v.collection.settings;
    let home = escape(v.home());
    let title = xml(c.title.as_str());
    let mut out = String::with_capacity(capacity(v, 125));
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\">\n");
    let _ = writeln!(out, "<id>{home}</id>\n<title>{title}</title>");
    if let Some(d) = &c.description {
        let _ = writeln!(out, "<subtitle>{}</subtitle>", xml(d.as_str()));
    }
    let _ = writeln!(out, "<updated>{}</updated>", rfc3339(v.updated()));
    let _ = writeln!(out, "<link rel=\"alternate\" type=\"text/html\" href=\"{home}\"/>");
    let _ = writeln!(out, "<link rel=\"self\" type=\"application/atom+xml\" href=\"{home}/feed.atom\"/>");
    let _ = writeln!(out, "<author><name>{title}</name></author>");
    out.push_str("<generator>NanoRSS</generator>\n");
    let mode = c.translate_feeds;
    // `xml:lang` goes on the very elements that hold a translation (docs/design.md §7.3).
    let lang = |l: Option<&str>| l.map(|l| format!(" xml:lang=\"{}\"", xml(l))).unwrap_or_default();
    for e in v.entries {
        let ((title, title_lang), body) = feed_parts(mode, v.show(), e);
        out.push_str("<entry>\n");
        let _ = writeln!(out, "<id>{}</id>", item_id(e));
        let _ = writeln!(out, "<title type=\"text\"{}>{}</title>", lang(title_lang), xml(&title));
        if let Some(u) = link(e) {
            let _ = writeln!(out, "<link rel=\"alternate\" href=\"{}\"/>", xml(u));
        }
        let _ = writeln!(out, "<updated>{}</updated>", rfc3339(entry_updated(e)));
        if let Some(at) = e.published_at {
            let _ = writeln!(out, "<published>{}</published>", rfc3339(at));
        }
        if let Some(a) = &e.author {
            let _ = writeln!(out, "<author><name>{}</name></author>", xml(a.as_str()));
        }
        match &body {
            Some((true, (h, l))) => {
                let _ = writeln!(out, "<content type=\"html\"{}>{}</content>", lang(*l), xml(h));
            }
            Some((false, (t, l))) => {
                let _ = writeln!(out, "<summary type=\"text\"{}>{}</summary>", lang(*l), xml(t));
            }
            None => {}
        }
        out.push_str("<source>");
        let _ = write!(out, "<title>{}</title>", xml(e.source.title.as_str()));
        if let Some(site) = v.site_url(&e.source) {
            let _ = write!(out, "<link rel=\"alternate\" href=\"{}\"/>", xml(site));
        }
        out.push_str("</source>\n</entry>\n");
    }
    out.push_str("</feed>\n");
    out
}

// ---- JSON Feed 1.1 ----

// Written straight from the entries, borrowed: up to `max_items` bodies are not copied into a value tree first. Keys
// are declared in alphabetical order, the order the output has always had.

#[derive(serde::Serialize)]
struct JsonFeed<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<&'a str>,
    feed_url: String,
    home_page_url: &'a str,
    items: JsonItems<'a>,
    title: &'a str,
    version: &'static str,
}

struct JsonItems<'a>(&'a View<'a>);

impl serde::Serialize for JsonItems<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let v = self.0;
        let mode = v.collection.settings.translate_feeds;
        s.collect_seq(v.entries.iter().map(|e| {
            let ((title, title_lang), body) = feed_parts(mode, v.show(), e);
            // An item has one language: given only when everything it shows is the translation.
            let language = title_lang.filter(|_| body.as_ref().is_none_or(|(_, (_, l))| l.is_some()));
            // One of content_html / content_text is required.
            let (content_html, content_text) = match body {
                Some((true, (h, _))) => (Some(h), None),
                Some((false, (t, _))) => (None, Some(t)),
                None => (None, Some(title.clone())),
            };
            JsonItem {
                nanorss: JsonExtension {
                    source: JsonSource { home_page_url: v.site_url(&e.source), title: &e.source.title },
                },
                authors: e.author.as_deref().map(|name| [JsonAuthor { name }]),
                content_html,
                content_text,
                date_modified: e.updated_at.map(rfc3339),
                date_published: e.published_at.map(rfc3339),
                id: item_id(e),
                language,
                title,
                url: link(e),
            }
        }))
    }
}

#[derive(serde::Serialize)]
struct JsonItem<'a> {
    #[serde(rename = "_nanorss")]
    nanorss: JsonExtension<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    authors: Option<[JsonAuthor<'a>; 1]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_html: Option<Cow<'a, str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content_text: Option<Cow<'a, str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    date_modified: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    date_published: Option<String>,
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<&'a str>,
    title: Cow<'a, str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<&'a str>,
}

#[derive(serde::Serialize)]
struct JsonAuthor<'a> {
    name: &'a str,
}

#[derive(serde::Serialize)]
struct JsonExtension<'a> {
    source: JsonSource<'a>,
}

#[derive(serde::Serialize)]
struct JsonSource<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    home_page_url: Option<&'a str>,
    title: &'a str,
}

pub fn json(v: &View<'_>) -> String {
    let c = &v.collection.settings;
    let home = v.home();
    let feed = JsonFeed {
        description: c.description.as_deref(),
        feed_url: format!("{home}/feed.json"),
        home_page_url: &home,
        items: JsonItems(v),
        title: &c.title,
        version: "https://jsonfeed.org/version/1.1",
    };
    serde_json::to_string(&feed).expect("JSON Feed has only string keys")
}

// ---- OPML ----

/// Member feeds with their URLs (only served when `publish_opml` is on).
pub fn opml(v: &View<'_>, feeds: &[PublicFeed]) -> String {
    let c = &v.collection.settings;
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n<head>\n");
    let _ = writeln!(out, "<title>{}</title>", xml(c.title.as_str()));
    let _ = writeln!(out, "<dateCreated>{}</dateCreated>", rfc822(v.collection.created_at));
    out.push_str("</head>\n<body>\n");
    for f in feeds.iter().filter(|f| is_web(&f.url)) {
        let t = xml(f.title.as_str());
        let _ = write!(out, "<outline type=\"rss\" text=\"{t}\" title=\"{t}\" xmlUrl=\"{}\"", xml(f.url.as_str()));
        if let Some(site) = f.site_url.as_deref().filter(|u| is_web(u)) {
            let _ = write!(out, " htmlUrl=\"{}\"", xml(site));
        }
        out.push_str("/>\n");
    }
    out.push_str("</body>\n</opml>\n");
    out
}
