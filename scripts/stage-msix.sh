#!/usr/bin/env bash
#
# Stage the folder that becomes the Microsoft Store (MSIX) package.
#
# The MSIX holds the same files the NSIS installer installs: the release exe
# plus every resource in the "resources" maps of src-tauri/tauri.conf.json and
# src-tauri/tauri.windows.conf.json, at the same relative paths. The resource
# list is read from those two files, so it cannot drift from the installer.
# The WebView2 installer is left out: an MSIX uses the WebView2 that Windows
# already has. The Store icons come from packaging/msix/Assets.
#
# Build first (npm run tauri build), then run scripts/check.sh. Packing and
# signing are done with winapp; see docs/WINDOWS.md, "Microsoft Store (MSIX)".
#
# Windows only. Run from Git Bash.
#
# Usage:
#   scripts/stage-msix.sh             # stage into target/msix/stage
#   scripts/stage-msix.sh <dir>       # stage into <dir>, which must not exist
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TAURI="$ROOT/src-tauri"
EXE="$ROOT/target/release/textaudible-app.exe"
ASSETS="$ROOT/packaging/msix/Assets"
STAGE="${1:-$ROOT/target/msix/stage}"

command -v node >/dev/null 2>&1 || { echo "error: 'node' is required but not installed" >&2; exit 1; }
[[ -f "$EXE" ]] || { echo "error: $EXE not found, run npm run tauri build first" >&2; exit 1; }
[[ -d "$ASSETS" ]] || { echo "error: $ASSETS not found" >&2; exit 1; }

# A stale stage could carry files the configs no longer list, so start empty.
# The default lives under target/, so only that one is cleared automatically.
if [[ -e "$STAGE" ]]; then
    if [[ "$STAGE" == "$ROOT/target/msix/stage" ]]; then
        rm -rf "$STAGE"
    else
        echo "error: $STAGE already exists, choose a new folder" >&2
        exit 1
    fi
fi

# source<TAB>destination, from both configs; the Windows one is merged last,
# as Tauri does on Windows.
pairs=$(cd "$TAURI" && node -e '
    const fs = require("fs");
    for (const f of ["tauri.conf.json", "tauri.windows.conf.json"]) {
        const r = JSON.parse(fs.readFileSync(f, "utf8")).bundle?.resources ?? {};
        for (const [src, dest] of Object.entries(r)) console.log(src + "\t" + dest);
    }')

mkdir -p "$STAGE"
cp -p "$EXE" "$STAGE/"
while IFS=$'\t' read -r src dest; do
    from="$TAURI/$src"
    if [[ "$src" == */ ]]; then
        [[ -d "$from" ]] || { echo "error: resource folder $from not found" >&2; exit 1; }
        mkdir -p "$STAGE/$dest"
        cp -p "$from"* "$STAGE/$dest"
    else
        [[ -f "$from" ]] || { echo "error: resource $from not found" >&2; exit 1; }
        mkdir -p "$(dirname "$STAGE/$dest")"
        cp -p "$from" "$STAGE/$dest"
    fi
done <<<"$pairs"
cp -rp "$ASSETS" "$STAGE/"

echo "ok: staged $(find "$STAGE" -type f | wc -l) files into $STAGE"
