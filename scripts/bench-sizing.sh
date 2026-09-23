#!/usr/bin/env bash
#
# Engine sizing matrix: CPU layout x engines x threads per engine.
#
# The dev laptop is a hybrid i7-1255U: CPUs 0-3 are two P-cores with
# hyperthreading, 4-11 are eight E-cores. "Four cores" can therefore mean very
# different machines, so two four-core layouts are measured:
#
#   e4     CPUs 4-7        four E-cores, the pessimistic 4-core laptop
#   mixed4 CPUs 0,2,4,5    two P-cores and two E-cores, a typical one
#   all12  CPUs 0-11       this laptop
#
# Passes alternate across configurations rather than repeating one config back
# to back, so thermal drift spreads evenly. Output lines are machine readable.
#
# Usage: scripts/bench-sizing.sh [passes] > bench-out/sizing.txt
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PASSES="${1:-2}"
cd "$ROOT"
cargo build -p textaudible --release --example sizing >&2
BIN="$ROOT/target/release/examples/sizing"

# Spinning was probed and made no difference, so it is left at the default.
four=(
    "1 default"
    "1 8"
    "2 default"
    "2 4"
)
twelve=(
    "1 default"
    "1 12"
    "2 default"
    "2 6"
    "3 4"
)

run() {
    local layout="$1" cpus="$2" cfg="$3"
    # shellcheck disable=SC2086
    # One failed configuration must not end the matrix.
    out=$(taskset -c "$cpus" "$BIN" $cfg 2>/dev/null | tail -1) || out="error=run-failed"
    echo "layout=$layout cpus=$cpus $out"
}

for pass in $(seq 1 "$PASSES"); do
    echo "# pass $pass $(date -Is)" >&2
    for cfg in "${four[@]}"; do
        run e4 4-7 "$cfg"
        run mixed4 0,2,4,5 "$cfg"
    done
    for cfg in "${twelve[@]}"; do
        run all12 0-11 "$cfg"
    done
done
