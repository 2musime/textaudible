#!/usr/bin/env bash
#
# Fetch and verify a CPU-only ONNX Runtime: a static library on Linux, and
# Microsoft's CPU-only onnxruntime.dll on Windows.
#
# Textaudible runs on the CPU and only on the CPU. Without this, ort-sys picks
# a CUDA/TensorRT build of ONNX Runtime for us, because kokoro-en asks for ort
# features we cannot switch off (SRS R-12). That is 110 MB of GPU code we never
# call, plus NVIDIA provider shared objects in the build tree that must never
# reach an installer.
#
# Pointing ORT_LIB_PATH at what this script produces stops that at the source:
# ort-sys links the library it is given and never consults its distribution
# table at all. .cargo/config.toml sets that variable, so an ordinary
# `cargo build` picks it up with nothing else to remember.
#
# Constraint C3: procurement happens at build time. Same rule as the model
# weights. The application has no runtime download path.
# Constraint C4: the library is gitignored, never committed.
#
# The script is idempotent: a library already present with the right hash is
# left alone. A download whose hash does not match is deleted, never used.
#
# Usage:
#   scripts/fetch-onnxruntime.sh           # fetch for the host target
#   scripts/fetch-onnxruntime.sh --verify  # check what is on disk, fetch nothing
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="$ROOT/scripts/onnxruntime.sha256"
VENDOR="$ROOT/vendor/onnxruntime"

VERIFY_ONLY=0
[[ "${1:-}" == "--verify" ]] && VERIFY_ONLY=1

need() {
    for tool in "$@"; do
        command -v "$tool" >/dev/null 2>&1 || { echo "error: '$tool' is required but not installed" >&2; exit 1; }
    done
}
need curl sha256sum

[[ -f "$MANIFEST" ]] || { echo "error: manifest not found at $MANIFEST" >&2; exit 1; }

# Default to the host triple. TARGET lets a cross build ask for another.
TARGET="${TARGET:-$(rustc -vV | awk '/^host:/{print $2}')}"

row=$(awk -F'\t' -v t="$TARGET" '!/^#/ && NF>=4 && $1==t {print; exit}' "$MANIFEST")
if [[ -z "$row" ]]; then
    echo "error: no pinned ONNX Runtime for target '$TARGET'" >&2
    echo "       add a row to $MANIFEST, taking the url and hash from" >&2
    echo "       ort-sys's build/download/dist.tsv for the feature set you want" >&2
    exit 1
fi

IFS=$'\t' read -r _target features url expected_hash <<<"$row"
dest="$VENDOR/$TARGET"

# Linux links pyke's static build; Windows loads Microsoft's release DLL at
# runtime (src-tauri/src/onnxruntime.rs). The archive format tells them apart.
case "$url" in
    *.zip) format=zip;   lib="$dest/onnxruntime.dll"; need unzip ;;
    *)     format=lzma2; lib="$dest/libonnxruntime.a"; need xz tar ;;
esac

# Refuse a GPU build outright. The whole point of this script is that the
# choice of feature set is deliberate, so a careless edit should not slip past.
case "$features" in
    *cuda*|*tensorrt*|*rocm*|*nvrtx*|*directml*)
        echo "error: manifest row for $TARGET requests GPU features: $features" >&2
        echo "       Textaudible is CPU-only. See SRS R-12." >&2
        exit 1
        ;;
esac

if [[ -f "$lib" ]]; then
    actual=$(sha256sum "$lib" | cut -d' ' -f1)
    stamp="$dest/.source-sha256"
    if [[ -f "$stamp" && "$(cat "$stamp")" == "$expected_hash" ]]; then
        echo "ok: $TARGET ($features) already present and pinned"
        exit 0
    fi
    echo "note: $lib does not match the pinned archive, replacing it"
    rm -f "$lib" "$stamp"
    unset actual
fi

if [[ "$VERIFY_ONLY" == 1 ]]; then
    echo "FAIL: no verified ONNX Runtime for $TARGET at $lib" >&2
    exit 1
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

echo "fetching ONNX Runtime for $TARGET ($features)"
curl -sSL --fail -o "$tmp/archive" "$url"

actual=$(sha256sum "$tmp/archive" | cut -d' ' -f1)
if [[ "$actual" != "$expected_hash" ]]; then
    echo "error: hash mismatch, refusing to use this file" >&2
    echo "       expected $expected_hash" >&2
    echo "       got      $actual" >&2
    exit 1
fi

mkdir -p "$dest"
if [[ "$format" == zip ]]; then
    # A GPU provider DLL has no business in the CPU release; if one appears,
    # the pin is wrong. Only the runtime and its notices are kept (R-12).
    if unzip -Z1 "$tmp/archive" | grep -qiE '(^|/)(directml\.dll|onnxruntime_providers_(cuda|tensorrt|rocm|migraphx|dml|openvino|nv_tensorrt_rtx|qnn|vitisai|webgpu)[^/]*\.dll)$'; then
        echo "error: archive contains a GPU execution provider, refusing it (SRS R-12)" >&2
        exit 1
    fi
    unzip -q -j -o "$tmp/archive" '*/lib/onnxruntime.dll' '*/LICENSE' '*/ThirdPartyNotices.txt' -d "$dest"
else
    # Raw LZMA2, not .xz: ort-sys reads it with Lzma2Reader::new(r, 1 << 26, None),
    # so the dictionary size has to be given explicitly here too.
    xz --format=raw --lzma2=dict=64MiB -dc "$tmp/archive" > "$tmp/archive.tar"
    tar -xf "$tmp/archive.tar" -C "$dest"
fi

[[ -f "$lib" ]] || { echo "error: archive did not contain $(basename "$lib")" >&2; exit 1; }
printf '%s' "$expected_hash" > "$dest/.source-sha256"

printf 'ok: %s (%s), %s\n' "$TARGET" "$features" "$(du -h "$lib" | cut -f1)"
