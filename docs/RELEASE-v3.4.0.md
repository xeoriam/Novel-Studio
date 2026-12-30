# Novel Studio v3.4.0 发布说明（纹理质感与收口）

V3 收官版。依据 docs/V3-大版本指导.md §1.3/§1.4/§3
v3.4 与 docs/V3.4.0-工程指导.md。用户真机反馈：纹理
质感要更明显、打字机方向偏现代化。许可维持
MIT/Apache，不引入新依赖、零 schema 变更。

## 本版变化

- 纹理三要素全界面统一表面系统（SurfaceSpec）：
  微噪点颗粒在大容器面（活动栏/Explorer/桌面条，
  确定性种子、数量上限）；卡片/右键菜单/选区浮条/
  Ctrl+F 查找条/toast 统一边缘高光+底暗线+层叠
  阴影（卡/浮层/拖拽三级）；纸面叠纸边线层数随
  强度（素净1/标准2/浓郁3），只在边缘不进阅读区。
  材质分工不变：纸=内容、木/现代深色=容器、哑光
  金属=结构件、墨=文字——现代写作软件，有打字机
  气质，不是复古模拟器。
- 强度三档素净/标准/浓郁设置页直选，默认标准
  （用户已拍板舒适档字体+标准纹理），全界面同步；
  正文纤维上限封顶，浓郁只加容器与边缘、不压
  阅读，正文对比度 ≥7:1 不变。
- 高对比模式纹理与阴影全部关闭（补 v3.0 遗留的
  卡片阴影），纹理选择保留、切回恢复。
- V3 全程真机验收卡 docs/V3-真机验收卡.md：
  字体/右键/编辑/AI 写作/AI 结构/纹理逐项编号，
  一趟约 30 分钟编号回报；遗留降级清仓评估在卡末
  （浮条不跟随选区、编译真后台排期等，如实标注）。
- v3.0 舒适档字体、v3.1 右键编辑、v3.2 AI 写作、
  v3.3 AI 结构全部保留；数据层零 schema 变更，
  旧项目与旧 layout.json 直接可开。

## 降级（如实）

- GPUI 无 shader：颗粒/高光/叠纸边为程序化 canvas
  + 边框阴影近似，近看有、远看净，不做照片贴图。
- 卡片不逐张铺颗粒（成本/噪声），质感靠边缘与
  阴影；纸边为描边近似，无真实不规则纸边几何。
- 纹理观感、帧率/输入延迟待真机（验收卡 E 节）。

## 验证（本机实跑 2026-12-30）

- cargo test：280 passed / 8 ignored（基线 279 +
  surface_spec 单测 1）
- release 构建 --version：novel-studio 3.4.0
- gpui_platform 含 wayland,x11（ci-checks 断言）
- scripts/ci-checks.sh：30 passed 0 failed
- scripts/smoke.sh：19 passed 0 failed（Xvfb 进程层，
  不证明 Wayland 窗口/IME/纹理观感）
- scripts/bench.sh：exit 0，四档预算内
- --contrast-audit：288 对未过 0；--doctor 无严重
  问题（4 项环境警告）
- 临时 HOME 预编译包实测：解包 install 成功 →
  --version 3.4.0 → --doctor 无严重问题 →
  uninstall 后二进制移除、~/NovelStudio 用户数据
  标记保留

## 包与校验

- 预编译包 novel-studio-v3.4.0-linux-x86_64.tar.gz
  SHA256: 767ead3e090c03591ef5a27d3165eafbf886f7a9292deb88af17937ecd75bd18
  （含 docs/REGRESSION.md v3.4 节、V3.4.0 工程
  指导、V3 真机验收卡、9 个音效 WAV、
  LICENSE-NOTICE.md、复刻预览 html+png，不含
  preview/data 样本与本说明）
- 源码包 novel-studio-v3.4.0-source.tar.gz（不含
  design/preview/target/tar 包；本说明在源码包内，
  预编译包内不放以免自引用）
- 仓库根 version.json 已更新为 3.4.0 + 上述 SHA256；
  预编译包内 version.json 为模板（sha256 空）。
- 复刻预览 preview/nocturne-desk-preview.html 已更新
  v3.4 纹理三档演示，标注非真机截图。

安装：解压预编译包后运行 ./install.sh（用户目录
安装，不动小说数据）；卸载 ./uninstall.sh。
