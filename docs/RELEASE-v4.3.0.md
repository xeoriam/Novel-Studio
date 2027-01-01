# Novel Studio v4.3.0 发布说明（引导与可读）

依据 docs/V4-大版本指导.md §4 v4.3 与
docs/V4.3.0-工程指导.md。bibisco/Manuskript/
novelWriter 均 GPL-3.0，只学机制，题库流程文案自写。
零 schema 变更：草稿/基线为项目 Guides/ 可选新文件，
项目说明与元数据为根目录可选新文件。

## 本版变化

- 人物访谈向导（书桌页「引导向导」）：10 题自写
  题库逐题作答可跳题，草稿存
  Guides/interview-draft.json，确认才建人物档案。
- 雪花法向导：6 步（一句话→梗概→主角→三幕），
  确认追加三幕骨架（三章各一场景 + 情节 Beat，
  场景正文带纲要提示），不改既有正文；重复确认
  会再生成一套，UI 明示追加性质。
- 纯文本可读（书桌页「纯文本可读」）：生成
  项目说明.md（不用本软件如何读/恢复）与
  元数据导出.json（结构/人物/设定/时间线/术语），
  并建外部改动基线；外部编辑器改章后可检测
  改动/新增/缺失，认领记新基线、不覆盖修改。
  只读实例生成/认领/落档拒绝，检测纯读允许。
- 圆盘菜单评估：与 v3.1 右键菜单收益重叠，GPUI
  需自绘扇区几何+键盘等价路径成本高，本版不落地；
  理由与复评条件见工程指导 §3。

## 降级（如实）

向导为单输入逐题作答（非多字段表单）；外部改动
基线覆盖 zh/en 正文文件，其他语言文件未纳入；
复刻预览 dashboard-dark.png 沿用旧图，非真机截图。

## 验证（本机实跑，2026-12-31）

cargo test 298 passed / 8 ignored（基线 294 + guide 4：
访谈映射、雪花三幕、基线差异、真实项目向导+可读+
外部改动全流程）；release --version 4.3.0；
ci-checks 30/30（含 Wayland 证据）；smoke 19/19
（Xvfb 进程层，不证明 Wayland 窗口/IME/手感）；
bench 四档预算内；对比度审计 288 对全过；
--doctor 无严重问题（4 项环境警告）；临时 HOME
实测预编译包 install→--version→--doctor→uninstall
后二进制移除、用户数据保留。
环境注记：VM 缺 libxkbcommon-x11，链接/运行用
apt 缓存 deb 解出的本地库（/tmp/xkbroot），
二进制本身不变。

待真机：向导作答落档手感、外部编辑器改章后
检测/认领、只读实例拒绝、fcitx5 组词期不抢焦点。

## 附件

- novel-studio-v4.3.0-linux-x86_64.tar.gz
  SHA256 `71a388563bbfb716ed9de51f6762f350266a4d65417bd332521c084e58316120`
- novel-studio-v4.3.0-source.tar.gz
- version.json（version 4.3.0 + 上述 SHA256）
