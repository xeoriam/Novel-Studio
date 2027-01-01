#!/usr/bin/env bash
# Novel Studio lint ratchet gate (v4.4.0 closeout).
#
# The codebase is not rustfmt/clippy-clean historically (see
# docs/V4.4.0-工程指导.md §0), so a zero-warning gate would be
# permanently red without catching regressions. Instead:
#   - clippy must have ZERO errors (deny-level lints fail);
#   - clippy warning count must not exceed the baseline;
#   - rustfmt diff hunk count must not exceed the baseline;
#   - files listed in scripts/lint-clean-files.txt (new/changed
#     files from v4.4 on) must be individually rustfmt-clean.
# Baselines only ever go down: when a cleanup lands, lower the
# numbers in scripts/lint-baseline.txt in the same commit.
set -u
cd "$(dirname "$0")/.." || exit 1
export PATH="$HOME/.cargo/bin:$PATH"

# shellcheck disable=SC1091
. scripts/lint-baseline.txt
FAIL=0

echo "== lint-gate (clippy warnings <= $CLIPPY_WARNINGS_MAX, fmt hunks <= $FMT_HUNKS_MAX)"

if ! command -v cargo >/dev/null 2>&1; then
    echo "FAIL - cargo not on PATH"
    exit 1
fi

# ---------- clippy: zero errors + warning ratchet ----------
CLIPPY_OUT="$(cargo clippy --all-targets 2>&1)"
CLIPPY_RC=$?
# Count distinct warning sites (duplicates across bin/test deduped
# by location line).
WARN_COUNT="$(printf '%s\n' "$CLIPPY_OUT" | grep -E '^warning: ' | sort -u | wc -l)"
ERR_COUNT="$(printf '%s\n' "$CLIPPY_OUT" | grep -cE '^error(\[|:)' || true)"
echo "clippy: exit=$CLIPPY_RC errors=$ERR_COUNT distinct-warnings=$WARN_COUNT (baseline $CLIPPY_WARNINGS_MAX)"
if [ "$ERR_COUNT" -ne 0 ]; then
    printf '%s\n' "$CLIPPY_OUT" | grep -A6 -E '^error(\[|:)' | head -40
    echo "FAIL - clippy has $ERR_COUNT error(s); deny-level lints must stay zero"
    FAIL=1
fi
if [ "$WARN_COUNT" -gt "$CLIPPY_WARNINGS_MAX" ]; then
    echo "FAIL - clippy warnings grew: $WARN_COUNT > $CLIPPY_WARNINGS_MAX (fix or justify+lower elsewhere)"
    FAIL=1
else
    echo "ok   - clippy warnings within baseline"
fi

# ---------- fmt: hunk ratchet + clean-files list ----------
FMT_HUNKS="$(cargo fmt --check 2>/dev/null | grep -c '^Diff in' || true)"
echo "fmt: diff-hunks=$FMT_HUNKS (baseline $FMT_HUNKS_MAX)"
if [ "$FMT_HUNKS" -gt "$FMT_HUNKS_MAX" ]; then
    echo "FAIL - rustfmt diff hunks grew: $FMT_HUNKS > $FMT_HUNKS_MAX"
    FAIL=1
else
    echo "ok   - fmt hunks within baseline"
fi
while IFS= read -r f; do
    case "$f" in ''|'#'*) continue ;; esac
    if rustfmt --edition 2024 --check "$f" >/dev/null 2>&1; then
        echo "ok   - rustfmt-clean: $f"
    else
        echo "FAIL - not rustfmt-clean: $f (run rustfmt --edition 2024 $f)"
        FAIL=1
    fi
done < scripts/lint-clean-files.txt

if [ "$FAIL" -eq 0 ]; then
    echo "== lint-gate: PASS"
else
    echo "== lint-gate: FAIL"
fi
exit "$FAIL"
