//! Scale budget (docs/design.md §1.3): 500 feeds / 500k entries, timeline
//! paging p95 < 50 ms. Too slow for a debug build, so ignored by default; CI
//! runs it in its own job with the optimised `ci` profile (see `Cargo.toml`):
//! `cargo test --profile ci --locked -- --ignored --nocapture scale_`.

use super::reading::{self, Cursor, Scope, ScopeFilter, View};
use super::{Store, collections};
use crate::store::collections::ShowContent;
use rusqlite::{Connection, params};
use std::time::{Duration, Instant};

const FEEDS: i64 = 500;
const FOLDERS: i64 = 20;
const ENTRIES: i64 = 500_000;
const PAGE: i64 = 50;
const RUNS: usize = 200;
const BUDGET: Duration = Duration::from_millis(50);

/// Small deterministic PRNG (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: i64) -> i64 {
        (self.next() % n as u64) as i64
    }
}

fn seed(c: &Connection) -> anyhow::Result<()> {
    let now = 1_800_000_000;
    for f in 1..=FOLDERS {
        c.execute(
            "INSERT INTO folders (id, name, position, created_at) VALUES (?1, ?2, ?1, ?3)",
            params![f, format!("Folder {f}"), now],
        )?;
    }
    for f in 1..=FEEDS {
        // Every seventh feed unfiled; every folder gets feeds.
        let folder = (f % 7 != 0).then_some(f % FOLDERS + 1);
        c.execute(
            "INSERT INTO feeds (id, kind, url, title, folder_id, next_fetch_at, created_at, updated_at)
             VALUES (?1, 'feed', ?2, ?3, ?4, ?5, ?5, ?5)",
            params![f, format!("https://feed{f}.example/rss"), format!("Feed {f}"), folder, now],
        )?;
    }
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let summary = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(2);
    let content = format!("<p>{}</p>", "Sed ut perspiciatis unde omnis iste natus error sit voluptatem. ".repeat(6));
    let mut st = c.prepare(
        "INSERT INTO entries (feed_id, dedupe_key, url, title, summary_text, content_html, content_hash,
                              published_at, first_seen_at, sort_at, read_at, starred_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?8, ?9, ?10)",
    )?;
    for i in 0..ENTRIES {
        let feed = rng.below(FEEDS) + 1;
        // About two years of history, newest first by i.
        let at = now - i * 120 - rng.below(120);
        let read = (rng.below(10) < 7).then_some(at + 3600);
        let starred = (rng.below(1000) == 0).then_some(at + 3600);
        st.execute(params![
            feed,
            format!("guid:{i}"),
            format!("https://feed{feed}.example/post/{i}"),
            format!("Entry {i}"),
            summary,
            content,
            &(i as u64).to_le_bytes()[..],
            at,
            read,
            starred
        ])?;
    }
    c.execute(
        "INSERT INTO collections (id, slug, title, enabled, created_at, updated_at) VALUES (1, 'scale', 'S', 1, ?1, ?1)",
        [now],
    )?;
    for f in [1, 2] {
        c.execute("INSERT INTO collection_folders (collection_id, folder_id) VALUES (1, ?1)", [f])?;
    }
    for f in (5..=50).step_by(5) {
        c.execute("INSERT INTO collection_feeds (collection_id, feed_id) VALUES (1, ?1)", [f])?;
    }
    c.execute_batch("ANALYZE")?;
    Ok(())
}

/// Name, whether budgeted, and p50 / p95 / max of `f` over [`RUNS`] calls.
type Timing = (&'static str, bool, [Duration; 3]);

fn measure(
    name: &'static str,
    budgeted: bool,
    mut f: impl FnMut(usize) -> anyhow::Result<usize>,
) -> anyhow::Result<Timing> {
    let mut times = Vec::with_capacity(RUNS);
    for i in 0..RUNS {
        let t = Instant::now();
        let n = f(i)?;
        times.push(t.elapsed());
        assert!(n > 0, "{name} returned nothing (run {i})");
    }
    times.sort();
    Ok((name, budgeted, [times[RUNS / 2], times[RUNS * 95 / 100], times[RUNS - 1]]))
}

#[tokio::test]
#[ignore = "seeds 500k entries; run in release mode"]
async fn scale_timeline_paging() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let t = Instant::now();
    store.write(|tx| seed(tx)).await.unwrap();
    println!("seeded {ENTRIES} entries in {:.1?}", t.elapsed());

    let report = store
        .read(|c| {
            // Cursors at random depths of the timeline.
            let mut rng = Rng(42);
            let mut cursors = Vec::with_capacity(RUNS);
            for _ in 0..RUNS {
                let id = rng.below(ENTRIES - 1000) + 1;
                let sort_at: i64 = c.query_row("SELECT sort_at FROM entries WHERE id = ?1", [id], |r| r.get(0))?;
                cursors.push(Cursor { sort_at, id });
            }
            let first_or_deep = |i: usize| (!i.is_multiple_of(4)).then(|| cursors[i]);
            let list = |scope: Scope, after: Option<Cursor>| -> anyhow::Result<usize> {
                Ok(reading::list(c, &scope, after, PAGE, false)?.0.len())
            };
            let scope = |view, filter| Scope { view, filter };
            let folder = |i: usize| ScopeFilter::Folder(i as i64 % FOLDERS + 1);
            let feed = |i: usize| ScopeFilter::Feed(i as i64 % FEEDS + 1);
            let all = ScopeFilter::All;
            Ok(vec![
                measure("all", true, |i| list(scope(View::All, all), first_or_deep(i)))?,
                measure("unread", true, |i| list(scope(View::Unread, all), first_or_deep(i)))?,
                measure("starred", true, |_| list(scope(View::Starred, all), None))?,
                measure("feed", true, |i| list(scope(View::All, feed(i)), None))?,
                measure("feed unread", true, |i| list(scope(View::Unread, feed(i)), None))?,
                measure("folder", true, |i| list(scope(View::All, folder(i)), first_or_deep(i)))?,
                measure("folder unread", true, |i| list(scope(View::Unread, folder(i)), None))?,
                measure("public collection", true, |_| {
                    Ok(collections::entries(c, 1, ShowContent::Full, None, 50)?.len())
                })?,
                // Refreshed after marking entries read.
                measure("counters", true, |_| Ok(reading::counters(c)?.feeds.len()))?,
            ])
        })
        .await
        .unwrap();

    let mut over = Vec::new();
    println!("{:<18} {:>9} {:>9} {:>9}", "query", "p50", "p95", "max");
    for (name, budgeted, [p50, p95, max]) in &report {
        println!("{name:<18} {p50:>9.2?} {p95:>9.2?} {max:>9.2?}{}", if *budgeted { "" } else { "  (not budgeted)" });
        if *budgeted && *p95 > BUDGET {
            over.push(*name);
        }
    }
    assert!(over.is_empty(), "p95 over {BUDGET:?}: {over:?}");
}
