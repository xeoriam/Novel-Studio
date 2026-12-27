#!/usr/bin/env bash
# Novel Studio v1.2.0 — user-local installer (no sudo required).
# Default: ~/.local/{bin,share}. Custom: install.sh --prefix DIR
# installs DIR/bin, DIR/share/novel-studio, DIR/share/applications.
# Safe to re-run (idempotent). Never touches user data ~/NovelStudio.
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="$HOME/.local"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix)
            [[ $# -ge 2 ]] || { echo "错误：--prefix 需要目录参数" >&2; exit 2; }
            PREFIX="$2"; shift 2 ;;
        --prefix=*) PREFIX="${1#--prefix=}"; shift ;;
        -h|--help)
            echo "用法: install.sh [--prefix DIR]  # 默认 ~/.local"; exit 0 ;;
        *) echo "未知参数: $1（用法: install.sh [--prefix DIR]）" >&2; exit 2 ;;
    esac
done
# Resolve relative prefix against the caller's cwd.
case "$PREFIX" in /*) ;; *) PREFIX="$PWD/$PREFIX" ;; esac

BIN_SRC="$SCRIPT_DIR/novel-studio"
ICONS_SRC="$SCRIPT_DIR/assets/icons"
DESKTOP_SRC="$SCRIPT_DIR/novel-studio.desktop"
BIN_DIR="$PREFIX/bin"
BIN_DST="$BIN_DIR/novel-studio"
SHARE_DIR="$PREFIX/share/novel-studio"
ICONS_DST="$SHARE_DIR/icons"
APPS_DIR="$PREFIX/share/applications"
DESKTOP_DST="$APPS_DIR/novel-studio.desktop"
MIME_DIR="$PREFIX/share/mime/packages"
ICON_FILE="$ICONS_DST/pen-line.svg"
[[ -f "$ICONS_SRC/pen-line.svg" ]] || ICON_FILE="$ICONS_DST/book-open.svg"

for f in "$BIN_SRC" "$DESKTOP_SRC"; do
    [[ -f "$f" ]] || { echo "错误：未找到 $f，请完整解压预编译包后重试。" >&2; exit 1; }
done
[[ -d "$ICONS_SRC" ]] || { echo "错误：未找到图标目录 $ICONS_SRC" >&2; exit 1; }

mkdir -p "$BIN_DIR" "$ICONS_DST" "$APPS_DIR" "$MIME_DIR"
cp -f "$BIN_SRC" "$BIN_DST"; chmod +x "$BIN_DST"
cp -f "$ICONS_SRC"/* "$ICONS_DST"/
sed -e "s|^Exec=.*|Exec=$BIN_DST|" -e "s|^Icon=.*|Icon=$ICON_FILE|" \
    "$DESKTOP_SRC" > "$DESKTOP_DST.tmp"
mv -f "$DESKTOP_DST.tmp" "$DESKTOP_DST"
# MIME association (.novel project packages / Markdown, optional)
if [[ -f "$SCRIPT_DIR/packaging/novel-studio-mime.xml" ]]; then
    cp -f "$SCRIPT_DIR/packaging/novel-studio-mime.xml" "$MIME_DIR/"
    command -v update-mime-database >/dev/null 2>&1 && \
        update-mime-database "$PREFIX/share/mime" || true
fi
# Shell completions (best effort, user dirs)
for pair in "bash:$PREFIX/share/bash-completion/completions/novel-studio" \
            "zsh:$PREFIX/share/zsh/site-functions/_novel-studio" \
            "fish:$PREFIX/share/fish/vendor_completions.d/novel-studio.fish"; do
    shell_name="${pair%%:*}"; dst="${pair#*:}"
    src="$SCRIPT_DIR/packaging/completions/novel-studio.$shell_name"
    if [[ -f "$src" ]]; then
        mkdir -p "$(dirname "$dst")"; cp -f "$src" "$dst"
    fi
done
command -v update-desktop-database >/dev/null 2>&1 && \
    update-desktop-database "$APPS_DIR" || true

echo "Novel Studio v1.2.0 安装完成（prefix: $PREFIX）："
echo "  程序：    $BIN_DST"
echo "  图标：    $ICONS_DST/"
echo "  启动器：  $DESKTOP_DST"
echo
echo "运行方式："
echo "  $BIN_DST            # 启动图形界面（也可从应用菜单启动）"
echo "  $BIN_DST --doctor   # 环境自检"
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) echo; echo "提示：$BIN_DIR 不在 PATH 中，可把 export PATH=\"$BIN_DIR:\$PATH\" 加入 ~/.bashrc。" ;;
esac
