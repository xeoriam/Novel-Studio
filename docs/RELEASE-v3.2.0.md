# Novel Studio v3.2.0 发布说明（AI 场景融合上·写作）

依据 docs/V3-大版本指导.md §1.2 与
docs/V3.2.0-工程指导.md。用户真机反馈：AI 融合不好，
需要配合场景而非单独侧边。v3.0 舒适档字体/标准纹理、
v3.1 右键编辑保留；本版 AI 长在正文旁边。

## 本版内容

- 选区浮条/正文右键 AI 润色·扩写·查一致性真落地
  （此前占位入口）：选中正文 → Manuscript 场景内面板
  组装上下文 → 生成 → 就地 Diff 确认（字级差异高亮、
  接受/拒绝/再生成），不确认不改稿；接受时复验选区
  哈希，正文已变拒绝防错位。查一致性为报告型：
  问题逐条注明依据上下文编号 + 可选最小修改建议，
  无问题明说未发现，只看报告不改稿。
- 段落旁续写：编辑器上方入口行明示光标段落、无选区
  右键「AI 续写本段」；以段落为锚生成一段续写，确认
  后插入锚点段落之后（新段落），锚点漂移拒绝插入。
- 上下文自动带入并明示：出场人物（姓名/别名/显式
  名单/POV 命中）、相关设定、术语、场景元数据
  （POV/地点/冲突）、前文梗概（无梗概用正文尾摘录
  并标注「非 AI 摘要」）、词法检索引用；每项带来源
  可追溯、可展开查看全文、可勾选增删，发送前确认。
  服从项目 AI 可读范围（默认仅选中文本）：超范围项
  默认不带入并明示，勾选即本次授权；项目禁用 AI 时
  拒绝生成。带入清单摘要记入 ai_history。
- 侧边 AI 页退为模型管理与历史总览（页首明示并给
  Manuscript 入口）；整场景修改/摘要/设定查询/人物
  深检/提示词版本/召回测试保留为总览工具，功能不删。
  AI 历史可重开场景内 Diff（采纳仍校验偏移）。
- 复用既有管线：Ollama 流式输出+取消+超时+历史记录；
  无本地模型但远程端点已显式开启时走远程（https
  rustls 不降级明文、非流式明示、取消为丢弃结果）。
  新提示词模板 scene-polish/expand/consistency/
  continue 注册版本 1.0。零 schema 变更。

## 降级（如实）

- 无模型/未连接：本地规则模式，面板照常组装展示
  上下文，说明启用步骤（Ollama 安装/拉模型/检测，
  或 Workbench 开远程端点），不假装生成。
- 选区浮条/续写入口固定编辑器顶部（Textarea 选区
  坐标无父容器换算回调），目标选区/段落在面板明示，
  不假装跟随光标像素位置。
- 英文正文 AI 仍置灰（中文正文专属，与选区改写一致）；
  字级 Diff 超长选区（>600 字）降级原文/建议对照并标注；
  语义 RAG 不在生成前同步阻塞，上下文引用走词法检索。
- 真实 Ollama 模型与远程端点在本开发环境无服务未验；
  管线以既有 mock Ollama 单测 + scene 纯逻辑单测覆盖，
  真机待验（见 docs/REGRESSION.md v3.2 节）。

## 验证（本机实跑 2026-12-30）

- cargo test：275 passed / 8 ignored（基线 268 +
  ai::scene 纯逻辑 7）
- release 构建 --version：novel-studio 3.2.0
- cargo tree gpui_platform：default,multithreaded,
  wayland,x11
- scripts/ci-checks.sh：30 passed, 0 failed
- scripts/smoke.sh：19 passed, 0 failed（Xvfb 进程
  存活 + 示例落盘，不证明 Wayland 窗口/IME/AI 手感）
- scripts/bench.sh：exit 0
- --contrast-audit：288 对，未过 0 对
- --doctor：无严重问题（4 项环境警告，含 ollama 未安装）
- 临时 HOME 实测：预编译 staging install 成功 →
  --version 3.2.0 → --doctor 无严重问题 → uninstall
  后二进制移除、~/NovelStudio 用户数据保留

待真机：真实 Ollama 润色/扩写/查一致性/续写全流程、
远程 https、流式/取消/再生成手感、上下文勾选授权、
Diff 落稿与漂移拒绝、只读实例拒写、fcitx5 不抢焦点。

## 包与校验

- 预编译包 novel-studio-v3.2.0-linux-x86_64.tar.gz
  SHA256: 0eca4ed9e736d9a8bd48a06546c18c03799d047ee1b9a463c65d018310c8296e
  （含 docs/REGRESSION.md v3.2 节、9 个音效 WAV、
  LICENSE-NOTICE.md、复刻预览）
- 源码包 novel-studio-v3.2.0-source.tar.gz（不含
  design/preview/target/tar 包；本说明在源码包内，
  预编译包内不放以免自引用）
- 仓库根 version.json 已更新为 3.2.0 + 上述 SHA256；
  预编译包内 version.json 为模板（sha256 空）。
- 复刻预览 preview/nocturne-desk-preview.html 已更新
  v3.2 场景内 AI 演示，标注非真机截图。

安装：解压预编译包后运行 ./install.sh（用户目录
安装，不动小说数据）；卸载 ./uninstall.sh。
