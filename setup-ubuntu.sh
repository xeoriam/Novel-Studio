#!/usr/bin/env bash
# Novel Studio — Ubuntu 一键准备检验环境（幂等，可重复运行）
#
# 做什么：
#   1. 检查 apt，安装 GPUI/Wayland 构建依赖与中文字体（缺失才装，已装跳过由 apt 处理）
#   2. 可选字体/驱动：有候选包才装，装不上只警告、不中断
#   3. 检查 fcitx5 中文输入法：只提示，不自动改你的输入法配置
#   4. cargo build --release，最后打印运行命令
#
# 包名核实（2026-12-23 在 Ubuntu 24.04.5 LTS noble 上用 apt-cache policy 实测）：
#   - fonts-inter / fonts-noto-cjk-extra / fonts-jetbrains-mono：noble 有候选包
#   - libasound2-dev：noble 仍有此名（运行时库改名为 libasound2t64，但 -dev 包名未变）
#   - libfreetype6-dev：noble 无候选包（旧名），必须用 libfreetype-dev
#   - libfontconfig1-dev：noble 有候选包（libfontconfig-dev 为同源新名）
# 若你的源里某个必需包没有候选，脚本会列出包名并退出，不会装一半神秘失败。
set -euo pipefail

cd "$(dirname "$0")"

log()  { printf '\n==> %s\n' "$*"; }
warn() { printf '警告: %s\n' "$*" >&2; }
die()  { printf '错误: %s\n' "$*" >&2; exit 1; }

command -v apt-get >/dev/null 2>&1 || die "未找到 apt-get，本脚本只适用于 Ubuntu/Debian。其他发行版请按 README 的依赖清单用对应包管理器安装。"

if [ "$(id -u)" -eq 0 ]; then
    SUDO=""
elif command -v sudo >/dev/null 2>&1; then
    SUDO="sudo"
else
    die "需要 root 或 sudo 才能安装系统包。"
fi

# 包是否有可安装候选（Candidate 不是 (none)）
has_candidate() {
    local cand
    cand="$(apt-cache policy "$1" 2>/dev/null | awk '/Candidate:/{print $2; exit}')"
    [ -n "$cand" ] && [ "$cand" != "(none)" ]
}

log "更新 apt 索引"
$SUDO apt-get update || die "apt-get update 失败：请检查网络与软件源后重试。"

REQUIRED=(
    build-essential pkg-config
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev
    libvulkan-dev libfontconfig1-dev libfreetype-dev libasound2-dev
    fonts-noto-cjk
)
OPTIONAL=(
    fonts-inter fonts-noto-cjk-extra fonts-jetbrains-mono
    # mesa-vulkan-drivers: lavapipe 软件 Vulkan，无 GPU 机器也能开窗口/
    # 跑无头冒烟；xvfb+ffmpeg: scripts/smoke.sh 与 screenshot.sh 需要
    mesa-vulkan-drivers xvfb ffmpeg
)

missing=()
for pkg in "${REQUIRED[@]}"; do
    has_candidate "$pkg" || missing+=("$pkg")
done
if [ "${#missing[@]}" -gt 0 ]; then
    die "以下必需包在当前软件源中没有可安装候选：${missing[*]}
请确认已启用 universe 源（sudo add-apt-repository universe 后重跑本脚本），或检查系统版本是否为 Ubuntu 24.04。"
fi

log "安装构建依赖与中文字体（已安装的会自动跳过）"
$SUDO apt-get install -y "${REQUIRED[@]}" \
    || die "必需包安装失败，请看上方 apt 输出处理后重跑本脚本（幂等）。"

log "安装可选字体/驱动（失败只警告，应用会自动回退系统字体）"
for pkg in "${OPTIONAL[@]}"; do
    if has_candidate "$pkg"; then
        $SUDO apt-get install -y "$pkg" || warn "可选包 $pkg 安装失败，已跳过。"
    else
        warn "可选包 $pkg 在当前源中无候选，已跳过。"
    fi
done

log "检查中文输入法 fcitx5（只提示，不自动配置）"
if command -v fcitx5 >/dev/null 2>&1; then
    echo "已检测到 fcitx5：$(command -v fcitx5)。请确保它已在你的桌面会话中运行，中文输入走 Wayland text-input 协议。"
else
    warn "未检测到 fcitx5，应用里可能无法输入中文。如需安装（Ubuntu 24.04 源中有 fcitx5 与 fcitx5-chinese-addons）："
    echo "    sudo apt install fcitx5 fcitx5-chinese-addons"
    echo "  安装后请自行用 im-config / 桌面设置启用，并重新登录会话；本脚本不替你改输入法配置。"
fi

log "检查 Rust 工具链"
if ! command -v cargo >/dev/null 2>&1; then
    # 常见 rustup 安装位置
    if [ -x "$HOME/.cargo/bin/cargo" ]; then
        export PATH="$HOME/.cargo/bin:$PATH"
    else
        die "未找到 cargo。请先安装 Rust stable 工具链：https://rustup.rs （装完重开终端或 source ~/.cargo/env 后重跑本脚本）。"
    fi
fi
cargo --version

log "构建 release 版本（首次构建较久，请耐心等待）"
# v0.6.0 起 Cargo.toml 已显式启用 gpui_platform 的 wayland+x11 特性，
# 普通 cargo build --release 即可在 Wayland/Niri 显示窗口，无需手动加 feature。
cargo build --release

cat <<'EOF'

构建完成。先自检环境，再运行：

    ./target/release/novel-studio --doctor
    ./target/release/novel-studio
    bash scripts/smoke.sh        # 可选：无头冒烟（需 xvfb + Vulkan ICD）

数据默认保存在 ~/NovelStudio/（可用环境变量 NOVEL_STUDIO_HOME 修改），
首次启动会自动创建示例项目《雾港来信》。
检验新功能：左侧导航 Knowledge 页 → 术语/专名管理（示例已预置 3 条）
→ 点「运行一致性检查」，应列出英文未译场景中的「灯塔 → lighthouse」等问题。
EOF
