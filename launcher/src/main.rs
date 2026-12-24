use axum::{http::HeaderValue, Router};
use std::{
    env, fs, io,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};
use tower_http::{services::ServeDir, set_header::SetResponseHeaderLayer};

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        // Security: Never follow or copy symlinks from the bundle
        if ft.is_symlink() {
            continue;
        }
        let target = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else if ft.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn run_install() {
    use std::os::unix::fs::PermissionsExt;

    let exe_path = env::current_exe().expect("Failed to locate current executable");
    let bundle_dir = exe_path.parent().expect("Invalid executable path");
    let home = PathBuf::from(env::var("HOME").expect("HOME not set"));

    let install_dir = home.join("stremio-oss");
    let mpv_dir = home.join(".config/mpv");
    let apps_dir = home.join(".local/share/applications");

    fs::create_dir_all(&install_dir).expect("Failed to create ~/stremio-oss");
    fs::create_dir_all(&mpv_dir).expect("Failed to create ~/.config/mpv");
    fs::create_dir_all(&apps_dir).expect("Failed to create ~/.local/share/applications");

    fs::copy(&exe_path, install_dir.join("stremio-qubes-launcher"))
        .expect("Failed to copy stremio-qubes-launcher");
    fs::copy(
        bundle_dir.join("stream-server"),
        install_dir.join("stream-server"),
    )
    .expect("Failed to copy stream-server");

    for bin in ["stremio-qubes-launcher", "stream-server"] {
        let p = install_dir.join(bin);
        if let Ok(meta) = fs::metadata(&p) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&p, perms);
        }
    }

    let dest_web = install_dir.join("web-build");
    let _ = fs::remove_dir_all(&dest_web);
    copy_dir_recursive(&bundle_dir.join("web-build"), &dest_web)
        .expect("Failed to copy web-build");

    fs::copy(bundle_dir.join("mpv.conf"), mpv_dir.join("mpv.conf"))
        .expect("Failed to copy mpv.conf");
    fs::copy(
        bundle_dir.join("mpv-stream.desktop"),
        apps_dir.join("mpv-stream.desktop"),
    )
    .expect("Failed to copy mpv-stream.desktop");
    fs::copy(
        bundle_dir.join("stremio-oss.desktop"),
        apps_dir.join("stremio-oss.desktop"),
    )
    .expect("Failed to copy stremio-oss.desktop");

    let _ = Command::new("xdg-mime")
        .args(["default", "mpv-stream.desktop", "x-scheme-handler/mpv"])
        .status();
    let _ = Command::new("xdg-mime")
        .args(["default", "mpv.desktop", "audio/x-mpegurl"])
        .status();
    let _ = Command::new("xdg-mime")
        .args(["default", "mpv.desktop", "application/x-mpegurl"])
        .status();
    let _ = Command::new("update-desktop-database")
        .arg(&apps_dir)
        .status();

    println!(
        "Installed into {}! Run 'qvm-sync-appmenus <your-vm-name>' in dom0.",
        install_dir.display()
    );
}

fn purge_cache() {
    if let Some(home) = env::var_os("HOME") {
        let home_path = PathBuf::from(home);
        let cache_dir = home_path.join(".cache");
        for entry in ["stream-server", "stremio-server", "librqbit"] {
            let target = cache_dir.join(entry);
            if let Ok(meta) = fs::symlink_metadata(&target) {
                if !meta.file_type().is_symlink() {
                    let _ = fs::remove_dir_all(target);
                }
            }
        }

        // Scrub transient browser cache & history while preserving Local Storage (Stremio login/addons)
        let chromium_default = home_path.join("stremio-oss/browser-profile/Default");
        for dir in ["Cache", "Code Cache", "GPUCache"] {
            let target = chromium_default.join(dir);
            if let Ok(meta) = fs::symlink_metadata(&target) {
                if !meta.file_type().is_symlink() {
                    let _ = fs::remove_dir_all(target);
                }
            }
        }
        for file in ["History", "History-journal", "Visited Links"] {
            let target = chromium_default.join(file);
            if let Ok(meta) = fs::symlink_metadata(&target) {
                if meta.file_type().is_file() {
                    let _ = fs::remove_file(target);
                }
            }
        }

        if let Ok(entries) = fs::read_dir(home_path.join("Downloads")) {
            for entry in entries.flatten() {
                if let Ok(ft) = entry.file_type() {
                    if ft.is_file() {
                        let path = entry.path();
                        if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("playlist") && n.ends_with(".m3u")) {
                            let _ = fs::remove_file(path);
                        }
                    }
                }
            }
        }
    }
}

async fn wait_for_server(addr: SocketAddr, timeout: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + timeout;
    while tokio::time::Instant::now() < deadline {
        if tokio::net::TcpStream::connect(addr).await.is_ok() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    false
}

#[tokio::main]
async fn main() {
    if env::args().any(|arg| arg == "--install") {
        run_install();
        return;
    }

    // Scrub any leftover caches/playlists from a prior unclean shutdown (e.g. SIGKILL)
    purge_cache();

    let home = env::var("HOME").expect("HOME environment variable not set");
    let base_dir = PathBuf::from(&home).join("stremio-oss");
    let server_bin = base_dir.join("stream-server");
    let web_dir = base_dir.join("web-build");
    let profile_dir = base_dir.join("browser-profile");

    let server_child = Command::new(&server_bin)
        .arg("--no-tray")
        .env("HOST", "127.0.0.1")
        .env("PORT", "11470")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("Failed to start stream-server");
    let _guard = ChildGuard(server_child);

    let backend_addr = SocketAddr::from(([127, 0, 0, 1], 11470));
    if !wait_for_server(backend_addr, Duration::from_secs(10)).await {
        eprintln!("Warning: stream-server did not become ready on 127.0.0.1:11470 within 10s");
    }

    let app = Router::new()
        .fallback_service(ServeDir::new(&web_dir))
        .layer(axum::middleware::from_fn(
            |req: axum::extract::Request, next: axum::middleware::Next| async move {
                let host=req.headers().get("host").and_then(|v| v.to_str().ok());
                if matches!(host, Some("127.0.0.1:8080" | "localhost:8080")) {
                   next.run(req).await
                } else {
                    axum::response::IntoResponse::into_response(http::StatusCode::FORBIDDEN)
                }
              },
        ))  
        .layer(SetResponseHeaderLayer::overriding(
            http::header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            http::header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            http::header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            http::header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'self' https: data: blob:; connect-src 'self' http://127.0.0.1:11470 https:; img-src 'self' https: data: blob:; style-src 'self' 'unsafe-inline' https:; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; frame-ancestors 'none'; base-uri 'self';",
            ),
        ));

    let addr = SocketAddr::from(([127, 0, 0, 1], 8080));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Failed to bind 127.0.0.1:8080");

    tokio::spawn(async move {
        axum::serve(listener, app).await.ok();
    });

    let has_bin = |name: &str| {
        Command::new(name)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    };

    let browser_task = tokio::task::spawn_blocking(move || {
        if has_bin("chromium") {
            let _ = Command::new("chromium")
                .arg("--app=http://127.0.0.1:8080")
                .arg(format!("--user-data-dir={}", profile_dir.display()))
                .arg("--no-first-run")
                .arg("--no-default-browser-check")
                .arg("--disable-background-networking")
                .arg("--disable-extensions")
                .arg("--disable-sync")
                .arg("--disable-gpu")
                .status();
        } else if has_bin("chromium-browser") {
            let _ = Command::new("chromium-browser")
                .arg("--app=http://127.0.0.1:8080")
                .arg(format!("--user-data-dir={}", profile_dir.display()))
                .arg("--no-first-run")
                .arg("--no-default-browser-check")
                .arg("--disable-background-networking")
                .arg("--disable-extensions")
                .arg("--disable-sync")
                .arg("--disable-gpu")
                .status();
        } else {
            let ff_profile = profile_dir.join("firefox");
            let _ = fs::create_dir_all(&ff_profile);
            let _ = Command::new("firefox")
                .arg("--no-remote")
                .arg("--profile")
                .arg(&ff_profile)
                .arg("--new-window")
                .arg("http://127.0.0.1:8080")
                .status();
        }
    });

    // Ensure graceful shutdown & cache purge on browser close OR Ctrl+C / SIGTERM
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = signal(SignalKind::terminate()).expect("Failed to bind SIGTERM");
        tokio::select! {
            _ = browser_task => {},
            _ = tokio::signal::ctrl_c() => {},
            _ = sigterm.recv() => {},
        }
    }
    #[cfg(not(unix))]
    {
        tokio::select! {
            _ = browser_task => {},
            _ = tokio::signal::ctrl_c() => {},
        }
    }

    // Explicitly drop server guard before purging cache so files aren't locked/recreated
    drop(_guard);
    purge_cache();
}
