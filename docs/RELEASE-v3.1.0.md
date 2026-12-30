# Novel Studio v3.1.0 发布说明（右键菜单与文字编辑）

依据 docs/V3-大版本指导.md §1.5/§1.6 与
docs/V3.1.0-工程指导.md。v3.0 舒适档字体、标准纹理
保留；本版补齐右键与文字编辑层。

## 本版内容

- 命令注册表（src/commands.rs）：id/标签/快捷键提示/
  分组/危险标记同源，右键菜单、命令面板（Ctrl+K）、
  快捷键速查、选区浮条、正文工具栏共用同一定义表。
- 全对象右键：正文选区、场景/章节节点、人物卡、
  世界观条目（Explorer 分类树）、情节卡、素材卡、
  时间线事件、标签、Research 条目、空白画布、
  标签页；每菜单 5–9 动作、分组分隔、删除置底标红
  走确认框、快捷键提示、Esc/点外关闭、↑↓+Enter
  键盘导航、位置钳制不溢出窗口。
- 正文右键：复制/剪切/粘贴/全选 ‖ AI 润色/扩写/
  查一致性（占位，接现有选区改写 Diff Review，
  v3.2 场景内 AI 深化）‖ 加批注/查术语 ‖ 选区字数。
- 选区浮条：选中中文正文浮现（加粗/斜体/「」/《》‖
  AI 润色/扩写 ‖ 批注 + 字数），无选区不出现；
  定位固定编辑器顶部居中（精确跟随选区降级，见下）。
- Ctrl+F 就地查找：当前场景浮层，计数 n/N、Enter/
  Shift+Enter/按钮上下跳转循环、当前匹配选中高亮；
  与 Ctrl+P 项目级查找、Workbench 批量替换分工。
- 拖拽文本：选区内拖动移动、Ctrl 拖动复制（应用层
  实现，Alt 多光标/Shift 扩展/双击选词不拦截）。
- 多光标/列选：引擎内置（Alt+点击加光标、Alt+Shift
  拖拽列选），速查与设置页已明示手势。
- 自动配对括号引号 + 智能标点：Settings 可关、默认
  开，存 layout.json 可选字段；fcitx5 组词期让路
  （is_composing 可观测）。

## 降级（如实）

- 选区浮条不精确跟随选区（Textarea 选区 bounds 为
  窗口坐标、无父容器换算回调），固定顶部居中；
  英文正文无浮条，有右键/查找/拖拽/配对。
- Ctrl+F 当前匹配以选中高亮呈现，无全匹配装饰高亮
  （需引擎 Editor 路径）。
- 格式标记不真隐形（语义样式识别已有，Textarea 无
  公开高亮注入面）。
- 拖拽文本无插入点竖线跟随，落点文本选中反馈；
  跨场景/跨语言拖拽未做。
- AI 润色/扩写/查一致性为占位入口，v3.2 深化。

## 验证（本机实跑 2026-12-30）

- cargo test：268 passed / 8 ignored（基线 262 +
  commands 逻辑单测 6）
- release 构建 --version：novel-studio 3.1.0
- cargo tree gpui_platform：default,multithreaded,
  wayland,x11
- scripts/ci-checks.sh：30 passed, 0 failed
- scripts/smoke.sh：19 passed, 0 failed（Xvfb 进程
  存活 + 示例落盘，不证明 Wayland 窗口/IME/手感）
- scripts/bench.sh：exit 0
- --contrast-audit：288 对，未过 0 对
- --doctor：无严重问题（4 项环境警告）
- 临时 HOME 实测：解压预编译包 → install 成功 →
  --version 3.1.0 → --doctor 无严重问题 → uninstall
  后二进制移除、用户数据标记保留

待真机：各对象右键逐项、菜单键盘导航/溢出、浮条
出现/定位、Ctrl+F 跳转滚动、拖拽手感、fcitx5 组词
让路、多光标/列选手感、只读实例拒写。

## 包与校验

- 预编译包 novel-studio-v3.1.0-linux-x86_64.tar.gz
  SHA256: 931ced61ce526c0a6f196b0f6cc6aa054578ae34f41f105b3636a0079defd835
- 源码包 novel-studio-v3.1.0-source.tar.gz（不含
  design/preview/target/tar 包；本说明在源码包内，
  预编译包内不放以免自引用）
- 仓库根 version.json 已更新为 3.1.0 + 上述 SHA256；
  预编译包内 version.json 为模板（sha256 空）。

安装：解压预编译包后运行 ./install.sh（用户目录
安装，不动小说数据）；卸载 ./uninstall.sh。
