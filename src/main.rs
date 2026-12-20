#[cfg(test)]
mod arch_tests;
mod auth;
#[cfg(test)]
mod bench_tests;
mod cli;
mod config;
mod feed;
mod fetch;
mod github;
mod opml;
mod public;
mod safehttp;
mod secret;
mod store;
#[cfg(test)]
mod testutil;
mod translate;
mod web;
mod zh;

use std::process::ExitCode;
use std::sync::Arc;

#[cfg(target_env = "musl")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Return freed memory to the OS right away instead of keeping it committed.
/// Without this, one argon2id hash (7 or 64 MiB) or a burst of large feeds stays in
/// the resident set for the life of the process (docs/design.md §1.3).
/// `MIMALLOC_*` environment variables still win for experiments.
#[cfg(target_env = "musl")]
fn tune_allocator() {
    use std::ffi::{c_int, c_long};
    // `mi_option_e` in the bundled mimalloc v3 `mimalloc.h`; libmimalloc-sys
    // only exports these ids behind its `extended` feature.
    const ARENA_EAGER_COMMIT: c_int = 4;
    const PURGE_DELAY: c_int = 15;
    unsafe extern "C" {
        fn mi_option_set(option: c_int, value: c_long);
    }
    for (option, env) in [(ARENA_EAGER_COMMIT, "MIMALLOC_ARENA_EAGER_COMMIT"), (PURGE_DELAY, "MIMALLOC_PURGE_DELAY")] {
        if std::env::var_os(env).is_none() {
            // SAFETY: a plain option setter of the statically linked mimalloc,
            // called before any other thread exists.
            unsafe { mi_option_set(option, 0) };
        }
    }
    sqlite_on_mimalloc();
}

/// SQLite allocates through mimalloc too. Left on musl's malloc, its page caches, records and statements (blocks of
/// about one 4 KiB page, freed and allocated again with every read transaction) fragment musl's heap, which only
/// returns a group of blocks to the OS once every block in it is free: after a refresh of every feed, two or three MiB
/// of freed pages could stay resident for good. In mimalloc they share the arena that is purged right away and
/// collected when a thread goes idle (`collect_thread_heap`).
#[cfg(target_env = "musl")]
fn sqlite_on_mimalloc() {
    use rusqlite::ffi;
    use std::ffi::{c_int, c_void};
    unsafe extern "C" {
        fn mi_malloc(size: usize) -> *mut c_void;
        fn mi_realloc(p: *mut c_void, size: usize) -> *mut c_void;
        fn mi_free(p: *mut c_void);
        fn mi_usable_size(p: *const c_void) -> usize;
        fn mi_good_size(size: usize) -> usize;
    }
    // SQLite asks for sizes above zero and below i32::MAX.
    unsafe extern "C" fn x_malloc(n: c_int) -> *mut c_void {
        // SAFETY: mimalloc's malloc; SQLite frees the block with `x_free`.
        unsafe { mi_malloc(usize::try_from(n).unwrap_or(0)) }
    }
    unsafe extern "C" fn x_free(p: *mut c_void) {
        // SAFETY: `p` came from `x_malloc` or `x_realloc`.
        unsafe { mi_free(p) }
    }
    unsafe extern "C" fn x_realloc(p: *mut c_void, n: c_int) -> *mut c_void {
        // SAFETY: `p` came from `x_malloc` or `x_realloc`.
        unsafe { mi_realloc(p, usize::try_from(n).unwrap_or(0)) }
    }
    unsafe extern "C" fn x_size(p: *mut c_void) -> c_int {
        // SAFETY: `p` came from `x_malloc` or `x_realloc`.
        c_int::try_from(unsafe { mi_usable_size(p) }).unwrap_or(c_int::MAX)
    }
    unsafe extern "C" fn x_roundup(n: c_int) -> c_int {
        // SAFETY: a pure size computation.
        c_int::try_from(unsafe { mi_good_size(usize::try_from(n).unwrap_or(0)) }).unwrap_or(n)
    }
    unsafe extern "C" fn x_init(_: *mut c_void) -> c_int {
        ffi::SQLITE_OK
    }
    unsafe extern "C" fn x_shutdown(_: *mut c_void) {}
    let methods = ffi::sqlite3_mem_methods {
        xMalloc: Some(x_malloc),
        xFree: Some(x_free),
        xRealloc: Some(x_realloc),
        xSize: Some(x_size),
        xRoundup: Some(x_roundup),
        xInit: Some(x_init),
        xShutdown: Some(x_shutdown),
        pAppData: std::ptr::null_mut(),
    };
    // SAFETY: called once, before any connection is opened (SQLite is not initialised yet), with the argument
    // SQLITE_CONFIG_MALLOC expects; SQLite copies the methods.
    let rc = unsafe { ffi::sqlite3_config(ffi::SQLITE_CONFIG_MALLOC, &raw const methods) };
    debug_assert_eq!(rc, ffi::SQLITE_OK, "sqlite3_config(SQLITE_CONFIG_MALLOC) must come before SQLite starts");
}

#[cfg(not(target_env = "musl"))]
fn tune_allocator() {}

/// Hand the calling thread's freed heap pages back to the allocator, and so to the OS.
/// mimalloc only notices blocks that another thread freed when the owning thread
/// allocates again. A fetch reads the body on a runtime worker, parses it on a blocking
/// thread and stores it on the database writer, so a thread that goes idle after a
/// burst would keep its high-water mark resident for good. Call it where a
/// long-lived thread is about to wait.
#[cfg(target_env = "musl")]
pub fn collect_thread_heap() {
    unsafe extern "C" {
        fn mi_collect(force: bool);
    }
    // SAFETY: a plain call into the statically linked mimalloc; it only touches the
    // calling thread's heap and takes no pointers. Forced, because a normal collect
    // skips full pages and keeps emptied ones for a few more rounds.
    unsafe { mi_collect(true) };
}

#[cfg(not(target_env = "musl"))]
pub fn collect_thread_heap() {}

/// Threads that run blocking jobs (queries, parsing, full-text extraction, password hashing) besides the one
/// runtime thread. Every thread keeps a heap of its own, so threads, not CPU time, set the memory used; one user
/// never needs the cores (docs/design.md §1.3).
const BLOCKING_THREADS: usize = 2;

/// `tokio::task::spawn_blocking`, handing the thread's freed heap back after the job (see `collect_thread_heap`).
/// A blocking-pool thread otherwise keeps the largest job it ran resident until it exits, idle for 10 s.
pub async fn blocking<F, R>(f: F) -> Result<R, tokio::task::JoinError>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let out = f();
        collect_thread_heap();
        out
    })
    .await
}

/// One job at a time among those that need a lot of memory for a moment.
static HEAVY: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

/// [`blocking`] for a job that needs a lot of memory for a moment (parsing a feed, extracting full text, hashing a
/// password): one at a time, so their peaks never add up.
pub async fn heavy<F, R>(f: F) -> anyhow::Result<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    let _one = HEAVY.acquire().await?;
    Ok(blocking(f).await?)
}

/// Package version, plus `+<commit>` for untagged CI builds (see build.rs).
pub const VERSION: &str = env!("NANORSS_VERSION");

/// Lower-case hex of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 0x0f)]));
    }
    out
}

fn main() -> ExitCode {
    tune_allocator();
    let command = match cli::parse(std::env::args().skip(1)) {
        Ok(cmd) => cmd,
        Err(msg) => {
            eprintln!("{msg}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };

    match command {
        cli::Command::Help => {
            println!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        cli::Command::Version => {
            println!("nanorss {VERSION}");
            ExitCode::SUCCESS
        }
        cli::Command::Healthcheck => cli::healthcheck(),
        cli::Command::Serve => match serve() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("fatal: {err:#}");
                ExitCode::FAILURE
            }
        },
    }
}

fn serve() -> anyhow::Result<()> {
    let config = config::Config::from_env()?;
    init_tracing(&config);

    let runtime = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(BLOCKING_THREADS)
        .enable_all()
        .on_thread_park(collect_thread_heap)
        .build()?;
    let store = runtime.block_on(async move {
        let store = store::Store::open(&config.data_dir)?;
        tracing::info!(version = VERSION, data_dir = %config.data_dir.display(), "store ready");

        let (kek, kek_source) = secret::Kek::load(&config.kek_file, config.kek_file_explicit, &config.data_dir)?;
        let keyring = Arc::new(store.write(move |tx| secret::Keyring::init(tx, &kek, store::now())).await?);

        let needs_setup = store.read(|c| Ok(auth::session::user(c)?.is_none())).await?;
        let setup_token = needs_setup.then(|| {
            let token = secret::random_token::<16>();
            tracing::warn!(setup_token = %token, "no user yet: open the web UI and finish setup with this one-time token");
            token
        });

        let fetch_policy = config.fetch.policy();
        tracing::info!(
            allow_cidrs = ?fetch_policy.allow_cidrs.iter().map(ToString::to_string).collect::<Vec<_>>(),
            allow_ports = ?fetch_policy.allow_ports,
            "fetch policy"
        );
        let http = Arc::new(safehttp::SafeHttp::new(fetch_policy, config.fetch.options())?);
        // Bound first: an address already in use fails the start before any feed is fetched or written.
        let listener = tokio::net::TcpListener::bind(config.listen).await?;
        let fetcher =
            fetch::Fetcher::new(store.clone(), http, keyring, config.fetch.concurrency, config.fetch.per_host);
        fetcher.spawn();
        let github = github::GitHub::new(store.clone(), fetcher.clone(), github::Endpoints::default());
        github.spawn();
        // Translation has a client of its own: its allowlist, a longer deadline, and answers that are no feed.
        let translate_policy = config.translate_policy();
        if !translate_policy.allow_cidrs.is_empty() {
            let ranges = translate_policy.allow_cidrs.iter().map(ToString::to_string).collect::<Vec<_>>();
            tracing::info!(allow_cidrs = ?ranges, "translation policy");
        }
        let translate_http = Arc::new(safehttp::SafeHttp::new(translate_policy, translate::options())?);
        let translator =
            translate::Translator::new(store.clone(), translate_http, fetcher.clone(), translate::Endpoints::default());

        let hasher = auth::Hasher::with_strength(config.password_hash);
        let services = web::Services { fetcher, github, translator };
        let state = web::AppState::new(config.clone(), store.clone(), services, hasher, kek_source, setup_token);
        tracing::info!(listen = %config.listen, base_url = %config.base_url, "listening");

        let app = web::router(state).into_make_service_with_connect_info::<std::net::SocketAddr>();
        axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()).await?;
        anyhow::Ok(store)
    })?;
    // The fetcher and GitHub tasks hold the store too: stopping the runtime drops them (and waits for running
    // blocking jobs), then the last handle closes the database writer's queue and joins it, so every write already
    // queued is committed before the process exits.
    drop(runtime);
    drop(store);
    tracing::info!("shutdown complete");
    Ok(())
}

/// html5ever logs `foster parenting not implemented` at WARN for every misnested table it parses (feed bodies and
/// fulltext pages are full of them), though it does foster-parent right after saying so. Its other warnings are just
/// as stale, so it is held to errors unless the configured filter names it.
const QUIET_TARGETS: &str = "html5ever=error";

/// The filter spec actually installed: the configured one (or `info` when it does not parse) plus [`QUIET_TARGETS`].
fn log_filter_spec(configured: &str) -> String {
    let configured = configured.trim();
    let base = if tracing_subscriber::EnvFilter::try_new(configured).is_ok() { configured } else { "info" };
    if base.contains("html5ever") {
        base.to_owned()
    } else if base.is_empty() {
        QUIET_TARGETS.to_owned()
    } else {
        format!("{base},{QUIET_TARGETS}")
    }
}

fn init_tracing(config: &config::Config) {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::new(log_filter_spec(&config.log));
    let ansi = std::io::IsTerminal::is_terminal(&std::io::stdout());
    let builder = tracing_subscriber::fmt().with_env_filter(filter).with_ansi(ansi);
    match config.log_format {
        config::LogFormat::Json => builder.json().init(),
        config::LogFormat::Text => builder.init(),
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn heavy_jobs_never_overlap() {
        let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let mut jobs = tokio::task::JoinSet::new();
        for _ in 0..4 {
            let (running, most) = (running.clone(), most.clone());
            jobs.spawn(super::heavy(move || {
                most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(20));
                running.fetch_sub(1, Ordering::SeqCst);
            }));
        }
        while let Some(done) = jobs.join_next().await {
            done.unwrap().unwrap();
        }
        assert_eq!(most.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn html5ever_is_held_to_errors_unless_configured() {
        use super::log_filter_spec as spec;
        assert_eq!(spec("info"), "info,html5ever=error");
        assert_eq!(spec(" debug,nanorss=trace "), "debug,nanorss=trace,html5ever=error");
        assert_eq!(spec(""), "html5ever=error");
        // A filter that does not parse falls back to `info`, still quiet.
        assert_eq!(spec("nanorss=[bogus"), "info,html5ever=error");
        // An explicit directive for html5ever wins.
        assert_eq!(spec("info,html5ever=warn"), "info,html5ever=warn");
    }

    #[test]
    fn html5ever_foster_parenting_warning_is_filtered() {
        use tracing_subscriber::layer::SubscriberExt;
        #[derive(Clone, Default)]
        struct Sink(Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for Sink {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let sink = Sink::default();
        let writer = sink.clone();
        let subscriber = tracing_subscriber::registry()
            .with(tracing_subscriber::EnvFilter::new(super::log_filter_spec("info")))
            .with(tracing_subscriber::fmt::layer().with_ansi(false).with_writer(move || writer.clone()));
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(target: "html5ever::tree_builder", "foster parenting not implemented");
            tracing::warn!(target: "nanorss::fetch", "kept");
        });
        let out = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        assert!(!out.contains("foster parenting"), "{out}");
        assert!(out.contains("kept"), "{out}");
    }

    proptest::proptest! {
        /// The table gives what one `format!` per byte gave.
        #[test]
        fn hex_matches_format(bytes in proptest::collection::vec(proptest::num::u8::ANY, 0..64)) {
            let expected: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            proptest::prop_assert_eq!(super::hex(&bytes), expected);
        }
    }
}
