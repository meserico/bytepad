#!/bin/sh
set -eu
source=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
install -Dm755 "$source/bytepad" "$prefix/bin/bytepad"
install -Dm644 "$source/bytepad.svg" "$prefix/share/icons/hicolor/scalable/apps/bytepad.svg"
mkdir -p "$prefix/share/applications"
sed "s|^Exec=bytepad|Exec=\"$prefix/bin/bytepad\"|" "$source/bytepad.desktop" > "$prefix/share/applications/bytepad.desktop"
update-desktop-database "$prefix/share/applications" 2>/dev/null || true
echo "BytePad is installed in $prefix/bin/bytepad"
