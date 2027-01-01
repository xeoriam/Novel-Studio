#!/usr/bin/env bash
# Build a Novel Studio AppImage (v1.0 R-40).
# Requires: cargo build --release done, appimagetool on PATH
# (https://github.com/AppImage/appimagetool). Without appimagetool
# the AppDir is still assembled and verified; pass --appdir-only
# to stop there intentionally.
# Sandbox note: AppImage runs unsandboxed with full filesystem
# access, so Git/Restic/Ollama local integration works as in the
# tar.gz install. FUSE is required to run the .AppImage.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)"
BIN="target/release/novel-studio"
APPDIR="target/appimage/NovelStudio.AppDir"
[[ -x "$BIN" ]] || { echo "错误：先 cargo build --release" >&2; exit 1; }
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/novel-studio/icons" \
         "$APPDIR/usr/share/applications" "$APPDIR/usr/share/mime/packages"
cp "$BIN" "$APPDIR/usr/bin/novel-studio"
cp assets/icons/* "$APPDIR/usr/share/novel-studio/icons/"
cp assets/icons/pen-line.svg "$APPDIR/novel-studio.svg" 2>/dev/null || \
  cp assets/icons/book-open.svg "$APPDIR/novel-studio.svg"
sed -e 's|^Exec=.*|Exec=novel-studio|' -e 's|^Icon=.*|Icon=novel-studio|' \
    novel-studio.desktop > "$APPDIR/novel-studio.desktop"
cp "$APPDIR/novel-studio.desktop" "$APPDIR/usr/share/applications/"
cp packaging/novel-studio-mime.xml "$APPDIR/usr/share/mime/packages/"
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
exec "$HERE/usr/bin/novel-studio" "$@"
EOF
chmod +x "$APPDIR/AppRun" "$APPDIR/usr/bin/novel-studio"
"$APPDIR/usr/bin/novel-studio" --version
chmod -R a+rX "$APPDIR"
echo "AppDir 已组装并验证: $APPDIR"
if [[ "${1:-}" == "--appdir-only" ]]; then exit 0; fi
# APPIMAGETOOL may point at a downloaded appimagetool AppImage;
# --appimage-extract-and-run avoids needing FUSE (CI/VM friendly).
TOOL="${APPIMAGETOOL:-appimagetool}"
if ! command -v "$TOOL" >/dev/null 2>&1 && [[ ! -x "$TOOL" ]]; then
    echo "未找到 appimagetool：AppDir 已就绪，安装 appimagetool 后重跑本脚本即可生成 .AppImage。" >&2
    echo "（未生成 .AppImage 文件——如实标注，见 docs/DISTRIBUTION.md）" >&2
    exit 3
fi
if [[ "$TOOL" == *.AppImage || "$TOOL" == */appimagetool ]]; then
    ARCH=x86_64 "$TOOL" --appimage-extract-and-run "$APPDIR" "novel-studio-v${VERSION}-x86_64.AppImage"
else
    ARCH=x86_64 "$TOOL" "$APPDIR" "novel-studio-v${VERSION}-x86_64.AppImage"
fi
echo "已生成 novel-studio-v${VERSION}-x86_64.AppImage"
