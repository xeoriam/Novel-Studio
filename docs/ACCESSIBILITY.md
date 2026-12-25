# 无障碍、国际化与输入法（R-37，v1.0）

## 已实现

- **键盘全流程**：Ctrl+1..9/0 切换模块（含 Professional）、Ctrl+K/P 命令面板、
  Ctrl+/ 快捷键速查、Alt+←/→ 导航历史、Esc 关闭对话框/浮层并取消待确认修复。
  焦点顺序：活动栏 → 资源管理器 → 标签栏 → 编辑器 → 检查器 → 状态栏
  （逻辑模型 `a11y::FocusOrder`，含对话框焦点陷阱与 Esc 退出，单测覆盖）。
- **焦点环**：Professional「无障碍」页可开关；开启时当前模块与确认态按钮有
  明确视觉指示。
- **对比度审计**：深色/浅色/高对比深/高对比浅四套主题主要文本
  （primary/secondary/muted/accent × app/panel/card）全部 ≥ 4.5:1
  （WCAG 2.1 AA）。明细：`novel-studio --contrast-audit`；单测
  `theme_palettes_pass_aa_for_primary_text` 守卫 token 变更。
  v1.0 为达标调亮了深色 muted、调暗了浅色 secondary/muted。
- **高对比模式**：纯黑/白底、无装饰透明、文本 ≥ 7:1（Professional 页开关，
  持久化 layout.json）。
- **减少动态**：开关持久化；本应用当前无装饰动画，开关保证未来动效默认关闭。
- **界面字号缩放**：80%–200%，作用于 Professional 页与标题层级；正文字号在
  专注/样式设置中独立调节。全界面像素级缩放为已知简化（见下）。
- **UI 字符串资源化**：主要界面字符串走 `a11y::ui_string` 中英资源表
  （31 个键，单测保证双语完整且不雷同），Professional 页可切换界面语言；
  日期/数字本地化格式（`format_date_locale`/`format_number_locale`）。
- **IME 回归矩阵**：fcitx5 中文 20 项 + 日文/韩文/越南语各 3 项基础项，
  单一数据源 `a11y::IME_MATRIX`，清单见 docs/REGRESSION.md v1.0 章节。
  逻辑层保证：Ctrl 组合键不劫持组合输入（剧本 Ctrl+1..6 仅在剧本页签生效）、
  引号配对不拦截 IME。

## 如实标注的限制（未声称完成）

- **屏幕阅读器**：GPUI 0.3 对自绘元素的 AccessKit 树支持有限。本版提供窗口
  标题、工具提示、文本内容与完整键盘路径，**不声称**读屏可遍历全部控件；
  主要控件与保存状态的读屏验收待真机（Orca + Wayland）回报。
- **高 DPI / 混合缩放**：跟随 Wayland 输出缩放；1x/1.25x/1.5x/2x 与 200%
  界面缩放下工具栏不遮挡、文字不截断需真机验证（REGRESSION 清单）。
- **字号缩放范围**：当前作用于 Professional 页与标题层级，非全界面像素缩放。
- **竖排 / RTL**：P3 研究项，不在 v1.0 承诺。中文竖排与阿拉伯语/希伯来语
  RTL 需要 GPUI 文本布局层支持，待上游能力与真机样本。
- **IME 真机**：矩阵为回归清单，开发环境无 fcitx5/日韩越输入法，未实测。
