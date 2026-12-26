use std::fs;

fn replace_once(content: &mut String, old: &str, new: &str, label: &str) {
    assert!(content.contains(old), "Anchor not found: {}", label);
    *content = content.replacen(old, new, 1);
}

fn main() {
    // 1. Harden server/src/routes/proxy.rs (SSRF URL guard + DNS-pinning/no-redirect client)
    let p_proxy = "server/src/routes/proxy.rs";
    let mut s_proxy = fs::read_to_string(p_proxy).expect("Failed to read proxy.rs");

    let target_url =
        "if is_path_format && let Some(q) = raw_query {\n        url.set_query(Some(&q));\n    }";
    let guard_url = format!(
        "{target_url}\n\n    if let Err(msg) = crate::ssrf_guards::validate_external_url(url.as_str()) {{\n        return (StatusCode::FORBIDDEN, msg).into_response();\n    }}"
    );
    replace_once(&mut s_proxy, target_url, &guard_url, "proxy.rs URL check");

    let old_client = "    let client = Client::builder()\n        .danger_accept_invalid_certs(true) // Parity with rejectUnauthorized: false\n        .build()\n        .unwrap();";
    let new_client = "    let client = match crate::ssrf_guards::build_safe_http_client() {\n        Ok(c) => c,\n        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, \"HTTP client init failed\").into_response(),\n    };";
    replace_once(&mut s_proxy, old_client, new_client, "proxy.rs Client::builder");

    fs::write(p_proxy, s_proxy).expect("Failed to write proxy.rs");

    // 2. Harden server/src/routes/subtitles.rs (block SSRF on ?from= subtitle proxy)
    let p_subs = "server/src/routes/subtitles.rs";
    let mut s_subs = fs::read_to_string(p_subs).expect("Failed to read subtitles.rs");

    let old_subs = "    // Fetch the subtitle from the external URL\n    let client = reqwest::Client::new();";
    let new_subs = "    if let Err(msg) = crate::ssrf_guards::validate_external_url(&from_url) {\n        return (StatusCode::FORBIDDEN, msg).into_response();\n    }\n    let client = match crate::ssrf_guards::build_safe_http_client() {\n        Ok(c) => c,\n        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, \"HTTP client init failed\").into_response(),\n    };";
    replace_once(&mut s_subs, old_subs, new_subs, "subtitles.rs SSRF guard");

    fs::write(p_subs, s_subs).expect("Failed to write subtitles.rs");

    // 3. Harden server/src/lib.rs (127.0.0.1 bind, no updater/SSDP/yt-dlp, strict CORS, strip unused routes)
    let p_lib = "server/src/lib.rs";
    let mut s_lib = fs::read_to_string(p_lib).expect("Failed to read lib.rs");

    replace_once(
        &mut s_lib,
        "SocketAddr::from(([0, 0, 0, 0], DEFAULT_HTTP_PORT))",
        "SocketAddr::from((Ipv4Addr::LOCALHOST, DEFAULT_HTTP_PORT))",
        "http_addr localhost",
    );
    replace_once(
        &mut s_lib,
        "Some(SocketAddr::from(([0, 0, 0, 0], DEFAULT_HTTPS_PORT)))",
        "None",
        "disable https_addr",
    );

    for flag in [
        "enable_update_exit",
        "enable_ssdp_discovery",
        "enable_background_update_checker",
        "enable_local_addon_scan",
    ] {
        let old_flag = format!("{flag}: true,");
        let new_flag = format!("{flag}: false,");
        replace_once(&mut s_lib, &old_flag, &new_flag, flag);
    }

    // Disable automatic yt-dlp binary download at startup
    let old_ytdlp = "if let Err(error) = ytdlp::resolve(&config_dir).await {";
    let new_ytdlp = "if false { let _ = &config_dir; if let Err(error) = Ok::<(), anyhow::Error>(()) {";
    replace_once(&mut s_lib, old_ytdlp, new_ytdlp, "ytdlp start");
    replace_once(
        &mut s_lib,
        "tracing::warn!(%error, \"could not prepare yt-dlp; YouTube trailers will be unavailable\");\n            }",
        "tracing::warn!(%error, \"yt-dlp disabled\");\n            } }",
        "ytdlp end",
    );

    // Remove unnecessary attack-surface routes
    for route_line in [
        ".nest(\"/update\", routes::update::router())",
        ".route(\"/get-https\", get(routes::system::get_https))",
        ".nest(\"/yt\", routes::youtube::router())",
        ".nest(\"/nzb\", routes::nzb::router())",
        ".nest(\"/local-addon\", local_addon::get_router())",
        ".nest(\"/ftp\", routes::ftp::router())",
        ".nest(\"/casting\", routes::casting::router())",
        ".nest(\"/rar\", routes::archive::router())",
        ".nest(\"/zip\", routes::archive::router())",
        ".nest(\"/7zip\", routes::archive::router())",
        ".nest(\"/tar\", routes::archive::router())",
        ".nest(\"/tgz\", routes::archive::router())",
    ] {
        replace_once(&mut s_lib, route_line, "", route_line);
    }

    // Restrict CORS strictly to http://127.0.0.1:8080 instead of CorsLayer::permissive()
    let old_cors = ".layer(CorsLayer::permissive())";
    let new_cors = ".layer(CorsLayer::new().allow_origin(\"http://127.0.0.1:8080\".parse::<axum::http::HeaderValue>().unwrap()).allow_methods(tower_http::cors::Any).allow_headers(tower_http::cors::Any)).layer(axum::middleware::from_fn(|req: axum::extract::Request, next: axum::middleware::Next| async move { let host_ok = matches!(req.headers().get(\"host\").and_then(|v| v.to_str().ok()), Some(\"127.0.0.1:11470\" | \"localhost:11470\")); let cross_site = req.headers().get(\"sec-fetch-site\").is_some_and(|v| v.as_bytes() == b\"cross-site\"); if host_ok && !cross_site { next.run(req).await } else { axum::response::IntoResponse::into_response(axum::http::StatusCode::FORBIDDEN) } }))";
    replace_once(&mut s_lib, old_cors, new_cors, "CorsLayer::permissive");

    // Stop proxied content from being run as a page on this server
    replace_once(
        &mut s_lib,
        "if host_ok && !cross_site { next.run(req).await }",
        "if host_ok && !cross_site { let mut res = next.run(req).await; res.headers_mut().insert(axum::http::header::X_CONTENT_TYPE_OPTIONS, axum::http::HeaderValue::from_static(\"nosniff\")); res.headers_mut().insert(axum::http::header::CONTENT_SECURITY_POLICY, axum::http::HeaderValue::from_static(\"sandbox\")); res }",
        "response security headers",
    );

    fs::write(p_lib, s_lib).expect("Failed to write lib.rs");

    // 4. Strip plaintext HTTP tracker from librqbit.rs (keep all 6 UDP trackers)
    let p_rqbit = "enginefs/src/backend/librqbit.rs";
    let mut s_rqbit = fs::read_to_string(p_rqbit).expect("Failed to read librqbit.rs");
    replace_once(
        &mut s_rqbit,
        "\"http://opentrackr.org\".to_string(),",
        "",
        "librqbit strip plaintext HTTP tracker",
    );
    replace_once(
        &mut s_rqbit,
        "downloaded: 0, // TODO: Implement per-file progress for librqbit if needed",
        "downloaded: stats.file_progress.get(files.len()).copied().unwrap_or(0),",
        "per-file downloaded",
    );
    replace_once(
        &mut s_rqbit,
        "progress: 0.0,",
        "progress: stats.file_progress.get(files.len()).map_or(0.0, |&b| b as f64 / f.len.max(1) as f64),",
        "per-file progress",
    );
    fs::write(p_rqbit, s_rqbit).expect("Failed to write librqbit.rs");
    
    // 5. Accept media URLs only for this server, so ffmpeg can't be pointed elsewhere
    let p_compat = "server/src/routes/compat.rs";
    let mut s_compat = fs::read_to_string(p_compat).expect("Failed to read compat.rs");
    replace_once(
        &mut s_compat,
        "let parsed = url::Url::parse(normalized.trim_end_matches('?'))",
        "if!(normalized.starts_with(\"http://127.0.0.1:11470/\") || normalized.starts_with(\"http://localhost:11470/\")) { return Err(\"Media URL must be this server\".to_string()); }\n let parsed = url::Url::parse(normalized.trim_end_matches('?'))",
        "media URL allowlist",
    );
    fs::write(p_compat,s_compat).expect("Failed to write compat.rs");

    // 6. Only magnet links may be added by URL
    let p_engine = "server/src/routes/engine.rs";
    let mut s_engine = fs::read_to_string(p_engine).expect("Failed to read engine.rs");
    replace_once(
        &mut s_engine,
        "let Some(from) = payload.from {",
        "let Some(from) = payload.from.filter(|f| f.starts_with(\"magnet:\")) {",
        "magnet only",
    );
    fs::write(p_engine, s_engine).expect("Failed to write engine.rs");

    // 7. Use patched zip and quick-xml releases ( delete once upstream updates them)
    let p_cargo = "server/Cargo.toml";
    let mut s_cargo = fs::read_to_string(p_cargo).expect("Failed to read server/Cargo.toml");
    replace_once(&mut s_cargo, "zip = \"8.6.0\"", "zip = \"9.0.5\"", "zip version");
    replace_once(
        &mut s_cargo,
        "quick-xml = { version = \"0.40.1\"",
        "quick-xml = { version = \"0.41\"",
        "quick-xml version",
    );

    fs::write(p_cargo, s_cargo).expect("Failed to write server/Cargo.toml");

    let p_ffmpeg = "server/src/ffmpeg_setup.rs";
    let mut s_ffmpeg = fs::read_to_string(p_ffmpeg).expect("Failed to read ffmpeg_setup.rs");
    replace_once(
        &mut s_ffmpeg,
        "let name = file.name().to_owned();",
        "let name = file.name()?.into_owned();",
        "zip 9 file name",
    );
    fs::write(p_ffmpeg, s_ffmpeg).expect("Failed to write ffmpeg_setup.rs");

    println!("Successfully hardened proxy.rs, subtitles.rs, lib.rs, and librqbit.rs for Qubes OS");
}

    
