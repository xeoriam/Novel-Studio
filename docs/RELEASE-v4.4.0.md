# Novel Studio v4.4.0 发布说明（清仓与分发收口，V4 收官）

依据 docs/V4-大版本指导.md §4 v4.4 与
docs/V4.4.0-工程指导.md。零 schema 变更，功能不回退。

## 本版内容

- 遗留降级清仓登记：V2–V4 已知降级 26 项逐项定级
  （已清仓 5 / 接受降级 7 / 待真机 6 / 待后续版本 6 /
  不做 2），每项带证据与下一步；
  `novel-studio --closeout-report` 输出登记表，
  `--doctor` 带清仓计数。待真机项未回报不关闭。
- V4 全程真机验收卡 docs/V4-真机验收卡.md（A–I 编号，
  约 40 分钟一趟）。
- lint 棘轮门禁 scripts/lint-gate.sh 进 CI：clippy
  零 error（修 approx_constant）、warnings 与 fmt diff
  不超基线只许降、新文件逐个 rustfmt 干净。
  基线如实：clippy distinct warnings 157、fmt hunks 3205。
- epubcheck 进 CI：`--export-sample-epub` 生成样例 EPUB，
  CI 装 JRE + 官方 epubcheck 5.2.1 真校验。
- AppImage 真产出：appimagetool extract-and-run 实产
  并验证 --version 4.4.0（运行需 FUSE 或
  --appimage-extract-and-run）。
- Flatpak 清单结构断言进 ci-checks。

## 降级（如实）

- Flatpak 未构建（本环境无 flatpak-builder），清单随包。
- epubcheck 本机未跑（无 Java），CI job 真校验；
  本机样例 EPUB 结构断言通过。
- 截图基线待真机生成确认，无头截图不冒充。
- fmt/clippy 棘轮非全清零；真机清仓证据待验收卡编号回报。

## 验证（本机实跑 2027-01-01）

cargo test 300 passed / 8 ignored（基线 298 + closeout 2）；
release --version 4.4.0；gpui_platform 含 wayland,x11；
ci-checks 40/40；smoke 19/19（Xvfb 进程层，不证明
Wayland 窗口/IME/手感）；bench 四档预算内；
对比度审计 288 对全过；lint-gate PASS（clippy 零 error）；
--closeout-report / --export-sample-epub 实跑；
AppImage 实产 + --version 验证；临时 HOME 实测见交付记录。

## 附件与校验

- novel-studio-v4.4.0-linux-x86_64.tar.gz
  SHA256 `a0ea58fb7b79ecdf9c6104feef3daf194231671150f7bb80878d89c2e52f1ca5`
- novel-studio-v4.4.0-source.tar.gz
- novel-studio-v4.4.0-x86_64.AppImage
  SHA256 `9546eeb54fe511ae45f54da70ff31bc596d3dc898b12e117b95ccfb24bcee713`
- version.json（version 4.4.0 + 预编译包 SHA256）
