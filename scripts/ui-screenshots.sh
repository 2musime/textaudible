#!/usr/bin/env bash
#
# Screenshots of the real application, for reviewing UI changes.
#
# Runs the release binary inside a Fedora 44 container (same glibc as the dev
# machine) on a virtual display, types a script with xdotool, and captures the
# screen. Nothing is installed on this machine.
#
# Build first: npx tauri build --no-bundle
# Usage: scripts/ui-screenshots.sh <out-dir> [WxH ...]    default 1920x1080 1366x768
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$(realpath -m "${1:?output directory}")"
shift || true
SIZES=("${@:-1920x1080 1366x768}")
[ $# -gt 0 ] || SIZES=(1920x1080 1366x768)
IMAGE="localhost/textaudible-ui:fedora44"
BIN="$ROOT/target/release/textaudible-app"

[ -x "$BIN" ] || { echo "error: build first: npx tauri build --no-bundle" >&2; exit 1; }
mkdir -p "$OUT"

podman build -q -t "$IMAGE" -f - "$ROOT" >/dev/null <<'EOF'
FROM registry.fedoraproject.org/fedora:44
RUN dnf -y -q install webkit2gtk4.1 gtk3 xorg-x11-server-Xvfb xdotool ImageMagick \
      dbus-x11 mesa-dri-drivers google-noto-sans-fonts google-noto-sans-mono-fonts \
      openbox wmctrl procps-ng \
      >/dev/null && dnf clean all >/dev/null
EOF

SCRIPT='A calm morning at the studio. Most creators leave the export settings alone, and it costs them 12 minutes a week.
Once you understand the audio levels, the rest of the workflow gets simpler.
Spend ten minutes on your microphone placement today and you will hear the difference tomorrow.'

for size in "${SIZES[@]}"; do
    w=${size%x*}; h=${size#*x}
    podman run --rm --security-opt label=disable \
        -v "$ROOT:/src:ro" -v "$OUT:/out" -e SIZE="$size" -e W="$w" -e H="$h" \
        -e SCRIPT="$SCRIPT" -w /src "$IMAGE" bash -euo pipefail -c '
        export HOME=/tmp/home DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1
        data=$HOME/.local/share/io.github.2musime.textaudible
        Xvfb :99 -screen 0 ${W}x${H}x24 >/dev/null 2>&1 &
        sleep 1
        # A window manager, so the app can be maximised as on a real desktop.
        openbox >/dev/null 2>&1 &
        sleep 1

        shoot() { import -window root "/out/$1-$SIZE.png"; }
        start() {
            dbus-launch --exit-with-session /src/target/release/textaudible-app >/tmp/app.log 2>&1 &
            for _ in $(seq 60); do
                win=$(xdotool search --name "^Textaudible$" 2>/dev/null | head -1 || true)
                [ -n "$win" ] && break; sleep 0.5
            done
            wmctrl -r Textaudible -b add,maximized_vert,maximized_horz
            sleep 5
        }
        stop() {
            pkill -f textaudible-app || true
            for _ in $(seq 20); do pgrep -f textaudible-app >/dev/null || break; sleep 0.5; done
        }

        # First launch: welcome and terms.
        rm -rf "$HOME"; mkdir -p "$data" /tmp/audio
        start; shoot first-run; stop

        # Terms accepted, folder chosen: first the welcome page it opens on,
        # then the workspace with the welcome page switched off.
        settings() {
            cat > "$data/settings.json" <<JSON
{"schema":1,"speed":1.0,"pauseMs":0,"limitSecs":60,"singleFile":true,
 "exportDir":"/tmp/audio/Podcast/Episodes","overwrite":false,"rememberScript":false,
 "showWelcome":$1,
 "accepted":{"version":"terms-1.0,privacy-1.0,acceptable-use-1.0","at":1790000000}}
JSON
        }
        mkdir -p /tmp/audio/Podcast/Episodes
        settings true; start; shoot welcome; stop
        settings false; start; shoot home-empty
        xdotool mousemove $((W / 3)) $((H / 3)) click 1
        first=1
        while IFS= read -r line; do
            [ $first = 1 ] || xdotool key Return
            xdotool type --delay 8 "$line"; first=0
        done <<<"$SCRIPT"
        sleep 3; shoot home-script
        xdotool key ctrl+Home ctrl+Return
        sleep 25; shoot home-preview
        # Make the file: the generating state, then the saved state.
        xdotool key ctrl+shift+Return
        sleep 2; shoot home-rendering
        sleep 40; shoot home-saved
        # Recordings: the file just made, played from the list.
        xdotool key ctrl+2; sleep 2; shoot recordings
        # Play button of the first row: content is centred, at most 1440 wide.
        left=$(( W > 1440 ? (W - 1440) / 2 : 0 ))
        xdotool mousemove $((left + 50)) 269 click 1; sleep 4; shoot recordings-playing
        for page in 4 5 6; do xdotool key ctrl+$page; sleep 1; shoot "page$page"; done
        stop
    '
done
ls -1 "$OUT"
