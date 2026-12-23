use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};

pub fn validate_external_url(raw_url: &str) -> Result<reqwest::Url, &'static str> {
    let parsed = reqwest::Url::parse(raw_url).map_err(|_| "Invalid URL")?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return Err("Blocked non-HTTP(S) scheme"),
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Blocked URL credentials");
    }

    let host = parsed.host_str().ok_or("Missing host")?;
    let port = parsed.port_or_known_default().unwrap_or(80);

    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|_| "DNS resolution failed")?;

    let mut resolved_any = false;
    for addr in addrs {
        resolved_any = true;
        if is_internal_ip(addr.ip()) {
            return Err("Blocked internal/loopback IP address");
        }
    }
    if !resolved_any {
        return Err("No DNS records resolved");
    }
    Ok(parsed)
}

fn is_internal_v4(v4: Ipv4Addr) -> bool {
    let octets = v4.octets();
    let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_unspecified()
        || is_cgnat
}

pub fn is_internal_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_internal_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_internal_v4(mapped);
            }
            v6.is_loopback()
                || v6.is_unicast_link_local()
                || v6.is_unique_local()
                || v6.is_multicast()
                || v6.is_unspecified()
        }
    }
}
