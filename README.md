# Stremio Qubes OSS

A 100% open-source, Rust-backed Stremio stack engineered for **Qubes OS**.

## Architecture
- **Rust Launcher & Static Server (`launcher/`):** Pure-Rust (`axum`) process supervisor and web server bound strictly to `127.0.0.1:8080` with hardened HTTP security headers and automatic cache purging.
- **Rust Streaming Engine (`upstream/stream-server`):** Open-source replacement for Stremio's closed-source Node.js server, bound to `127.0.0.1:11470`.
- **Open-Source Frontend (`upstream/stremio-web`):** Official Stremio web client served locally without heavy Electron/WebKit wrappers.
- **X11 Software Playback (`qubes/mpv.conf`):** Uses system `mpv` (`profile=sw-fast`, `vo=x11`) so all torrent codecs (MKV, 10-bit HEVC, VP9, AV1) play smoothly on Qubes OS without browser transcoding overhead.

## Quick Install (Prebuilt Binary)

### I. TemplateVM Prerequisites
1. Install runtime packages in your Debian or Fedora TemplateVM, then shut it down:
- **Debian:** `sudo apt update && sudo apt install -y mpv ffmpeg chromium xdg-utils shared-mime-info desktop-file-utils pipewire-qubes, qubes-core-agent-networking`
- **Fedora with RPM Fusion:** `sudo dnf install -y mpv ffmpeg chromiumxdg-utils, shared-mime-info, desktop-file-utils, pipewire-qubes, qubes-core-agent-networking`


### II. AppVM Setup
1. Create a dedicated AppVM (`4 vCPUs`, `4096 MB RAM`, `25 GB` private storage, attached to `sys-vpn`).
2. Download `stremio-qubes-oss-linux-x86_64.tar.gz` from **Releases**.
3. Extract and install:
   ```bash
   tar -xzf stremio-qubes-oss-linux-x86_64.tar.gz
   cd stremio-qubes-oss
   ./stremio-qubes-launcher --install

4. First-time Chromium .m3u auto-open step: Clicking "Always open files of this type" on playlist.m3u once so mpv auto-launches on every stream.
5. Network / Firewall note: Outbound TCP peer ports (1024:65535) may be needed.
