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

### Prefab Apply 退回复验准备（`task_6f20e776`）

复核 `4eff489` 固定 Editor／Player、原夹具 ZIP 及 QA 回执指纹。普通路径和长路径两个独立工程均由固定 Editor 后台打开 `DualInstances`，退出 `0` 并返回 Editor Ready，各 8 个资产和侧车文件及工程清单指纹保持。首次解压长路径副本触及 Windows 路径长度限制。缩短工程父目录后通过，保留源文件及侧车字节和项目内 `154` 字符的路径。 [两个复验副本、命令与启动证据](../../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_6f20e776/producer-recheck/desktop-preflight.json)

PF-AP-04～06 沿用同候选离屏回执。真实停靠、`200 px` 栏位中心命中、长路径可读性、键盘焦点环及外部窗口失焦后返焦均未执行。当前会话仅具备无头验收条件，实际 DPI、窗口及栏宽留待交互式 Windows 桌面采证。

## 原接续轮自测

系统规格 §4.1.1 的四组 UUIDv5 路径、GUID 文本和 16 字节元组一致。`python -B scripts/generate-canvas-image-fill-fixture.py --check` 检查 12 个文件，`python -B scripts/verify-canvas-image-fill.py --self-test` 通过，两项均退出 `0`。历史 Canvas 回执 SHA-256 为 `02ad6e85f4f3fd48dbad399d04c72f113ab21af687fed56df20c75f3bf70cc61`，与台账一致。本轮完成接续大纲与静态核对，Prefab 集成、候选、打包 Player 实测和原生走查待执行。
