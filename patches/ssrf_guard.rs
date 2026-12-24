use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect::Policy;
use reqwest::{Client, Url};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Validates URL syntax, scheme, and literal IP addresses prior to network activity.
pub fn validate_external_url(raw_url: &str) -> Result<Url, &'static str> {
    let parsed = Url::parse(raw_url).map_err(|_| "Invalid URL")?;

    match parsed.scheme() {
        "http" | "https" => {}
        _ => return Err("Blocked non-HTTP(S) scheme"),
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Blocked URL credentials");
    }

    let host = parsed.host_str().ok_or("Missing host")?;

    // Block localhost aliases explicitly
    let lower_host = host.trim_end_matches('.').to_ascii_lowercase();
    if lower_host == "localhost"
        || lower_host.ends_with(".localhost")
        || lower_host.ends_with(".local")
    {
        return Err("Blocked local hostname");
    }

    // If host is an IP literal, validate immediately
    if let Ok(ip) = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
    {
        if is_internal_ip(ip) {
            return Err("Blocked internal/Qubes IP literal");
        }
    }

    Ok(parsed)
}

/// Custom DNS resolver that validates every resolved IP before reqwest connects.
/// Eliminates DNS rebinding (TOCTOU) and blocks slow-DNS thread starvation.
#[derive(Debug, Default)]
pub struct QubesSafeResolver;

impl Resolve for QubesSafeResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let host = name.as_str();
            let lookup = tokio::net::lookup_host((host, 0))
                .await
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;

            let mut safe_addrs: Vec<SocketAddr> = Vec::new();
            for addr in lookup {
                if is_internal_ip(addr.ip()) {
                    return Err(Box::new(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "SSRF Guard: DNS resolved to blocked internal or Qubes subnet IP",
                    ))
                        as Box<dyn std::error::Error + Send + Sync>);
                }
                safe_addrs.push(addr);
            }

            if safe_addrs.is_empty() {
                return Err(Box::new(io::Error::new(
                    io::ErrorKind::NotFound,
                    "SSRF Guard: No DNS records resolved",
                ))
                    as Box<dyn std::error::Error + Send + Sync>);
            }

            let iter: Addrs = Box::new(safe_addrs.into_iter());
            Ok(iter)
        })
    }
}

/// Builds a hardened reqwest::Client safe for Qubes OS AppVMs.
/// Reuse this client across requests via shared state (e.g., Arc<Client>).
static SAFE_HTTP_CLIENT: OnceLock<Client> = OnceLock::new();

/// Returns a shared, hardened reqwest::Client safe for Qubes OS AppVMs.
pub fn build_safe_http_client() -> Result<&'static Client, reqwest::Error> {
    if let Some(client) = SAFE_HTTP_CLIENT.get() {
        return Ok(client);
    }
    let client = Client::builder()
        .dns_resolver(Arc::new(QubesSafeResolver))
        .redirect(Policy::none()) // Prevent HTTP 301/302 redirect bypasses
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .no_proxy() // Ignore environment HTTP_PROXY variables that could route internally
        .build()?;
    Ok(SAFE_HTTP_CLIENT.get_or_init(|| client))
}

fn is_internal_v4(v4: Ipv4Addr) -> bool {
    let octets = v4.octets();

    // CGNAT (100.64.0.0/10)
    let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
    // IETF Protocol Assignments (192.0.0.0/24)
    let is_ietf_protocol = octets[0] == 192 && octets[1] == 0 && octets[2] == 0;
    // Benchmarking (198.18.0.0/15)
    let is_benchmarking = octets[0] == 198 && (octets[1] & 0b1111_1110) == 18;
    // Reserved for future use / Class E (240.0.0.0/4)
    let is_reserved = (octets[0] & 0b1111_0000) == 240;

    v4.is_loopback()
        || v4.is_private() // Covers Qubes 10.137.0.0/16 & 10.138.0.0/16
        || v4.is_link_local() // Covers cloud/hypervisor metadata 169.254.0.0/16
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_unspecified()
        || v4.is_documentation()
        || is_cgnat
        || is_ietf_protocol
        || is_benchmarking
        || is_reserved
}

fn is_internal_v6(v6: Ipv6Addr) -> bool {
    // 1. IPv4-mapped IPv6 (::ffff:0:0/96)
    if let Some(mapped) = v6.to_ipv4_mapped() {
        return is_internal_v4(mapped);
    }

    let segments = v6.segments();

    // 2. Deprecated IPv4-compatible IPv6 (::/96)
    if segments[0..6] == [0, 0, 0, 0, 0, 0] {
        let embedded_v4 = Ipv4Addr::new(
            (segments[6] >> 8) as u8,
            (segments[6] & 0xff) as u8,
            (segments[7] >> 8) as u8,
            (segments[7] & 0xff) as u8,
        );
        return is_internal_v4(embedded_v4);
    }

    // 3. NAT64 Well-Known Prefix (64:ff9b::/96)
    if segments[0..6] == [0x0064, 0xff9b, 0, 0, 0, 0] {
        let embedded_v4 = Ipv4Addr::new(
            (segments[6] >> 8) as u8,
            (segments[6] & 0xff) as u8,
            (segments[7] >> 8) as u8,
            (segments[7] & 0xff) as u8,
        );
        return is_internal_v4(embedded_v4);
    }

    // 4. NAT64 Local-Use Prefix (64:ff9b:1::/48) — always internal
    let is_nat64_local = segments[0] == 0x0064 && segments[1] == 0xff9b && segments[2] == 0x0001;

    // 5. 6to4 (2002::/16) — embeds IPv4 in segments[1] and segments[2]
    if segments[0] == 0x2002 {
        let embedded_v4 = Ipv4Addr::new(
            (segments[1] >> 8) as u8,
            (segments[1] & 0xff) as u8,
            (segments[2] >> 8) as u8,
            (segments[2] & 0xff) as u8,
        );
        return is_internal_v4(embedded_v4);
    }

    // 6. Teredo (2001:0000::/32)
    let is_teredo = segments[0] == 0x2001 && segments[1] == 0x0000;

    // 7. Documentation (2001:db8::/32)
    let is_documentation = segments[0] == 0x2001 && segments[1] == 0x0db8;

    v6.is_loopback()
        || v6.is_unicast_link_local()
        || v6.is_unique_local()
        || v6.is_multicast()
        || v6.is_unspecified()
        || is_nat64_local
        || is_teredo
        || is_documentation
}

pub fn is_internal_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_internal_v4(v4),
        IpAddr::V6(v6) => is_internal_v6(v6),
    }
}
