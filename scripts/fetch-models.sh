#!/usr/bin/env bash
#
# Fetch and verify Kokoro-82M ONNX weights and voice packs.
#
# Constraint C4: weights are never committed. They are fetched here, verified
# against scripts/models.sha256, and land in gitignored directories.
# Constraint C3: procurement happens at build time. The application itself has
# no runtime download path and no network permission whatsoever.
#
# The script is idempotent: a file already present with the right hash is left
# alone. A file whose hash does not match is deleted, never used.
#
# Usage:
#   scripts/fetch-models.sh              # models + voices
#   scripts/fetch-models.sh --verify     # verify what is on disk, download nothing
set -euo pipefail

REPO="https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX"
REVISION="main"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="$ROOT/scripts/models.sha256"

VERIFY_ONLY=0
[[ "${1:-}" == "--verify" ]] && VERIFY_ONLY=1

if [[ ! -f "$MANIFEST" ]]; then
    echo "error: manifest not found at $MANIFEST" >&2
    exit 1
fi

for tool in curl sha256sum; do
    command -v "$tool" >/dev/null 2>&1 || { echo "error: '$tool' is required but not installed" >&2; exit 1; }
done

# Remote layout maps onto the local layout kokoro-en expects:
#   onnx/<file>.onnx -> models/<file>.onnx
#   voices/<name>.bin -> voices/<name>.bin
local_path_for() {
    case "$1" in
        onnx/*)   printf '%s/models/%s' "$ROOT" "${1#onnx/}" ;;
        voices/*) printf '%s/voices/%s' "$ROOT" "${1#voices/}" ;;
        *)        printf '%s/%s' "$ROOT" "$1" ;;
    esac
}

mkdir -p "$ROOT/models" "$ROOT/voices"

total=0; fetched=0; cached=0; failed=0

while read -r expected_hash remote_path expected_size; do
    [[ -z "${expected_hash:-}" || "$expected_hash" == \#* ]] && continue
    total=$((total + 1))

    dest="$(local_path_for "$remote_path")"
    name="$(basename "$dest")"

    if [[ -f "$dest" ]]; then
        actual="$(sha256sum "$dest" | cut -d' ' -f1)"
        if [[ "$actual" == "$expected_hash" ]]; then
            printf '  ok       %-28s (cached)\n' "$name"
            cached=$((cached + 1))
            continue
        fi
        echo "  stale    $name (hash mismatch) - removing"
        rm -f "$dest"
    fi

    if (( VERIFY_ONLY )); then
        printf '  MISSING  %-28s\n' "$name"
        failed=$((failed + 1))
        continue
    fi

    url="$REPO/resolve/$REVISION/$remote_path"
    printf '  fetching %-28s (%s MB)\n' "$name" "$(( expected_size / 1048576 ))"

    tmp="$dest.partial"
    if ! curl --fail --location --silent --show-error --retry 3 --retry-delay 2 \
              --output "$tmp" "$url"; then
        echo "  ERROR    download failed: $name" >&2
        rm -f "$tmp"
        failed=$((failed + 1))
        continue
    fi

    actual_size="$(stat -c%s "$tmp")"
    actual="$(sha256sum "$tmp" | cut -d' ' -f1)"

    if [[ "$actual" != "$expected_hash" ]]; then
        # Treat as a supply-chain event, not a retryable network blip.
        echo "  ERROR    SHA-256 MISMATCH for $name" >&2
        echo "             expected $expected_hash" >&2
        echo "             actual   $actual" >&2
        echo "             size     $actual_size (manifest says $expected_size)" >&2
        echo "           Refusing the file. Do not repin without investigating." >&2
        rm -f "$tmp"
        failed=$((failed + 1))
        continue
    fi

    mv "$tmp" "$dest"
    printf '  verified %-28s\n' "$name"
    fetched=$((fetched + 1))
done < "$MANIFEST"

echo
echo "  $total in manifest: $fetched fetched, $cached cached, $failed failed"

if (( failed > 0 )); then
    echo "  FAILED - see errors above" >&2
    exit 1
fi

echo "  all files verified against scripts/models.sha256"
