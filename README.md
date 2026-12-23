# Stremio Qubes OSS

A 100% open-source, pure-Rust Stremio stack engineered for Qubes OS AppVms and DisposableVms.

## Architecture & Security Design

• Pure-Rust Streaming Backend (stream-server + librqbit:) Built directly from upstream stremio-native/stream-server with C++ libtorrent and system tray dependencies stripped (--no-default-features --features librqbit).
• SSRF Hardening (patches/ssrf_guards.rs:) Validates outbound /proxy/* URLs and requests blocks targeting loopback (127.0.0.1), link-local, or Qubes internal RFC1918 (10.137.0.0/16) subnets.
• Hardened Local Web Server & Launcher (launcher/:) Serves stremio-web over 127.0.0.1:8080 with X-Frame-Options: DENY, X-Content-Type-Options: nosniff, and Referrer-Policy: no-referrer, isolates Chromium in --app mode, and wipes torrent caches and .m3u playlists on exit.
• Smooth X11 Software Playback (qubes/mpv.conf:) Configured for vo=x11, hwdec=no, profile=sw-fast, 150MiB RAM demuxer cache, and network-timeout=30 so high-bitrate torrents play smoothly without GPU acceleration.

## 1. TemplateVM Prerequisites

Install the required runtime packages in your TemplateVM, then shut down the TemplateVM before starting your AppVM.
• Debian (debian-13:)
```Bash 
 sudo apt update && sudo apt install -y \
  mpv ffmpeg chromium xdg-utils shared-mime-info desktop-file-utils \
  pipewire-qubes qubes-core-agent-networking 
  ```

• Fedora (fedora-44 / fedora-44-minimal with RPM Fusion enabled:)
```bash
 sudo dnf install -y \
  mpv chromium xdg-utils shared-mime-info desktop-file-utils \
  pipewire-qubes qubes-core-agent-networking mesa-dri-drivers \
  dejavu-sans-fonts ffmpeg --allowerasing
```

## 2. Quick Install (Prebuilt Release)

1. Create a dedicated AppVM (4 vCPUs, 4096 MB RAM, 25 GB private storage, attached to sys-vpn or your NetVM).
2. Download stremio-qubes-oss-linux-x86_64.tar.gz & stremio-qubes-oss-linux-x86_64.tar.gz.sha256 from Releases into your media AppVM.
3. Verify checksum integrity and Sigstore build provenance:
```bash
sha256sum -c stremio-qubes-oss-linux-x86_64.tar.gz.sha256
# Optional: verify GitHub Sigstore build provenance
gh attestation verify stremio-qubes-oss-linux-x86_64.tar.gz --owner 92VV3M42d3v8
```

4. Extract and install into ~/stremio-oss:
```bash

tar -xzf stremio-qubes-oss-linux-x86_64.tar.gz
cd stremio-qubes-oss
./stremio-qubes-launcher --install
```

5. In Dom0, sync the Qubes Application Menu:
`qvm-sync-appmenus <your-media-vm>`


## 3. First-Launch Configuration

1. Launch Stremio (Open Source Rust) from the Qubes menu (or run ~/stremio-oss/stremio-qubes-launcher).
2. Open Settings -> Player -> Advanced -> Play in External Player and select MPV (recommended for lowest CPU usage and smoothest X11 playback in Qubes).
3. On your first stream click, Chromium downloads playlist.m3u—click the arrow next to the download and select "Always open files of this type" So mpv auto-launches on every click.

## 4. Building from Source

To compile locally inside a Qubes AppVM (allocate at least 6 GB RAM and 15 GB Private Storage in Qube Settings):

### Step 1: Install Build Toolchain

• Debian (debian-13:)
```bash
 sudo apt update && sudo apt install -y 
  git curl build-essential pkg-config libssl-dev python3 nodejs npm
 sudo npm install -g pnpm@10
 curl --proto '=https' --tlsv1.2 -sSf https://rustup.rs | sh -s -- -y
 source "$HOME/.cargo/env"
 ```

• Fedora (fedora-44 / fedora-44-minimal:)
```bash
 sudo dnf install -y 
 git curl gcc gcc-c++ make pkg-config openssl-devel python3 nodejs npm
 sudo npm install -g pnpm@10
 curl --proto '=https' --tlsv1.2 -sSf https://rustup.rs | sh -s -- -y
 source "$HOME/.cargo/env"
```

### Step 2: Clone & Build

```bash
GH="https://github.com"
git clone --depth 1 "${GH}/92VV3M42d3v8/stremio-qubes-oss.git"
cd stremio-qubes-oss
mkdir -p upstream
git clone --depth 1 "${GH}/stremio-native/stream-server.git" upstream/stream-server
git clone --depth 1 "${GH}/Stremio/stremio-web.git" upstream/stremio-web
```

# 1. Build pure-Rust launcher 
```bash
cargo build --release --manifest-path launcher/Cargo.toml
```

# 2. Apply pure-Rust librqbit patch + SSRF guard and build stream-server
```bash
cd upstream/stream-server
git apply ../../patches/0001-pure-rust-librqbit.patch
cp ../../patches/ssrf_guards.rs server/src/ssrf_guards.rs
sed -i '1i pub mod ssrf_guards;' server/src/lib.rs
python3 -c '
p = "server/src/routes/proxy.rs"
s = open(p).read()
target = "if is_path_format && let Some(q) = raw_query {\n        url.set_query(Some(&q));\n    }"
guard = target + "\n\n    if let Err(msg) = crate::ssrf_guards::validate_external_url(url.as_str()) {\n        return (StatusCode::FORBIDDEN, msg).into_response();\n    }"
assert target in s, "proxy.rs target anchor not found"
open(p, "w").write(s.replace(target, guard, 1))
'
cargo build --release -p server --no-default-features --features librqbit
cd ../..
```

# 3. Enable Linux MPV and build stremio-web
```bash
cd upstream/stremio-web
sed -i "s/platforms: \['macos'\],/platforms: ['linux', 'macos'],/g" src/common/CONSTANTS.js
pnpm install --frozen-lockfile
pnpm run build
cd ../..
```

# 4. Bundle and install
```bash
mkdir -p dist/stremio-qubes-oss
cp launcher/target/release/stremio-qubes-launcher dist/stremio-qubes-oss/
cp upstream/stream-server/target/release/server dist/stremio-qubes-oss/stream-server
cp -r upstream/stremio-web/build dist/stremio-qubes-oss/web-build
cp -r qubes/* dist/stremio-qubes-oss/
chmod +x dist/stremio-qubes-oss/stream-server dist/stremio-qubes-oss/stremio-qubes-launcher

./dist/stremio-qubes-oss/stremio-qubes-launcher --install
```
## Maintenance

• Automated Compatibility Check: GitHub Actions runs every Sunday at 06:00 UTC against upstream stremio-native/stream-server and Stremio/stremio-web to verify patch compatibility.
• Updating to Latest Upstream: Draft and publish a new v* tag under Releases to build fresh upstream binaries with Sigstore provenance attestations.
