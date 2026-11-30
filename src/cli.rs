//! Minimal hand-written CLI (no clap, to keep the binary small).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::ExitCode;
use std::time::Duration;

pub const USAGE: &str = "\
Usage: nanorss [COMMAND]

Commands:
  serve         Start the server (default)
  healthcheck   Probe the local /healthz endpoint (for container health checks)
  version       Print the version
  help          Show this help

Configuration is read from NANORSS_* environment variables (see docs/design.md §3.3).";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Serve,
    Healthcheck,
    Version,
    Help,
}

pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let cmd = match args.next().as_deref() {
        None | Some("serve") => Command::Serve,
        Some("healthcheck") => Command::Healthcheck,
        Some("version" | "--version" | "-V") => Command::Version,
        Some("help" | "--help" | "-h") => Command::Help,
        Some(other) => return Err(format!("unknown command: {other}")),
    };
    if let Some(extra) = args.next() {
        return Err(format!("unexpected argument: {extra}"));
    }
    Ok(cmd)
}

/// Issue `GET /healthz` against the configured listen address.
/// Distroless has no shell or curl, so the binary probes itself.
pub fn healthcheck() -> ExitCode {
    let listen = std::env::var("NANORSS_LISTEN").unwrap_or_else(|_| crate::config::DEFAULT_LISTEN.into());
    let Ok(mut addr) = listen.parse::<SocketAddr>() else {
        eprintln!("invalid NANORSS_LISTEN: {listen}");
        return ExitCode::FAILURE;
    };
    if addr.ip().is_unspecified() {
        addr.set_ip(if addr.is_ipv4() {
            std::net::Ipv4Addr::LOCALHOST.into()
        } else {
            std::net::Ipv6Addr::LOCALHOST.into()
        });
    }
    match probe(addr) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("healthcheck: unexpected status");
            ExitCode::FAILURE
        }
        Err(err) => {
            eprintln!("healthcheck: {err}");
            ExitCode::FAILURE
        }
    }
}

fn probe(addr: SocketAddr) -> std::io::Result<bool> {
    let timeout = Duration::from_secs(3);
    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    stream.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut buf = [0u8; 64];
    let n = stream.read(&mut buf)?;
    let head = std::str::from_utf8(&buf[..n]).unwrap_or_default();
    Ok(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_commands() {
        assert_eq!(p(&[]), Ok(Command::Serve));
        assert_eq!(p(&["serve"]), Ok(Command::Serve));
        assert_eq!(p(&["healthcheck"]), Ok(Command::Healthcheck));
        assert_eq!(p(&["--version"]), Ok(Command::Version));
        assert!(p(&["bogus"]).is_err());
        assert!(p(&["serve", "extra"]).is_err());
    }
}
