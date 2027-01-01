#!/usr/bin/env bash
# Novel Studio CI assertion checks (v0.7.0 category 6).
#
# Single source of truth: .github/workflows/ci.yml runs this exact
# script, and it can be run locally to reproduce CI failures:
#   cargo build --release && scripts/ci-checks.sh
#
# Asserts:
#   - gpui_platform compiled WITH wayland (+x11) features (cargo tree)
#     — the v0.5.0 "window never shows" bug must fail CI, not users
#   - Lucide SVG icons: assets/icons/*.svg >= 24, LICENSE present,
#     every file really is an <svg>
#   - release binary: --version matches Cargo.toml, ldd resolves all
#     libraries and includes libxcb / libxkbcommon / libxkbcommon-x11,
#     binary contains Wayland backend strings
#   - CJK font visible to fc-list (PDF export + UI need one)
#   - install/uninstall/smoke/screenshot scripts parse (bash -n),
#     .desktop entry present
#
# Usage: scripts/ci-checks.sh [path-to-binary]
set -u
cd "$(dirname "$0")/.." || exit 1
ROOT="$PWD"
BIN="${1:-target/release/novel-studio}"
case "$BIN" in /*) ;; *) BIN="$ROOT/$BIN" ;; esac

PASS=0; FAIL=0
ok()  { PASS=$((PASS+1)); echo "  ok   - $*"; }
bad() { FAIL=$((FAIL+1)); echo "  FAIL - $*"; }

echo "== ci-checks (binary: $BIN)"

# ---------- Wayland feature evidence ----------
echo "-- gpui_platform features (cargo tree)"
if command -v cargo >/dev/null 2>&1; then
    TREE="$(cargo tree -i gpui_platform -f '{p} {f}' 2>/dev/null | head -1)"
    echo "       $TREE"
    case "$TREE" in
        *wayland*) ok "gpui_platform built with wayland feature" ;;
        *) bad "gpui_platform WITHOUT wayland feature (v0.5.0 window bug): $TREE" ;;
    esac
    case "$TREE" in
        *x11*) ok "gpui_platform built with x11 fallback" ;;
        *) bad "gpui_platform without x11 fallback: $TREE" ;;
    esac
else
    bad "cargo not on PATH; cannot verify Wayland feature"
fi

# ---------- Icons ----------
echo "-- Lucide icons"
N_SVG="$(find assets/icons -maxdepth 1 -name '*.svg' | wc -l)"
if [ "$N_SVG" -ge 24 ]; then ok "assets/icons SVG count: $N_SVG (>= 24)"
else bad "assets/icons SVG count: $N_SVG (want >= 24)"; fi
if [ -f assets/icons/LICENSE-lucide.txt ]; then ok "assets/icons/LICENSE-lucide.txt present"
else bad "assets/icons/LICENSE-lucide.txt missing"; fi
NOT_SVG=0
for f in assets/icons/*.svg; do
    grep -q '<svg' "$f" || { NOT_SVG=$((NOT_SVG+1)); echo "       not an svg: $f"; }
done
if [ "$NOT_SVG" -eq 0 ]; then ok "every icon file contains <svg"
else bad "$NOT_SVG icon file(s) are not SVG"; fi

# ---------- Binary ----------
echo "-- binary"
if [ -x "$BIN" ]; then ok "binary executable: $BIN"
else bad "binary missing/not executable: $BIN (cargo build --release first)"; fi
if [ -x "$BIN" ]; then
    EXPECTED="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)"
    OUT="$("$BIN" --version 2>&1)"
    case "$OUT" in
        *"$EXPECTED"*) ok "--version matches Cargo.toml: $OUT" ;;
        *) bad "--version '$OUT' != Cargo.toml $EXPECTED" ;;
    esac
    if command -v ldd >/dev/null 2>&1; then
        LDD="$(ldd "$BIN" 2>&1)"
        echo "$LDD" | sed 's/^/       ldd: /'
        case "$LDD" in
            *"not found"*) bad "ldd has unresolved libraries" ;;
            *) ok "ldd: all libraries resolve" ;;
        esac
        for lib in libxcb.so libxkbcommon.so libxkbcommon-x11.so; do
            case "$LDD" in
                *"$lib"*) ok "ldd includes $lib" ;;
                *) bad "ldd missing $lib" ;;
            esac
        done
    else
        bad "ldd not available; cannot check binary dependencies"
    fi
    if command -v strings >/dev/null 2>&1; then
        N_WL="$(strings "$BIN" | grep -ci wayland || true)"
        if [ "$N_WL" -gt 0 ]; then ok "binary contains Wayland backend strings ($N_WL hits)"
        else bad "binary has no Wayland strings (backend not compiled in?)"; fi
    else
        echo "  note - strings not available; skipped Wayland string check"
    fi
fi

# ---------- Fonts ----------
echo "-- CJK font"
if command -v fc-list >/dev/null 2>&1; then
    ZH="$(fc-list :lang=zh family 2>/dev/null | head -3)"
    if [ -n "$ZH" ]; then
        ok "fc-list sees CJK fonts:"; echo "$ZH" | sed 's/^/       /'
    else
        bad "fc-list sees no CJK font (Ubuntu: sudo apt install fonts-noto-cjk)"
    fi
else
    echo "  note - fc-list not available; font check skipped (warning only)"
fi

# ---------- Scripts / desktop entry ----------
echo "-- scripts & desktop entry"
for s in install.sh uninstall.sh setup-ubuntu.sh scripts/smoke.sh scripts/screenshot.sh scripts/ci-checks.sh scripts/build-appimage.sh scripts/sbom.sh scripts/bench.sh scripts/lint-gate.sh; do
    if [ -f "$s" ] && bash -n "$s"; then ok "bash -n $s"
    else bad "bash -n $s failed or file missing"; fi
done
if [ -f novel-studio.desktop ] && grep -q '^Exec=' novel-studio.desktop; then
    ok "novel-studio.desktop present with Exec="
else
    bad "novel-studio.desktop missing or has no Exec="
fi

# ---------- v1.0 packaging / a11y ----------
echo "-- v1.0 packaging"
for f in SBOM.md packaging/novel-studio-mime.xml packaging/org.novelstudio.NovelStudio.yml packaging/completions/novel-studio.bash docs/ACCESSIBILITY.md docs/DISTRIBUTION.md; do
    if [ -f "$f" ]; then ok "present: $f"; else bad "missing: $f"; fi
done
if [ -x "$BIN" ]; then
    if "$BIN" --contrast-audit >/dev/null 2>&1; then ok "--contrast-audit passes (AA >= 4.5:1)"
    else bad "--contrast-audit failed"; fi
fi

# ---------- v4.4 closeout / distribution ----------
echo "-- v4.4 closeout"
for f in docs/V4.4.0-工程指导.md docs/V4-真机验收卡.md scripts/lint-baseline.txt scripts/lint-clean-files.txt; do
    if [ -f "$f" ]; then ok "present: $f"; else bad "missing: $f"; fi
done
# Flatpak manifest structural assertions (not a build: no
# flatpak-builder here, see docs/DISTRIBUTION.md).
for key in "app-id: org.novelstudio.NovelStudio" "runtime:" "command: novel-studio" "--socket=wayland"; do
    if grep -qF -- "$key" packaging/org.novelstudio.NovelStudio.yml; then
        ok "flatpak manifest has: $key"
    else
        bad "flatpak manifest missing: $key"
    fi
done
if [ -x "$BIN" ]; then
    if "$BIN" --closeout-report | grep -q "清仓登记"; then
        ok "--closeout-report prints registry"
    else
        bad "--closeout-report failed"
    fi
fi

echo "== ci-checks: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
