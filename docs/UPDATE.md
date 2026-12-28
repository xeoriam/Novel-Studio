# 自动更新提醒与发布说明（v2.1.0）

## 用户侧行为

- 每次打开 Novel Studio 时，后台线程发**一个**版本 GET 请求
  （连接超时 3 秒、读取超时 5 秒），不阻塞启动、不影响写作。
- 有严格更新的版本：弹 toast 提醒，状态栏出现
  「⬆ 新版本 X.Y.Z · 打开下载页」，点它用系统浏览器打开下载页；
  Professional「更新分发」页可看变更说明、跳过此版。
- 没网、超时、DNS 失败、更新源 404/格式异常：**一律静默**，
  不弹窗、不刷状态栏。
- **只提醒，不自动下载、不自动安装。** 下载后请核对 SHA256
  （提醒里/发布页给出），再解压覆盖安装；升级前备份与回滚
  路径不变（Professional 页「升级前备份」）。
- 开关：Professional「更新分发」→「自动检查：开/关」，
  默认开，存 `layout.json` 的 `update_auto_check`。
- 更新源：同页可改 `update_url`（留空 = 默认 GitHub Releases API）。
  只接受 https（回环地址 http 仅供本地测试），不接受 URL 内嵌
  凭据，应用不保存任何 token。
- 隐私：请求只有通用 `User-Agent: novel-studio/<版本>`，
  不带项目数据、设备标识或遥测；服务器只能看到普通 HTTP
  请求本身暴露的 IP 与 UA。关掉开关即完全不联网查更新。

## 默认源与私有仓库（如实说明）

默认源是
`https://api.github.com/repos/xeoriam/Novel-Studio/releases/latest`。

仓库为**私有**时，未认证请求返回 **404**，应用按设计静默，
提醒不会触发——这是预期行为，不是故障。两种让提醒生效的办法：

1. 仓库转公开并发布 Release（tag 形如 `v2.2.0`）：应用解析
   `tag_name`/`html_url`/`body`，并从 Release 说明里提取
   64 位十六进制 SHA256 供核对。
2. 保持私有，但把仓库根目录的 `version.json` 发布到一个可
   访问的 https 地址（例如公开的静态托管），在设置里把
   更新源填成该地址。

## 发布新版时怎么做（维护者）

1. 更新 `Cargo.toml` 版本，构建双包，算预编译包 SHA256：
   `sha256sum novel-studio-vX.Y.Z-linux-x86_64.tar.gz`
2. 更新仓库根 `version.json`：`version` 改新版，`url` 填
   Release/下载页，`sha256` 填上一步的值，`notes` 写一句话
   变更说明。
3. 在 GitHub 建 Release：tag `vX.Y.Z`，上传双包，说明里写明
   `SHA256: <64位十六进制>`，并把 `version.json` 一并作为
   附件上传（方便手动检查与将来切换更新源）。
4. 旧版用户下次打开即收到提醒；点「打开下载页」下载，
   核对 SHA256 后覆盖安装。用户数据在 `~/NovelStudio`，
   不受覆盖安装影响。

## 手动检查（保留）

- Professional「更新分发」→「立即联网检查」：失败会明说原因
  （自动检查则静默）。
- 本地清单：同页选清单 JSON，或
  `novel-studio --check-update <清单.json>`。
