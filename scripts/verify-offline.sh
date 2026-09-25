#!/usr/bin/env bash
#
# SRS NFR-3.1: prove the application does no network I/O.
#
# Method: run the product inside an empty network namespace and show it still
# works. This is stronger than a packet capture, which only shows that nothing
# happened to leave during the window you watched. Here there is nowhere for a
# packet to go, so anything that depended on the network would fail outright
# rather than fail quietly.
#
# Needs no root. `unshare -rn` uses an unprivileged user namespace, and
# --map-user keeps the process running as you rather than as namespace root,
# so the app sees the same home directory and the same model files it
# normally does.
#
# Run from a clean build:
#     cargo test --workspace --release --no-run
#     npm run tauri build -- --no-bundle
#     ./scripts/verify-offline.sh
set -uo pipefail

cd "$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

APP=target/release/textaudible-app
UID_NOW=$(id -u)
fail=0

echo "== C1 offline verification =="
echo

if ! unshare -rn true 2>/dev/null; then
    echo "  unprivileged user namespaces unavailable on this host."
    echo "  Cannot run this check. See docs/INSTALL.md for the tcpdump alternative."
    exit 2
fi

# 1. Control. If the namespace does not actually block egress then every
#    result below is meaningless, so establish that first.
echo "  [1/4] control: namespace blocks outbound TCP"
ctl=$(unshare -rn --map-user="$UID_NOW" bash -c \
    'timeout 5 bash -c "exec 3<>/dev/tcp/1.1.1.1/443"' 2>&1)
if echo "$ctl" | grep -qi 'unreachable\|refused\|timed out'; then
    echo "        ok  (${ctl##*: })"
else
    echo "        FAIL  the namespace is not isolating; results below prove nothing"
    exit 1
fi

# 2. The synthesis path, headless and assertable. real_engine loads the model
#    and synthesises; batch_real renders a script; lexicon and normalisation
#    cover the text pipeline. All of it with no route to anywhere.
# `cargo test --release` rebuilds the bin target without going through the Tauri
# pipeline, producing a textaudible-app with no frontend embedded: the same
# binary that once failed with "Could not connect to 127.0.0.1". Set it aside
# and put it back, so running this check never leaves a broken app behind.
echo "  [2/4] full test suite inside the namespace"
stash=""
if [ -x "$APP" ]; then
    stash=$(mktemp -u "${TMPDIR:-/tmp}/textaudible-app.XXXXXX")
    cp -p "$APP" "$stash"
fi
out=$(unshare -rn --map-user="$UID_NOW" \
    cargo test --workspace --release --offline 2>&1)
[ -n "$stash" ] && cp -p "$stash" "$APP" && rm -f "$stash"
if echo "$out" | grep -q 'FAILED\|error\[' ; then
    echo "        FAIL"
    echo "$out" | sed 's/^/          /' | tail -30
    fail=1
else
    echo "        ok  ($(echo "$out" | grep -c '^test .* ok$') tests passed)"
fi

# 3. The GUI, including the WebView. Nothing to assert on beyond "it did not
#    die", but a frontend reaching for a remote asset would stall or error here.
echo "  [3/4] app starts and stays up inside the namespace"
if [ ! -x "$APP" ]; then
    echo "        SKIPPED  ($APP not built: npm run tauri build -- --no-bundle)"
else
    unshare -rn --map-user="$UID_NOW" "$APP" >/dev/null 2>&1 &
    app_pid=$!
    sleep 20
    if kill -0 "$app_pid" 2>/dev/null; then
        echo "        ok  (alive after 20 s)"
        kill "$app_pid" 2>/dev/null
        wait "$app_pid" 2>/dev/null
    else
        echo "        FAIL  (exited inside the namespace)"
        fail=1
    fi
fi

# 4. Static half of the same claim: C1 is meant to be verifiable by reading
#    config, not by trusting behaviour. scripts/check.sh asserts this too; it
#    is repeated here so this script stands alone as the NFR-3.1 record.
echo "  [4/4] capabilities manifest grants no network permission"
netperm=$(grep -cE '"(http|shell|upload)[:-]' src-tauri/capabilities/*.json || true)
if [ "${netperm:-0}" = "0" ]; then
    echo "        ok  (no http, shell or upload permission)"
else
    echo "        FAIL  network-capable permission present"
    fail=1
fi

echo
if [ "$fail" = "0" ]; then
    echo "PASS. Record the run in docs/benchmarks/C1-network-evidence.md"
else
    echo "FAIL."
fi
exit "$fail"
