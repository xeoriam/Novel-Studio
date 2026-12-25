# Novel Studio v1.0.0 — License Notice / 许可说明

## Novel Studio 本身

Novel Studio 以 **MIT OR Apache-2.0** 双重许可发布（见 `Cargo.toml` 的
`license` 字段）。你可以任选其一使用、复制、修改和分发本软件：

- MIT License，或
- Apache License, Version 2.0

软件按「原样」（AS IS）提供，不附带任何明示或默示担保。

## Lucide 图标

`assets/icons/` 中的 SVG 图标来自 [Lucide](https://lucide.dev) 图标集，
以 **ISC License** 发布；其中部分图标源自 Feather 项目，适用 **MIT
License**。完整许可文本见随包附带的 `assets/icons/LICENSE-lucide.txt`
（经 `install.sh` 安装后位于 `~/.local/share/novel-studio/icons/LICENSE-lucide.txt`）。
再分发这些图标时，请保留该许可文件中的版权与许可声明。

## 第三方 Rust 依赖

v0.7.0 新增导出相关依赖：`subsetter`（PDF 字体子集化）、`ttf-parser`
（字体度量解析）、`flate2`（DEFLATE 压缩，纯 Rust 后端）；v0.9.0 新增
加密备份依赖：`argon2`（Argon2id 密钥派生）、`chacha20poly1305`
（ChaCha20-Poly1305 AEAD，RustCrypto），均为 MIT OR Apache-2.0 双重许可。PDF 导出嵌入的是用户系统上已安装的中文字体
（如 Noto CJK，SIL OFL-1.1）的子集，字体文件不随本软件分发，子集保留
原字体版权信息，嵌入行为遵循 OFL 条款。

完整依赖清单（包/版本/许可证）见随包 `SBOM.md`（由 `scripts/sbom.sh`
从 `Cargo.lock` 生成，含全部传递依赖）。

预编译二进制静态链接了多个第三方 Rust crate（包括但不限于 GPUI 等
界面与基础库）。这些依赖各自适用其原作者声明的许可（多为 MIT 和/或
Apache-2.0，个别组件可能适用其他宽松许可），其版权归各自作者所有。
本说明不改变、也不替代各依赖自身的许可条款。

## 系统要求

预编译二进制的系统要求（操作系统、架构及系统库版本等）见随包的
`README.md`。
