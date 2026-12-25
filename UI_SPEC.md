# Novel Studio --- UI 设计规范与前端实现方案

> 设计方向：现代工作站型（Modern Workstation）\
> 默认主题：Auto（跟随系统）\
> 信息密度：Compact（紧凑）\
> 目标平台：Linux 桌面优先，后续支持 Windows / macOS

## 1. 产品与设计定位

Novel Studio
是一款面向长篇小说创作的本地优先工作站，整合正文编辑、人物管理、世界观、剧情规划、时间线、知识库和本地
AI。

设计上结合三类软件的优点：

-   **IDE**：多面板、标签页、快捷键、可调整工作区。
-   **知识管理工具**：实体、关系、标签、双向引用。
-   **专业写作软件**：舒适的正文排版、专注模式、版本管理。

核心原则：

1.  信息密度高，但视觉噪声低。
2.  功能丰富，但操作路径短。
3.  正文内容始终是视觉主体。
4.  所有模块共享统一设计系统。
5.  本地优先，离线时核心创作功能仍可使用。
6.  AI 只能提出建议，不得未经确认覆盖原稿。
7.  UI 与数据库、文件系统、模型服务解耦。

## 2. 整体视觉规范

### 2.1 视觉关键词

`Professional` · `Minimal` · `Modular` · `Dense` · `Local-first`

避免过度装饰、复杂渐变、大面积玻璃拟态和不必要的动画。采用中性背景、细边框、克制的强调色和紧凑控件。

### 2.2 全局布局

桌面默认采用五区域工作站布局：

  区域               默认尺寸 职责
  ---------------- ---------- ----------------------------
  Activity Bar           52px 一级模块导航
  Explorer              220px 当前模块目录和对象列表
  Main Workspace       自适应 正文、卡片、图表和工作内容
  Inspector             260px 属性、引用、元数据
  Status Bar             26px 保存、字数、模型和项目状态

尺寸必须可调整，不得写死为不可变布局。

支持： - 隐藏或展开 Explorer、Inspector。 - 拖动调整侧栏宽度。 -
多标签页。 - 保留各模块滚动位置和打开状态。 - 保存工作区布局。 -
三种工作区预设：Writing、Planning、Research。

### 2.3 设计 Token

使用 CSS Variables
管理颜色、字体、间距、边框和尺寸。禁止在业务组件中随意硬编码颜色。

``` css
:root {
  --sidebar-width: 52px;
  --explorer-width: 220px;
  --inspector-width: 260px;
  --statusbar-height: 26px;

  --space-1: 4px;
  --space-2: 8px;
  --space-3: 12px;
  --space-4: 16px;
  --space-5: 20px;
  --space-6: 24px;

  --radius-sm: 4px;
  --radius-md: 6px;
  --radius-lg: 9px;

  --font-ui: Inter, "Noto Sans SC", sans-serif;
  --font-editor: "Source Serif 4", "Noto Serif SC", serif;
  --font-mono: "JetBrains Mono", monospace;

  --text-xs: 11px;
  --text-sm: 12px;
  --text-base: 13px;
  --text-lg: 15px;
  --text-xl: 18px;
}

[data-theme="dark"] {
  --bg-app: #17191f;
  --bg-sidebar: #1c1f27;
  --bg-panel: #20232b;
  --bg-card: #272b35;
  --bg-hover: #303541;
  --border: #343945;
  --text-primary: #e5e7eb;
  --text-secondary: #a0a6b4;
  --text-muted: #737b8c;
  --accent: #9288e8;
}

[data-theme="light"] {
  --bg-app: #f4f5f7;
  --bg-sidebar: #eceef2;
  --bg-panel: #ffffff;
  --bg-card: #f8f9fb;
  --bg-hover: #e9ebf0;
  --border: #dfe2e8;
  --text-primary: #20232b;
  --text-secondary: #5f6674;
  --text-muted: #89909d;
  --accent: #695bd4;
}
```

### 2.4 字体与排版

-   UI 中文：Noto Sans SC / 思源黑体。
-   UI 英文：Inter。
-   正文中文：Noto Serif SC / 思源宋体，可允许用户切换无衬线字体。
-   正文英文：Source Serif 4。
-   代码和 ID：JetBrains Mono。
-   正文最大宽度建议 760--860px。
-   正文行高建议 1.75--1.9。
-   正文字号默认 16--18px。
-   UI 字体与正文排版字体分离。

### 2.5 颜色语义

  颜色     用途
  -------- ----------------------
  Accent   当前选中、主要操作
  Green    已确认、保存成功
  Amber    待确认、潜在问题
  Red      冲突、错误、危险操作
  Blue     AI 建议、信息提示
  Gray     禁用、辅助信息

强调色仅用于关键交互和状态，不要给所有卡片和按钮添加彩色背景。

## 3. 全局导航与标签页

### 3.1 主导航

使用紧凑 Activity Bar，模块如下：

1.  Dashboard
2.  Manuscript
3.  Characters
4.  Worldbuilding
5.  Plot
6.  Timeline
7.  Knowledge Base
8.  AI Assistant
9.  Settings

使用 Lucide 图标。当前模块显示明确的选中状态，悬停显示
Tooltip。底部可显示模型状态和项目状态。

### 3.2 Workspace Tabs

支持多标签页，例如：

`[Chapter 01] [Character: Alice] [World: Empire]`

要求： - 打开、关闭、切换标签。 - 关闭当前标签或其他标签。 -
标签固定和拖动排序。 - 未保存状态标记。 - 最近访问历史。 -
切换页面不丢失编辑状态。 - 使用稳定对象 ID 识别标签，不依赖标题字符串。

### 3.3 Command Palette

全局命令面板，快捷键 `Ctrl+K`。

支持搜索： - 应用命令。 - 项目对象。 - 章节。 - 人物。 - 世界观条目。 -
最近访问内容。

## 4. 核心页面设计

### 4.1 Dashboard

目标：帮助用户快速回到创作现场，而不是做成复杂的数据分析后台。

页面内容： - 项目概览：项目名、总字数、章节数、最后编辑时间。 - Continue
Writing：最近编辑章节和继续写作入口。 - Recent
Activity：近期正文、人物和设定变更。 - Project Progress：写作进度。 - AI
Notifications：需要用户处理的冲突或待确认事项。 - Quick
Actions：新建章节、人物、地点和设定。

### 4.2 Manuscript

这是整个软件最重要的页面。

布局： - 左侧：卷、章节和场景树。 - 中央：正文编辑器。 -
右侧：Inspector。

功能： - 章节层级、折叠、拖拽排序。 - 富文本编辑和 Markdown 支持。 -
字数统计。 - 自动保存和保存状态。 - 当前章节与全项目搜索。 -
人物和世界观引用。 - 中英双语对照。 - 版本历史。 - 选中段落后触发 AI
操作。

编辑器要求： - 正文区域优先，避免过多工具栏。 -
支持舒适的阅读宽度和独立字体设置。 - 支持键盘操作。 - 支持 `@人物名` 和
`#设定名` 等实体引用交互。 - 右侧 Inspector
可显示章节属性、人物、地点和引用。

AI 修改必须采用 Diff Review： - 原始文本。 - 建议文本。 - 修改原因。 -
检索依据。 - 接受、拒绝、重新生成。

**严禁 AI 未经确认直接覆盖原文。**

### 4.3 Characters

提供三种视图： - Grid View：人物卡片。 - List View：紧凑列表或表格。 -
Graph View：人物关系图。

人物字段： - 姓名、头像、身份和角色定位。 - 性格、背景、动机、目标。 -
人物弧线。 - 人物关系。 - 出现章节和事件。

人物详情页使用 Tab： - Overview - Personality - Background -
Relationships - Character Arc - Appearances - AI Analysis

关系图要求： - 节点代表人物。 - 连线代表关系，支持关系类型和描述。 -
点击节点打开人物详情。 - 支持按章节或时间筛选。 -
大型关系图需考虑性能和节点数量控制。

### 4.4 Worldbuilding

采用 Wiki + Database 混合设计。

分类示例： - Geography - Countries - Cities - Regions - History -
Organizations - Cultures - Technology - Magic System - Rules

每个设定条目支持： - 标题、类型、正文和标签。 -
关联人物、地点、组织和事件。 - 相关章节引用。 - 创建和修改时间。 -
设定来源。 - AI 检查结果。

设定状态： - Draft - Confirmed - Deprecated - Conflicted

### 4.5 Plot

提供： - Board View：场景卡片看板。 - Outline View：树状剧情大纲。 -
Graph View：情节依赖关系。

Scene Card 显示： - 场景标题。 - 所属章节。 - POV 人物。 - 场景地点。 -
核心冲突。 - 场景状态。

支持拖拽排序和场景详情 Inspector。

### 4.6 Timeline

必须区分： - **Story Time**：小说世界内事件发生的时间。 - **Creation
Time**：用户实际创作和修改的时间。

功能： - 时间线事件。 - 多人物泳道。 - 地点过滤。 - 横向缩放。 -
拖动事件。 - 事件详情侧栏。 - 时间先后关系和冲突提示。

不得把故事时间和创作时间混成同一个字段。

### 4.7 Knowledge Base

管理用于 RAG 检索的内容： - 小说正文。 - 人物资料。 - 世界观。 -
地点。 - 事件。 - 术语词典。

显示： - 文档索引状态。 - 最近更新时间。 - 检索来源。 -
分块和向量化状态（适当抽象，不必暴露复杂技术细节）。

知识库是原稿的检索表示，不是原稿的唯一存储位置。

### 4.8 AI Assistant

采用集成式 AI 工作区，而不是简单复制聊天应用。

界面包括： - Conversation。 - Context Selector。 - Model Selector。 -
Retrieval Sources。 - Response。 - Citation Panel。 - Actions。

上下文范围： - 当前章节。 - 指定人物。 - 指定世界观条目。 - 整个项目。

AI 输出必须区分： 1. 原稿中明确记载的事实。 2. 根据已有内容推导的结果。
3. AI 自行提出的创作建议。

重要事实必须展示章节、段落或设定来源。AI 生成内容不得自动成为正式设定。

## 5. 可复用组件库

### 5.1 基础组件

-   Button：Primary、Secondary、Ghost、Destructive。
-   IconButton：Tooltip 和可访问名称。
-   Input：校验、清空。
-   Select：搜索、分组、键盘导航。
-   Dialog：确认、取消、危险操作二次确认。
-   Tooltip。
-   Dropdown。
-   Tabs：关闭、固定、拖动。
-   ContextMenu。
-   Toast。
-   CommandPalette。
-   EmptyState。
-   LoadingState。
-   ErrorState。

### 5.2 工作站组件

-   ActivityBar
-   ExplorerTree
-   InspectorPanel
-   WorkspaceTabs
-   StatusBar
-   EntityCard
-   EntityBadge
-   SceneCard
-   TimelineEvent
-   RelationGraph
-   CitationItem
-   ConflictAlert
-   DiffViewer
-   WordCount
-   SaveIndicator
-   ModelStatus

组件应共享统一的颜色、间距、字体和交互规则，不要在不同页面重复实现同一功能。

## 6. 交互规范

### 6.1 主题

支持 Auto / Light / Dark。

优先级： 1. 用户手动选择优先。 2. Auto 时跟随操作系统。 3. 初次启动默认
Auto。

主题变化必须覆盖所有面板、弹窗、图表和编辑器外围。正文区域可以提供独立纸张配色选项，但需保持整体一致。

### 6.2 快捷键

  快捷键         操作
  -------------- ------------------------
  Ctrl+K         Command Palette
  Ctrl+P         项目搜索
  Ctrl+S         手动保存
  Ctrl+B         显示/隐藏 Explorer
  Ctrl+J         显示/隐藏底部面板
  Ctrl+Shift+E   聚焦正文编辑器
  Ctrl+Tab       切换标签
  Ctrl+,         Settings
  Esc            关闭浮层或退出当前操作

不要不必要地覆盖编辑器原生快捷键。快捷键应可配置，并在菜单中显示。

### 6.3 保存状态

状态机：

``` text
Clean
  │ User edits
  ▼
Dirty
  │ Debounce
  ▼
Saving
  ├── Success → Clean
  └── Failure → Error
```

界面状态： - Saved - Unsaved - Saving - Save failed

保存失败必须提供重试或恢复路径，不得静默丢弃内容。

### 6.4 空状态、加载和错误状态

所有页面都要考虑： - Empty：无数据时显示说明和创建入口。 -
Loading：加载时避免整页闪烁。 - Error：显示可理解的错误和重试入口。 -
Offline：本地功能继续可用。 - Permission：权限不足时说明原因。

本地模型未启动不应导致整个应用看起来不可用。

## 7. 响应式布局

根据窗口宽度调整，而不是仅按设备类型判断。

  宽度           行为
  -------------- --------------------------------
  ≥1440px        完整工作站布局
  1100--1439px   Inspector 默认收起，可手动展开
  800--1099px    Explorer 改为覆盖式侧栏
  600--799px     单工作区模式，导航抽屉
  \<600px        以阅读和基础编辑为主

禁止出现意外横向滚动或面板遮挡主要内容。

## 8. 推荐技术栈

  层级            技术
  --------------- --------------------
  Desktop         Tauri 2
  Frontend        React + TypeScript
  Build           Vite
  Styling         Tailwind CSS
  UI Components   shadcn/ui + Radix
  Icons           Lucide
  Editor          Tiptap
  Graph           React Flow
  UI State        Zustand
  Async State     TanStack Query
  Routing         React Router
  Validation      Zod

UI 不得直接访问 SQLite、文件系统或 Ollama。通过 Service / Repository
接口访问业务层。

示例接口：

``` ts
interface ProjectService {
  listProjects(): Promise<Project[]>;
  getProject(id: string): Promise<Project>;
  createProject(input: CreateProjectInput): Promise<Project>;
}

interface ManuscriptService {
  listChapters(projectId: string): Promise<Chapter[]>;
  getChapter(id: string): Promise<Chapter>;
  saveChapter(id: string, content: string): Promise<void>;
}

interface AIService {
  getModelStatus(): Promise<ModelStatus>;
  queryProject(input: AIQueryInput): Promise<AIAnswer>;
  suggestRevision(input: RevisionInput): Promise<RevisionResult>;
}
```

后端未就绪时可以使用 Mock
Service，但必须明确标记，不能把模拟数据或模拟操作伪装成真实功能。

## 9. 推荐项目结构

``` text
src/
├── app/
│   ├── App.tsx
│   ├── router.tsx
│   └── providers/
├── components/
│   ├── ui/
│   ├── layout/
│   ├── navigation/
│   ├── editor/
│   ├── graph/
│   ├── timeline/
│   └── ai/
├── features/
│   ├── dashboard/
│   ├── manuscript/
│   ├── characters/
│   ├── worldbuilding/
│   ├── plot/
│   ├── timeline/
│   ├── knowledge/
│   └── assistant/
├── stores/
├── hooks/
├── services/
├── types/
├── styles/
└── utils/
```

## 10. 质量与验收标准

### P0：基础工作站

-   主布局正常工作。
-   Auto / Light / Dark 主题正常。
-   Explorer 和 Inspector 可收起、调整。
-   多标签页可打开、关闭和切换。
-   Dashboard 和 Manuscript 页面可用。
-   正文编辑、自动保存状态和字数统计可用。
-   窄窗口下布局不会溢出。
-   所有可见按钮有实际行为。

### P1：创作管理模块

-   人物卡片、详情和关系图。
-   世界观分类树和详情。
-   场景看板与拖拽排序。
-   时间线和多泳道。
-   AI 助手、引用和 Diff 审阅界面。

### P2：高级工作区

-   自定义工作区布局。
-   快捷键配置。
-   高级图谱交互。
-   复杂项目性能优化。

其他质量要求： - 无意外横向滚动。 - 无主题硬编码颜色残留。 -
切换标签不丢失未保存内容。 - 空状态、加载状态和错误状态完整。 -
图标按钮有 Tooltip 和可访问名称。 - 关系图和时间线考虑大数据量性能。 -
TypeScript 类型明确。 - 不创建巨型单体组件。

## 11. 给 Codex / OpenCode 的执行指令

你是负责 Novel Studio 前端实现的工程 Agent。

### 工作原则

1.  开始前先检查现有仓库，不要假设项目是空的。
2.  先报告现有框架、依赖和目录结构。
3.  尊重已有架构；确需变更时先说明原因。
4.  不要一次性实现全部功能。
5.  优先建立设计 Token、主题和应用外壳。
6.  组件必须可复用、类型明确。
7.  不得伪造后端连接或模型状态。
8.  不得让 AI 修改逻辑绕过用户确认。
9.  每个阶段完成后运行类型检查、Lint 和相关测试。
10. 修复当前阶段错误后再继续。

### 分阶段开发

**Phase 1 --- Application Shell** - 检查仓库。 - 建立设计 Token。 -
配置主题。 - 实现 Activity Bar。 - 实现 Explorer 和 Inspector。 - 实现
Workspace Tabs。 - 实现 Status Bar。 - 实现基础快捷键和 Command
Palette。 - 加入代表性 Mock Data。 - 验证构建成功。

**Phase 2 --- Dashboard & Manuscript** - Dashboard。 -
正文编辑器布局。 - 章节树。 - 字数统计。 - 保存状态 UI。 -
编辑器基础交互。

**Phase 3 --- Characters & Worldbuilding** - 人物卡片和详情。 -
人物关系图。 - 世界观分类树和详情。 - 统一 Entity 组件。

**Phase 4 --- Plot & Timeline** - 场景卡片。 - 看板和大纲。 -
时间线事件。 - 多泳道和筛选。

**Phase 5 --- Knowledge & AI** - 知识库界面。 - 上下文选择。 -
检索来源。 - Citation Panel。 - Diff Review。

**Phase 6 --- Refinement** - 响应式布局。 - 可访问性。 - 快捷键完善。 -
性能优化。 - 测试和文档。

### 第一轮具体任务

第一轮不要开发所有功能。

请先： 1. 检查仓库并报告现状。 2. 提出前端目录结构。 3. 建立设计 Token。
4. 实现 Auto / Light / Dark 主题。 5. 实现应用主框架和面板布局。 6.
实现导航、标签页和基础交互。 7. 添加代表性 Mock Data。 8.
运行构建、类型检查和 Lint。 9. 汇报修改文件、运行结果和未完成事项。

**第一轮交付标准：**
能启动桌面应用，切换页面、打开标签、调整面板、切换主题，并能在
Manuscript 原型中编辑示例文本。不要在第一轮追求所有业务功能完整。
