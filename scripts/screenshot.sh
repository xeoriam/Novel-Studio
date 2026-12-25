#!/usr/bin/env bash
# Novel Studio screenshot regression framework (v0.7.0 category 6).
#
# Captures key pages under Xvfb with ffmpeg x11grab and diffs them
# against baselines in tests/screenshots/baseline/.
#
# Honest limits — read before trusting a green run:
#   * This is X11/Xvfb (+ software Vulkan/lavapipe on GPU-less
#     machines), NOT Wayland/Niri on a real GPU. Fonts, theme
#     (Auto follows the session), scaling and rendering can differ
#     from the user's machine. A baseline generated here proves
#     "UI still renders and looks like this under Xvfb", nothing
#     about the real desktop. Generate/confirm baselines on a
#     machine with GPU/Wayland before treating diffs as regressions.
#   * On a machine with no Vulkan ICD at all the GPUI window never
#     opens and captures are black. This script DETECTS black
#     frames and reports them as failures — it never reports a
#     black capture as a pass.
#   * Only the Dashboard (first page) is captured without input
#     automation. If xdotool is installed, Ctrl+2..8 / Ctrl+, are
#     sent to also capture manuscript/characters/world/plot/
#     timeline/knowledge/ai/settings; without xdotool those pages
#     are reported as not captured, not silently skipped.
#
# Usage:
#   scripts/screenshot.sh [--dry-run] [binary]
#   scripts/screenshot.sh --update-baseline [binary]  # write baselines
#   NS_SHOT_PAGES="dashboard manuscript" scripts/screenshot.sh
#   NS_SHOT_THRESHOLD=2.0   # max mean-abs-diff (0-255) to pass
#   NS_SHOT_PIXEL_PCT=1.0   # max % pixels differing by >16 to pass
#
# Exit codes: 0 = all captured pages within threshold of baseline
#             1 = black frame / diff over threshold / capture error
#             2 = captured fine but NO baseline to compare (not a pass)
#             3 = --dry-run (plan printed, nothing captured)
set -u
cd "$(dirname "$0")/.." || exit 1
ROOT="$PWD"

DRY_RUN=0; UPDATE=0; BIN=""
for arg in "$@"; do
    case "$arg" in
        --dry-run) DRY_RUN=1 ;;
        --update-baseline) UPDATE=1 ;;
        -h|--help) sed -n '2,40p' "$0"; exit 0 ;;
        *) BIN="$arg" ;;
    esac
done
if [ -z "$BIN" ]; then
    if [ -x target/release/novel-studio ]; then BIN=target/release/novel-studio
    elif [ -x target/debug/novel-studio ]; then BIN=target/debug/novel-studio
    else BIN=target/release/novel-studio; fi
fi
case "$BIN" in /*) ;; *) BIN="$ROOT/$BIN" ;; esac

BASELINE_DIR="${NS_SHOT_BASELINE_DIR:-$ROOT/tests/screenshots/baseline}"
OUT_DIR="${NS_SHOT_OUT_DIR:-$ROOT/tests/screenshots/out}"
PAGES="${NS_SHOT_PAGES:-dashboard manuscript characters world plot timeline knowledge ai settings}"
THRESHOLD="${NS_SHOT_THRESHOLD:-2.0}"
PIXEL_PCT="${NS_SHOT_PIXEL_PCT:-1.0}"
WIDTH=1440; HEIGHT=900

page_key() { # Ctrl+<key> per Module::from_shortcut_key; settings = Ctrl+,
    case "$1" in
        dashboard) echo 1 ;; manuscript) echo 2 ;; characters) echo 3 ;;
        world) echo 4 ;; plot) echo 5 ;; timeline) echo 6 ;;
        knowledge) echo 7 ;; ai) echo 8 ;; settings) echo comma ;;
        *) echo "" ;;
    esac
}

echo "== screenshot regression"
echo "   binary:    $BIN"
echo "   baseline:  $BASELINE_DIR"
echo "   output:    $OUT_DIR"
echo "   pages:     $PAGES"
echo "   threshold: mean-abs-diff <= $THRESHOLD and differing pixels <= $PIXEL_PCT%"
for tool in Xvfb ffmpeg python3; do
    if command -v "$tool" >/dev/null 2>&1; then echo "   tool ok:   $tool"
    else echo "   tool MISSING: $tool"; fi
done
if command -v xdotool >/dev/null 2>&1; then echo "   tool ok:   xdotool (page switching enabled)"
else echo "   tool absent: xdotool (only dashboard capturable)"; fi
ls /usr/share/vulkan/icd.d/*.json >/dev/null 2>&1 \
    && echo "   vulkan ICD: present ($(ls /usr/share/vulkan/icd.d/ | tr '\n' ' '))" \
    || echo "   vulkan ICD: NONE found — window likely never opens, captures will be black (reported, not passed)"

if [ "$DRY_RUN" = 1 ]; then
    echo "-- dry-run: would start Xvfb ${WIDTH}x${HEIGHT}, launch app with isolated"
    echo "   NOVEL_STUDIO_HOME, wait for sample project, capture pages [$PAGES],"
    echo "   black-frame check each capture, diff vs $BASELINE_DIR/<page>.png,"
    echo "   write report to $OUT_DIR/report.txt. Nothing captured."
    exit 3
fi

for tool in Xvfb ffmpeg python3; do
    command -v "$tool" >/dev/null 2>&1 || { echo "FAIL: $tool not installed" >&2; exit 1; }
done
[ -x "$BIN" ] || { echo "FAIL: binary not executable: $BIN (cargo build --release first)" >&2; exit 1; }

mkdir -p "$OUT_DIR" "$BASELINE_DIR"
TMP="$(mktemp -d /tmp/novel-studio-shot.XXXXXX)"
export HOME="$TMP/home" NOVEL_STUDIO_HOME="$TMP/data"
mkdir -p "$HOME" "$NOVEL_STUDIO_HOME"
APP_PID=""; XVFB_PID=""
cleanup() {
    [ -n "$APP_PID" ] && kill "$APP_PID" 2>/dev/null
    [ -n "$XVFB_PID" ] && kill "$XVFB_PID" 2>/dev/null
    rm -rf "$TMP"
}
trap cleanup EXIT

DISP=""
for n in 90 91 92 93 94 95 96 97 98 99; do
    [ -e "/tmp/.X$n-lock" ] || { DISP=":$n"; break; }
done
[ -n "$DISP" ] || { echo "FAIL: no free X display :90-:99" >&2; exit 1; }
Xvfb "$DISP" -screen 0 ${WIDTH}x${HEIGHT}x24 >"$TMP/xvfb.log" 2>&1 &
XVFB_PID=$!
sleep 1
DISPLAY="$DISP" WAYLAND_DISPLAY= "$BIN" >"$TMP/app.log" 2>&1 &
APP_PID=$!

# Wait for first-launch sample (window opened + app initialized).
WAITED=0
while [ "$WAITED" -lt 25 ]; do
    kill -0 "$APP_PID" 2>/dev/null || { echo "FAIL: app exited early"; cat "$TMP/app.log"; exit 1; }
    ls "$NOVEL_STUDIO_HOME"/Projects/*/project.json >/dev/null 2>&1 && break
    sleep 1; WAITED=$((WAITED+1))
done
if ! ls "$NOVEL_STUDIO_HOME"/Projects/*/project.json >/dev/null 2>&1; then
    echo "FAIL: sample project never landed (window probably never opened;"
    echo "      check Vulkan ICD: install mesa-vulkan-drivers or use a GPU machine)"
    cat "$TMP/app.log"
    exit 1
fi
sleep 3 # first paint settle

# Pixel stats / diff via ffmpeg rawvideo + python3 stdlib (no PIL).
stats_py() { # $1=png -> "mean nonzero_pct"
    ffmpeg -v error -i "$1" -vf format=gray -f rawvideo - 2>/dev/null | python3 -c '
import sys
d = sys.stdin.buffer.read()
if not d: print("0 0"); raise SystemExit
mean = sum(d) / len(d)
nz = 100.0 * sum(1 for b in d if b > 8) / len(d)
print(f"{mean:.2f} {nz:.2f}")'
}
diff_py() { # $1=baseline $2=capture -> "mean_abs_diff differing_pct" or "size-mismatch"
    python3 - "$1" "$2" <<'PYEOF'
import subprocess, sys
def raw(p):
    return subprocess.run(["ffmpeg","-v","error","-i",p,"-vf","format=gray",
                           "-f","rawvideo","-"], capture_output=True).stdout
a, b = raw(sys.argv[1]), raw(sys.argv[2])
if not a or len(a) != len(b):
    print("size-mismatch"); raise SystemExit
diffs = [abs(x-y) for x, y in zip(a, b)]
print(f"{sum(diffs)/len(diffs):.3f} {100.0*sum(1 for d in diffs if d>16)/len(diffs):.3f}")
PYEOF
}

REPORT="$OUT_DIR/report.txt"
{
    echo "screenshot report $(date -u +%Y-%m-%dT%H:%M:%SZ) binary=$BIN display=$DISP ${WIDTH}x${HEIGHT}"
    echo "environment: Xvfb/X11 software rendering; NOT Wayland/GPU real-device proof"
} > "$REPORT"

RESULT=0
for page in $PAGES; do
    key="$(page_key "$page")"
    if [ "$page" != dashboard ]; then
        if command -v xdotool >/dev/null 2>&1 && [ -n "$key" ]; then
            DISPLAY="$DISP" xdotool key "ctrl+$key" 2>/dev/null
            sleep 2
        else
            echo "  SKIP $page: no xdotool for page switching (not captured, not a pass)" | tee -a "$REPORT"
            continue
        fi
    fi
    shot="$OUT_DIR/$page.png"
    if ! DISPLAY="$DISP" ffmpeg -y -loglevel error -f x11grab \
            -video_size ${WIDTH}x${HEIGHT} -i "$DISP" -frames:v 1 "$shot"; then
        echo "  FAIL $page: ffmpeg capture failed" | tee -a "$REPORT"; RESULT=1; continue
    fi
    read -r mean nz <<EOF
$(stats_py "$shot")
EOF
    # Black-frame detection: a rendered UI is never ~all-black.
    if python3 -c "import sys; sys.exit(0 if float('$nz') < 1.0 else 1)"; then
        echo "  FAIL $page: BLACK frame (mean=$mean nonzero=${nz}%) — window did not render; not a pass" | tee -a "$REPORT"
        RESULT=1; continue
    fi
    echo "  captured $page: $shot (mean=$mean nonzero=${nz}%)" | tee -a "$REPORT"
    base="$BASELINE_DIR/$page.png"
    if [ "$UPDATE" = 1 ]; then
        cp "$shot" "$base"
        echo "  baseline updated: $base (confirm on GPU/Wayland machine before trusting)" | tee -a "$REPORT"
        continue
    fi
    if [ ! -f "$base" ]; then
        echo "  NO-BASELINE $page: captured OK but nothing to compare (exit 2, not a pass;" | tee -a "$REPORT"
        echo "              generate with --update-baseline on a GPU/Wayland machine)" | tee -a "$REPORT"
        [ "$RESULT" = 0 ] && RESULT=2
        continue
    fi
    read -r mad pct <<EOF
$(diff_py "$base" "$shot")
EOF
    if [ "$mad" = "size-mismatch" ]; then
        echo "  FAIL $page: size mismatch vs baseline" | tee -a "$REPORT"; RESULT=1; continue
    fi
    if python3 -c "import sys; sys.exit(0 if float('$mad') <= float('$THRESHOLD') and float('$pct') <= float('$PIXEL_PCT') else 1)"; then
        echo "  PASS $page: mean-abs-diff=$mad differing=${pct}%" | tee -a "$REPORT"
    else
        echo "  FAIL $page: mean-abs-diff=$mad (<= $THRESHOLD) differing=${pct}% (<= $PIXEL_PCT%)" | tee -a "$REPORT"
        RESULT=1
    fi
done

echo "report: $REPORT (exit $RESULT)"
exit "$RESULT"
