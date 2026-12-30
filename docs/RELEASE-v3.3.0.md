# Novel Studio v3.3.0 发布说明（AI 场景融合下·结构）

依据 docs/V3-大版本指导.md §1.2 与
docs/V3.3.0-工程指导.md。用户真机反馈：AI 融合不好，
需要配合场景而非单独侧边。v3.2 写作 AI 已长在正文
旁边；本版结构 AI 长在各页对象自身。v3.0 舒适档
字体/标准纹理、v3.1 右键编辑、v3.2 写作场景 AI
保留。

## 本版内容

- 每页各自 AI，入口在对象自身（卡片右键走 v3.1
  命令注册表 + 详情区/画布/Beat 编辑区按钮），不塞
  回侧边栏；侧边 AI 页保持模型管理与历史总览：
  - 人物卡一致性检查：档案 vs 出场场景、结构化
    关系、相关设定（Characters 右键/详情按钮）。
  - 情节卡逻辑检查：场景链前后、情节依赖、关联
    Beat 的因果与冲突推进（Plot 场景卡右键/页内
    按钮）；Beat 卡查 Flow Line 邻居与关联场景
    （Beat 编辑区按钮）。
  - 素材卡摘要：要点摘要带出处（素材画布卡片
    按钮、Research 右键/行按钮），确认才写入
    「摘要」字段，原素材正文不动。
  - 世界观条目冲突检查：同分类/同标签/互提条目
    及提及该设定的场景（World 右键/详情按钮）。
  - 时间线事件检查：排序邻居、同人物/同地点事件、
    人物档案对照顺序、时长与人物地点（Timeline
    事件卡右键/详情按钮）。
- 报告型优先：【问题】逐条注明依据的上下文编号，
  无问题明说未发现；可选【建议】为单个字段最小
  修改全文（人物人际关系/场景核心冲突/Beat 正文/
  素材摘要/设定正文/事件描述），就地 Diff（字级
  差异高亮、接受/拒绝/再生成）确认才写入；接受
  复验字段锚点哈希，字段已改则拒绝防覆盖，只读
  实例拒写。只看报告不改任何数据。
- 上下文自动组装并明示（沿用 v3.2 机制）：每项带
  来源可追溯、可展开查看、可勾选增删，发送前确认；
  目标对象始终带入并明示，其余服从项目 AI 可读
  范围（默认仅选中文本，超范围默认不带入、勾选即
  本次授权），项目禁用 AI 时拒绝生成；带入清单
  摘要记入 ai_history。场景正文只带摘录并标注
  「非 AI 摘要」。
- 复用既有管线：Ollama 流式输出+取消+超时+历史
  记录；无本地模型但远程端点已显式开启时走远程
  （https rustls 不降级明文、非流式明示、取消为
  丢弃结果）。新提示词模板 struct-character/plot/
  material/world/timeline 注册版本 1.0。零 schema
  变更（ai_history kind 新增 struct-* 取值）。

## 降级（如实）

- 无模型/未连接：本地规则模式，面板照常组装展示
  上下文，说明启用步骤（Ollama 安装/拉模型/检测，
  或 Workbench 开远程端点），不假装生成；本地规则
  检查（Knowledge 检查中心/时间线冲突卡）照常可用。
- 字级 Diff 超长字段（>600 字）降级原文/建议对照
  并标注；语义 RAG 不在生成前同步阻塞，上下文引用
  走词法检索。
- 复刻预览 html 已更新 v3.3 各页 AI 演示并标注非
  真机截图；dashboard-dark.png 沿用旧图。
- 真实 Ollama 模型与远程端点在本开发环境无服务
  未验；管线以既有 mock Ollama 单测 + structure
  纯逻辑单测覆盖，真机待验（见 docs/REGRESSION.md
  v3.3 节）。

## 验证（本机实跑 2026-12-30）

- cargo test：279 passed / 8 ignored（基线 275 +
  ai::structure 纯逻辑 4）
- release 构建 --version：novel-studio 3.3.0
- cargo tree gpui_platform：default,multithreaded,
  wayland,x11
- scripts/ci-checks.sh：30 passed, 0 failed
- scripts/smoke.sh：19 passed, 0 failed（Xvfb 进程
  存活 + 示例落盘，不证明 Wayland 窗口/IME/AI 手感）
- scripts/bench.sh：exit 0
- --contrast-audit：288 对，未过 0 对
- --doctor：无严重问题（4 项环境警告，含 ollama
  未安装）
- 临时 HOME 实测：解包预编译包 install 成功 →
  --version 3.3.0 → --doctor 无严重问题 → uninstall
  后二进制移除、~/NovelStudio 用户数据标记保留

待真机：真实 Ollama 五场景检查全流程、远程 https、
流式/取消/再生成手感、上下文勾选授权、Diff 单字段
写入与漂移拒绝、素材摘要出处保留、只读实例拒写、
fcitx5 不抢焦点、各页入口可达性。

## 包与校验

- 预编译包 novel-studio-v3.3.0-linux-x86_64.tar.gz
  SHA256: 2e176ea20d83616b546aa5d7a60f3f92bd536f810620e8045178d116efe0de41
  （含 docs/REGRESSION.md v3.3 节与 V3.3.0 工程
  指导、9 个音效 WAV、LICENSE-NOTICE.md、复刻
  预览 html+png，不含 preview/data 样本）
- 源码包 novel-studio-v3.3.0-source.tar.gz（不含
  design/preview/target/tar 包；本说明在源码包内，
  预编译包内不放以免自引用）
- 仓库根 version.json 已更新为 3.3.0 + 上述 SHA256；
  预编译包内 version.json 为模板（sha256 空）。
- 复刻预览 preview/nocturne-desk-preview.html 已更新
  v3.3 各页结构 AI 演示，标注非真机截图。

安装：解压预编译包后运行 ./install.sh（用户目录
安装，不动小说数据）；卸载 ./uninstall.sh。
