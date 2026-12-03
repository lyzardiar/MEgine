# task_bfe7130d：3D 粒子独立对账

- 变更：`scripts/verify-particles-3d-audit.py` 与 `scripts/test-particles-3d-audit.py`；不修改业务实现，不构建 Release。
- 对账输入为标准化 JSON，示例结构由测试文件 `example()` 给出。执行 `python -B scripts/verify-particles-3d-audit.py <report.json>`；返回 0 表示所覆盖检查通过，返回 1 表示输入不全或断言失败。RGBA 文件路径相对报告目录，必须为宽×高×4 字节的线性 RGBA8 原始数据。生产报告尚未实现，需由候选验收将真实报告和图像转换为此格式，并保留原始输入及指纹。
- P3D-01 核对种子、步长、双端 F0–F7、规格六个检查点、计数守恒、出生序号和循环首发帧。P3D-03 检查 Alpha、Additive 两类线性颜色公式及双端各通道 2 LSB 容差，测量值须来自隔离曝光、后处理和 MSAA 的内部探针。P3D-06 检查提交标识存在、适配器／场景／帧／尺寸／格式／配置相同，2D 计数、排序、绘制事件一致，且整帧字节完全一致。每个场景及帧各运行一次。
- 脚本不证明报告真实性，也不覆盖 P3D-03 广告牌方向、UV、遮挡、排序和透明网格层位；候选验收须另取证。P3D-06 的两类代表场景均需实测，不可用合成结果替代。
- 自测：`python -B scripts/test-particles-3d-audit.py`，退出 0，5 项通过，覆盖合成报告、CLI、错误计数、错误混合、非零像素差、缺失模式和适配器不一致。测试在系统临时目录生成合成输入并自动清理；无实际候选报告或图像产物。

## 见证核查与待补

- 当前提交 `556c58d6573622a4b70e0ba55abc4322fd5d881f` 仅合入规格；功能前源码基线为 `a5086ad4a96576643dbb2a26ce3b2b9d8c6d12e3`。该提交已有 `assets/particles-2d/scenes/Main.mscene.ron`，以及 3D 场景 `assets/physics-3d-events-layers/scenes/Main.mscene.ron`，后者是否适合作为 3D 基准须验收方确认。
- `scripts/verify-particles-2d-collision.ps1` 将旧 2D Main 设置为 320×180，帧 F0、F1、F2、F3、F4、F5、F6、F10；其余碰撞场景为 F0–F5，旧 Editor／Player 图像路径必须从外部传入。它是可复用的配置线索，并非已经证明满足本次 P3D-06 的冻结见证。
- `docs/test-records/task_4993d2c2.md` 的历史 Collision 取证环境为 Windows Debug、Vulkan、AMD Radeon RX 6800 XT；该记录的 `baseline.log` 是旧 Inspector 单测失败日志，非空路径图像见证。未发现 `a5086ad` 对应共享冻结候选目录；尚缺可核验的功能前双端二进制与 SHA-256、同适配器驱动／目标格式、3D 基准场景及帧配置、两类场景同步编号的图像与 2D 计数／排序／绘制事件。需先冻结或找到满足条件的旧见证后再与候选比较。
- 待批次验证：实际 Editor／Player 3D 报告接口、真实计数与探针、两类空路径见证及上述未覆盖项。原始证据应放 `tmp/docs-artifacts/`，候选清单与二进制放 `tmp/shared-release-candidates/<shortSha>/`。
