use axum::{http::HeaderValue, Router};
use std::{
    env, fs,
    net::SocketAddr,
    path::PathBuf,
    process::{Child, Command, Stdio},
};
use tower_http::{services::ServeDir, set_header::SetResponseHeaderLayer};

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn purge_cache() {
    if let Some(home) = env::var_os("HOME") {
        let cache_dir = PathBuf::from(home).join(".cache");
        for entry in ["stream-server", "stremio-server"] {
            let _ = fs::remove_dir_all(cache_dir.join(entry));
        }
    }
}

#[tokio::main]
async fn main() {
    let home = env::var("HOME").expect("HOME environment variable not set");
    let base_dir = PathBuf::from(&home).join("stremio-oss");
    let server_bin = base_dir.join("stream-server");
    let web_dir = base_dir.join("web-build");
    let profile_dir = base_dir.join("browser-profile");

    let server_child = Command::new(&server_bin)
        .env("HOST", "127.0.0.1")
        .env("PORT", "11470")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("Failed to start stream-server");
    let _guard = ChildGuard(server_child);

    let app = Router::new()
        .fallback_service(ServeDir::new(&web_dir))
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

    if has_bin("chromium") {
        let _ = Command::new("chromium")
            .arg("--app=http://127.0.0.1:8080")
            .arg(format!("--user-data-dir={}", profile_dir.display()))
            .arg("--no-first-run")
            .arg("--disable-background-networking")
            .status();
    } else if has_bin("chromium-browser") {
        let _ = Command::new("chromium-browser")
            .arg("--app=http://127.0.0.1:8080")
            .arg(format!("--user-data-dir={}", profile_dir.display()))
            .arg("--no-first-run")
            .arg("--disable-background-networking")
            .status();
    } else {
        let _ = Command::new("firefox")
            .arg("--new-window")
            .arg("http://127.0.0.1:8080")
            .status();
    }

    purge_cache();
}
