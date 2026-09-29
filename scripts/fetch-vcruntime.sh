#!/usr/bin/env bash
#
# Stage and verify the Visual C++ runtime DLLs the Windows installer ships.
#
# onnxruntime.dll needs them and a clean Windows PC may not have them. See
# scripts/vcruntime.sha256 for why they ship app-local and on what licence.
#
# They are copied from the local Visual Studio install, found with vswhere,
# and must match the pinned hashes exactly. A file that does not match is
# deleted, never used. Output lands in gitignored vendor/ (constraint C4).
#
# Windows only. Run from Git Bash.
#
# Usage:
#   scripts/fetch-vcruntime.sh           # stage from Visual Studio
#   scripts/fetch-vcruntime.sh --verify  # check what is on disk, copy nothing
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="$ROOT/scripts/vcruntime.sha256"
DEST="$ROOT/vendor/vcruntime/x86_64-pc-windows-msvc"
VSWHERE="/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe"

VERIFY_ONLY=0
[[ "${1:-}" == "--verify" ]] && VERIFY_ONLY=1

command -v sha256sum >/dev/null 2>&1 || { echo "error: 'sha256sum' is required but not installed" >&2; exit 1; }
[[ -f "$MANIFEST" ]] || { echo "error: manifest not found at $MANIFEST" >&2; exit 1; }

rows=$(awk -F'\t' '!/^#/ && NF>=3' "$MANIFEST")
version=$(echo "$rows" | cut -f1 | sort -u)
[[ $(echo "$version" | wc -l) == 1 ]] || { echo "error: manifest pins more than one version" >&2; exit 1; }

check() {
    [[ -f "$1" && "$(sha256sum "$1" | cut -d' ' -f1)" == "$2" ]]
}

missing=0
while IFS=$'\t' read -r _ file hash; do
    check "$DEST/$file" "$hash" || missing=1
done <<<"$rows"
if [[ "$missing" == 0 ]]; then
    echo "ok: Visual C++ runtime $version present and pinned"
    exit 0
fi
if [[ "$VERIFY_ONLY" == 1 ]]; then
    echo "FAIL: no verified Visual C++ runtime at $DEST, run scripts/fetch-vcruntime.sh" >&2
    exit 1
fi

[[ -x "$VSWHERE" ]] || { echo "error: Visual Studio not found (no vswhere.exe)" >&2; exit 1; }
vs=$("$VSWHERE" -latest -products '*' -property installationPath | tr -d '\r')
src="$(cygpath -u "$vs")/VC/Redist/MSVC/$version/x64/Microsoft.VC145.CRT"
if [[ ! -d "$src" ]]; then
    echo "error: Visual C++ runtime $version not found in $vs" >&2
    echo "       installed: $(ls "$(cygpath -u "$vs")/VC/Redist/MSVC" 2>/dev/null | tr '\n' ' ')" >&2
    echo "       repin scripts/vcruntime.sha256 deliberately if Visual Studio was updated" >&2
    exit 1
fi

mkdir -p "$DEST"
while IFS=$'\t' read -r _ file hash; do
    cp "$src/$file" "$DEST/$file"
    if ! check "$DEST/$file" "$hash"; then
        rm -f "$DEST/$file"
        echo "error: $file does not match the pinned hash, refusing it" >&2
        exit 1
    fi
done <<<"$rows"
echo "ok: Visual C++ runtime $version staged into $DEST"
