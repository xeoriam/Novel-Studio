# 发布前检查表（R-39，v0.9.1 起）

每轮发布逐项执行并在 TODO.md 记录结果；未执行/未通过如实标注，
不得以「应该没问题」代替证据。

## 代码与测试

- [ ] `cargo test` 全过，保留既有测试数（只增不减）；ignored 仅 bench 类
- [ ] `cargo build --release` 成功
- [ ] Wayland 特性证据：`cargo tree -i gpui_platform -f '{p} {f}'`
      输出含 `wayland,x11`
- [ ] `scripts/ci-checks.sh` 通过（图标/二进制/ldd/字体/desktop）
- [ ] `scripts/smoke.sh` 通过（--version/--doctor/Xvfb 存活/示例落盘；
      不证明 Wayland 显示/IME/拖拽，见 REGRESSION.md）
- [ ] `scripts/bench.sh` 复跑，四档/正则200/检查300 数据更新 docs/BENCH.md，
      超预算先查回归再改预算并注明原因

## 迁移与恢复演练

- [ ] 旧版本项目样本打开自动迁移：迁移前备份
      `backups/pre-migration-*.db` 生成，Markdown 逐字节不丢
- [ ] 迁移失败回滚演练（模拟失败后恢复迁移前备份，原项目不变）
- [ ] 备份恢复演练：临时目录校验 + 只读打开 + 报告（应用内一键演练）
- [ ] 只读 guard 覆盖本轮全部新写路径（测试证明）
- [ ] 故障注入：导出中断/网络断开/Ollama 超时/多实例抢占，
      原项目不变（src/fault_tests.rs）

## 安全与隐私

- [ ] 远程端点默认关闭，未显式配置不联网（测试证明）
- [ ] 密钥只存数据根目录 0600 文件，不入项目/日志/argv/导出
- [ ] AI 未经用户采纳不改稿；采纳前快照、偏移漂移拒绝
- [ ] 无模型时 AI/语义结果明确标不可用/未测，不伪造

## 打包

- [ ] 版本号一致：Cargo.toml / README / `--version` / install.sh
- [ ] 双包生成且旧包不覆盖：`novel-studio-vX.Y.Z-source.tar.gz`、
      `novel-studio-vX.Y.Z-linux-x86_64.tar.gz`
- [ ] 预编译包含二进制/图标/README/许可/install/uninstall/.desktop/
      docs（REGRESSION.md、BENCH.md、RELEASE-CHECKLIST.md）
- [ ] 临时 HOME 实测：install → `--version` → `--doctor` →
      uninstall 后用户数据保留
- [ ] TODO.md 勾选真实完成项，真机项留未勾；README 新增本轮章节，
      已知简化如实标注

## 真机（用户机器，未验不声称已验）

- [ ] Wayland 窗口显示、fcitx5 输入（本轮新字段全覆盖）
- [ ] 本轮功能手感与阅读器/Word/LibreOffice 打开导出文件
- [ ] Ollama/bge-m3 真实模型路径（候选/评测/语义检索）
- [ ] 清单见 docs/REGRESSION.md 本轮章节，逐项回报后勾选

## v1.0.0 执行记录（2026-12-25）

- [x] cargo test 全过（见 TODO/汇报：保留 191，新增 19，ignored 8 bench 类）
- [x] cargo build --release 成功；Wayland 证据 cargo tree 含 wayland,x11
- [x] scripts/ci-checks.sh、smoke.sh、bench.sh 复跑（结果见 docs/BENCH.md）
- [x] 迁移：旧项目样本自动迁移、pre-migration 备份、Markdown 不丢；
      降级打开新 schema 只读（单测）；只读 guard 覆盖本轮新写路径（单测）
- [x] 对比度审计 --contrast-audit 全过；手动更新检查不联网（单测+CLI）
- [x] 双包生成旧包不覆盖；临时 HOME install→--version 1.0.0→--doctor→
      uninstall 数据保留；install.sh --prefix 另测；AppDir 组装验证
      （.AppImage/Flatpak 因环境无工具未产出，如实标注）
- [ ] 真机项：见 docs/REGRESSION.md v1.0 章节（未验不勾）
