# 回归测试清单（v0.7.0 第 6 类「GUI 自动化测试」）

本文区分三层验证，**不互相冒充**：

1. **逻辑层自动化**（`cargo test`，含 `src/smoke_logic.rs`）：用 UI 实际调用的
   store/ai/export API 按 UI 的调用顺序走冒烟路径。无头、CI 可跑。
2. **进程层自动化**（`scripts/smoke.sh` / `scripts/ci-checks.sh` /
   `scripts/screenshot.sh`）：真二进制启动、存活、落盘、依赖与特性断言、
   Xvfb 截图。CI 跑前两者；截图对比不进 CI 门禁（理由见下）。
3. **真机手测**：Wayland/Niri 窗口真显示、中文输入法、拖拽手感、GPU 渲染。
   无头环境测不了，**任何自动化绿灯都不等于这一层通过**（v0.5.0 教训：
   Xvfb 冒烟只验了进程不崩，没验窗口显示，Wayland 特性缺失漏到了用户真机）。

## v4.4.0（清仓与分发收口，V4 收官，2027-01-01）

工程指导 docs/V4.4.0-工程指导.md。落地：遗留降级
清仓登记 26 项（src/closeout.rs，--closeout-report，
doctor 计数）、V4 全程真机验收卡、lint 棘轮门禁
进 CI（clippy 零 error、warnings/fmt 基线只许降）、
epubcheck 进 CI（--export-sample-epub）、AppImage
真产出。零 schema 变更。

降级（如实）：Flatpak 未构建（无 flatpak-builder）；
epubcheck 本机未跑（无 Java，CI 跑）；截图基线待
真机；fmt/clippy 棘轮非全清零，基线如实公布。

待真机：V4 验收卡 A–I 全部编号项，未回报不关闭。

## v4.3.0（引导与可读，2026-12-31）

工程指导 docs/V4.3.0-工程指导.md。落地：人物访谈
向导（10 题自写、草稿 Guides/、确认落档）、雪花法
向导（6 步、三幕骨架追加章/场景/Beat）、纯文本可读
（项目说明.md+元数据导出.json+外部改动基线检测/认领
不覆盖）。零 schema 变更。圆盘菜单评估不落地，
理由与复评条件见指导 §3。

降级（如实）：向导为单输入逐题作答（非多字段表单）；
外部改动基线只覆盖 zh/en 正文文件；复刻预览
dashboard-dark.png 沿用旧图。

待真机：向导作答落档手感、外部编辑器改章后检测/
认领、只读实例拒绝、fcitx5 组词期输入不抢焦点。

## v4.2.0（开放与交付，2026-12-31）

工程指导 docs/V4.2.0-工程指导.md。落地：MCP stdio
本机连接（默认关、只读/提议分级、提议文件确认落稿
可撤销、操作记录 jsonl）、版本组标定稿+交付记录
（Exports/version-groups.json）、批量编译真后台
（只读句柄 worker、进度/取消、落库回主线程）。
零 schema 变更。

降级（如实）：MCP 可读写直写未放（提议先行）；
编译取消粒度到格式之间，单格式内部长耗时不逐页
取消；单格式小导出仍同步；复刻预览
dashboard-dark.png 沿用旧图。

验证见 RELEASE-v4.2.0.md（本机实跑记录）。

待真机：外部 MCP 客户端实连、提议接受/撤销手感、
大项目编译不卡 UI 与取消、只读实例拒接受提议。

## v4.1.0（项目画布与案头，2026-12-31）

工程指导 docs/V4.1.0-工程指导.md。落地：书桌页全项目
画布（六类同图拖拽/平移/缩放/筛选/搜索/打开跳转，
位置 layout.json project: 键）、案头收件（research 标签
复用、规则建议、确认归位人物/设定/场景/Beat/素材、
回收站可恢复）、空格预览（输入聚焦不拦截）。零 schema。

降级（如实）：引用行非几何连线；收件文本输入/粘贴，
系统拖放未做；规则建议非 AI；预览仅画布选中对象；
复刻预览 dashboard-dark.png 沿用旧图。

验证（本机实跑 2026-12-31）：cargo test 287 passed /
8 ignored；release --version 4.1.0；ci-checks 30/30
（含 Wayland 证据）；smoke 19/19（Xvfb 进程层）；
bench 四档预算内；对比度 288 对全过；doctor 无严重
问题；临时 HOME 安装实测见 RELEASE-v4.1.0.md。

待真机：画布拖拽缩放手感、300 节点流畅、收件归位
全流程、空格预览与 fcitx5 组词、只读拒写。

## v4.0.0（编辑器内核探针与升级，2026-12-31）

工程指导 docs/V4.0.0-工程指导.md。探针证据：查
gpui-base 1.1.0 源码，Textarea/Editor 同引擎
（InputBaseState<M>），range_to_bounds/cursor_bounds/
hit_test 几何与 TextareaState::set_decorations 文本
装饰（HighlightStyle color/background/weight/style/
fade_out）均公开；Editor 独有仅几何装饰集合/行装饰/
诊断/LSP。裁决不换模式不自绘。落地：浮条 anchored
跟随选区（几何不可得回退顶部，英文新增浮条）、
Ctrl+F 全匹配高亮、标记弱化+加粗斜体标题真渲染、
Focus 非当前段 fade_out 变暗、拖拽插入线、逐字墨效
装饰近似（550ms，组词期不触发）。纯逻辑
src/editor_kernel.rs 单测 6，装饰上限 4000，签名守卫。

降级（如实）：标记字形仍占位非真隐形；墨效为装饰
近似非逐字 alpha；浮条几何取上一帧布局，滚动中
可能一帧滞后；复刻预览 dashboard-dark.png 沿用旧图。

验证（本机实跑 2026-12-31）：见 RELEASE-v4.0.0.md
包与校验节（cargo test/release/Wayland/ci/smoke/
bench/对比度/doctor/临时 HOME）。

待真机：浮条跟随手感与贴顶翻转、查找高亮观感、
标记弱化可读性、Focus 变暗程度、插入线位置、
墨效观感、fcitx5 组词期无干扰、长场景输入延迟。

## v3.4.0（纹理质感与收口，2026-12-30）

工程指导 docs/V3.4.0-工程指导.md。落地：纹理三要素
全界面统一表面系统 SurfaceSpec（src/v3.rs 纯逻辑）——
Container 容器颗粒（活动栏/Explorer/桌面条，确定性
种子、GRAIN_CAP 上限）+ 顶高光/底暗线；Card 卡片
边缘高光暗线 + shadow_sm；Floating 菜单/选区浮条/
Ctrl+F 查找条/toast 统一浮层材质 + shadow_md；Paper
纸面叠纸边线层数随强度（素净1/标准2/浓郁3）只画
边缘、正文纤维因子上限 0.6 封顶；Drag 拖拽预览/
拖拽卡 shadow_lg。强度三档素净/标准/浓郁设置页
直选、默认标准，全界面同步（theme 全局纹理状态
render 时同步，共享组件 card/floating_surface 读
同一规格）。高对比纹理与阴影全关（补 v3.0 遗留
卡片 shadow_sm），选择保留。V3 全程真机验收卡
docs/V3-真机验收卡.md（A 字体/B 右键编辑/C AI
写作/D AI 结构/E 纹理/F 数据更新，遗留降级清仓
评估在卡末）。零 schema 变更，layout.json 沿用
texture 可选字段；字体/右键/编辑/AI 保留。

降级（如实）：GPUI 无 shader，颗粒/高光/叠纸边为
程序化 canvas + 边框阴影近似；卡片不逐张铺颗粒
（成本/噪声，靠边缘与阴影）；纸边描边近似、无真实
不规则纸边几何；复刻预览 dashboard-dark.png 沿用
旧图、html 已更新 v3.4 纹理三档演示（标注非真机
截图）。

验证（本机实跑 2026-12-30）：cargo test 280 passed /
8 ignored（v3.3 基线 279 + surface_spec 统一/高对比
全关/阴影阶梯/正文封顶 1）；release 构建 --version
输出 novel-studio 3.4.0；cargo tree gpui_platform 含
wayland,x11（ci-checks 内断言）；scripts/ci-checks.sh
30 passed 0 failed；scripts/smoke.sh 19 passed
0 failed（Xvfb 进程存活+示例落盘，不证明 Wayland
窗口/IME/纹理观感）；scripts/bench.sh exit 0（四档
预算内）；--contrast-audit 288 对未过 0；--doctor
无严重问题（4 项环境警告）；临时 HOME 预编译包
实测见 RELEASE-v3.4.0.md 包与校验节。

待真机：三档纹理观感与全界面统一感、浓郁档正文
可读、高对比纹理阴影全关与切回恢复、输入延迟/
滚动帧率不回退（验收卡 E 节，A–D/F 一趟）。

## v3.3.0（AI 场景融合下·结构，2026-12-30）

工程指导 docs/V3.3.0-工程指导.md。落地：每页各自 AI，
入口在对象自身（人物/世界观/情节/素材/Research/时间线
卡片右键走 v3.1 命令注册表 + 详情区/画布/Beat 编辑区
按钮），不塞回侧边栏；人物一致性（档案 vs 出场/关系/
设定）、情节逻辑（场景链/依赖/Beat）、素材摘要（带
出处）、设定冲突（条目之间及与正文）、时间线检查
（顺序/时长/人物地点）五动作，面板渲染在对象所在页，
先组装并明示上下文（关系/出场场景/场景链/依赖/节拍/
链接与同标签素材/同分类条目/相邻与同人物同地点事件/
人物档案/术语/词法引用，每项来源可追溯、可展开、
可勾选增删），服从项目 AI 可读范围（目标对象始终
带入并明示，其余超范围默认不带入、勾选即本次授权），
确认后才发送，带入清单记入 ai_history；结果报告型
优先（问题逐条引上下文编号），可选最小修改只改一个
字段、就地 Diff 确认才写入，接受复验字段锚点哈希、
漂移拒绝，只读实例拒写。复用 v3.2 面板/Diff/授权
机制与生成管线（Ollama 流式+取消+ai_history；远程
显式开启走 https 不降级、非流式、取消丢弃）；无模型
本地规则模式照常组装展示上下文并说明启用步骤，
不假装生成。侧边 AI 页保持模型管理与历史总览。
零 schema 变更（ai_history kind 新增 struct-* 取值）。

降级（如实）：字级 Diff 超长字段降级原文/建议对照；
语义 RAG 不在生成前同步阻塞（引用走词法检索）；
真实 Ollama 模型与远程端点本环境无服务未验（管线以
既有 mock Ollama 单测 + structure 纯逻辑单测覆盖）；
复刻预览 dashboard-dark.png 沿用旧图、html 已更新
v3.3 演示（标注非真机截图）。

验证（本机实跑 2026-12-30）：cargo test 279 passed /
8 ignored（v3.2 基线 275 + ai::structure 组装/范围/
提示词出处/字段锚点漂移 4；commands 菜单不变量覆盖
新右键菜单）；release 构建 --version 输出
novel-studio 3.3.0；cargo tree gpui_platform 含
wayland,x11；scripts/ci-checks.sh 30 passed 0 failed；
scripts/smoke.sh 19 passed 0 failed（Xvfb 进程存活+
示例落盘，不证明 Wayland 窗口/IME/AI 手感）；
scripts/bench.sh exit 0；--contrast-audit 288 对
未过 0；--doctor 无严重问题（4 项环境警告，含
ollama 未安装）；临时 HOME 预编译包实测：解包
install 成功 → --version 3.3.0 → --doctor 无严重
问题 → uninstall 后二进制移除、~/NovelStudio
用户数据标记保留。

待真机：真实 Ollama 模型五场景检查全流程（流式、
取消、再生成）、远程 https 端点生成与取消丢弃、
上下文勾选与超范围授权观感、Diff 单字段写入与
漂移拒绝、素材摘要出处保留、只读实例接受被拒、
fcitx5 组词期面板不抢焦点、各页入口可达性。

## v3.2.0（AI 场景融合上·写作，2026-12-30）

工程指导 docs/V3.2.0-工程指导.md。落地：选区浮条/
正文右键 AI 润色·扩写·查一致性真落地（此前占位），
无选区右键/段落旁入口行 AI 续写本段；场景内面板
（Manuscript 正文旁）先组装并明示上下文（出场人物/
相关设定/术语/场景元数据/前文梗概或尾摘录标注非
AI 摘要/词法检索引用，每项来源可追溯、可展开、
可勾选增删），服从项目 AI 可读范围（默认仅选中
文本，超范围默认不带入、勾选即本次授权），确认后
才发送；结果就地 Diff（字级差异高亮、接受/拒绝/
再生成），不确认不改稿，接受复验选区哈希/续写
锚点漂移拒绝；查一致性报告型（问题逐条+可选最小
修改）。复用生成管线（Ollama 流式+取消+ai_history）；
无本地模型但远程端点显式开启时走远程（https 不
降级、非流式、取消丢弃结果）；无模型本地规则模式
照常组装展示上下文并说明启用步骤，不假装生成。
侧边 AI 页退为模型管理与历史总览，历史可重开场景
Diff。零 schema 变更（ai_history kind 新增取值）。

降级（如实）：浮条/续写入口固定编辑器顶部（Textarea
坐标无父容器换算，不假装跟随光标）；英文正文 AI
置灰；字级 Diff 超长选区降级对照；语义 RAG 不在
生成前同步阻塞（上下文引用走词法检索）；真实
Ollama 模型与远程端点本环境无服务未验（管线以
既有 mock Ollama 单测+scene 纯逻辑单测覆盖）。

验证（本机实跑 2026-12-30）：cargo test 275 passed /
8 ignored（v3.1 基线 268 + ai::scene 组装/范围/提示
词/一致性解析/段落锚点续写/字级 Diff/降级文案 7）；
release 构建 --version 输出 novel-studio 3.2.0；
cargo tree gpui_platform 含 wayland,x11；
scripts/ci-checks.sh 30 passed 0 failed；
scripts/smoke.sh 19 passed 0 failed（Xvfb 进程存活+
示例落盘，不证明 Wayland 窗口/IME/AI 手感）；
scripts/bench.sh exit 0；--contrast-audit 288 对
未过 0；--doctor 无严重问题（4 项环境警告，含
ollama 未安装）；临时 HOME 预编译 staging 实测：
install 成功 → --version 3.2.0 → --doctor 无严重
问题 → uninstall 后二进制移除、~/NovelStudio
用户数据标记保留。

待真机：真实 Ollama 模型润色/扩写/查一致性/续写
全流程（流式逐字、取消、再生成）、远程 https 端点
生成与取消丢弃、上下文勾选与超范围授权观感、
Diff 接受落稿与漂移拒绝、段落旁入口定位、只读
实例接受被拒、fcitx5 组词期面板不抢焦点。

## v3.1.0（右键菜单与文字编辑，2026-12-30）

工程指导 docs/V3.1.0-工程指导.md。Textarea 探针
（gpui-base 1.1.0 依赖源码实测）：多光标/列选引擎
内置（Alt+点击加光标、Alt+Shift 拖拽列选，Linux
另支持 Ctrl+Alt）、is_composing 可观测 IME 组词、
index_for_mouse_position 鼠标转偏移、auto_close 仅
Editor 模式（Textarea 无效，配对走应用层）、无拖拽
选中文本行为（应用层实现）、range_to_bounds 为窗口
坐标且无父容器换算回调（浮条精确跟随降级）。

落地：命令注册表 src/commands.rs 同源右键/命令
面板/速查/浮条/工具栏；全对象右键（正文/场景/
章节/人物/世界观条目/情节卡/素材卡/时间线事件/
标签/Research/空白画布/标签页）5–9 动作、分组、
删除置底标红走确认框、快捷键提示、Esc/点外关闭、
↑↓+Enter、钳制不溢出；正文 AI 组占位接现有选区
改写 Diff Review（v3.2 深化）；选区浮条（顶部
居中）；Ctrl+F 当前场景查找（计数/循环跳转/当前
匹配选中）；拖拽文本移动/Ctrl 复制；自动配对+
智能标点可关（layout 可选字段、组词让路）。

降级（如实）：浮条不精确跟随选区；Ctrl+F 无全匹配
装饰高亮；格式标记不真隐形（语义样式已有，
Textarea 无高亮注入面）；拖拽无插入点竖线、跨场景/
跨语言未做；多光标/列选只明示手势。

验证（本机实跑 2026-12-30）：cargo test 268 passed /
8 ignored（v3.0 基线 262 + commands 注册表/菜单/查找/
配对/拖拽逻辑 6）；release 构建 --version 输出
novel-studio 3.1.0；cargo tree gpui_platform 含
wayland,x11；scripts/ci-checks.sh 30 passed 0 failed；
scripts/smoke.sh 19 passed 0 failed（Xvfb 进程存活+
示例落盘，不证明 Wayland 窗口/IME/拖拽手感）；
scripts/bench.sh exit 0；--contrast-audit 288 对
未过 0；--doctor 无严重问题（4 项环境警告）；
临时 HOME 解压预编译包 install→--version→--doctor→
uninstall 实测见 RELEASE-v3.1.0.md。

待真机：各对象右键逐项执行、菜单键盘导航/溢出、
浮条出现/定位、Ctrl+F 跳转滚动、拖拽手感、fcitx5
组词期配对让路、多光标/列选手感、只读实例拒写。

## v3.0.0 字体与现代视觉地基

工程指导 docs/V3.0.0-工程指导.md；默认舒适档字体、标准纹理
（用户拍板）。落地：字号阶梯 XS12/SM13.5/BASE14.5/LG17/
XL20/EDITOR17，scaled_text 下限 11.5px 且密度联动
（舒适 1.00/标准 0.96/紧凑 0.92），活动栏 8px 标签与
workbench/desk strip/拖拽预览硬编码小字消灭（grep
`text_size(px(<数字>` 无结果），图谱画布字号守下限；
层级靠字重 600/500 与墨色。现代视觉：圆角 6/9/12、
卡片/浮层/拖拽层叠阴影、活动栏 60/状态栏 30/标签栏 38、
日间容器加深、夜间现代深色材质+木纹点缀。纹理三要素
（容器微噪点程序化绘制/层叠阴影/1px 高光描边+纸面边缘）
素净/标准/浓郁三档，layout.json 可选字段 `texture`，
正文纤维封顶、高对比关纹理。零 schema 变更。
- 单测新增 5 项（v3 逻辑层：字阶/下限/密度联动/纹理档
  迁移与正文封顶/颗粒确定性/现代 token）；旧 layout.json
  无 texture 字段→标准断言补进既有迁移测试。
- 本轮实测（2026-12-30）：cargo test 262 passed / 8 ignored
  （基线 257，新增 5；中途 1 项 changelog 版本断言随
  CHANGELOG 更新同步为 v3.0.0 后全过）；release
  --version 3.0.0；Wayland 证据 cargo tree gpui_platform
  `default,multithreaded,wayland,x11`；ci-checks 30/30；
  smoke 19/19（首跑因本环境缺 Vulkan ICD 失败 2 项，
  装 mesa-vulkan-drivers 后重跑全过，如实记录）；
  bench 全档预算内；--contrast-audit 288 对全过；
  --doctor 无严重问题（4 项环境警告）。
  临时 HOME 安装实测见 docs/RELEASE-v3.0.0.md。
  待真机：舒适档逐页观感与遮挡、活动栏新标签、纹理
  标准档质感与正文可读性、密度三档切换、200% 字号
  遮挡、fcitx5 组词（本版未碰输入路径）。

## v2.2.0 素材积累画布 + 路径回顾

- 素材画布（Knowledge 折叠区 knowledge:material-canvas）：
  Research 卡片化、拖卡/平移/缩放、位置 layout.json
  `research:<项目目录>` 键（零 schema 变更）；标签数据库
  筛选、类型筛选、搜索；高亮成卡带出处；双向链接增删与
  跳转。路径回顾（Dashboard dashboard:journey，只读）：
  四泳道时间带，点击场景/快照跳转。
- 单测新增 6 项（canvas 逻辑 5 + store 高亮/链接/历程 1）。
- 本轮实测（2026-12-29）：cargo test 257 passed / 8 ignored
  （基线 251，新增 6）；release --version 2.2.0；ci-checks
  30/30（含 Wayland 特性证据）；smoke 19/19；bench 四档
  预算内；--contrast-audit 288 对全过；--doctor 无严重问题；
  临时 HOME 安装实测见交付记录。
  待真机：拖拽手感、位置重启恢复、筛选与跳转、只读实例
  拖卡只写 layout、fcitx5 在搜索/高亮输入框。

## v2.1.0 自动更新提醒

- 打开时后台 GET 版本信息（src/update.rs）：默认源 GitHub
  Releases API（xeoriam/Novel-Studio），兼容 version.json
  清单；有新版 toast + 状态栏「打开下载页」；失败/超时/
  私有仓库 404 静默；开关默认开可关（layout.json
  update_auto_check/update_url/update_dismissed_version）；
  只提醒不自动下载安装，SHA256 路径保留。
- 单测 7 项：清单/GitHub 两种载荷、无效载荷、https 与
  无凭据 URL 规则、跳过此版、重定向、回环 HTTP 服务器
  真 GET + 404 形状。私有仓库真实 404 未联网实测（按
  GitHub 未认证行为与本地 404 单测推定，自动路径静默）。
- 本轮实测（2026-12-29）：cargo test 251 passed / 8 ignored
  （基线 244，新增 7）；release --version 2.1.0；
  --check-update version.json 正确报已是最新；
  ci-checks 30/30、smoke 19/19、bench 四档预算内；
  --contrast-audit 288 对全过；--doctor 无严重问题。
  临时 HOME 安装实测见交付记录。待真机：新版提醒观感、
  打开下载页、关开关后不联网。

## v2.0.0 大版本（阶段 0–5 整档）

工程指导 docs/V2.0.0-工程指导.md；真机验收卡
docs/V2-真机验收卡.md（约 30 分钟编号回报，截图基线须真机
生成并人工确认，复刻预览不是基线；本轮无真机，未假造）。

落地（代码+单测）：

- 阶段1：ViewMemory 选中场景跨视图/重启恢复（layout.json
  可选字段）；折叠头弱化；空状态组件（一句人话+一按钮，
  注册表 10 项，已接无项目/无人物/无时间线等主要页）；
  统一反馈 toast 队列+状态栏色点；Inspector 当前场景卡；
  渐进揭示三提示可关闭持久化。
- 阶段2：Appearance 日间/夜间/高对比，现代主题退役迁移
  （migrate_appearance 全组合单测），旧 theme 字段兼容写回；
  材质/语义色/密度/动效/排版 token；日间色板对比度单测。
- 阶段3：编辑器探针保守路线（保留 Textarea+指示增强，理由
  见指导文件）；SmartType 中文正文补全；图谱 Tab/Alt+方向键/
  双击打开/大图折叠；Freeform 像素拖拽；Beat 平移缩放；
  音效真实录音不变。
- 阶段4：Compile 预览标注；DOCX PAGEREF/STYLEREF、ODT
  index/chapter 域（模板单测断言）；图片 compress 重编码
  （只保留更小）；关系图/Folio PNG（resvg，单测 IHDR）；
  远程 https rustls+webpki 校验+chunked 解码（单测）；
  全部检查真后台线程；术语英文词形+词边界。
- 阶段5：字号缩放覆盖 text_size token（375 处调用机械替换，
  正文独立字号除外）；AppImage/Flatpak 尝试记录见
  DISTRIBUTION.md；clippy 未安装、fmt 现状见下。

诚实降级（不冒充完成）：

- 编译仍在 UI 线程同步执行：JobState/进度/取消/toast 已接，
  大项目编译可能卡界面；真后台化待办（写路径锁语义需设计）。
- 视图滚动偏移为逻辑层（ViewMemory 已备，未接 GPUI 滚动
  容器）；每页折叠计数为逻辑层，未在页眉展示。
- SmartType 仅中文正文；英文/剧本模式未接 UI。
- Inspector 伏笔/目标字数未接真实数据（空字段自动省略）。
- 渐进提示 has_snapshot 未接真实快照状态，可能对已有快照
  用户多提示一次（可关闭）。
- 图谱 Tab 与输入框焦点冲突、200% 字号遮挡、fcitx5、
  Wayland 窗口、音效听感：待真机验收卡。
- PNG 光栅文字依赖系统字体，缺 CJK 字体可能缺字。
- 检查后台线程只读句柄打开失败时错误原因不透传（空结果）。
- 本轮实测（2026-12-29）：cargo test 244 passed / 8 ignored
  （基线 228）；release 构建成功（72MB，117 warnings 含既有）；
  Wayland 证据 cargo tree gpui_platform wayland+x11、二进制
  Wayland 字符串 111 处、ldd libxcb/libxkbcommon 齐；
  ci-checks 30/30、smoke 19/19（Xvfb 进程层，非真机）、
  bench 全过（四档预算内）；--contrast-audit 288 对全过；
  --doctor 无严重问题。AppImage：AppDir 组装验证通过，
  无 appimagetool 未生成 .AppImage（脚本 exit 3 如实报错）；
  Flatpak 无 flatpak-builder/flatpak，未产出。临时 HOME
  实测：install 成功 → --version 2.0.0 → --doctor 无严重
  问题 → uninstall 后二进制移除、~/NovelStudio 用户数据
  文件原样保留。
- fmt/clippy 现状（2026-12-29 实测）：rustfmt 1.11 已装，
  `cargo fmt --check` 报 2736 处 diff（既有手写风格与 rustfmt
  默认风格长期不一致，非本轮引入；未大面积重排以免掩盖本轮
  diff）；clippy 未安装（`cargo clippy` 明确报错需
  `rustup component add clippy`），未跑。

## 固定测试数据：示例项目《雾港来信》

所有冒烟/回归都以首次启动自动创建的示例项目为固定数据（隔离目录：
`NOVEL_STUDIO_HOME=$(mktemp -d)`，绝不碰真实 `~/NovelStudio`）。其内容由
`src/store/sample.rs` 固定生成，逻辑层测试逐项断言：

| 数据 | 固定值 |
|---|---|
| 章节 / 场景 | 2 章（雾港、守夜人）/ 3 场景（抵达、第一封信、旧档案） |
| 人物 / 关系 | 3 人（林晚舟、老陈、沈雾）/ 3 条结构化关系 |
| 世界观 / 关联 | 3 条（雾港、雾中人、守夜人公会）/ 2 条 world_links |
| 时间线 | 2 事件（灯塔大火 sort=1.0、林晚舟抵达雾港 sort=2.0） |
| 术语 | 3 条（林晚舟、雾港、灯塔→lighthouse，故意留未译场景供检查演示） |
| 情节依赖 | 2 条 scene_deps（抵达→第一封信→旧档案） |
| 双语正文 | 场景「抵达」中英双语，其余中文 |

改示例数据必须同步改 `src/smoke_logic.rs` 断言与本表。

## 自动化已覆盖

### 逻辑层（cargo test，v0.7.0 共 99 passed / 3 ignored）

冒烟路径等价测试（`src/smoke_logic.rs`，新增 8 个）：

- 打开示例项目：播种一次、列表、打开，各模块数据计数与正文/落盘布局断言
- 模块切换状态机：`Module::NAV` 顺序、Ctrl+1..8 映射、未知键不切换、
  Settings 不在数字键映射内、9 模块 label 唯一、图标 SVG 已嵌入
- 编辑保存往返：改正文（中英）→ 重开项目 → 内容在盘上、改前快照存在
- 导出：预览计数（2 章/3 场景/字数/预计页数）、MD 含书名与正文、
  DOCX/ODT 落 `Exports/` 且为 zip 包（PDF 需系统 CJK 字体，由 export
  测试覆盖，不在冒烟里断言，免字体缺失的机器误红）
- AI Diff Review 接受：建议先记录不落稿 → 接受写正文 + 历史标记采纳 +
  采纳前快照 → 历史回退恢复原稿
- AI Diff Review 拒绝 + 选区改写：拒绝后正文逐字节不变、历史标记 -1、
  不可回退；选区接受只替换捕获范围；正文漂移时拒绝替换（防错位）
- 主题切换循环 Auto→Dark→Light→Auto；标签 key 互异/稳定/可解析

其余 91 个既有测试覆盖：存储 CRUD/迁移、回收站、备份包、完整性检查、
快照治理、搜索/RAG 词法与向量增量、检查规则与忽略反馈、图谱布局/平移
缩放数学、分页、导出模板/PDF 字体子集自检/DOCX-ODT 往返导入、AI 历史/
提示词/预算/召回、快捷键冲突检测、Git 真实往返、Restic 命令构造等。
3 个 ignored 为手动测试（导出样例供外部验证、LibreOffice 文件导入、
50 万字基准），命令见 docs/EXPORT.md。

### 进程层（scripts/smoke.sh，CI 门禁）

- `--version`（与 Cargo.toml 一致）/ `--help` / `--doctor` 退出码、
  未知参数退出 2
- Xvfb 无头启动：进程存活、示例项目在隔离目录落盘
  （project.json/project.db/Manuscript 中英/Exports/Assets、≥3 个 .md）、
  播种后继续存活；二次启动不重复播种（仍 1 个项目）
- 前提：Xvfb + Vulkan ICD（真 GPU 驱动或 lavapipe 软件渲染，
  `sudo apt install xvfb mesa-vulkan-drivers`）。**无 Vulkan ICD 时
  GPUI 窗口不开、示例不落盘，脚本明确失败并给出诊断，不假装通过。**
  本地开发 VM 初始即无 Vulkan ICD，实测进程存活但示例不落盘；
  装 mesa-vulkan-drivers 后窗口真开、冒烟全过（见 README 已知限制）。

### CI 断言（scripts/ci-checks.sh，CI 门禁，本地可复现）

- `cargo tree` 断言 gpui_platform 含 `wayland`+`x11` 特性（缺失即红，
  防 v0.5.0 窗口不显示 bug 回归）
- `assets/icons/*.svg` ≥ 24、LICENSE-lucide.txt 存在、每个文件含 `<svg`
- 二进制 `--version` 与 Cargo.toml 一致；`ldd` 无未解析库且含
  libxcb/libxkbcommon/libxkbcommon-x11；二进制含 Wayland 后端字符串
- `fc-list :lang=zh` 有中文字体；各脚本 `bash -n`；.desktop 有 Exec=
- fmt/clippy：**非门禁**（informational job）。现有代码非 rustfmt 干净
  （v0.7.0 实测 705 处 diff），clippy 本地未装未验证干净；设为门禁会让
  CI 恒红且不抓回归。做完专门的格式化/clippy 清理提交后再升为门禁。

### 截图框架（scripts/screenshot.sh，非 CI 门禁）

Xvfb + ffmpeg x11grab 截关键页，与 `tests/screenshots/baseline/<page>.png`
对比（均值绝对差 + 差异像素占比双阈值，默认 2.0 / 1.0%），报告写
`tests/screenshots/out/report.txt`。黑帧检测：非黑像素 <1% 判失败，
绝不把黑屏报成通过。无基线时退出 2（截到了但没得比，不算通过）；
`--dry-run` 只打印计划退出 3；`--update-baseline` 写基线。

**基线必须在有 GPU/Wayland 的机器上生成或确认**：Xvfb+lavapipe 是
X11 软件渲染，字体/主题（Auto 跟随会话）/缩放与真机不同，此处基线
只能证明「Xvfb 下仍渲染成这样」。无 xdotool 时只能截 Dashboard
（首屏），其余页明确报 SKIP 不假装截过；装 xdotool 后用 Ctrl+2..8/
Ctrl+, 切页。

## 真机手测清单（自动化未覆盖，逐项勾）

环境：Niri/Wayland 真机、fcitx5、示例项目《雾港来信》（或副本）。
每项记录：通过/不通过 + 现象截图。发现问题先记 TODO，不要改测试数据掩盖。

### Wayland 窗口与渲染
- [ ] 普通构建/预编译包双击或命令行启动，窗口在 Niri 正常显示、平铺/浮动切换正常
- [ ] 窗口缩放（窄 <1100px Inspector 收起、<800px Explorer 收起）、HiDPI 缩放下文字/图标清晰
- [ ] 主题 Auto 跟随系统、Dark/Light 切换即时生效；Lucide 图标与 Tooltip 悬停正常
- [ ] `--doctor` 输出与真机环境相符（Wayland 会话、fcitx5、中文字体、图标数）

### 输入法（fcitx5 真机 20 项，v0.7.1 扩充；开发环境无 fcitx5，未验）
环境：Niri/Wayland + fcitx5（拼音或 Rime），示例项目副本。每项记录通过/不通过+现象。
1. [ ] 正文组词：拼音输入整句，预编辑串显示正常、候选框跟随光标不遮挡正文
2. [ ] 选词上屏：数字键选词、空格上屏首选、翻页键（-/= 或 PgUp/PgDn）正常
3. [ ] 组词中 Esc：取消组词不丢已上屏文字、不退出专注模式、不关浮层
4. [ ] 组词中 Ctrl+S：不误触发保存快照命令，组词不被打断
5. [ ] 组词中 Ctrl+K / Ctrl+/：不误开命令面板/速查，组词继续
6. [ ] 组词中退格：逐字母删拼音而非删已上屏汉字；删空后退格删正文
7. [ ] 组词中方向键/光标移动：候选选择与光标移动互不串扰
8. [ ] 中英文切换：Shift 或 Ctrl+Space 切换后立即生效，状态指示正确
9. [ ] 全角标点：，。、；：「」《》输入正确，半角模式标点正确
10. [ ] 中英混排：中文后直接输英文单词/数字，空格与标点不吞字
11. [ ] 长句组词：连续输入 50 字以上拼音不卡顿、不丢字母
12. [ ] 撤销/重做：上屏后 Ctrl+Z 撤销整段、重做恢复，组词中 Ctrl+Z 不误触发
13. [ ] 选区替换：选中正文后组词上屏，选区被新词替换且只替换一次
14. [ ] 搜索框输入：命令面板搜索框中文组词选词正常，Enter 执行不误上屏
15. [ ] 表单输入：人物/设定/术语表单中文输入与自动保存正常
16. [ ] 双语对照：中英双栏切换输入，输入法状态不串栏
17. [ ] 专注模式输入：组词、选词、Esc 取消组词与 Esc 退出专注不冲突
18. [ ] 防抖保存：组词未上屏时停手 >800ms，预编辑串不被写盘、不闪烁消失
19. [ ] 窗口失焦/切回：组词中切到其他窗口再回来，无残留预编辑串、不重复上屏
20. [ ] Emoji/特殊符号：fcitx5 表情与符号面板插入后保存重开不乱码

### 拖拽（手感与落点）
- [ ] 情节看板：卡片同章改序、跨章拖拽，落点高亮准确，放手后顺序落盘（重启仍在）
- [ ] 标签拖动改序（含固定标签不可关闭、重启恢复顺序）
- [ ] 时间线泳道：拖动事件块左右移动改 story_sort 并落盘，冲突提示随之更新
- [ ] 图谱平移：关系图/依赖图/世界观图谱/时间线泳道空白处拖动平移不误选节点
- [ ] Explorer/Inspector 分隔条拖动调宽，重启恢复宽度

### 时间线与图谱缩放
- [ ] 时间线泳道 50%–400% 缩放按钮/滚轮（如有）步进平滑，事件块不重叠错位
- [ ] 图谱缩放后节点搜索定位、筛选、折叠、自动布局结果可读（长项目节点拥挤程度）

### 快捷键冲突
- [ ] 默认快捷键逐个验证：Ctrl+K/P 面板、Ctrl+B/J 面板、Ctrl+Shift+F 专注（Esc 退出）、
      Ctrl+S 保存快照、Ctrl+, 设置、Ctrl+/ 快捷键速查、Ctrl+1..8 切模块
- [ ] Settings 改绑定：与已有绑定冲突时明确提示；改后新绑定生效、旧绑定失效；恢复默认可用
- [ ] 与 Niri 系统快捷键冲突项记录（哪些被合成器截获）

### v0.6.0 数据安全复测
- [ ] 编辑停手约 800ms 自动落盘；Ctrl+S/切场景立即 flush；状态栏保存状态正确
- [ ] 删除场景/章节/人物/设定进回收站，撤销删除、回收站恢复/彻底删除均正确
- [ ] 项目备份包导出→恢复为新项目（不覆盖）；损坏包被拒绝
- [ ] 每日自动备份在项目 backups/ 生成、保留 7 份；快照差异查看正确

### v0.7.0 新功能复测
- [ ] 导出面板：三模板×封面/目录/页眉页脚/章前分页，预览确认后导出；
      PDF 在真机阅读器（Evince/浏览器）中文字形、目录页码、书签正确；
      DOCX/ODT 在 LibreOffice/Word 打开版式正常；DOCX/ODT 反向导入往返
- [ ] AI：Ollama 真机连接、模型切换、流式输出、超时/取消；选区改写 Diff
      接受/拒绝；AI 历史重开 Diff/回退/对比
- [ ] RAG：`ollama pull bge-m3` 后真机向量化、索引进度/失败重试/增量重建、
      语义召回质量（召回测试集结果记录）
- [ ] 检查中心：忽略一次/忽略此类/误报反馈保存与重启恢复；规则配置改后生效
- [ ] Restic 真机 init/backup/snapshots/restore 到隔离目录（密码不入项目文件）
- [ ] 截图基线：在真机（GPU/Wayland）生成/确认基线后，screenshot.sh 对比通过

### v0.8.0 上半结构骨架复测（R-01/R-02/R-03/R-07）
- [ ] Binder：Explorer 顶部「模块/Binder」切换与重启恢复；七分组条目齐全
      （Research 文件、Plot 场景卡/依赖、Trash 恢复/彻底删除）
- [ ] Binder 文件夹：新建嵌套文件夹、重命名、删除后条目回组根；折叠/展开重启恢复
- [ ] Binder 拖拽手感：章节拖动改序（Manuscript/Plot/导出顺序一致）、场景跨章拖动、
      人物/设定拖入文件夹、拖到分组头回组根；↑/↓ 兜底排序
- [ ] Binder 多选：复选框、Ctrl 点选、Shift 范围选；批量移动到文件夹、
      批量删除进回收站、批量改状态/标签/POV/编译开关后「撤销批量修改」一次全回退
- [ ] Collections：手动集合加入/移除/集合内排序（原文顺序不变）；智能集合条件编辑
      （字段/运算符/值、多条件 AND），改场景 POV/状态后成员自动变化；
      集合设为导出范围后导出面板预览与实际导出只含集合场景（两种顺序各验一次）
- [ ] Inspector 元数据：摘要/状态（自定义状态增删）/标签颜色/目标字数/完成度/
      出场人物/时间线关联/编译开关保存与重启恢复；自定义字段五类型新建与值校验报错
- [ ] Outliner：列头排序、状态/POV/标签/类型/文本筛选、列显隐与列宽重启恢复、
      分组、行内编辑（标题/状态/POV/标签/目标字数）后 Binder 同步、
      多选批量修改+撤销、导出 CSV/Markdown 到 Exports/、保存筛选为智能集合
- [ ] 旧项目迁移：v0.7.1 项目副本首次打开后 backups/ 有 pre-migration-*.db，
      正文不丢；只读第二实例 Binder/Collections/元数据/Outliner 编辑被拒并提示
- [ ] 上述输入框 fcitx5 中文输入（文件夹名/集合名/条件值/元数据/行内编辑）

### v0.8.1 下半写作流复测（R-06/R-08/R-12/R-13/R-05/R-23/R-33/R-17/R-35）
- [ ] Corkboard：网格拖卡跨章改序、拖章节标题改章序，Manuscript/大纲/导出顺序一致，
      「撤销重排」一次回退；按章折叠、状态/标签过滤、密度三档；双击进正文、卡片分屏
- [ ] Corkboard Freeform：点选卡方向移动后顺序不变，「提交布局」后按阅读顺序写回，
      「放弃自由布局」顺序未改；重启后已提交位置保留
- [ ] Scrivenings：Binder 多选/整章连续打开，分隔条折叠，多场景连贯编辑后
      「保存全部」逐场景回写（制造一处失败看标记）；只读审阅不保存；撤销不串场景
- [ ] 专注/打字机：居中/上 1/3/关切换、纸宽/字号/行距/背景主题、会话目标进度；
      Esc 退出后光标选区保持；fcitx5 组词中打字机滚动不劫持候选窗（清单 17 项）
- [ ] 分屏：场景中/英、人物、设定、笔记四类目标切换；锁定只读后编辑不保存；
      跟随当前场景联动；左右/上下切换；拖分隔条改比例重启恢复；关闭一侧另一侧不受影响；
      专注模式参考栏开/关
- [ ] 模板库：五种项目模板各建一项目查章节/场景/标签/卡片；结构/卡模板应用到当前项目；
      自定义模板保存→导出文件→导入应用往返；坏模板文件被拒绝并说明
- [ ] 报告中心：四类报告生成与筛选，导出 Markdown/CSV/PDF 并在阅读器打开；
      删除被引用人物后报告标「引用缺失」；报告生成前后正文不变
- [ ] 数据安全：加密备份导出→错密码恢复被拒且无新项目→正确密码恢复为新项目；
      恢复演练通过报告与临时目录清理；备份提醒状态栏显示；归档/恢复归档，
      当前打开项目归档被拒；旧项目（v0.8.0 副本）打开迁移前备份存在、正文不丢；
      只读第二实例 Corkboard/Scrivenings/笔记/书签/模板/报告导出/加密备份均被拒
- [ ] 导航：Alt+←/→ 跨模块（人物→场景→设定）逐步返回原位置，与 Niri 快捷键冲突记录；
      Ctrl+P 模糊搜索与 @人物/#设定//命令 前缀；关闭标签后命令面板恢复；面包屑正确；
      笔记保存重开在、导出不含笔记；书签跳转与改文后偏移失效提示
- [ ] 上述新输入框 fcitx5 中文输入（标签过滤/模板名/报告筛选/笔记/书签/密码框）

### v0.9.0 上半交付复测（R-19/R-20/R-21）
- [ ] Compile：保存「某出版社 A5 投稿模板」预设（项目级+全局各一）重启后切换可用；
      状态过滤 Final 只出最终场景且目录页码正确；集合/选中范围、双语对照/分册、
      匿名投稿（封面/元数据无作者）、奇偶页页眉页脚、场景标题+目录深度 2
- [ ] 批量编译组合包 PDF+DOCX+EPUB 一次生成，Exports/manifest.json 字段齐全，
      backups/ 有 pre-export 安全快照；编译前检查对空场景/未翻译/缺图/坏链接有提示
- [ ] PDF 在阅读器打开：中文无缺字、目录页码与内链跳转、书签、封面无页码、
      脚注页底/尾注、引用块/表格/图片；DOCX/ODT 在 Word/LibreOffice/WPS 打开
      不报错，TOC 域可更新页码，样式表/页眉页脚/脚注/图片 alt 正常
- [ ] EPUB 在 Calibre/Apple Books/Thorium 打开：中文目录、封面、嵌入字体正常；
      RTF/HTML（单文件与分章）/Fountain 导出打开检查
- [ ] 导入真实文件：EPUB 按目录拆章、HTML 标题段落图片链接、Fountain 场景头、
      RTF、含图片脚注标题层级的 DOCX（表格/批注转批注）；导入前预览数字与实际一致，
      导入后迁移报告；坏文件导入失败且原项目不变
- [ ] 上述新输入框 fcitx5 中文输入（作者/预设名/状态标签过滤）；只读第二实例
      Compile/保存预设/导入均被拒

### v0.9.1 编辑深度复测（R-14/R-15/R-16/R-18/R-25/R-27–R-30）
- [ ] 工作台入口：Activity Bar Workbench/Ctrl+9 打开，六页签切换；
      Wayland 窗口正常显示、活动栏 9 图标不溢出
- [ ] 修订：开轮次改文保存→预览颜色/下划线正确→逐条接受/拒绝恢复原文→
      改动锚点后失效标注与重新定位→结束轮次重启后待处理仍在；
      导出显示修订/接受全部/仅最终稿三模式在阅读器/Word 打开核对
- [ ] 批注线程：回复、状态三态切换、汇总数字、审阅报告导出打开；
      脚注/尾注插入光标处、侧栏改内容、切换类型、删除，导出脚注位置正确
- [ ] 查找替换：三范围/正则/整词/忽略标点预览勾选、点击定位选区正确、
      替换后回滚恢复、保存搜索集合在集合页可见
- [ ] 样式字数：八类样式改字体字号行高缩进段距对齐保存重启恢复；
      选区加「」《》“”不打断 fcitx5 组词；标点规范化后快照可恢复；
      字数口径切换与导出预览/清单一致
- [ ] 目标历史：五类目标保存重启恢复、状态栏今日/会话进度、
      热力图周/月与精确/近似切换、无数据时为空不伪造
- [ ] 检查工作台：13 规则开关/级别/阈值、运行分组、详情复制建议、
      批量忽略/取消/误报、报告导出、历史对比；AI 检查未连接标不可用，
      连接后与本地分离标注模型/置信度
- [ ] AI 深度（真 Ollama）：2–4 候选生成并排、采纳/拒绝/重生成/部分段落、
      回退、改原文后采纳被拒；模型列表上下文/任务绑定生效；
      提示词版本/A-B；评测一键运行保存对比；RAG 三模式引用跳转高亮、
      过时标记、索引暂停恢复取消；Style Card 仅选中引用；AI 段落导出排除
- [ ] 远程端点：默认关不联网；开启填错地址失败分类与修复建议；
      密钥不在项目目录/日志中（grep 项目目录无密钥）；https 被拒绝说明清楚
- [ ] 上述全部新输入框 fcitx5 中文输入；只读第二实例工作台全部写操作被拒；
      项目禁用 AI 后 AI 页签操作明确拒绝、本地功能照常

## v0.9.2 补轮真机回归（R-04/R-09/R-10/R-24/R-32/R-34/R-36）

> 开发环境已验：cargo test 全过（含新增 13 项）、release 构建、
> gpui_platform wayland+x11 依赖树证据、ci-checks/smoke/bench 复跑、
> 临时 HOME 安装→--version 0.9.2→--doctor→卸载后用户数据保留。
> 以下为真机待验，未验证不声称已验。

- [ ] R-04 Research：导入真实图片（预览显示/缩放）、真实 PDF（多页跳页/书签/
      摘录页码正确、原 PDF 未改）、网页快照真实站点（HTML/MD/来源 URL）、
      @research 引用插入后正文显示、编译附录只含显式加入项、Scrapbook
      跨项目可见且删项目不影响、RAG 勾选 Research 后引用命中
- [ ] R-09 Beat Board：卡片拖动手感与落点、分组/颜色/标签保存重启恢复、
      Flow Line 四种类型、模板生成后分配场景完成度、删除/合并影响提示
- [ ] R-10 结构重组：多选批量移动/合并/拆分/复制模板的 Impact Preview
      与实际一致、撤销/重做/恢复到操作前、导出顺序与预览一致
- [ ] R-24 实体图谱：扩展字段 fcitx5 输入、别名归并统计、矩阵显示、
      图谱筛选/布局切换、导出 SVG 在浏览器/Inkscape 打开、删除引用确认
- [ ] R-32 快照：里程碑三范围、批量快照进度、Split Diff 词级高亮与
      差异跳转定位、逐段恢复、清理策略不删里程碑、快照包 manifest 校验
- [ ] R-34 Git：真实远程推送/拉取（系统凭据）、冲突文件指引可操作、
      .gitignore 合并不丢用户行、提交模板填充
- [ ] R-34 Restic（本环境无 restic，真机必验）：安装→复制命令初始化→
      备份→快照列表→恢复到隔离目录→校验和对比报告；密码不出现在
      项目文件/日志/argv（grep 验证）；状态机各状态显示正确
- [ ] R-36 引导：全新数据目录首次启动四步（跳过/完成两条路）、导览清单
      打勾重启保留、模块帮助、错误诊断复制、更新日志要点、HELP.md 离线可读
- [ ] 只读第二实例：本轮全部新写路径（Research/Beat/结构/里程碑/Gitignore/
      图谱导出）被拒且提示清楚；旧项目（v0.9.1）打开迁移备份生成、正文不丢

## v1.0.0 专业化真机回归（R-11/R-22/R-26/R-37/R-40）

> 开发环境已验：cargo test 全过（保留 191，新增 19）、release 构建、
> Wayland 依赖树证据、ci-checks/smoke/bench 复跑、对比度审计全过、
> 临时 HOME install→--version 1.0.0→--doctor→uninstall 数据保留、
> install.sh --prefix 实测、AppDir 组装验证。
> 以下真机待验，未验证不声称已验。

- [ ] R-11：双世界线切换事件不串、分组折叠重启保留、事件关联场景后
      Inspector/对齐视图一致、相对时间标签显示、CSV/MD 报告打开核对
- [ ] R-22：剧本项目类型切换、Ctrl+1..6 与 fcitx5 组合不冲突、Enter/Tab
      推进手感、双人对话并排显示、场景号锁定后插入得 A/B 号、
      Format Assistant 五类以上错误检出与确认修复、标题页/页码、
      制作报表、小说↔剧本互转确认、剧本 PDF 在阅读器打开分页/大写正确
- [ ] R-26：新增第三语言（如日语）输入法录入、旧中英正文不变、术语
      CSV/TMX 导出再导入一致、仪表盘四状态与实际一致、源文改动后
      过期标记、左右/上下/分册导出场景 ID 对齐、标点提示
- [ ] R-37 键盘：全流程不用鼠标完成新建项目→写作→检查→导出；
      焦点环可见、Esc 关对话框、Ctrl+0 进 Professional
- [ ] R-37 显示：高对比深/浅可读、字号 200% 工具栏不遮挡文字不截断、
      高 DPI 1x/1.25x/1.5x/2x 与混合缩放、减少动态开关
- [ ] R-37 读屏：Orca + Wayland 读主要控件与保存状态（已知限制，
      记录实际可达范围，不预设通过）
- [ ] R-37 IME 矩阵（fcitx5 中文 20 项）：拼音上屏/候选翻页/数字选词/
      回车上屏原文/Esc 取消/长按退格/全角标点/中英切换/Emoji/
      组合中 Ctrl+S/组合中切场景/候选窗不被 Ctrl+1..9 劫持/Rime 双拼/
      五笔/长句组合/选区替换后组合/撤销后组合/专注模式组合/
      分屏两侧组合/剧本 Ctrl+1..6 与组合不冲突
- [ ] R-37 IME 基础（日/韩/越）：假名转换与全半角、韩文音节组合与
      退格逐字母、越南语声调组合与快捷键不冲突
- [ ] R-40：--prefix 安装到自定义目录启动、桌面菜单图标/MIME 关联
      .novel 与 .md、命令补全生效、手动检查更新全流程（清单→SHA256
      核对→升级前备份→覆盖安装→回滚旧包）、降级打开新库只读提示
- [ ] R-40 AppImage/Flatpak：装 appimagetool 生成 .AppImage 后运行
      （FUSE、Git/Restic/Ollama 集成）；flatpak-builder 构建运行
      （沙箱内工具不可见的降级提示是否清楚）
- [ ] 只读第二实例：本轮全部新写路径（时间线/剧本/语言/术语导入/
      导出/升级前备份）被拒且提示清楚；旧项目（v0.9.2）打开迁移
      备份生成、正文逐字节不丢

## 运行方式速查

```bash
cargo test                                   # 逻辑层（含冒烟等价）
cargo build --release
bash scripts/ci-checks.sh                    # CI 断言（本地复现）
bash scripts/smoke.sh                        # 进程层冒烟（需 Xvfb+Vulkan ICD）
bash scripts/screenshot.sh --dry-run         # 截图计划
bash scripts/screenshot.sh                   # 截图对比（无基线退出 2）
```

## v1.1.0 Nocturne Desk 真机回归

> 开发环境已验：cargo test 全过（保留 210，新增 nocturne 8）、release 构建、
> Wayland 依赖树证据、ci-checks/smoke/bench、对比度审计三主题×六纸×四灯极值全过。
> 临时 HOME install→--version 1.1.0→--doctor→uninstall 数据保留实测：
> 初版打包时被系统执行风险检查拦截、**当时未做**；2026-12-25 晚更正版
> 重新打包时已补做并通过（--version 输出 novel-studio 1.1.0、--doctor
> 无严重问题、卸载后 ~/NovelStudio 数据保留）。双包内含 REGRESSION.md
> 与 9 个音效 WAV。以下真机待验，未验证不声称已验。
> （更正 2026-12-25 晚：初版 REGRESSION.md 误写该安装实测已完成，
> 特此纠正并记录补做结果。）

- [ ] 三主题切换不闪屏、现代主题安全阀切回 v1.0 外观、重启恢复 Studio 配置
- [ ] 六纸×三主题切换光标/选区/滚动不丢；纸纹不影响选区复制与 IME
- [ ] 四灯开关/亮度/窗格列数倾斜实时跟随无闪；拉绳台灯点击；关全部灯退回纸面
- [ ] 快速输入字车不堆积不丢字、回车回位、退格短击、行末铃视觉提示
- [ ] 音效：按键/空格/退格/回车真实录音出声、音量/预设/静音、空格选词不重复键音、
      系统播放器（paplay/pw-play）在 Niri 会话可用、视听偏差主观可接受
- [ ] fcitx5 20 项全测（组合中装饰不抢焦点、候选窗不被遮挡）
- [ ] Focus 进出光标选区滚动不丢、拉绳隐藏、Esc 可断
- [ ] Studio 改动重启恢复、配置 JSON 导出导入、恢复默认
- [ ] The Press Folio SVG/PDF 在阅读器打开（蜡封/缎带/署名）、Archive 删除、只读拒写
- [ ] 画质四档与 Auto 降档提示、HUD 帧率/输入延迟数值、Low 档编辑流畅度
- [ ] 减少动态三档、高对比关纸纹光效、墨滴/竖线/块状光标
- [ ] 截图基线真机生成（scripts/screenshot.sh --update-baseline 后人工确认）

## v1.2.0 呈现优化真机回归（阶段1-3）

> 开发环境已验（2026-12-26）：cargo test 222 passed / 8 ignored（v1.1.0 为 218，
> 新增：正文对比度≥7:1 六纸×四灯×色温极值、哑光金属 token、电报机预设迁移、
> 图谱 fit 不裁切、手动位置撤销/重置、拖动 4px 阈值）；release 构建
> --version 1.2.0；--contrast-audit 290 对全过；ci-checks 30/30（含 Wayland
> 特性证据）；smoke 19/19；bench 全过（300 场景打开中位 ~5ms）。
> 音效：源录音自 Wikimedia Commons 同一文件重新获取并核许可（CC BY 4.0，
> Work With Sounds / Konrad Gutkowski），return.wav 重切 0.74s、9 WAV 同源
> 后期处理（scripts/process-sounds.py，峰值 ≤0.75、响度统一）——听感未经
> 人耳试听，清脆/柔和程度以真机试听为准。
> 临时 HOME 安装实测已做：预编译包 staging 目录 install.sh → --version
> 输出 novel-studio 1.2.0 → --doctor 无严重问题（对比度 290 对全过）→
> uninstall 后 ~/NovelStudio 数据保留。双包内含 docs/REGRESSION.md 本节、
> 9 个音效 WAV 与 LICENSE-NOTICE.md。以下真机待验，未验证不声称已验。

- [ ] 满版纸面：Manuscript 中文/双语/分屏纸张铺满、无右侧黑空白；侧栏开关/
      窗口缩放纸面自适应；正文栏居中、行宽舒适；六纸×三主题正文清晰不被纹理干扰
- [ ] 木质工具条：灯光短标签点击开关、拉绳台灯、字车/字头跟随列、回车回位；
      Studio 高级参数折叠/展开、改动重启恢复、现代主题安全阀切回
- [ ] 音效试听：return 回车清脆短促无杂音；连续打字整体柔和清新不刺耳；
      空格选词不重复、快速输入不堆积；清晰机械/柔和/夜书房/静音预设与音量
- [ ] 关系图：拖节点连线实时跟随、松开落位、关重开位置保持；拖空白平移、
      滚轮缩放 50–200%、适应窗口全图可见、撤销移动/重置布局可恢复；
      单击打开详情不被拖动误触发；世界观/情节图同验
- [ ] fcitx5 中文输入（组合/上屏/候选窗）与满版纸面、图谱搜索框不冲突
- [ ] 只读第二实例：图谱拖动位置只写 layout.json，不写项目库；正文编辑仍被拒

## v1.3.0 呈现收敛真机回归（阶段4）

> 开发环境已验（2026-12-28）：cargo test 228 passed / 8 ignored
> （v1.2.0 为 222，新增 presentation 6：注册表键唯一/页面齐全、
> 49 区默认折叠、未知键永不隐藏、toggle/open、过期键清理、
> layout.json 往返+旧配置兼容、命令面板搜索）；release 构建
> --version 1.3.0；--contrast-audit 290 对全过；ci-checks 30/30
> （含 Wayland 特性证据 gpui_platform wayland,x11）；smoke 19/19；
> bench 全过（300 场景打开中位 ~7ms）。
> 临时 HOME 安装实测已做：预编译包 staging 目录 install.sh →
> --version 输出 novel-studio 1.3.0 → --doctor 无严重问题
> （对比度 290 对全过）→ uninstall 后 ~/NovelStudio 数据保留。
> 双包内含 docs/REGRESSION.md 本节、9 个音效 WAV 与
> LICENSE-NOTICE.md。
> 以下真机待验，未验证不声称已验。

- [ ] 逐页第一屏：引导 3 步、Dashboard 继续写作+进度、Manuscript
      纸面（工具栏三件）、Focus 纸面+当前行、Characters 卡片+图、
      World 树+条目、Plot 看板/大纲/Corkboard、Timeline 泳道+冲突
      摘要、Knowledge 术语+检查、AI 状态+任务+Diff、Press 预览+
      导出、Studio 主题/纸/灯/声音/画质——无高级项平铺、无调试信息
- [ ] 折叠展开/收起手感与折叠头摘要（统计数、引用数、问题数）；
      展开后重启应用状态恢复（layout.json section_expanded）；
      折叠区内功能逐项可达（版本/分屏/批注、Beat/结构重组、
      Research/RAG、Git/Restic、快捷键、Compile 高级等）
- [ ] 活状态自动露出：AI 引用生成后、术语检查运行后、工具在用时、
      Plot 依赖图/Outliner 当前视图时，折叠区自动展开不藏状态
- [ ] 命令面板 Ctrl+K 搜区名（如「统计」「RAG」）跳转并展开对应区
- [ ] 活动栏分组与中文短标签可辨；Inspector/Explorer 折叠后
      元数据/笔记/Collections 仍可达；现代主题安全阀切回正常
- [ ] fcitx5 中文输入与折叠头点击、命令面板搜索不冲突；
      只读第二实例下折叠只写 layout.json、不写项目库
