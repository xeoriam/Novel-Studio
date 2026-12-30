#!/usr/bin/env bash
# Novel Studio v3.1.0 — uninstaller. Removes only what install.sh
# placed under the prefix (default ~/.local; --prefix DIR to match
# a custom install). NEVER deletes user data ~/NovelStudio.
set -euo pipefail
if [[ -z "${HOME:-}" ]]; then
    echo "错误：HOME 未设置，已中止，未删除任何文件。" >&2; exit 1
fi
PREFIX="$HOME/.local"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix) [[ $# -ge 2 ]] || { echo "错误：--prefix 需要目录" >&2; exit 2; }
                  PREFIX="$2"; shift 2 ;;
        --prefix=*) PREFIX="${1#--prefix=}"; shift ;;
        -h|--help) echo "用法: uninstall.sh [--prefix DIR]"; exit 0 ;;
        *) echo "未知参数: $1" >&2; exit 2 ;;
    esac
done
case "$PREFIX" in /*) ;; *) PREFIX="$PWD/$PREFIX" ;; esac
rm -f "$PREFIX/bin/novel-studio"
rm -f "$PREFIX/share/applications/novel-studio.desktop"
rm -f "$PREFIX/share/mime/packages/novel-studio-mime.xml"
rm -f "$PREFIX/share/bash-completion/completions/novel-studio"
rm -f "$PREFIX/share/zsh/site-functions/_novel-studio"
rm -f "$PREFIX/share/fish/vendor_completions.d/novel-studio.fish"
rm -rf "$PREFIX/share/novel-studio"
command -v update-desktop-database >/dev/null 2>&1 && \
    update-desktop-database "$PREFIX/share/applications" || true
echo "Novel Studio 已卸载（prefix: $PREFIX）。"
echo "未删除你的数据：~/NovelStudio（小说项目与原稿）保持原样。"
