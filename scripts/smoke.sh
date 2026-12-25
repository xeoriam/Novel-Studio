#!/usr/bin/env bash
# Novel Studio GUI smoke test (v0.7.0 category 6) — process level.
#
# What this proves:
#   1. --version / --help / --doctor work without a GUI, exit codes sane
#   2. the GUI process starts headlessly (Xvfb), stays alive, and the
#      first-launch sample project 《雾港来信》 lands on disk in an
#      isolated NOVEL_STUDIO_HOME (nothing touches your real data)
#   3. a second launch does not re-seed (still exactly one project)
#
# What this does NOT prove (v0.5.0 lesson): that a window is really
# displayed on Wayland/Niri, IME works, or dragging feels right.
# Process-alive + sample-on-disk is a necessary, not sufficient,
# signal. Real-device items: docs/REGRESSION.md.
# Logic-layer equivalents (open sample / switch modules / edit-save /
# export / AI Diff Review accept+reject) run in `cargo test`
# (src/smoke_logic.rs).
#
# Requirements for the GUI part: Xvfb + a Vulkan ICD (real GPU driver
# or software lavapipe: Ubuntu `sudo apt install xvfb
# mesa-vulkan-drivers`). Without a Vulkan ICD the GPUI window never
# opens, the sample project never lands, and this script FAILS with
# that diagnosis — by design, it does not fake a pass.
# If Xvfb is absent but DISPLAY/WAYLAND_DISPLAY is set, the app is
# launched on your real session briefly (a window will appear).
#
# Usage: scripts/smoke.sh [path-to-binary]
#        NOVEL_STUDIO_BIN=... scripts/smoke.sh
#        NS_SMOKE_TIMEOUT=30 scripts/smoke.sh   # seconds to wait
#        NS_SMOKE_KEEP=1 scripts/smoke.sh       # keep temp dir
set -u

cd "$(dirname "$0")/.." || exit 1
ROOT="$PWD"

BIN="${1:-${NOVEL_STUDIO_BIN:-}}"
if [ -z "$BIN" ]; then
    if [ -x target/release/novel-studio ]; then BIN=target/release/novel-studio
    elif [ -x target/debug/novel-studio ]; then BIN=target/debug/novel-studio
    else
        echo "FAIL: no binary found (build first: cargo build --release, or pass a path)" >&2
        exit 1
    fi
fi
case "$BIN" in /*) ;; *) BIN="$ROOT/$BIN" ;; esac
[ -x "$BIN" ] || { echo "FAIL: binary not executable: $BIN" >&2; exit 1; }

TIMEOUT="${NS_SMOKE_TIMEOUT:-20}"
PASS=0; FAIL=0
ok()   { PASS=$((PASS+1)); echo "  ok   - $*"; }
bad()  { FAIL=$((FAIL+1)); echo "  FAIL - $*"; }
note() { echo "  note - $*"; }

TMP="$(mktemp -d /tmp/novel-studio-smoke.XXXXXX)"
export HOME="$TMP/home"
export NOVEL_STUDIO_HOME="$TMP/data"
mkdir -p "$HOME" "$NOVEL_STUDIO_HOME"
APP_PID=""; XVFB_PID=""
cleanup() {
    [ -n "$APP_PID" ] && kill "$APP_PID" 2>/dev/null
    [ -n "$XVFB_PID" ] && kill "$XVFB_PID" 2>/dev/null
    if [ "${NS_SMOKE_KEEP:-}" = "1" ] || [ "$FAIL" -gt 0 ]; then
        echo "smoke temp dir kept: $TMP"
    else
        rm -rf "$TMP"
    fi
}
trap cleanup EXIT

echo "== Novel Studio smoke: $BIN"
echo "   isolated HOME=$HOME NOVEL_STUDIO_HOME=$NOVEL_STUDIO_HOME"

# ---------- CLI checks (no GUI) ----------
echo "-- CLI"
EXPECTED_VERSION=""
if [ -f Cargo.toml ]; then
    EXPECTED_VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)"
fi
OUT="$("$BIN" --version 2>&1)"; RC=$?
if [ $RC -eq 0 ] && [ -n "$OUT" ]; then ok "--version: $OUT"; else bad "--version rc=$RC out=$OUT"; fi
if [ -n "$EXPECTED_VERSION" ]; then
    case "$OUT" in
        *"$EXPECTED_VERSION"*) ok "--version matches Cargo.toml ($EXPECTED_VERSION)" ;;
        *) bad "--version '$OUT' != Cargo.toml $EXPECTED_VERSION" ;;
    esac
fi
OUT="$("$BIN" --help 2>&1)"; RC=$?
if [ $RC -eq 0 ]; then
    case "$OUT" in *--doctor*) ok "--help mentions --doctor" ;; *) bad "--help missing --doctor" ;; esac
else bad "--help rc=$RC"; fi
OUT="$("$BIN" --doctor 2>&1)"; RC=$?
if [ $RC -eq 0 ]; then ok "--doctor exit 0 (warnings allowed)"
else bad "--doctor rc=$RC"; echo "$OUT" | sed 's/^/       /'; fi
"$BIN" --no-such-flag >/dev/null 2>&1; RC=$?
if [ $RC -eq 2 ]; then ok "unknown flag exits 2"; else bad "unknown flag rc=$RC (want 2)"; fi

# ---------- GUI launch (headless) ----------
echo "-- GUI launch"
DISPLAY_TO_USE=""
if command -v Xvfb >/dev/null 2>&1; then
    for n in 90 91 92 93 94 95 96 97 98 99; do
        if [ ! -e "/tmp/.X$n-lock" ]; then DISPLAY_TO_USE=":$n"; break; fi
    done
    if [ -n "$DISPLAY_TO_USE" ]; then
        Xvfb "$DISPLAY_TO_USE" -screen 0 1440x900x24 >"$TMP/xvfb.log" 2>&1 &
        XVFB_PID=$!
        sleep 1
        if kill -0 "$XVFB_PID" 2>/dev/null; then
            ok "Xvfb up on $DISPLAY_TO_USE"
        else
            bad "Xvfb failed to start"; sed 's/^/       /' "$TMP/xvfb.log"
            DISPLAY_TO_USE=""
        fi
    fi
fi
if [ -z "$DISPLAY_TO_USE" ]; then
    if [ -n "${WAYLAND_DISPLAY:-}" ] || [ -n "${DISPLAY:-}" ]; then
        note "no Xvfb; launching on your real session (window will appear briefly)"
        DISPLAY_TO_USE="${DISPLAY:-}"
    else
        bad "no Xvfb and no DISPLAY/WAYLAND_DISPLAY: cannot launch GUI"
        echo "== smoke: $PASS passed, $FAIL failed"
        exit 1
    fi
fi

sample_project_dir() {
    # First (only) project dir under the isolated data root, if seeded.
    local d
    for d in "$NOVEL_STUDIO_HOME"/Projects/*/; do
        [ -f "${d}project.json" ] && { printf '%s' "${d%/}"; return 0; }
    done
    return 1
}

launch_and_check() {
    local label="$1"
    if [ -n "$DISPLAY_TO_USE" ]; then
        DISPLAY="$DISPLAY_TO_USE" WAYLAND_DISPLAY= "$BIN" >"$TMP/app-$label.log" 2>&1 &
    else
        "$BIN" >"$TMP/app-$label.log" 2>&1 &
    fi
    APP_PID=$!
    local waited=0 proj=""
    while [ "$waited" -lt "$TIMEOUT" ]; do
        if ! kill -0 "$APP_PID" 2>/dev/null; then
            bad "$label: GUI process exited early (log follows)"
            sed 's/^/       /' "$TMP/app-$label.log"
            APP_PID=""; return 1
        fi
        proj="$(sample_project_dir || true)"
        [ -n "$proj" ] && break
        sleep 1; waited=$((waited+1))
    done
    if [ -z "$proj" ]; then
        bad "$label: sample project did not land within ${TIMEOUT}s (process alive: $(kill -0 "$APP_PID" 2>/dev/null && echo yes || echo no))"
        note "common cause: no Vulkan ICD (install mesa-vulkan-drivers for lavapipe, or run on a GPU machine); window never opens so first-launch seeding never runs"
        sed 's/^/       /' "$TMP/app-$label.log"
        kill "$APP_PID" 2>/dev/null; APP_PID=""; return 1
    fi
    ok "$label: sample project on disk after ~${waited}s: $proj"
    # Stay-alive check beyond first paint.
    sleep 3
    if kill -0 "$APP_PID" 2>/dev/null; then
        ok "$label: GUI process still alive after sample seeded"
    else
        bad "$label: GUI process died after seeding"
        sed 's/^/       /' "$TMP/app-$label.log"
        APP_PID=""; return 1
    fi
    kill "$APP_PID" 2>/dev/null
    wait "$APP_PID" 2>/dev/null
    APP_PID=""
    return 0
}

if launch_and_check "first-launch"; then
    PROJ="$(sample_project_dir)"
    for f in project.json project.db; do
        [ -f "$PROJ/$f" ] && ok "sample has $f" || bad "sample missing $f"
    done
    for d in Manuscript/Chinese Manuscript/English Exports Assets; do
        [ -d "$PROJ/$d" ] && ok "sample has $d/" || bad "sample missing $d/"
    done
    if grep -q "雾港来信" "$PROJ/project.json"; then ok "sample project is 《雾港来信》"
    else bad "project.json does not name 《雾港来信》"; fi
    N_MD="$(find "$PROJ/Manuscript" -name '*.md' | wc -l)"
    if [ "$N_MD" -ge 3 ]; then ok "sample manuscript files: $N_MD"
    else bad "sample manuscript files: $N_MD (want >=3)"; fi
fi

if launch_and_check "second-launch"; then
    N_PROJ="$(find "$NOVEL_STUDIO_HOME/Projects" -mindepth 1 -maxdepth 1 -type d | wc -l)"
    if [ "$N_PROJ" -eq 1 ]; then ok "second launch did not re-seed (1 project)"
    else bad "project count after second launch: $N_PROJ (want 1)"; fi
fi

echo "== smoke: $PASS passed, $FAIL failed"
note "process-alive + sample-on-disk does not prove Wayland window display / IME / drag feel; see docs/REGRESSION.md"
[ "$FAIL" -eq 0 ]
