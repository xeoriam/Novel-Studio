#!/usr/bin/env bash
# Novel Studio performance benchmark (v0.7.1).
#
# Generates a synthetic project in a temp directory (deleted afterwards
# unless NS_BENCH_KEEP=1), then measures, at the logic layer:
#   project open / full-text search (common, rare, miss) /
#   outliner data preparation / Markdown export / PDF export.
# The harness is the ignored Rust test `bench_synthetic_project`
# (src/store/backup.rs) because the crate is binary-only; this script
# is the supported entry point.
#
# Usage:
#   scripts/bench.sh
#   NS_BENCH_CHARS=500000 NS_BENCH_SCENES=500 scripts/bench.sh
#   PROFILE=debug scripts/bench.sh          # default: release
#   BENCH_OUT=/tmp/bench.json scripts/bench.sh
#
# Scale env (defaults: ~300k chars / 300 scenes / 30 chapters / 60
# characters): NS_BENCH_CHARS NS_BENCH_SCENES NS_BENCH_CHAPTERS
# NS_BENCH_CHARACTERS. Output: a Markdown table on stdout plus JSON
# written to $BENCH_OUT (default /tmp/novel-studio-bench.json) —
# nothing generated is left in the repository.
set -u
cd "$(dirname "$0")/.." || exit 1

export PATH="$HOME/.cargo/bin:$PATH"
PROFILE="${PROFILE:-release}"
BENCH_OUT="${BENCH_OUT:-/tmp/novel-studio-bench.json}"
export NS_BENCH_OUT="$BENCH_OUT"
export NS_BENCH_CHARS="${NS_BENCH_CHARS:-300000}"
export NS_BENCH_SCENES="${NS_BENCH_SCENES:-300}"
export NS_BENCH_CHAPTERS="${NS_BENCH_CHAPTERS:-30}"
export NS_BENCH_CHARACTERS="${NS_BENCH_CHARACTERS:-60}"

echo "== novel-studio bench (profile=$PROFILE chars=$NS_BENCH_CHARS scenes=$NS_BENCH_SCENES chapters=$NS_BENCH_CHAPTERS characters=$NS_BENCH_CHARACTERS)"
echo "   $(uname -srm) / $(nproc) cores / $(grep -m1 'model name' /proc/cpuinfo 2>/dev/null | cut -d: -f2- | sed 's/^ //')"

LOG="$(mktemp /tmp/novel-studio-bench.XXXXXX.log)"
trap 'rm -f "$LOG"' EXIT

if [ "$PROFILE" = "release" ]; then
    cargo test --release bench_synthetic_project -- --ignored --nocapture 2>&1 | tee "$LOG"
else
    cargo test bench_synthetic_project -- --ignored --nocapture 2>&1 | tee "$LOG"
fi
STATUS=${PIPESTATUS[0]}
if [ "$STATUS" -ne 0 ]; then
    echo "bench FAILED (cargo test exit $STATUS)" >&2
    exit "$STATUS"
fi
if ! grep -q '^BENCH_JSON=' "$LOG"; then
    echo "bench FAILED: no BENCH_JSON line in test output" >&2
    exit 1
fi
echo "== JSON: $BENCH_OUT"
cat "$BENCH_OUT"
echo "== writing-flow 300-scene exit-standard bench (v0.8.1)"
if [ "$PROFILE" = "release" ]; then
    cargo test --release bench_writing_flow_300 -- --ignored --nocapture 2>&1 | grep -E 'FLOW_JSON=|test result'
else
    cargo test bench_writing_flow_300 -- --ignored --nocapture 2>&1 | grep -E 'FLOW_JSON=|test result'
fi

echo "== v0.9.1 editing-depth benches (R-15 regex200 / R-25 checks300 / R-38 four tiers)"
for BENCH_TEST in bench_find_regex_200 bench_checks_300 bench_tiers_4scale; do
    if [ "$PROFILE" = "release" ]; then
        cargo test --release "$BENCH_TEST" -- --ignored --nocapture 2>&1 | grep -E 'REGEX200_JSON=|CHECKS_JSON=|TIER_JSON=|test result'
    else
        cargo test "$BENCH_TEST" -- --ignored --nocapture 2>&1 | grep -E 'REGEX200_JSON=|CHECKS_JSON=|TIER_JSON=|test result'
    fi
done
