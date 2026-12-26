# Security Policy & Hardening

- **Local only:** the server (`127.0.0.1:11470`) and launcher (`127.0.0.1:8080`) listen on localhost and check the `Host` header. The server also rejects cross-site requests.
- **Fetch limits:** `/proxy` and `/subtitles` block private addresses, media probing accepts only this server, URL-based torrent adds accept only magnet links, and archive routes are removed.
- **mpv:** external scripts and `yt-dlp` are off. `mpv://` accepts this server's stream links or public addresses.
- **Cleanup:** the server cache and `playlist*.m3u` files are removed on exit.

## Known limits

- Programs inside the qube can use the local server without a password.
- Magnet links can name trackers on internal addresses.
- A public `mpv://` link could redirect to a local address.
- Cleanup may not remove everything, such as logs.
- Stremio's web app has usage-reporting code, which is not blocked.
- `quick-xml` 0.37.5, required by `librqbit` 8.1.1, has two known vulnerabilities (RUSTSEC-2026-0194 and 0195).
- Not independently audited.
