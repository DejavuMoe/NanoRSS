mod cli;
mod config;
mod feed;
mod fetch;
mod safehttp;
mod store;
#[cfg(test)]
mod testutil;
mod web;

use std::process::ExitCode;

#[cfg(target_env = "musl")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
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

    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    runtime.block_on(async move {
        let store = store::Store::open(&config.data_dir)?;
        tracing::info!(version = VERSION, data_dir = %config.data_dir.display(), "store ready");

        let fetch_policy = config.fetch.policy();
        tracing::info!(
            allow_cidrs = ?fetch_policy.allow_cidrs.iter().map(ToString::to_string).collect::<Vec<_>>(),
            allow_ports = ?fetch_policy.allow_ports,
            "fetch policy"
        );
        let http = std::sync::Arc::new(safehttp::SafeHttp::new(fetch_policy, config.fetch.options())?);
        let fetcher = fetch::Fetcher::new(store.clone(), http, config.fetch.concurrency, config.fetch.per_host);
        fetcher.spawn();

        let state = web::AppState::new(config.clone(), store);
        let listener = tokio::net::TcpListener::bind(config.listen).await?;
        tracing::info!(listen = %config.listen, base_url = %config.base_url, "listening");

        axum::serve(listener, web::router(state)).with_graceful_shutdown(shutdown_signal()).await?;
        tracing::info!("shutdown complete");
        Ok(())
    })
}

fn init_tracing(config: &config::Config) {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_new(&config.log).unwrap_or_else(|_| EnvFilter::new("info"));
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
