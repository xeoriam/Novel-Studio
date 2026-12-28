# 导出 / 导入（v0.7.0 第 3 类「导出可交付性」）

Dashboard 与 Settings 共用同一个导出面板：选模板 → 按需开关封面/目录/页眉页脚/章前分页 → 点格式 → 看结构预览（章数/场景数/字数/段数/图片数/预计页数/各章字数）→ 确认导出。导出文件写到项目 `Exports/`，文件名带模板后缀（如 `雾港来信-submission.pdf`），不同模板互不覆盖。Markdown/TXT 不受模板影响。

## 模板预设

| 模板 | 版式 | 默认开关 |
|---|---|---|
| 投稿版 submission | A4，正文 12pt / 1.5 倍行距，首行缩进两字，宽边距（左右 90pt） | 封面 ✓ 目录 ✓ 页眉页脚 ✓ 章前分页 ✓ |
| 打印版 print | A4，正文 10.5pt / 1.7 倍行距，首行缩进两字，书籍式边距（左右 68pt） | 同上 |
| 简洁版 minimal | A4，正文 11pt / 1.5 倍行距，段间空行不缩进，窄边距（56pt） | 全部关，章节连排 |

三个格式（DOCX/ODT/PDF）共用同一套模板几何与字号/行距/缩进定义（`src/export/model.rs`），尽量一致。已知差异：

- **页眉**：PDF 页眉左书名、右章名（目录页右为「目录」），页脚居中页码，封面页无页眉页脚。DOCX 页眉书名+`STYLEREF "heading 1"` 逐章域，ODT 页眉书名+`text:chapter` 域（v2.0.0）；页脚为页码域（DOCX `PAGE` 域 / ODT `text:page-number`）。域在 Word/LibreOffice 打开/更新域后显示，静态文本兜底可读。
- **目录页码**：PDF 目录带真实页码（两遍排版算出章节起始页）与点线引导；DOCX 目录条目带 tab+`PAGEREF` 页码域（章标题带书签），ODT 为真实 index 目录结构（entry 模板含页码），更新域/索引后显示页码，静态条目兜底可读（v2.0.0）。DOCX/ODT 目录条目用专用样式（TOC1/TocEntry），反向导入时会被跳过，不会变成正文章节。
- **图片**：正文用 Markdown 图片语法 `![说明](Assets/图.png)`（路径相对项目目录或 `Assets/`，远程 URL 不抓取）；封面图放 `Assets/cover.png|jpg|jpeg|gif`。DOCX/ODT 原生嵌入 PNG/JPEG/GIF 并带说明文字；PDF 嵌入 JPEG（原样 DCTDecode）与 PNG（解码为 RGB，支持 8-bit 灰度/RGB/调色板/带透明，透明合成到白底；不支持隔行扫描与 16-bit），GIF 在 PDF 中跳过（DOCX/ODT 正常）。找不到的图片引用保留原文，不静默删除。
- **字体**：DOCX/ODT 只声明字体名（Noto Serif SC / Georgia），由阅读器匹配；PDF 真嵌入（见下）。

## PDF 嵌入中文字体子集

系统 CJK 字体（Noto Serif/Sans CJK）是 TTC 集合 + CFF 轮廓（OTTO），手写 TrueType glyf 子集化不适用。实现路径：

1. **发现字体**：`$NOVEL_STUDIO_PDF_FONT` → 常见系统路径（`/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc` 等，含 Source Han、文泉驿、uming/ukai）→ 字体目录过滤扫描（文件名含 cjk/han/wqy 等、排除 Bold）。集合字体优先选简体中文面（名称含 ` SC`/`Hans`），并校验含常用汉字字形。
2. **真子集化**：用 `subsetter` crate（MIT OR Apache-2.0，typst 项目，专为 PDF 嵌入；关掉 variable-fonts 特性后只依赖 rustc-hash）只保留全书实际用到的字形（封面/目录/页眉页脚/页码/正文/图注）。三章样例（封面+目录+正文+图注）子集 51,756 B，整份 PDF 124,304 B；整本 TTC 约 26 MB。
3. **嵌入方式**：Type0 + Identity-H，CFF 走 CIDFontType0 + FontFile3（OpenType），TrueType 走 CIDFontType2 + FontFile2 + CIDToGIDMap Identity；CID = 子集重映射后的 GID；`/W` 写真实字宽（hmtx），排版也用真实字宽换行（含标点禁则：句读不落在行首）；ToUnicode CMap 保证文本可提取/搜索；带章节书签（Outlines）与文档标题元数据；所有流 Flate 压缩。旧版引用 Adobe-GB1 STSong-Light 靠阅读器替代的做法已删除。
4. **自检**：导出前 `verify_pdf` 解析生成结果，断言含 FontFile2/FontFile3 嵌入流、ToUnicode 可解压且含 bfchar、Identity-H、页数与 `/Count` 一致、无 STSong-Light 残留；不通过则报错不写盘。活动日志记录页数、文件大小、字体名与子集大小。
5. **找不到字体时**：导出明确报错并给出安装方法（`sudo apt install fonts-noto-cjk`）或设置 `NOVEL_STUDIO_PDF_FONT`，不会静默降级为替代字体。字体文件本身不随软件分发；Noto CJK 为 OFL-1.1，允许子集嵌入，子集保留版权信息。

外部验证（开发机）：`pdffonts` 显示 `QSPLQB+NotoSerifCJKSC  CID Type 0C (OT)  Identity-H  emb yes  sub yes  uni yes`；`pdftotext` 正确提取封面/目录（带真实页码）/正文/图注。

## DOCX / ODT 反向导入

Settings 导入区填路径后可选「导入为新章节」或「导入为新项目」（.docx/.odt/.md）：

- 解析 `word/document.xml` / `content.xml`（zip 读取支持 stored + deflate，Word/LibreOffice 写的文件可直接导入；XML 为手写轻量 tokenizer，含实体/CDATA/属性处理）。
- 标题层级：Title/标题 → 书名；Heading 1/标题 1/大纲级别 0（ODT `text:h` outline-level=1）→ 章节；Heading 2 → 场景。样式名通过 `word/styles.xml` 的 styleId→名称映射识别本地化样式名。目录条目、图注、页眉页脚、页码域跳过。
- 章标题的「第X章」前缀导入时剥除，避免导出→导入→导出叠前缀。首章前段落：导入为新项目时作简介，导入为新章节时作「前言」章。无标题文档整体作一章。
- 往返测试覆盖：本软件导出（简洁版/投稿版）→ 导入，标题与正文逐段一致；LibreOffice 转换生成的 DOCX/ODT 亦可导入（ignored 测试 `import_libreoffice_files_if_present`，需先生成样例）。

## 长篇性能基准

合成 508,481 字、100 章项目（组合生成文本，非逐句重复），投稿版模板，开发机 debug 构建单次测量（`cargo test export_benchmark_500k -- --ignored --nocapture`）：

| 格式 | 耗时 | 文件大小 |
|---|---|---|
| Markdown | ~11 ms | 1,533,271 B |
| DOCX | ~121 ms | 138,105 B |
| ODT | ~118 ms | 135,864 B |
| PDF | ~831 ms | 901,892 B |

说明：合成文本可压缩性高于真实散文，DOCX/ODT 实际会更大；PDF 含嵌入字体子集与全部内容流。release 构建会更快（本轮未测 release 数字，debug 已在 1 秒内）。本轮优化：DOCX/ODT 条目与 PDF 流 DEFLATE 压缩（旧版 zip 全 stored，50 万字 DOCX 约 1.5 MB 级）、CRC32 查表、XML 转义单遍、PDF 字形集合改 HashMap（旧版逐字 `Vec::contains` 在长篇下是平方级）、字符串预分配、预览按需计算不在每帧重组全书。

## 相关测试

- 单元测试：模板/页数估算、图片尺寸解析、zip deflate 往返、字体子集、PDF 自检（含拒绝未嵌入字体）、PNG 解码、DOCX/ODT 模板结构、导入往返、预览与图片解析、导入为章节/项目往返。
- ignored 手动测试：`export_sample_for_external_check`（样例导出到 `/tmp/ns-export-check` 供 pdffonts/LibreOffice 验证）、`import_libreoffice_files_if_present`、`export_benchmark_500k`。

## v0.9.0 上半：Compile 编译系统（R-19/R-20/R-21）

导出面板升级为 Compile：可保存编译预设（项目级 `<项目>/CompilePresets/*.json` /
全局 `<数据根>/CompilePresets/*.json`，schema_version=1 版本化校验与 v0 迁移，
同名项目级遮蔽全局级，重启仍可用）；包含范围全部/集合/选中，过滤状态/标签/
compile_include；章节/场景布局（场景标题、分隔符、场景分页）、字体字号行距、
标题样式、封面模板（classic/minimal/title-only）、目录深度、页眉页脚占位符
模板、图片处理（embed/scale/omit）、双语（中/英/对照/分册）；占位符
`{project_title}/{author}/{chapter_title}/{chapter_number}/{scene_title}/
{word_count}/{date}/{volume}/{part}/{page}/{version}`；样式继承
项目样式集 → 模板 → 本次覆盖，结构预览显示有效样式值（简化预览，非像素级
页面渲染）；编译前检查（空场景/未翻译/缺图/坏链接/未保存/低分辨率图/字体
缺失）+ 导出前自动安全快照（`backups/pre-export-*.zip`，可恢复）；批量编译
多格式组合包；每次导出生成/更新 `Exports/manifest.json`（文件/预设/模板版本/
场景顺序/章标题/字数/时间/文件大小/字体嵌入与 OFL 说明/警告/校验结果）。

输出质量：PDF 中英混排同一子集（含拉丁字形真实字宽）、目录真实页码+内部链接
注释、章节书签、页眉页脚占位符与奇偶页镜像、封面无页码、孤行寡行控制、标题
与正文不分页分离、引用块/表格/图片、脚注页底或尾注、元数据与匿名投稿；
DOCX/ODT 样式表（Title/Heading1-3/Body/Quote/Footnote/TOC1-2/Separator）、
TOC 域（DOCX TOC 域 / ODT table-of-content，静态条目作域结果）、页眉页脚域
（PAGE / page-number，奇偶页 header2/footer2）、图片 alt（descr/svg:title）、
DOCX 真脚注（footnotes.xml）、核心元数据（core.xml/meta.xml）、导出后结构
校验（zip/XML 标签配平/关系目标完整，校验结果入 manifest）。

新格式：EPUB 3（mimetype 首文件未压缩、container/OPF/nav、封面、元数据、
目录深度、嵌入子集字体 @font-face；结构校验断言，epubcheck 可用时另跑）、
RTF、HTML 单文件（图片 data URI）/分章（index+chapterNNN+images/）、
Fountain；导入 EPUB 按 spine 拆章、HTML 标题段落图片链接、Fountain 场景头
拆场景、RTF 样式拆章、DOCX 表格/图片（入 Assets）/脚注/批注（转 Novel
Studio 批注）/样式映射/目录跳过；导入前预览（章/场景/字数/脚注/批注/图片）、
导入后迁移报告、失败回滚新建章节/删除半成品项目、原项目不变。Markdown
扩展语法见 docs/MARKDOWN-EXT.md。

已知简化：结构预览非像素级；PDF 拉丁与中文共用 CJK 字体子集（非独立西文字体
子集）；图片 compress 模式未做重编码（scale/omit 已实现，zip 条目本身 DEFLATE）；
RTF 图片占位文本；Fountain 往返损失见 MARKDOWN-EXT.md；脚注编辑 UI 在
v0.9.0 下半；编译在 UI 线程同步执行（取消令牌+分块进度在逻辑层，50 万字
取消有测试，GUI 后台化待后续）。

## v2.0.0 增补

- **图片模式**：导出面板可循环 原图嵌入 → 压缩重编码 → 不嵌入。
  压缩重编码把封面/正文图片限长边 1600 并重编码为 PNG，
  只在更小时采用，否则保留原图；失败保留原图并在结果里说明。
- **PNG 导出**：关系图与 The Press Folio 新增 PNG（resvg 2x
  光栅，白底）；SVG 文字用系统字体，缺 CJK 字体可能缺字。
- **Compile 预览标注**：预览区明示结构示意非像素级、预计
  页数为估算、DOCX/ODT 域更新说明。
- **远程 TLS**：远程 AI 端点 https 经 rustls + webpki 根证书
  校验，默认仍关，永不降级明文（见 README）。
