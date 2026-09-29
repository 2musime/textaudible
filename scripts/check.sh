#!/usr/bin/env bash
#
# The project gate. Everything that must hold before code leaves this machine.
#
# GitHub Actions is not available on this account, so this script is the
# enforcement point for SRS NFR-5.2 and risk R-3, which require the licence
# gate to exist from the first commit. Wire it up with:
#
#     git config core.hooksPath .githooks
#
# after which it runs automatically on every push.
set -uo pipefail

cd "$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# Git Bash on Windows has no nm or strings, and builds .exe files. Checks that
# cannot run there say so; none may pass by default.
case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) windows=1; exe=.exe ;;
    *)                    windows=0; exe= ;;
esac

fail=0
run() {
    local label="$1"; shift
    printf '  %-34s' "$label"
    if out=$("$@" 2>&1); then
        echo "ok"
    else
        echo "FAIL"
        echo "$out" | sed 's/^/      /' | tail -25
        fail=1
    fi
}

echo "== Textaudible gate =="

run "cargo fmt --check"      cargo fmt --all --check
run "cargo clippy -D warnings" cargo clippy --workspace --all-targets -- -D warnings
run "cargo test"             cargo test --workspace

# C2 / NFR-5.1: licence and copyleft gate.
if command -v cargo-deny >/dev/null 2>&1; then
    run "cargo deny"         cargo deny check licenses bans sources
else
    echo "  cargo-deny                         SKIPPED (cargo install cargo-deny)"
fi

# NFR-5.2, and the reason this is separate from cargo-deny: espeak-rs declares
# license = "MIT" while linking GPL-3.0 espeak-ng, so the licence check reports
# "licenses ok" with espeak in the tree. Asserting on crate NAMES is what
# actually catches the regression.
printf '  %-34s' "no espeak / piper in tree"
# grep -c, not grep -q: see the note on pipefail and SIGPIPE below.
espeak_hits=$(cargo tree --workspace --all-features 2>/dev/null | grep -ciE 'espeak|piper-phonemize' || true)
if [ "${espeak_hits:-0}" != "0" ]; then
    echo "FAIL"
    echo "      GPL phonemiser present. kokoro-en must use --no-default-features."
    cargo tree --workspace --all-features 2>/dev/null | grep -iE 'espeak|piper-phonemize' | sed 's/^/      /'
    fail=1
else
    echo "ok"
fi

# C4: weights must never become committable.
printf '  %-34s' "model weights ignored (C4)"
unignored=""
for f in models/model.onnx voices/af_heart.bin test.onnx weights.safetensors; do
    git check-ignore -q "$f" || unignored="$unignored $f"
done
if [ -n "$unignored" ]; then
    echo "FAIL"; echo "      not ignored:$unignored"; fail=1
else
    echo "ok"
fi

# C1 / NFR-3.2 / NFR-3.7: the capabilities manifest must grant no network and
# no shell permission. This is the check a sceptical user would run: it reads
# the config rather than trusting the code.
printf '  %-34s' "capabilities grant no net/shell"
caps=$(cat src-tauri/capabilities/*.json 2>/dev/null)
if [ -z "$caps" ]; then
    echo "SKIPPED (no capabilities yet)"
elif echo "$caps" | grep -oE '"[a-z-]+:[a-z0-9:-]+"' | grep -qiE '"(http|shell|websocket|upload):'; then
    echo "FAIL"
    echo "      network or shell permission granted:"
    echo "$caps" | grep -oE '"[a-z-]+:[a-z0-9:-]+"' | grep -iE '"(http|shell|websocket|upload):' | sed 's/^/      /'
    fail=1
else
    echo "ok"
fi

# NFR-3.6: no remote asset in the built frontend. Checks source and, when
# present, the production bundle.
printf '  %-34s' "frontend loads no remote asset"
remote=$(grep -rInE '(https?:)?//[a-z0-9.-]+\.(com|net|org|io|dev)/'              --include=*.html --include=*.css --include=*.tsx --include=*.ts              index.html src dist 2>/dev/null          | grep -viE 'schema\.tauri\.app|^\s*//|\*' || true)
if [ -n "$remote" ]; then
    echo "FAIL"; echo "$remote" | sed 's/^/      /' | head -5; fail=1
else
    echo "ok"
fi

# C1: no network-capable crate in the RUNTIME dependency tree. Build-time
# fetching (ort downloading ONNX Runtime) is permitted by SRS C-3.
printf '  %-34s' "no network crate at runtime"
if cargo tree -p textaudible -e normal 2>/dev/null \
     | grep -qiE '\b(reqwest|ureq|hyper|curl|isahc|attohttpc)\b'; then
    echo "FAIL"; echo "      a network-capable crate ships in the binary"; fail=1
else
    echo "ok"
fi

# C2 / SRS R-12: the linked ONNX Runtime must be the CPU-only build. kokoro-en
# declares ort with coreml/cuda/directml outside any cargo feature, so without
# ORT_LIB_PATH pinning a CPU build, ort-sys links a CUDA/TensorRT ONNX Runtime
# and drops NVIDIA provider shared objects into target/. Nothing non-permissive
# has ever shipped, but this is what keeps it that way.
printf '  %-34s' "ONNX Runtime is CPU-only"
ort_problems=""
if ! grep -q 'ORT_LIB_PATH' .cargo/config.toml 2>/dev/null; then
    ort_problems="$ort_problems no ORT_LIB_PATH in .cargo/config.toml;"
fi
# grep -c, not grep -q: pipefail plus SIGPIPE makes -q report failure on a match.
gpu_libs=$(ls target/*/libonnxruntime_providers_*.so 2>/dev/null | grep -c . || true)
if [ "${gpu_libs:-0}" != "0" ]; then
    ort_problems="$ort_problems GPU provider libraries in target/;"
fi
if [ -n "$ort_problems" ]; then
    echo "FAIL"
    echo "     $ort_problems" | tr ';' '\n' | sed 's/^/     /'
    echo "      fix: scripts/fetch-onnxruntime.sh, then rebuild"
    fail=1
else
    echo "ok"
fi

# R-12 on Windows: the app loads Microsoft's CPU-only onnxruntime.dll, and no
# GPU execution provider DLL may exist anywhere in the build tree or bundle.
# The staged copy beside the built app must be the pinned one.
if [ "$windows" = 1 ]; then
    run "ONNX Runtime DLL pinned"   scripts/fetch-onnxruntime.sh --verify
    run "VC++ runtime DLLs pinned"  scripts/fetch-vcruntime.sh --verify

    printf '  %-34s' "no GPU provider DLL (Windows)"
    gpu_dlls=$(find target -type f \( -iname 'DirectML.dll' -o -iname 'onnxruntime_providers_*.dll' \
        -o -iname 'cudart*.dll' -o -iname 'cublas*.dll' -o -iname 'cudnn*.dll' -o -iname 'nvinfer*.dll' \) \
        2>/dev/null)
    if [ -n "$gpu_dlls" ]; then
        echo "FAIL"; echo "$gpu_dlls" | head -10 | sed 's/^/      /'; fail=1
    else
        echo "ok"
    fi

    printf '  %-34s' "staged onnxruntime.dll is pinned"
    vendored=vendor/onnxruntime/x86_64-pc-windows-msvc/onnxruntime.dll
    staged=$(find target -type f -ipath '*/onnxruntime/onnxruntime.dll' 2>/dev/null)
    if [ -z "$staged" ]; then
        echo "SKIPPED (not built)"
    elif [ ! -f "$vendored" ]; then
        echo "FAIL"; echo "      $vendored missing, run scripts/fetch-onnxruntime.sh"; fail=1
    else
        want=$(sha256sum "$vendored" | cut -d' ' -f1)
        bad=""
        for f in $staged; do
            [ "$(sha256sum "$f" | cut -d' ' -f1)" = "$want" ] || bad="$bad $f"
        done
        if [ -n "$bad" ]; then
            echo "FAIL"; echo "      not the pinned DLL:$bad"; fail=1
        else
            echo "ok"
        fi
    fi
fi

# C5 / NFR-3.5: kokoro-en prints the user's script text and phonemes to stderr
# in synthesizer.rs, guarded by #[cfg(debug_assertions)]. Release builds are
# therefore clean (verified empirically: zero occurrences). If an upstream
# version drops that guard, shipped builds would write user text to stderr, so
# assert the guard is still there.
printf '  %-34s' "upstream logs text debug-only"
# The patched copy is what we compile (R-13); fall back to the registry.
kok=vendor/kokoro-en
[ -d "$kok" ] || kok=$(find "${CARGO_HOME:-$HOME/.cargo}/registry/src" -maxdepth 2 -type d -name 'kokoro-en-*' 2>/dev/null | head -1)
if [ -z "$kok" ]; then
    echo "SKIPPED (kokoro-en source not vendored)"
elif grep -B2 'kokoro g2p | voice=' "$kok/src/synthesizer.rs" 2>/dev/null | grep -q 'cfg(debug_assertions)'; then
    echo "ok"
else
    echo "FAIL"
    echo "      kokoro-en may now log user text in release builds (C5, NFR-3.5)."
    echo "      Re-check $kok/src/synthesizer.rs before shipping."
    fail=1
fi

# NFR-5.3: the shipped notices must match the current dependency tree. Checks
# staleness rather than regenerating, so the gate stays fast.
printf '  %-34s' "third-party notices current"
if [ ! -s THIRD_PARTY_LICENSES.md ]; then
    echo "FAIL"; echo "      run: cargo about generate about.hbs -o THIRD_PARTY_LICENSES.md"; fail=1
elif [ Cargo.lock -nt THIRD_PARTY_LICENSES.md ]; then
    echo "FAIL"
    echo "      Cargo.lock is newer than the notices; dependencies changed."
    echo "      run: cargo about generate about.hbs -o THIRD_PARTY_LICENSES.md"
    fail=1
else
    echo "ok"
fi

# WCAG AAA: every text colour meets 7:1 on the surfaces it is used
# on. Reads the live palette from src/styles.css.
run "text contrast (WCAG AAA)" node scripts/check-contrast.mjs

# House style: no em dashes in anything the user reads.
printf '  %-34s' "no em dashes in UI copy"
# The legal documents are shown inside the app, so they count as UI copy.
# $'...' makes bash emit the UTF-8 bytes; grep itself does not read \x escapes.
em_dash=$'\xe2\x80\x94'
if grep -rlq "$em_dash" src/ LICENSE.md docs/legal/ 2>/dev/null; then
    echo "FAIL"
    grep -rn "$em_dash" src/ LICENSE.md docs/legal/ 2>/dev/null | head -5 | sed 's/^/      /'
    fail=1
else
    echo "ok"
fi

# A release binary built with plain `cargo build --release` does NOT embed the
# frontend: Tauri bundles it only through its own CLI, and the binary then falls
# back to the dev server, showing "Connection refused" instead of the interface.
# Build with `npm run tauri build`.
#
# Detected by looking for the built asset keys. Checking for the dev URL does
# NOT work: tauri embeds the whole config, devUrl included, in every build.
printf '  %-34s' "release binary embeds frontend"
bin=target/release/textaudible-app$exe
asset=$(ls dist/assets/*.js 2>/dev/null | head -1)
# Git Bash has no strings(1); grep -a reads the binary directly instead.
if [ "$windows" = 1 ]; then
    embedded() { grep -acF "/assets/$(basename "$asset")" "$bin" || true; }
else
    embedded() { strings "$bin" 2>/dev/null | grep -cF "/assets/$(basename "$asset")" || true; }
fi
if [ ! -f "$bin" ]; then
    echo "SKIPPED (not built)"
elif [ -z "$asset" ]; then
    echo "SKIPPED (no dist build to compare)"
elif [ "$(embedded)" != "0" ]; then
    echo "ok"
else
    echo "FAIL"
    echo "      binary does not carry the current frontend."
    echo "      rebuild with: npm run tauri build"
    fail=1
fi

# R-13 / R-14: kokoro-en is a verified, patched copy. The patch adds session
# threading, fixes the 509 phoneme panic, and stops en_ipa.c (derived from
# GPL-3.0 espeak-ng) being compiled at all.
run "kokoro-en patched copy"  scripts/fetch-kokoro-en.sh --verify

# R-14: belt and braces on the above. Upstream never linked en_ipa.c, so its
# symbols have never been in a binary; this keeps it that way.
printf '  %-34s' "no espeak-derived C in binary"
# A Windows exe carries no symbol table: the names live in the .pdb beside
# it. Without one there is nothing to scan, and that must not read as ok.
pdb=target/release/textaudible_app.pdb
if [ ! -f "$bin" ]; then
    echo "SKIPPED (not built)"
elif [ "$windows" = 1 ] && [ ! -f "$pdb" ]; then
    echo "SKIPPED on Windows (no .pdb to scan)"
elif [ "$windows" = 1 ]; then
    if [ "$(grep -acE 'TextToPhonemes|TranslateWord|LookupDict2' "$pdb" || true)" != "0" ]; then
        echo "FAIL"
        echo "      espeak-derived symbols found in $pdb (C-1, R-14)"
        fail=1
    else
        echo "ok"
    fi
elif [ "$(nm "$bin" 2>/dev/null | grep -cE 'TextToPhonemes|TranslateWord|LookupDict2' || true)" != "0" ]; then
    echo "FAIL"
    echo "      espeak-derived symbols found in the release binary (C-1, R-14)"
    fail=1
else
    echo "ok"
fi

# C5: no user text in logs or temp files. Guards against a regression where the
# espeak subprocess path is reopened.
printf '  %-34s' "C5 espeak guard present"
if grep -rq "KOKORO_ESPEAK_NG" --include=*.rs . 2>/dev/null; then
    echo "ok"
else
    echo "FAIL"; echo "      guards::enforce_no_subprocess_g2p() missing"; fail=1
fi

echo
if [ "$fail" -eq 0 ]; then
    echo "  gate PASSED"
else
    echo "  gate FAILED" >&2
fi
exit "$fail"
