#!/bin/bash
set -u
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run DISPLAY=:99 APPIMAGE_EXTRACT_AND_RUN=1
mkdir -p "$HOME" "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
Xvfb :99 -screen 0 1280x900x24 > /tmp/xvfb.log 2>&1 &
sleep 2
/app.AppImage --version || exit 1
/app.AppImage > /tmp/app.log 2>&1 &
app=$!
sleep 12
problems=()
if kill -0 "$app" 2>/dev/null; then
    xwininfo -root -tree | grep -q '"com.meserico.bytepad"' || problems+=("no window")
else
    wait "$app"
    problems+=("exited early with status $?")
fi
import -window root /out/smoke-test.png || problems+=("no screenshot")
[ "$(convert /out/smoke-test.png -unique-colors -format '%w' info:)" -gt 50 ] || problems+=("the window is empty")
if [ "${#problems[@]}" -gt 0 ]; then
    printf 'FAILED: %s\n' "${problems[@]}"
    cat /tmp/app.log
    exit 1
fi
echo "passed: the window opened without network"
