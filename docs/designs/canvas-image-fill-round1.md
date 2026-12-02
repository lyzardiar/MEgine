# Canvas 图像条形与径向填充 · 第 1 轮接续大纲

制作人任务 `task_6901ccc4`。程序接续 `task_ddadaec2`，视觉接续 `task_a4f21ae0`。验收沿用 [系统规格](canvas-image-fill.md)（`dc9a434`）与 [Inspector 和预览规格](canvas-image-fill-ue.md)（`fc8a1bd`）的 CIFU-01～12。

## 主工作区核验与接续范围

核验基线为 `rewrite/v2@af8b921c842a7eaf30164d573806fd19545ef240`。对历史提交执行 `git merge-base --is-ancestor <sha> HEAD`，下表六项均返回 `1`。并以 `git ls-files`、工作区状态和入口搜索交叉核对：主工作区现有 `UiImage`、Canvas 绘制与 Player 显示入口可用，填充模型、填充绘制接线与验收入口尚未落地。此前的规格与 UE 已经交付。

| 历史交付 | 可复用成果 | 主程序集成范围 |
| --- | --- | --- |
| `subtask_c2445cb4` / `57bf342`、`8fe2731` | 共享几何、GPU 投影桥、双端 Canvas 绘制 | `crates/me-base/src/image_fill.rs`、`crates/me-gpu/src/projected_quad.rs`、`crates/me-ui-bridge/src/{canvas_draw.rs,canvas_image_fill.rs}`。保留普通／投影视口路径，填充只裁剪绘制；继续共用原矩形、父裁剪和射线命中。 |
| `subtask_e8146d36` / `e3c73ac` | `UiImage.fill`、四子键 Prefab 覆盖与二进制迁移 | `crates/me-scene/src/{canvas.rs,canvas_transaction.rs,prefab_image_fill.rs,format/binary.rs}`。检查基线的 `MSCENE21` 与 `MSCENE20` 兼容分支，接入历史 `MSCENE22` 迁移，并实测旧 RON 默认值和旧二进制归档可读、保存重开与单项还原。 |
| `subtask_fff32159` / `e77d2c7` | Inspector 作者态、操作与 Scene 导引 | `crates/me-editor/src/{inspector_2d.rs,inspector_image_fill.rs,inspector_image_fill_actions.rs,inspector_image_fill/guide.rs}`。校对双视口同帧预览、单次撤销和 200 px 窄栏，Scene 导引仅在 Scene 出现。 |
| `subtask_6ec283a1` / `a2203ae` | 填充值标量动画通道、时间轴与预览 | `crates/me-anim/src/anim2d/track.rs`、`crates/me-scene/src/animation_2d/property.rs`、`crates/me-editor/src/timeline_2d_actions.rs`。核对 `TrackProperty2D::ImageFillAmount` 同帧求值和停止时恢复基线。 |
| `subtask_787dcaa7` / `796dc5a` | QuickJS 暂存式读写与脚本测试 | `crates/me-script/src/{image_fill.rs,host_api.js,host_api.rs,sdk_behavior.d.ts}`、`crates/me-scene/src/script_host.rs`。核对 `getImageFill[Amount]`、`setImageFill[Amount]` 的回调内读回、回调提交后当帧出图和同值无变更。 |
| `subtask_f21f05c4` / 历史树 `HEAD=796dc5a` | 原创夹具、无窗口验证入口、Player 点击回放和 Python 对账 | `D:/MEngineNativeQA/subtask-f21f05c4` 含暂存和未暂存成果。复用 `assets/canvas-image-fill/`（含 `.meta`）、`crates/me-editor/src/headless_canvas{.rs,/image_fill.rs,/image_fill/}`、`crates/me-player/src/{canvas_events.rs,presentation.rs}`、`scripts/{generate,verify}-canvas-image-fill.py`。`canvas_events.rs` 和验证脚本各有两层改动，`presentation.rs` 仅有未暂存改动。确认完整交接并经针对性评审后纳入候选。 |

## 共享验收与接力产物

1. **程序候选。** 主程序在同一提交集成六项历史提交及夹具差异，保留现有资产 GUID、场景迁移和其他在办改动。运行 `python scripts/check-arch.py`、`npm.cmd run check:asset-meta` 和 UE §4.2 的填充定向测试。固定提交与 `me-cli`、`me-editor`、`me-player` 三个二进制的配置和 SHA-256。用 `python scripts/verify-canvas-image-fill.py --binary-dir <绝对路径> --baseline-ref af8b921` 跑完整对账，登记实际命令、退出码和 CIFU 逐项结果。沿用脚本的 `--nographics --verify-canvas-image-fill` 与 Player `--canvas-event-script` / `--headless-capture` 入口。
2. **像素与点击。** 固定候选的 Editor 和 Player 均验证条形及径向的 0%、25%、50%、100%，覆盖五种填充方法、起点与反向、240×80 非方形、父级多层裁剪、源图或切片缺失及当帧恢复、图集散图／pad=2／pad=8 重烘焙／删页回退。图元断言单独证明 0% 发射 0 个图元，100% 走单 Quad。双端均执行 F1～F10 点击回放并对账检查点计数 `5/2/0/1/1`，核对空填充、裁剪、NoRaycast、Blocker 和 Scene 选框。探针按系统规格逐通道 `±2/255`，双端及图集四态全屏对账按 UE `<= 1/255`，对照紧邻洋红图零渗色。
3. **作者态与运行时。** 同候选验证旧 RON 默认保存零新增行、历史二进制、Prefab 四键独立覆盖与单项还原、保存重开；验证 QuickJS 与动画同帧改值出图、停止恢复、拖动取消与单次撤销；核对 1600×900、1024×720 和 880×640 下的字段、键盘与实际 200 px 窄栏。窄栏可交互节点宽度至少 20 px，无裁切重叠。核对 `Game` 和 Player 无 Scene 导引。程序提供固定候选和机器对账，视觉沿用同候选走查 CIFU-02～05 和 CIFU-10～12，可直接引用其余机器断言。
4. **记录。** 主程序在 `docs/testing-batches.md` 登记候选、命令、退出码、逐项通过／失败／未执行及本地产物路径。若现有夹具仅证明单端点击、部分像素矩阵或部分脚本入口，补齐对应断言后再收口。视觉记录实际字段、布局、预览和问题定位。真实 Shift 连续拖动及 `Alt+Tab` 失焦回滚单列 `DESK-*`，按实际覆盖登记。临时文件留在 `tmp/docs-artifacts/` 下的任务目录，验收后清理临时项目、构建及抓帧。

## 本轮已校验

- 历史夹具工作树执行 `python scripts/verify-canvas-image-fill.py --fixture-only`，退出 `0`。夹具配对、固定 GUID、源纹素及十个回放检查点通过静态核验。
- 同一工作树执行 `python scripts/verify-canvas-image-fill.py --self-test`，退出 `0`。RGBA 容差、缺失回执、棋盘格相位及洋红污染注入的正负断言通过。
- 本轮为接续大纲。代码集成、架构与资产提交门禁、候选编译、双端像素／点击实跑和原生桌面走查均待执行。

## 原生补验接续（`task_19ceb0fe`）

复用 `task_a4f21ae0`／`task_8f0943d3` 的 [原单交接和 CIFU 逐项结果](../testing-batches.md)。固定 Debug `76af5b2` 的 Editor 与 Player 位于 `target/canvas-image-fill-76af5b2/bin/`，两份 SHA-256 已按台账复算一致。现有台账可查，所列原始 `task_ddadaec2.json` 在本机路径缺件。用 [UE §1.3、§4.2～4.3](canvas-image-fill-ue.md) 登记实测，不把机器探针计作桌面覆盖。

| 用例 | 可引用已验收结果 | 本轮需登记的差额 |
| --- | --- | --- |
| CIFU-02、03、05 | 字段矩阵与隐藏值保留、起点顺序和跨方法单步撤销、数值校验与键盘隔离通过。 | 从原视觉回填关闭已有项目；三档实窗中补记字段可见与控件可操作性，缺少原生证据的路径按实际覆盖标记。 |
| CIFU-04 | 离屏 Scene／Game 同帧、Esc、焦点处理器回滚、松手单事务通过。 | DESK-01 真实按住 Shift 连续拖动验证 5% 步进、松手仅一笔并一次撤销。DESK-02 拖动中保持左键切换 Alt+Tab，返回检查值、脏标和撤销历史恢复，确认旧拖动不再捕获。 |
| CIFU-10 | 缺源图及缺切片的红框、保留断链、原位棋盘格与首帧恢复通过。 | 引用既有回执；原视觉若缺现场反馈记录，仅在隔离副本补查红框、棋盘格随填充裁剪和恢复。 |
| CIFU-11 | 旧 RON 默认零新增行、MSCENE21／20、脚本／动画同帧和 Stop 恢复、Prefab 值级四键通过。 | 关联实例由 `task_d791b644` 的固定候选回执补齐。按 UE §2.4 对 `method`、`origin`、`amount`、`clockwise` 分别登记独立标记、菜单还原、同源双实例传播和值与覆盖集的 Undo／Redo。 |
| CIFU-12 | 三档离屏布局、Scene 导引隔离、Game 与 Player 全帧一致通过。 | 窗口化 1600×900、1024×720、880×640，记录实际逻辑宽度；最窄档 Inspector 200 px 且 Amount 双行，交互热区至少 20×20 px，中心可点、零遮挡及裁切。相同填充值核对 Scene 导引只出现在 Scene，Game 同步出图，Player 隔离引用固定回执。 |

以 `assets/canvas-image-fill/scenes/canvas_image_fill_matrix.mscene.ron` 做隔离副本，保留可复现步骤、DPI、前后值与证据路径。桌面结果回填原视觉单，关联实例逐键结果登记 `docs/testing-batches.md`。验证产物写入 `tmp/docs-artifacts/testing-batches/canvas-image-fill/task_19ceb0fe/`。大纲轮未运行桌面或重建候选。

### 制作人退回复验（`task_2a12d1fc`）

复算 `76af5b2` 冻结 Debug Editor、Player 和既有离屏回执指纹。从同提交的矩阵夹具创建 `shift-and-layout` 与 `focus-loss` 两套独立工程，用同一 Editor 后台打开 `canvas_image_fill_matrix.mscene.ron`，两次退出 `0` 并返回 Editor Ready，每套 13 个文件指纹保持。另核对 `f41de27` Editor、四键回执和独立 `CanvasFillInstances` 副本。 [两套矩阵工程、CIFU-11 入口及启动回执][cifu-desk-preflight]

| 原生用例 | 现场采证 | 本轮判定 |
| --- | --- | --- |
| CIFU-02～05／12 实窗与同步 | 在 `shift-and-layout` 分别量 `1600×900`、`1024×720`、`880×640` 的实际客户区、DPI、逻辑栏宽。在最窄档实拖至 `200 px`，检查 Amount 双行、热区至少 `20×20 px`、中心点击及无裁切重叠。按 Shift 持续拖动，记录多次 `0.05` 量化值、松手一笔、一次撤销及 Scene／Game 同步。核对导引仅在 Scene，Player 沿用固定回执。 | 原生未执行。离屏布局、双视口和事务断言沿用上节。 |
| CIFU-04 Alt+Tab | 在 `focus-loss` 按住左键拖动时 Alt+Tab。返回后保持左键按下继续移动，再松手，逐点记录值、脏标、Undo／Redo 栈及旧捕获是否解除。另作一次新拖动确认可正常提交。 | 原生未执行。无头焦点回调已覆盖字段、历史与脏标恢复。 |
| CIFU-11 蓝条及菜单 | 改用 `f41de27` 的 `CanvasFillInstances`，分别对 Method、Origin、Amount、Clockwise 采集独立蓝条，右击各字段还原一项，记录其余键及右实例保持，Undo 恢复后再测下一键。 | 原生未执行。四键回执仍有效。 |

当前会话仅具备后台无头验收条件。实际窗口、DPI、栏宽、实体鼠键及双视口原生观测均待交互式 Windows 桌面采证。 [准备回执][cifu-desk-preflight]

[cifu-desk-preflight]: ../../tmp/docs-artifacts/testing-batches/canvas-image-fill/task_19ceb0fe/task_2a12d1fc-recheck/desktop-preflight.json
