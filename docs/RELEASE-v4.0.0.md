# Novel Studio v4.0.0 发布说明（编辑器内核探针与升级）

V4 开篇。依据 docs/V4-大版本指导.md §4 v4.0 与
docs/V4.0.0-工程指导.md。探针查已锁定依赖源码后裁决：
Textarea 与 Editor 是同一引擎，选区几何与文本装饰
在 Textarea 模式已是公开 API——不换 Editor、不自绘
文本层、不升级依赖。许可维持 MIT/Apache，零 schema
变更。

## 本版变化

- 选区浮条跟随选区：引擎几何 + anchored 定位，选区
  上方居中、贴顶自动翻下；几何不可得回退顶部居中。
  英文正文新增浮条（格式/批注）。
- Ctrl+F 全匹配高亮：全部匹配背景高亮、当前强高亮。
- 格式标记弱化：#、**、*、>、-、反引号弱化呈现，
  加粗/斜体/标题真渲染。标记字形仍占位，非真隐形。
- Focus 当前段落聚焦：非当前段落变暗。
- 拖拽文本插入线跟随落点；逐字墨效装饰近似
  （组词期不触发）。
- v3.4 纹理、v3.3/v3.2 AI、v3.1 右键编辑、舒适档
  字体全部保留；数据层零 schema 变更。

## 包与校验

- 预编译包 novel-studio-v4.0.0-linux-x86_64.tar.gz
  SHA256 `9d5c0db186ecaee78f50e45b9a3cbb1b58f358d5d59a6459f8a308a5ae1ce36f`
- 验证（2026-12-31 本机实跑）：cargo test 286 passed /
  8 ignored；release --version 4.0.0；gpui_platform 含
  wayland,x11；ci-checks 30/30；smoke 19/19（Xvfb
  进程层，不证明 Wayland 窗口/IME/手感）；bench 四档
  预算内；对比度审计 288 对全过；--doctor 无严重问题；
  临时 HOME install→--version→--doctor→uninstall
  数据保留实测通过。
- 待真机：浮条跟随与翻转、查找高亮、标记可读、
  Focus 变暗、插入线、墨效、fcitx5 组词无干扰。
