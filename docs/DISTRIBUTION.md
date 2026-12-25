# 分发、更新与跨平台（R-40，v1.0）

## 发布形态

| 形态 | 状态 | 说明 |
|---|---|---|
| tar.gz 预编译包 | ✅ 随版交付 | 二进制+图标+README+许可+SBOM+install/uninstall+.desktop+docs |
| 源码包 | ✅ 随版交付 | src/assets/docs/scripts/packaging/.github/tests |
| install.sh --prefix | ✅ 实测 | `install.sh --prefix DIR` 装到 DIR/{bin,share}，uninstall 同参 |
| AppImage | ⚠ 脚本+AppDir 已验证 | `scripts/build-appimage.sh` 组装 AppDir 并验证 --version；生成 .AppImage 需 appimagetool，本环境无此工具，未产出 .AppImage 文件（如实标注） |
| Flatpak | ⚠ 清单已提供 | `packaging/org.novelstudio.NovelStudio.yml`；本环境无 flatpak-builder，未构建验证 |

## 沙箱与本机集成评估

- **AppImage**：无沙箱、全文件系统访问，Git/Restic/Ollama 本机集成与 tar.gz
  安装一致；运行需要 FUSE。
- **Flatpak**：清单给 `--filesystem=home`（项目数据可达）与 Wayland/X11、
  DRI、网络（仅本地 Ollama 端点用途）。宿主机 git/restic/ollama 二进制在
  沙箱内不可见（未授 flatpak-spawn --host），相关功能会如实显示「未安装」
  并给指引，不假装可用。需要完整本机集成时请用 tar.gz/AppImage。
- **tar.gz / --prefix**：无沙箱，集成最完整，推荐主力形态。

## 手动更新（不后台联网）

- 应用**不会**在后台联网检查或自动安装。检查入口：Professional「更新分发」
  页选择你从发布页下载的更新清单 JSON，或
  `novel-studio --check-update <清单.json>`。
- 清单格式：`{"version":"1.0.1","url":"…","sha256":"…","notes":"…"}`。
  检查结果给出变更说明、下载地址与应核对的 SHA256
  （`store::sha256_hex`/`verify_file_sha256`，纯 Rust 实现，测试向量覆盖）。
- **升级前备份**：Professional 页「升级前备份」把当前项目库 VACUUM INTO
  `backups/pre-update-<版本>-<时间>.db` 并写 update_log（迁移快照）。
- **回滚**：保留旧版本包，解压覆盖安装即可；用户数据在 `~/NovelStudio`
  不受安装/卸载影响。数据库回滚：关闭应用后把 pre-update/pre-migration
  备份拷回 `project.db`。
- 签名说明：当前发布未做代码签名；完整性靠发布页公布的 SHA256 核对。
  不要运行来源不明的包。

## 数据版本兼容

- 数据 schema 版本号写入 project_config（v1.0 为 **v10**），最小兼容 v1
  （所有历史 schema 向前迁移，迁移前自动备份 `backups/pre-migration-*.db`）。
- **降级保护**：更新版本写入的数据库（schema > 本版支持）在旧版中只读打开
  并明确提示，不迁移、不写入（单测覆盖）。
- 旧项目打开自动迁移，Markdown 正文逐字节不丢（既有迁移测试 + 本轮新表）。

## 桌面集成

- `.desktop`（含 zh_CN 注释/关键词、MimeType 关联 .novel 与 text/markdown）、
  `packaging/novel-studio-mime.xml`、Lucide 图标、bash/zsh/fish 命令补全
  （packaging/completions/，install.sh 自动安装）。
- 诊断：`novel-studio --doctor`（含 schema/对比度/更新策略摘要）与
  Professional 页图形化入口；`--contrast-audit`、`--check-update`。

## 跨平台差异（Windows/macOS 未真机）

Linux/Wayland（Niri）为首要平台。Windows/macOS **未真机验证**，已知差异点：

- **路径**：数据根默认 `~/NovelStudio`（`NOVEL_STUDIO_HOME` 可改）；Windows
  应改 `%USERPROFILE%\NovelStudio`，路径分隔与长路径需回归。
- **字体**：UI 依赖 Noto Sans/Serif SC 回退；Windows（微软雅黑/宋体）与
  macOS（苹方/宋体）字体名与 PDF 子集嵌入需单独验证。
- **输入法**：fcitx5 矩阵仅覆盖 Linux；Windows 微软拼音/macOS 系统输入法
  的组合事件路径未测。
- **系统工具**：Git/Restic/Ollama 命令路径与凭据存储各平台不同；当前走
  PATH 查找与系统凭据，Windows 需确认 .exe 后缀与凭据管理器行为。
- **窗口/缩放**：Wayland 缩放与标题栏逻辑不适用于 Win32/Cocoa。

## 许可与 SBOM

`LICENSE-NOTICE.md` + `SBOM.md`（scripts/sbom.sh 从 Cargo.lock 生成，
含全部传递依赖与许可证）随预编译包分发；Lucide 图标 ISC 许可随图标目录。
