# Hardens upstream stremio-native/stream-server for Qubes OS AppVMs

# 1. Harden server/src/routes/proxy.rs (SSRF URL guard + DNS-pinning/no-redirect client)
p_proxy = "server/src/routes/proxy.rs"
s_proxy = open(p_proxy).read()

target_url = "if is_path_format && let Some(q) = raw_query {\n        url.set_query(Some(&q));\n    }"
guard_url = target_url + "\n\n    if let Err(msg) = crate::ssrf_guards::validate_external_url(url.as_str()) {\n        return (StatusCode::FORBIDDEN, msg).into_response();\n    }"
assert target_url in s_proxy, "proxy.rs URL anchor not found"
s_proxy = s_proxy.replace(target_url, guard_url, 1)

old_client = """    let client = Client::builder()
        .danger_accept_invalid_certs(true) // Parity with rejectUnauthorized: false
        .build()
        .unwrap();"""
new_client = """    let client = match crate::ssrf_guards::build_safe_http_client() {
        Ok(c) => c,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "HTTP client init failed").into_response(),
    };"""
assert old_client in s_proxy, "proxy.rs Client::builder anchor not found"
s_proxy = s_proxy.replace(old_client, new_client, 1)
open(p_proxy, "w").write(s_proxy)

# 2. Harden server/src/lib.rs (127.0.0.1 bind, no updater/SSDP/yt-dlp, strict CORS, strip unused routes)
p_lib = "server/src/lib.rs"
s_lib = open(p_lib).read()

assert "SocketAddr::from(([0, 0, 0, 0], DEFAULT_HTTP_PORT))" in s_lib, "http_addr anchor not found"
s_lib = s_lib.replace(
    "SocketAddr::from(([0, 0, 0, 0], DEFAULT_HTTP_PORT))",
    "SocketAddr::from((Ipv4Addr::LOCALHOST, DEFAULT_HTTP_PORT))",
    1,
)
assert "Some(SocketAddr::from(([0, 0, 0, 0], DEFAULT_HTTPS_PORT)))" in s_lib, "https_addr anchor not found"
s_lib = s_lib.replace("Some(SocketAddr::from(([0, 0, 0, 0], DEFAULT_HTTPS_PORT)))", "None", 1)

for flag in [
    "enable_update_exit",
    "enable_ssdp_discovery",
    "enable_background_update_checker",
    "enable_local_addon_scan",
]:
    assert f"{flag}: true," in s_lib, f"{flag} anchor not found"
    s_lib = s_lib.replace(f"{flag}: true,", f"{flag}: false,")

# Disable automatic yt-dlp binary download at startup
old_ytdlp = "if let Err(error) = ytdlp::resolve(&config_dir).await {"
new_ytdlp = "if false { let _ = &config_dir; if let Err(error) = Ok::<(), anyhow::Error>(()) {"
assert old_ytdlp in s_lib, "ytdlp anchor not found"
s_lib = s_lib.replace(old_ytdlp, new_ytdlp, 1).replace(
    'tracing::warn!(%error, "could not prepare yt-dlp; YouTube trailers will be unavailable");\n            }',
    'tracing::warn!(%error, "yt-dlp disabled");\n            } }',
    1,
)

# Remove unnecessary attack-surface routes
for route_line in [
    '.nest("/update", routes::update::router())',
    '.route("/get-https", get(routes::system::get_https))',
    '.nest("/yt", routes::youtube::router())',
    '.nest("/nzb", routes::nzb::router())',
    '.nest("/local-addon", local_addon::get_router())',
    '.nest("/ftp", routes::ftp::router())',
    '.nest("/casting", routes::casting::router())',
]:
    assert route_line in s_lib, f"Route anchor not found: {route_line}"
    s_lib = s_lib.replace(route_line, "")

# Restrict CORS strictly to http://127.0.0.1:8080 instead of CorsLayer::permissive()
old_cors = ".layer(CorsLayer::permissive())"
new_cors = '.layer(CorsLayer::new().allow_origin("http://127.0.0.1:8080".parse::<axum::http::HeaderValue>().unwrap()).allow_methods(tower_http::cors::Any).allow_headers(tower_http::cors::Any))'
assert old_cors in s_lib, "CorsLayer anchor not found"
s_lib = s_lib.replace(old_cors, new_cors, 1)

open(p_lib, "w").write(s_lib)
print("Successfully hardened proxy.rs and lib.rs for Qubes OS")
