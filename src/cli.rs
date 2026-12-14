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
    // Read exactly as the server reads it, so the probe goes where the server listens.
    let mut addr = match crate::config::parse_listen(std::env::var("NANORSS_LISTEN").ok().as_deref()) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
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
    // The status line may arrive in pieces: read until its end (or the connection's).
    let mut buf = [0u8; 64];
    let mut n = 0;
    while n < buf.len() && !buf[..n].windows(2).any(|w| w == b"\r\n") {
        match stream.read(&mut buf[n..])? {
            0 => break,
            read => n += read,
        }
    }
    let head = std::str::from_utf8(&buf[..n]).unwrap_or_default();
    Ok(head.starts_with("HTTP/1.1 200 ") || head.starts_with("HTTP/1.0 200 "))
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

    /// A server that answers every connection with `parts`, written one at a time.
    fn server(parts: &'static [&'static [u8]]) -> SocketAddr {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut s = stream.unwrap();
                let mut req = [0u8; 256];
                let _ = s.read(&mut req);
                for part in parts {
                    s.write_all(part).unwrap();
                    s.flush().unwrap();
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        });
        addr
    }

    #[test]
    fn healthcheck_reads_the_whole_status_line() {
        assert!(probe(server(&[b"HTTP/1.1 200 OK\r\n\r\n"])).unwrap());
        // Split across reads.
        assert!(probe(server(&[b"HT", b"TP/1.1 2", b"00 OK\r\ncontent-length: 2\r\n\r\nok"])).unwrap());
        assert!(!probe(server(&[b"HTTP/1.1 503 Service Unavailable\r\n\r\n"])).unwrap());
        assert!(!probe(server(&[b"HTTP/1.1 2000\r\n"])).unwrap());
        // Closed before a full line.
        assert!(!probe(server(&[b"HTTP/1.1"])).unwrap());
    }
}
