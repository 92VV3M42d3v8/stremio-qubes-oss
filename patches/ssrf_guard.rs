use std::net::{IpAddr, ToSocketAddrs};

pub fn validate_external_url(raw_url: &str) -> Result<reqwest::Url, &'static str> {
    let parsed = reqwest::Url::parse(raw_url).map_err(|_| "Invalid URL")?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return Err("Blocked non-HTTP(S) scheme"),
    }

    let host = parsed.host_str().ok_or("Missing host")?;
    let port = parsed.port_or_known_default().unwrap_or(80);

    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|_| "DNS resolution failed")?;

    for addr in addrs {
        if is_internal_ip(addr.ip()) {
            return Err("Blocked internal/loopback IP address");
        }
    }
    Ok(parsed)
}

pub fn is_internal_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_unspecified()
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unicast_link_local()
                || v6.is_unique_local()
                || v6.is_multicast()
                || v6.is_unspecified()
        }
    }
}
