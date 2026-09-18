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

echo "== TextAudible gate =="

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
if cargo tree --workspace --all-features 2>/dev/null | grep -iqE 'espeak|piper-phonemize'; then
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
