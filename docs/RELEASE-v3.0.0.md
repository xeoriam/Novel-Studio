# Novel Studio v3.0.0 Release 说明（字体与现代视觉地基）

字大了，界面现代了。默认舒适档字体、标准纹理（用户按
V3 指导拍板）。工程指导：docs/V3.0.0-工程指导.md；
大版本指导：docs/V3-大版本指导.md。

## 本版变化

- 字体上移一档：UI 正文 14.5px、次要 13.5px、小标签 12px、
  小标题 17px、页标题 20px、手稿正文 17px（行高 1.8）；
  功能性文字下限 11.5px，活动栏 8px 标签消灭；层级靠
  字重（600/500）与墨色，不靠缩小；密度三档与字号联动
  （舒适默认/标准/紧凑），手稿正文字号不随密度变。
- 现代视觉：圆角 6/9/12、卡片/浮层/拖拽层叠阴影、活动栏
  60px/状态栏 30px/标签栏 38px；木质转现代深色材质 +
  木纹点缀，材质分工不变（纸=内容、木/深色材质=容器、
  哑光金属=结构件、墨=文字）。
- 纹理三要素：微噪点纤维、层叠阴影、边缘厚度（1px 高光
  描边+纸面边缘）；素净/标准（默认）/浓郁三档在设置页
  外观卡切换，正文区强度封顶不压阅读，高对比自动关纹理。
- 旧配置迁移不丢纸/灯/音/字号/密度偏好（layout.json 只加
  可选字段 `texture`，零 schema 变更）。
- 本版不做右键/编辑大改（v3.1）与 AI 场景融合
  （v3.2/v3.3），功能不回退。

## 下载与校验

- 预编译包：`novel-studio-v3.0.0-linux-x86_64.tar.gz`
- SHA256: 5efe0894d48c70e1fd3a25701ff70c4f86f9555254dab21f07878344214bd5d2
- 源码包：`novel-studio-v3.0.0-source.tar.gz`
- `version.json`（仓库根）已更新为 3.0.0 + 上述 SHA256；
  预编译包内 version.json 为模板（sha256 空，沿用既有约定）。
- 安装：解压后 `./install.sh`（用户级 ~/.local，无需 sudo）；
  用户数据在 `~/NovelStudio`，覆盖安装/卸载不删数据。
- 自动更新只提醒、不自动安装：下载后核对 SHA256 再覆盖。

## 验证（2026-12-30 真跑）

- cargo test 262 passed / 8 ignored（基线 257，新增 v3
  逻辑层 5 项）。
- cargo build --release 成功；--version 3.0.0。
- Wayland 证据：cargo tree gpui_platform
  `default,multithreaded,wayland,x11`。
- ci-checks 30/30；smoke 19/19（首跑因本环境缺 Vulkan
  ICD 失败 2 项，装 mesa-vulkan-drivers 后重跑全过）。
- bench 全档预算内；--contrast-audit 288 对全过
  （界面 ≥4.5:1、正文 ≥7:1）；--doctor 无严重问题。
- 临时 HOME 实测：解压预编译包 install → --version
  3.0.0 → --doctor 无严重问题 → uninstall，用户数据
  （~/NovelStudio 标记文件）保留、二进制已移除。

## 待真机（如实标注，未验）

舒适档逐页观感与遮挡、活动栏新标签、纹理标准档质感与
正文可读性、密度三档切换、200% 字号遮挡、fcitx5 组词
（本版未碰输入路径）。复刻预览
preview/nocturne-desk-preview.html 非真机截图。
