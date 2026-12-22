# Security Policy & Hardening Design

- **Strict Loopback Binding:** Both `stream-server` (`127.0.0.1:11470`) and `stremio-qubes-launcher` (`127.0.0.1:8080`) bind exclusively to localhost.
- **SSRF Filtering:** `patches/ssrf_guard.rs` blocks loopback, RFC1918 private, and link-local IP targets.
- **Media Player Sandboxing:** `mpv` disables external Lua scripts (`load-scripts=no`) and restricts protocols via `protocol_whitelist=file,http,https,tcp,tls,crypto`.
- **Ephemeral Cache Cleanup:** Cached torrent chunks are wiped automatically on exit.
