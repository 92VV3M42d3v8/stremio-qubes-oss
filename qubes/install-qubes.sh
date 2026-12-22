#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
INSTALL_DIR="$HOME/stremio-oss"

echo "Installing Stremio Qubes OSS into $INSTALL_DIR..."
mkdir -p "$INSTALL_DIR" "$HOME/.config/mpv" "$HOME/.local/share/applications"

cp "$SCRIPT_DIR/stream-server" "$INSTALL_DIR/"
cp "$SCRIPT_DIR/stremio-qubes-launcher" "$INSTALL_DIR/"
rm -rf "$INSTALL_DIR/web-build"
cp -r "$SCRIPT_DIR/web-build" "$INSTALL_DIR/"
chmod +x "$INSTALL_DIR/stream-server" "$INSTALL_DIR/stremio-qubes-launcher"

cp "$SCRIPT_DIR/mpv.conf" "$HOME/.config/mpv/mpv.conf"
cp "$SCRIPT_DIR/mpv-stream.desktop" "$HOME/.local/share/applications/"
cp "$SCRIPT_DIR/stremio-oss.desktop" "$HOME/.local/share/applications/"

xdg-mime default mpv-stream.desktop x-scheme-handler/mpv
echo "Done! Run 'qvm-sync-appmenus <your-vm-name>' in dom0."
