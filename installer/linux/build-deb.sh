#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-1.3.1}"
BIN="${2:-target/release/ThaaanHost}"
OUT_DIR="release"
PKG_ROOT="$(mktemp -d)"

mkdir -p "$OUT_DIR"
mkdir -p "$PKG_ROOT/DEBIAN"
mkdir -p "$PKG_ROOT/usr/bin"
mkdir -p "$PKG_ROOT/usr/share/applications"
mkdir -p "$PKG_ROOT/usr/share/icons/hicolor/128x128/apps"
mkdir -p "$PKG_ROOT/usr/share/icons/hicolor/256x256/apps"

install -m 755 "$BIN" "$PKG_ROOT/usr/bin/thaaan-host"
install -m 644 "installer/linux/thaaan-host.desktop" "$PKG_ROOT/usr/share/applications/thaaan-host.desktop"
install -m 644 "assets/icons/128x128.png" "$PKG_ROOT/usr/share/icons/hicolor/128x128/apps/thaaan-host.png"
install -m 644 "assets/icons/128x128@2x.png" "$PKG_ROOT/usr/share/icons/hicolor/256x256/apps/thaaan-host.png"

cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: thaaan-host
Version: $VERSION
Section: sound
Priority: optional
Architecture: amd64
Depends: libgtk-3-0, libayatana-appindicator3-1 | libappindicator3-1, pipewire-jack | libjack-jackd2-0, libx11-6
Maintainer: Thaaan <https://github.com/Thaaan184/Thaaan-Host>
Description: Lightweight Pure-Rust VST2/VST3 insert host for PipeWire and JACK
 Runs three stereo plugin insert chains with per-strip Auto-Sleep DSP
 and minimal memory usage when minimized to the system tray.
EOF

dpkg-deb --build --root-owner-group "$PKG_ROOT" "$OUT_DIR/Thaaan-Host-v${VERSION}-linux-x86_64.deb"
rm -rf "$PKG_ROOT"
echo "Built $OUT_DIR/Thaaan-Host-v${VERSION}-linux-x86_64.deb"
