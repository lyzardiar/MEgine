# Prefab 实例差异与局部还原 · 第 1 轮接续大纲

制作人任务 `task_8d54d700`。实现接续 `task_d56b1fda`，走查接续 `task_33a7fd36`，Canvas 补验交接 `task_2fb7d99e`。共享验收按 [系统规格](prefab-instance-overrides.md)（`46310b1`）和 [编辑器规格](prefab-instance-overrides-ue.md)（`c24419e`）。

## 当前基线与可复用入口

本节保留原接续基线。当前归档版本及实现、夹具、候选依赖见下方 `task_20178b88` 交接。

- 核验基线 `rewrite/v2@8670bf4f5bda98e233681e8d7cf474d2d07cc369`。`crates/me-scene/src/format.rs` 已有 `PrefabAsset`、`PrefabOverride`、`instantiate_prefab` 和场景快照。`crates/me-editor/src/asset_db.rs` 已直接读取并实例化 Prefab，`scene_ops.rs` 的现有导出写入的是单节点。当前主工作区尚无规格约定的源注册、关联实例节点、覆盖集事务、专用双实例夹具或 `--verify-prefab-overrides` 入口。
- `crates/me-scene/src/format/binary.rs` 当前写 `MSCENE22`。按合入时的实际布局冻结并顺延，读取覆盖旧 RON、无前缀 v2 和历代已发布二进制。保留 `instantiate_prefab(..., &[PrefabOverride])` 的调用行为。物化实例值与作者链接一并保存，打包 Player 读取物化场景，无需源 `.prefab.ron`。
- `crates/me-scene/src/prefab_image_fill.rs` 已提供 `PrefabImageFillField`、`prefab_image_fill_overrides`、`merge_prefab_image_fill`、`revert_prefab_image`。`crates/me-editor/src/inspector_2d.rs` 仍向 `inspector_image_fill::build` 传入 `None`，`inspector_image_fill_actions.rs` 的 `revert_from_source` 只完成值编辑。已有回执见 `docs/testing-batches.md` 的 Canvas 图像填充集成小节，`76af5b2` 的 CIFU-11 为部分通过。

## 执行与验收

1. **通用实现 `task_d56b1fda`。** 按系统 §1～3 建立 Prefab 源索引／注册、GUID 与稳定 ID 实例链接、子树导出与同实例内部引用重映射。普通编辑、源传播及字段／组件／实例还原共用覆盖集查询和事务。源离线时保留物化值与覆盖键并支持原地恢复；同值零入栈，改回源值自动消解。按 UE §2～5 接入 Hierarchy、顶栏、差异浮层与还原入口。按包定向验证历史归档、两实例隔离、Undo／Redo、Play／Stop 和根放置保护。
2. **并行夹具。** 依据系统 §4.1～4.2 独立准备 `assets/prefab-instance-overrides/` 的两个源模板、两个场景及 `.meta`，静态校验固定 GUID、稳定 ID、内部引用和双分辨率探针。夹具单只改资产及其验收驱动，通用实现单提供运行模块，不共改同一文件。真实控件驱动 `crates/me-editor/src/headless_prefab_overrides.rs` 根据 UE §6 的控件 ID 编写，在实现合入后联编并注册 `--verify-prefab-overrides`。
3. **Canvas 四键交接。** 在通用查询、传播与还原分派注册 `ui_image.fill.{method,origin,amount,clockwise}`，给 Inspector 传入已解析源。字段标记与菜单还原由通用事务提交，单字段独立还原，覆盖集和值一起 Undo／Redo。双实例证据展示源仅传播未覆盖项、整组件还原按组件边界清键、Play／Stop 恢复链接和覆盖集。按 [Canvas UE](canvas-image-fill-ue.md) §2.4、CIFU-11 交付 `task_2fb7d99e` 候选提交、复现命令和证据位置。
4. **固定候选验证。** `candidate-validation` 单汇合实现和夹具，按系统 §4.3～4.4、UE §6 一次构建 Release Editor／Player／CLI，登记候选和 SHA-256。运行 `--verify-prefab-overrides`、历史归档回归及 CIFU-11 的关联实例补验。以 T7 物化 BIN 制作无 `.prefab.ron` 的独立 Player 包，在 1280×720 和 1024×768 核对实例值、行为及 Editor／Player 全帧 `max_abs_diff == 0`。将 T0～T9、PF-00～PF-10、CIFU-11 的实际命令、退出码、结果与原生待测项写到 `docs/testing-batches.md`。
5. **视觉走查。** `task_33a7fd36` 使用固定候选验证 PF-00～PF-10 的真实控件、焦点、200 px、源失效和恢复，记录 `PF-DESK-01` 实际覆盖。Canvas 走查在同候选的独立夹具副本复核四键标记、菜单还原和两实例传播，并将视觉回执交 `task_2fb7d99e`。

## 制作人任务 `task_20178b88` · 当前交接

核验点为 `rewrite/v2@f48984e`。关联 Canvas 回填为 `task_19ceb0fe`／`task_2fb7d99e`。验收依据为系统 §1～4 和 UE §2～6。

1. **集成顺序。** 三个提交均可读且均未进入当前 HEAD。按父链 `7d87b5d → 02bfe4d → 47eeef7` 顺序移植实际差异，依次复用 `prefab_index`／`prefab_instance` 源链接、`prefab_diff` 传播与拓扑对账、`prefab_transaction`／`prefab_input` 事务。两个事务分支指向同一 `47eeef7`。接续 `task_d56b1fda` 补齐 Hierarchy、Inspector、差异浮层、还原入口、Canvas 四键和 `main.rs` 分发。交付集成提交和定向检查。
2. **归档版本。** 主线写 `MSCENE24`，支线写 `MSCENE23`。冻结合入时主线的精确布局并顺延，按本轮基线冻结 v24、写 v25。若 Sprite 法线等并行改动先升版，按实际布局继续顺延。保留 v23 粒子翻页、v24 正交相机、旧 RON、无前缀 v2 与历代二进制读取。保留 `instantiate_prefab(..., &[PrefabOverride])` 既有行为。
3. **并行夹具。** 在 `assets/prefab-instance-overrides/` 准备 BannerUnit、LegacyV4Unit、DualInstances、LegacyV4Check 四对资产及侧车，在 `crates/me-editor/src/headless_prefab_overrides.rs` 准备验收驱动。按系统 §4.1～4.2、UE §6 核对固定 GUID、稳定 ID、内部引用和双档探针，覆盖 T0～T9、PF-00～PF-10 和 CIFU-11。集成单负责 `main.rs`，两份交付汇合后联编。T7 导出 `DualInstances.mscene.bin`、两档 Editor RGBA 帧和带实例状态的 `summary.json`。
4. **共享候选及打包。** QA 等实现与夹具就绪后统一构建 Release Editor／Player／CLI。按系统 §4.3～4.4 与 UE §6 做跨包、历史档及双端验收。以 T7 物化 BIN 制作独立 Player 包，从隔离包根启动，递归清单确认无 `.prefab.ron`，核对实例值和行为。1280×720、1024×768 各自与同候选 Editor 的全帧 RGBA `max_abs_diff == 0`。候选、命令、三程序 SHA-256、包清单及结果登记 `docs/testing-batches.md`，临时产物按系统 §4.4 管理。
5. **回填实际覆盖。** `task_33a7fd36` 使用该候选按 UE §6 回填 PF-00～PF-10 及 PF-DESK-01。Canvas 依其 UE 规格 §2.4、CIFU-11 对 method、origin、amount、clockwise 逐键登记独立标记、菜单还原、双实例传播及值和覆盖集同事务 Undo／Redo，附 Prefab 固定候选回执。

本轮核对了提交父链、主线与支线归档版本及 §4.1.1 的 GUID 真值。集成联编、候选打包和原生走查待派单执行。

## 走查回填（`task_409695d1`，接续 `task_33a7fd36`）

按 [UE §6](prefab-instance-overrides-ue.md) 核对 `f41de2775ab6d67c16aeb4d46417e6d03930fab2` 固定 Release。Editor 路径为 `target/prefab-instance-overrides-f41de27/bin/me-editor.exe`，实算 SHA-256 `4943d91e63f1599979329e02dacda7cb7f2980da22fca254ac9aebe79479bba1`，Player 与 CLI 指纹也匹配。当前工作树缺这组夹具，从候选 commit 提取 `DualInstances`、`LegacyV4Check`、`BannerUnit`、`LegacyV4Unit` 四对资产，逐文件验证隔离副本与 Git blob 的 SHA-256 一致。保留 `fixture-f41de27.zip`，解压后的临时副本已清理。 [固定候选验收台账](../testing-batches.md#prefab-固定-release-与-t7-无源独立包验收task_78bfcbd2)

复核固定 Editor 的 `--nographics --verify-prefab-overrides` 回执，50 条通过、0 失败或跳过，含聚合项。以下操作和结果来自同候选的离屏 Editor 控件及输入路由。T7 独立 Player 在 1280×720 和 1024×768 各通过 10 个探针，两档全帧 RGBA 最大通道差和不同像素数均为 0。本轮复用 QA 执行结果。 [Editor 逐项回执](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/t7/editor-fixed.json) · [T7 双端回执](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/t7/fixed-run.json)

| 用例 | 已执行操作及结果 | 覆盖 |
| --- | --- | --- |
| PF-00 | 打开 `DualInstances`，依次核对左根／左 Banner `100 → 101`、右根／右 Banner `200 → 201`。初态双实例均 `Overrides (1)`，根放置与子节点内部引用无伪覆盖，历史 `0/0`、场景未置脏。 | 离屏通过，原生切换未执行。 |
| PF-01 | 左 Banner 设红、排序设 `5`、左根 Scale 拖至 `1.5`；右 Banner 设绿并隐藏。实例间切换覆盖计数左 `4`／右 `3`，历史 `5/0`，拖拽合为一笔。 | 离屏通过，原生输入未执行。 |
| PF-02 | 右排序输入 `0`、位置 Y 输入 `-0.0`，历史和覆盖数不动；重新勾选 Active，其覆盖消解，右计数 `3 → 2`，历史 `6/0`。 | 离屏通过，原生输入未执行。 |
| PF-03 | 左 Banner 用颜色行还原，蓝色恢复，排序 `5` 和根 Scale `1.5` 保留，右绿色覆盖不动；左计数 `3`，历史 `7/0`。 | 离屏通过，原生点击未执行。 |
| PF-04 | 左 Sprite 组件菜单执行整组件还原，排序回 `0`，左计数 `2`，根 Scale 与右实例保留，历史 `8/0`。 | 离屏通过，原生菜单未执行。 |
| PF-05 | 两次 Undo、两次 Redo，历史 `7/1 → 6/2 → 7/1 → 8/0`。左计数 `3 → 4 → 3 → 2`，对比像素蓝／红／蓝／青，右实例保持。 | 离屏通过，原生快捷键未执行。 |
| PF-06 | 修改源 Banner 为黄、Y `+0.75` 并重载。左继承黄，右保留绿；两侧继承 Y，Select 资产保留实例选择。保存重开后栈 `0/0`、清洁；无源独立 Player 两档零差异。 | 离屏与 T7 通过，原生 Project 联动未执行。 |
| PF-07 | 隔离副本模拟源缺失／损坏／恢复。物化值与采样不变，告警去重，失效时还原门控且保留 Unpack／Re-scan；恢复时实例原地重连。 | 离屏通过，原生文件操作与恢复点击未执行。 |
| PF-08 | 旧 v4 源只读迁移，Focused Color 无伪覆盖；模拟拖入新实例验证 `(+2,0,0)` 放置、`Overrides (0)`，源与侧车未被改写。 | 离屏通过，原生 Project 拖放未执行。 |
| PF-09 | 子节点 Delete 受保护；新增组件提示、还原和幽灵行重挂通过。右根 Unpack 一次 Undo 恢复链接且像素一致。源组件移除用直接 SceneOp 构造。 | 离屏通过，原生菜单／快捷键未执行。 |
| PF-10 | 离屏 `880×640`／Inspector `200 px`，顶栏按钮跨度 `186 px`，浮层 `192 px`，Color 输入宽 `≥102 px`。受测组中心命中且互不重叠，色条 3 px 且圆角为 0。Tab／Enter／方向键／Esc 通过，Esc 回 `Overrides`，行尾还原回 Color 输入。Play 禁用还原、Stop 后撤销通过。 | 离屏通过，原生焦点、DPI 和实际命中未执行。 |

### PF-DESK-01 · 原生窗口与 Project

**等待人工桌面。** 用同指纹 Editor 打开新解压的 `DualInstances`，手拖分栏至 `200 px` 逻辑宽，记录 880×640 客户区、DPI、实际栏宽、右边界、中心命中和还原后的返焦。用真实鼠标验证 Project `Select` 保持实例 Inspector、资产双击及 Prefab 拖放，记录各自结果。当前无原生桌面记录。

### Canvas CIFU-11 · 同候选四键

冻结 Editor 以左 `#104`、右 `#204` 执行标记和字段右键还原。`method`、`origin`、`amount`、`clockwise` 各自通过，且值与覆盖集同步撤销／重做，栈 `5/0 → 4/1 → 5/0`。同源码的场景层独立传播补测覆盖四键，逐键实测已回填 Canvas 原视觉单。原生四键标记及菜单点击尚待现场。 [四键 QA 回执](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/editor/cifu11-four-keys.json) · [Canvas 原视觉单](canvas-image-fill-round1.md)

本轮证据位于 `tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_409695d1/`。`evidence-index.json` SHA-256 为 `ea0fbb91e559b4ef74bdf89e8cb4f2ee72b570190433fc2ca17f05ebd5ed6bc0`，包含候选、夹具及复核回执指纹。

### 制作人退回复验（`task_409695d1`）

复算 `f41de27` Release Editor 的 SHA-256 为 `4943d91e63f1599979329e02dacda7cb7f2980da22fca254ac9aebe79479bba1`，核对原四对资产及三份 QA 回执。用冻结 Editor 执行 `--nographics --verify-prefab-overrides` 生成专用 Canvas 夹具，退出 `0`，50/50 通过。复制生成的 CanvasFillInstances、CanvasFillUnit 和源侧车至独立工程，并把验收过程中演变的源填充值恢复至初始 `Radial360 / origin 0 / 0.875 / clockwise true`，与两实例场景初态一致。未改动 DualInstances 原版。以同候选分别无窗口打开两套场景，均返回 Editor Ready，源文件和侧车指纹保持。 [复验工程、命令与启动回执][pf-desktop-recheck] · [原四键回执][pf-desktop-cifu]

| 门禁 | 隔离工程与原生采证 | 本轮判定 |
| --- | --- | --- |
| PF-DESK-01 分栏、命中与返焦 | `projects/pf-desk`，启动 DualInstances。在 `880×640` 目标窗口拖分栏至 Inspector 逻辑宽 `200 px`，登记物理客户区及 DPI。以左根 `#100`／Banner `#101` 验证 Overrides、行尾还原和字段菜单中心。用 Tab／Enter／Esc 记录打开、取消及还原后焦点去向。 | 原生未执行。冻结入口的逻辑尺寸、中心命中及键盘路由仍通过。 |
| PF-DESK-01 Project 交互 | 同一隔离工程，验证 Select 定位源后实例 Inspector 仍保留；分别记录 BannerUnit 双击实际打开或聚焦的对象、拖入 Scene 的落点、新实例及覆盖计数。 | 原生未执行。离屏 Select 与模拟拖入分别沿用 PF-06／08。 |
| CIFU-11 四键标记与单项还原 | `projects/cifu11`，启动 CanvasFillInstances。编辑左 ActionBtn `#104` 为 `Radial180 / origin 2 / 35% / 逆时针`，右 `#204` 留在源值。截图确认 Method、Origin、Amount、Clockwise 四个独立标记。逐键右击字段菜单执行一次还原，记录该字段及标记恢复、另外三键和右实例保持。每轮 Undo 回到四标记初态后再测下一键。 | 原生未执行。本轮同候选四键及菜单路由离屏通过。 |

当前会话的运行验收限于后台无头／离屏。PF-DESK-01 与 CIFU-11 的实体鼠键、实际窗口、DPI、栏宽和可见标记留待交互式 Windows 桌面采证。 [复验证据目录][pf-desktop-recheck]

[pf-desktop-recheck]: ../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_409695d1/producer-recheck/evidence-index.json
[pf-desktop-cifu]: ../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/editor/cifu11-four-keys.json

## Prefab Apply 原生走查接续（`task_6f20e776`）

按 [Prefab Apply UE §3～4](prefab-apply-ue.md) 接续 `task_5806975d`。固定 Windows x64 Release 源码 `4eff489446ca429890cab85738318e401364feed`。`target/prefab-apply-release-4eff489/bin/me-editor.exe` 实算 SHA-256 `9f3eb6f1253e74a0b7f9097a6cce585081d7f716af46d1791d50cba0d643002f`，Player 也匹配候选清单。复用 `6f53766` 台账的运行证据。 [冻结候选](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/candidate.json) · [Release 台账](../testing-batches.md#prefab-apply-固定-release-与写回回归task_5806975d)

本轮从冻结源码提取 `DualInstances` 所在夹具包的四对资产，逐文件核对候选字节。`fixtures-4eff489.zip` 含 `baseline/` 与 `long-path/` 两套独立资产根。长路径副本按 QA 布置将 `BannerUnit.prefab.ron` 与原 `.meta` 移到 `Prefabs/a-long-project-folder-for-prefab-apply-geometry/another-long-folder-for-wrapped-target-path/`，源文件和侧车内容未改。解压后每组操作使用独立副本的 `assets/prefab-instance-overrides/scenes/DualInstances.mscene.ron`。 [夹具归档](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_6f20e776/fixtures-4eff489.zip)

| 用例 | 同指纹 QA 实测与本轮复核 | 原生判定与取证条件 |
| --- | --- | --- |
| PF-AP-04 | `Cancel`、Esc、外点、切选、Play、失焦事件、键盘确认、返焦回退 8 项通过。字段入口默认聚焦 `PrefabApplyCancelBtn`，直接 Enter 取消且源散列保持；明确移到 Apply 才提交。取消回 `OpenColor_Sprite`，回退用例聚焦 `CompMenu_Sprite`；离屏失焦后确认关闭且焦点为 `None`。 | **原生未执行。** 在真实 Windows 桌面分别打开字段、组件、整实例确认，以 Tab／Shift+Tab／Enter／Esc 走焦点环。确认待定时切到另一个窗口再返回，记录前台窗口、焦点环位置及旧确认是否关闭。Cancel 路径对账源／侧车指纹、覆盖、历史和脏标。 |
| PF-AP-05 | 只读、写入失败 Retry、源冲突重审、写后刷新失败 4 项通过。离屏失败摘要聚焦 `PrefabApplyFeedback`。复核 PF-AP-05／06 的两次 Re-scan 记录，已发布源 SHA-256、修改时间、侧车指纹及 GUID 保持一致。 | **原生未执行。** 在独立副本中分别验证只读、失败 Retry、外部改写后的 Review，以及写后刷新失败的 Re-scan。记录可见错误文字和焦点、恢复动作前后文件散列／修改时间，仅复用候选已有的故障触发方式。 |
| PF-AP-06 | 三入口、Retry、Re-scan 5 项通过。复核 8 次 `880×640` 离屏采样，Inspector `200 px`、浮层 `192 px`、净宽 `180 px`，所测按钮高 `≥24 px`，横溢出和中心误命中均为 `0`。长路径字段确认折成 5 行，可见控件按入口返焦。 | **原生未执行。** 实拖停靠分栏至 `200 px` 逻辑宽，记录物理客户区、实际 DPI 与逻辑栏宽。用长路径副本检查完整路径可读性、Ctrl+C、错误换行和焦点环，实点三入口及恢复动作的中心并核对返焦。混合 DPI 有设备时记录切屏前后读数。 |

原生窗口的客户区、DPI、分栏宽度和键盘焦点视觉均无本轮实测。离屏尺寸和内部失焦事件只用于引用。固定 Editor 的 24 个子项全部通过；场景及归档 8 项、Player 四次无 Prefab 源加载及两组 RON／BIN 全帧零差异沿用 QA。 [Editor 逐项证据](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/editor-summary.json) · [QA 总回执](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/receipt.json) · [Player 回执](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/player-receipt.json)

本轮证据写入 `tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_6f20e776/`，保留夹具归档及 `evidence-index.json`。索引 SHA-256 为 `beae98a441fe2f1389a8a770db6f7694c86b705f264324ed10c343b1a3bcd744`。 [本轮证据索引](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_6f20e776/evidence-index.json)

### Prefab Apply 退回复验准备（`task_6f20e776`）

复核 `4eff489` 固定 Editor／Player、原夹具 ZIP 及 QA 回执指纹。普通路径和长路径两个独立工程均由固定 Editor 后台打开 `DualInstances`，退出 `0` 并返回 Editor Ready，各 8 个资产和侧车文件及工程清单指纹保持。首次解压长路径副本触及 Windows 路径长度限制。缩短工程父目录后通过，保留源文件及侧车字节和项目内 `154` 字符的路径。 [两个复验副本、命令与启动证据](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_6f20e776/producer-recheck/desktop-preflight.json)

PF-AP-04～06 沿用同候选离屏回执。真实停靠、`200 px` 栏位中心命中、长路径可读性、键盘焦点环及外部窗口失焦后返焦均未执行。当前会话仅具备无头验收条件，实际 DPI、窗口及栏宽留待交互式 Windows 桌面采证。

## 原接续轮自测

系统规格 §4.1.1 的四组 UUIDv5 路径、GUID 文本和 16 字节元组一致。`python -B scripts/generate-canvas-image-fill-fixture.py --check` 检查 12 个文件，`python -B scripts/verify-canvas-image-fill.py --self-test` 通过，两项均退出 `0`。历史 Canvas 回执 SHA-256 为 `02ad6e85f4f3fd48dbad399d04c72f113ab21af687fed56df20c75f3bf70cc61`，与台账一致。本轮完成接续大纲与静态核对，Prefab 集成、候选、打包 Player 实测和原生走查待执行。
