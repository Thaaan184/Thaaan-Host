#!/usr/bin/env bash
set -euo pipefail

PREFIX="${PREFIX:-$HOME/.local}"
mkdir -p "$PREFIX/bin" "$PREFIX/share/applications" "$PREFIX/share/icons/hicolor/128x128/apps"
install -m 755 "ThaaanHost" "$PREFIX/bin/thaaan-host"
install -m 644 "128x128.png" "$PREFIX/share/icons/hicolor/128x128/apps/thaaan-host.png"
sed "s|/usr/bin/thaaan-host|$PREFIX/bin/thaaan-host|g" "thaaan-host.desktop" > "$PREFIX/share/applications/thaaan-host.desktop"
echo "Installed Thaaan Host to $PREFIX/bin/thaaan-host"
