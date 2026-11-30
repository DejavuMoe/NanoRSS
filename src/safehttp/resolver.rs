//! DNS resolution with the address policy applied at connection time.
//!
//! reqwest dials exactly the addresses returned here (direct route) or
//! hands the first one to the proxy (`socks5` route), so the checked
//! address is the used address and DNS rebinding cannot slip between
//! check and connect. If *any* returned address is refused, the whole
//! answer is refused: we never fall back to "the good ones", and never
//! return an empty list (reqwest's socks5 path would then send the bare
//! host name to the proxy).

use super::addr::{Denied, Policy};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

#[derive(Clone)]
pub(super) enum Lookup {
    System,
    #[cfg(test)]
    Static(Arc<std::collections::HashMap<String, Vec<IpAddr>>>),
}

impl Lookup {
    /// Static DNS: `("host", "ip[,ip...]")`.
    #[cfg(test)]
    pub(super) fn from_pairs(pairs: &[(&str, &str)]) -> Self {
        let map = pairs
            .iter()
            .map(|(host, ips)| (host.to_string(), ips.split(',').map(|ip| ip.parse::<IpAddr>().unwrap()).collect()))
            .collect();
        Self::Static(Arc::new(map))
    }

    async fn ips(&self, host: &str) -> std::io::Result<Vec<IpAddr>> {
        match self {
            Self::System => Ok(tokio::net::lookup_host((host, 0)).await?.map(|a| a.ip()).collect()),
            #[cfg(test)]
            Self::Static(map) => map
                .get(host)
                .cloned()
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, format!("no such host {host}"))),
        }
    }
}

#[derive(Clone)]
pub(super) struct GuardedResolver {
    policy: Arc<Policy>,
    lookup: Lookup,
    /// The configured proxy's own host name. reqwest resolves it through
    /// this same resolver; it is exempt so a proxy on localhost or a private
    /// sidecar keeps working. `SafeHttp::get` refuses target URLs on this
    /// host, so the exemption only ever covers the connection to the proxy.
    exempt_host: Option<Arc<str>>,
}

impl GuardedResolver {
    pub(super) fn new(policy: Arc<Policy>, lookup: Lookup, exempt_host: Option<&str>) -> Self {
        Self { policy, lookup, exempt_host: exempt_host.map(|h| normalize(h).into()) }
    }

    async fn resolve_checked(&self, host: String) -> Result<Vec<IpAddr>, Box<dyn std::error::Error + Send + Sync>> {
        let ips = match host.parse::<IpAddr>() {
            Ok(ip) => vec![ip],
            Err(_) => self.lookup.ips(&host).await?,
        };
        if self.exempt_host.as_deref() == Some(host.as_str()) {
            return Ok(ips);
        }
        if ips.is_empty() {
            return Err(Denied::NoAddress.into());
        }
        for ip in &ips {
            self.policy.check_ip(*ip)?;
        }
        Ok(ips)
    }
}

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let this = self.clone();
        let host = normalize(name.as_str());
        Box::pin(async move {
            let ips = this.resolve_checked(host).await?;
            let addrs: Addrs = Box::new(ips.into_iter().map(|ip| SocketAddr::new(ip, 0)));
            Ok(addrs)
        })
    }
}

pub(super) fn normalize(host: &str) -> String {
    host.trim_start_matches('[').trim_end_matches(']').trim_end_matches('.').to_ascii_lowercase()
}
