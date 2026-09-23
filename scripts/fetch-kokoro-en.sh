#!/usr/bin/env bash
#
# Fetch kokoro-en 0.1.5, verify it, and apply Textaudible's patch.
#
# Why a patched copy: upstream builds every ONNX session with runtime defaults,
# so each engine in the pool claims every core and they contend. The patch adds
# SessionOptions (intra-op threads, spinning) so the app can size engines to the
# machine. It also lowers MAX_PHONEME_CHARS from 510 to 508, fixing at source
# the index-out-of-bounds panic that segment.rs otherwise works around.
#
# The root Cargo.toml points [patch.crates-io] at vendor/kokoro-en. vendor/ is
# gitignored (C4), so this script must run once on a fresh checkout, like
# fetch-onnxruntime.sh.
#
# Source: the local cargo cache when present, else crates.io. Either way the
# archive must match the checksum Cargo.lock recorded for the registry crate.
#
# Usage:
#   scripts/fetch-kokoro-en.sh           # fetch, verify, patch
#   scripts/fetch-kokoro-en.sh --verify  # check what is on disk, fetch nothing
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="0.1.5"
SHA256="1445ee0320264221395986e9d5c797883663d13329b6f48053bc21588e3651d1"
PATCH="$ROOT/patches/kokoro-en-$VERSION.patch"
DEST="$ROOT/vendor/kokoro-en"
STAMP="$DEST/.textaudible-patch"

VERIFY_ONLY=0
[[ "${1:-}" == "--verify" ]] && VERIFY_ONLY=1

for tool in sha256sum tar patch; do
    command -v "$tool" >/dev/null 2>&1 || { echo "error: '$tool' is required but not installed" >&2; exit 1; }
done
[[ -f "$PATCH" ]] || { echo "error: patch not found at $PATCH" >&2; exit 1; }

want="$SHA256 $(sha256sum "$PATCH" | cut -d' ' -f1)"
if [[ -f "$STAMP" && "$(cat "$STAMP")" == "$want" ]]; then
    echo "ok: kokoro-en $VERSION present and patched"
    exit 0
fi
if [[ "$VERIFY_ONLY" == 1 ]]; then
    echo "FAIL: no patched kokoro-en at $DEST, run scripts/fetch-kokoro-en.sh" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
crate="$work/kokoro-en-$VERSION.crate"

cached=$(ls "${CARGO_HOME:-$HOME/.cargo}"/registry/cache/*/kokoro-en-$VERSION.crate 2>/dev/null | head -1 || true)
if [[ -n "$cached" ]]; then
    cp "$cached" "$crate"
else
    command -v curl >/dev/null 2>&1 || { echo "error: 'curl' is required but not installed" >&2; exit 1; }
    curl -fsSL "https://static.crates.io/crates/kokoro-en/kokoro-en-$VERSION.crate" -o "$crate"
fi

actual=$(sha256sum "$crate" | cut -d' ' -f1)
if [[ "$actual" != "$SHA256" ]]; then
    echo "error: kokoro-en archive hash mismatch" >&2
    echo "       expected $SHA256" >&2
    echo "       got      $actual" >&2
    exit 1
fi

tar -xzf "$crate" -C "$work"
(cd "$work/kokoro-en-$VERSION" && patch -p1 --quiet --forward < "$PATCH")

rm -rf "$DEST"
mkdir -p "$(dirname "$DEST")"
mv "$work/kokoro-en-$VERSION" "$DEST"
echo "$want" > "$STAMP"
echo "ok: kokoro-en $VERSION fetched, verified and patched into $DEST"
