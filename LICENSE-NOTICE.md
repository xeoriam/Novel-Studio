# Novel Studio v2.0.0 — License Notice / 许可说明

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

## 打字机音效录音（v1.1.0 接入，v1.2.0 同源重切）

`assets/sounds/` 中的 9 个 WAV 切片（key-1..6、space、backspace、return）
剪辑自真实录音 **“WWS Typewriter.ogg”**（Erika 5 机械打字机，录音者
Work With Sounds / Konrad Gutkowski），以 **Creative Commons Attribution
4.0 International (CC BY 4.0)** 许可发布，源文件：
https://commons.wikimedia.org/wiki/File:WWS_Typewriter.ogg
许可文本：https://creativecommons.org/licenses/by/4.0/
本软件对录音所做的修改：截取片段、淡入淡出、音量归一化、转单声道 WAV。
v1.2.0 进一步修改（音源不变、无合成）：return.wav 重新截取为干净的回车
滑轨片段（源录音 20.50–21.24s，0.74s；v1.1.0 的 1.30s 切片含后续键击与
手部噪声）；全部 9 个切片做低切（150/220Hz 高通）、轻度频谱降噪（噪声
样本取自同一录音的安静段）、软起音/淡出、响度统一与峰值封顶。处理脚本
随源码包提供：scripts/process-sounds.py（源 .ogg 不随包分发）。
行末铃、Tab、棘轮、擒纵等事件无已核实录音，保持静音，未使用合成音。
Freesound 上核实为 CC0 的候选录音（ramsamba 的 Typewriter Bell /
Carriage Return、keithpeter 的 Olivetti Lettera 22）因下载需账号登录
未接入，登记见 Studio 面板音效来源表。

## 第三方 Rust 依赖

v0.7.0 新增导出相关依赖：`subsetter`（PDF 字体子集化）、`ttf-parser`
（字体度量解析）、`flate2`（DEFLATE 压缩，纯 Rust 后端）；v0.9.0 新增
加密备份依赖：`argon2`（Argon2id 密钥派生）、`chacha20poly1305`
（ChaCha20-Poly1305 AEAD，RustCrypto），均为 MIT OR Apache-2.0 双重许可。PDF 导出嵌入的是用户系统上已安装的中文字体
（如 Noto CJK，SIL OFL-1.1）的子集，字体文件不随本软件分发，子集保留
原字体版权信息，嵌入行为遵循 OFL 条款。

v2.0.0 新增直接依赖：`image`（PNG/GIF 解码与 PNG 重编码，
MIT OR Apache-2.0）、`resvg`（SVG 光栅化，MIT OR Apache-2.0）、
`rustls`（远程端点 TLS，MIT OR Apache-2.0）与 `webpki-roots`
（Mozilla 根证书数据，CDLA-Permissive-2.0）。其中 image/resvg 已在既有
依赖树中，本版改为直接 pin。

打字机氛围机制参考 MIT 许可项目 Typewriter Nocturne 与
Inkrail（概念与机制借鉴，未复制其代码/素材，在此署名致谢）。
Paper Notepad 为专有许可软件，本软件仅借「纸质记事本」通用
概念，纸面为自有程序化实现，未复制或重创其代码与视觉。

完整依赖清单（包/版本/许可证）见随包 `SBOM.md`（由 `scripts/sbom.sh`
从 `Cargo.lock` 生成，含全部传递依赖）。

预编译二进制静态链接了多个第三方 Rust crate（包括但不限于 GPUI 等
界面与基础库）。这些依赖各自适用其原作者声明的许可（多为 MIT 和/或
Apache-2.0，个别组件可能适用其他宽松许可），其版权归各自作者所有。
本说明不改变、也不替代各依赖自身的许可条款。

## 系统要求

预编译二进制的系统要求（操作系统、架构及系统库版本等）见随包的
`README.md`。
