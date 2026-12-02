# Frame Debugger 渲染图与资源生命周期 · 第 1 轮接续大纲

制作人任务 `task_653f9c04`。程序接续 `task_ac61907a`，视觉接续 `task_0c9c276a`。共同依据为 [系统规格](render-graph-inspection.md)（`a9714f1`）和 [编辑器规格](render-graph-inspection-ue.md)（`e965a5c`）。

## 当前基线与实际缺口

本节保留原接续轮现场。主线冻结报告和 Editor 集成差额见下方 `task_a03323e9`。

核验基线 `rewrite/v2@8670bf4f5bda98e233681e8d7cf474d2d07cc369`。Frame Debugger 原双端候选 `582c67b` 已合入，回执见 `docs/testing-batches.md` 的 `task_9dfcc2c0` 小节。既有 Canvas／Sprite 与 PBR 夹具都曾通过首末步、无计时回放及末步对常规渲染零像素差。该历史结果用于本轮定向回归对照。

| 当前入口 | 可复用产物与缺口 |
| --- | --- |
| `crates/me-gpu/src/graph.rs` | `RenderGraph::compile` 与 `CompiledGraph` 已生成实际存活顺序、`resource_to_slot` 和物理槽。现有 `live_nodes` 给出运行态读写元数据。补只读全量检视报告、声明身份、依赖和剔除理由，槽位直接取编译产物。 |
| `crates/me-render/src/{frame_debugger.rs,pbr_pipeline/{urp.rs,frame_debug_3d.rs}}` | `FrozenFrameSession` 已冻结真实 Pass 和事件。`FrameCaptureReport` 为 v1，记录剔除数；`PassGroupRecord.graph_node` 为名称。补捕获期图快照、提交／节点／拓扑步外键、图外 Pass 和兼容默认态，区分纯 2D 无图与旧报告未采集。 |
| `crates/me-editor/src/{frame_debugger_panel.rs,frame_debugger_actions.rs,frame_debugger_input.rs,headless_frame_debugger.rs}`、`crates/me-player/src/frame_debug_capture.rs` | 复用时间轴、步进、附件预览、失效恢复、双端捕获入口。接入 RenderGraph 节点／依赖／资源泳道、双向定位和真实控件断言。Player 继续走共用报告序列化。 |

## 接续与共享验收

1. **编译快照及冻结会话。** 按系统 §2～4 实现 SG-01～SG-06。剔除和依赖由当前编译依据导出，瞬态槽位直接读 `CompiledGraph`；闭区间仅在 `last < first` 且描述相同时复用，外部／闲置资源无物理槽。一次捕获固化图，回放仅派生高亮。以 `(submit_index, node_id)` 关联实际 Pass，覆盖 `1→0`、`1→N` 与图外 Pass 的完备分类；旧 RON 默认为 `NotCaptured`，纯正交 2D 为 `NotApplicable`。常规帧和截断重放均不做图检视，禁用 GPU 时间戳时节点耗时为空。运行相关包定向测试。
2. **SG-02 口径。** §4 的 `S4` 明确再次读取 `R_b`／`R_c`，按 §2.2 闭区间，期望为 `R_a [0,1]`、`R_b [1,4]`、`R_c [2,4]`。保留该拓扑，槽 0 放 `R_a` 和 `R_c`，槽 1 放 `R_b`，节省 `2,097,152 B`。按实际最后访问计算区间，避免测试将 S4 的访问排除。
3. **Editor 检视。** 按 UE §2～4 接入 `FdGraphPane`、节点与泳道视图、筛选和键盘。可以先用合成报告接线，联编时复用冻结报告和 `set_step`。单击只选择，双击或明确按钮跳至输出事件，子 Pass 可准确定位。零 Pass 和剔除节点只更新详情，保留当前步和附件。图外 2D 事件保留原图并给出当前位置反馈。失效清除图选择，重捕重建。
4. **固定候选。** 独立 `candidate-validation` 单统一构建一次 Release Editor／Player，执行系统 §5、UE §5 的 SG-01～06、RGI-01～08 和跨包回归。检查真实 PBR 七节点和九个 Bloom 子 Pass、半分 SSAO 复用槽与字节节省，以及硬件允许时的全分 SSAO；对比混合、纯 2D、v1 和禁用计时。运行 `--nographics --verify-frame-debugger`（开／禁时间戳）和 Player `--frame-debug-capture`，验证 RON 往返、图同构、原有捕获及末步对常规渲染零像素差。将候选、双端 SHA-256、命令、退出码、实际结果与原生待测登记在 `docs/testing-batches.md`。
5. **视觉 `task_0c9c276a`。** 复用候选验证的 Editor 和冻结报告。按 RGI-02～08 记录剔除、生命周期、复用、跳转、键盘、窄窗、无图与失效重捕的真实反馈，原生覆盖依实测登记。

## 制作人任务 `task_a03323e9` · 当前交接

接续 `task_ac61907a`。主线 `f48984e` 已合入 `CompiledGraph` 检视、冻结报告 v2 与实际 Pass 外键。既有回执按 [测试台账](../testing-batches.md) `task_9dfcc2c0` 定位，作为既有捕获的对照。当前集成范围由系统 §4～5、UE §2～5 界定。

1. **Editor 集成。** `76e9049 → 823d18c` 为面板到输入接线的直系父链，均尚未进入主线。从这两份提交移植 `crates/me-editor/src/frame_debugger_graph_*.rs` 及宿主接线，基于 `f48984e` 的 `FrozenCapture::shared_report` 使用提交号与节点 ID 定位，复用 `set_step`。在 `--nographics --verify-frame-debugger` 中补齐真实报告和控件断言。验证筛选、节点／依赖／泳道、双向定位、子 Pass 精确跳步、零 Pass 和剔除只更新详情、图外 2D 事件保留图、键盘与窄窗，以及失效后清选择和重捕。保留常规帧和截断回放零次图检视。交付集成提交、执行入口和定向回执。
2. **SG-02 统一真值。** 系统 §4 的表格已对齐主线 `sg02_slot_reuse_uses_last_access_including_s4`。保留 S4 读 `R_b`、`R_c`，闭区间分别为 `[1,4]`、`[2,4]`。`R_a [0,1]` 与 `R_c` 共用槽 0，`R_b` 占槽 1，节省 `2,097,152 B`。
3. **独立候选。** 集成就绪后由 QA 一次构建同提交 Release Editor／Player，运行 SG-01～06、RGI-01～08 和相关跨包回归。PBR 实测七图节点、九个 Bloom 子 Pass、默认半分 SSAO 复用槽及节省字节，硬件支持时加测全分变体。对账混合提交边界、纯 2D `NotApplicable`、v1 `NotCaptured`、禁用时间戳、失效重捕、RON 往返与图同构。双端各自将捕获末步与同进程常规渲染全帧对账，最大通道差为 0。将候选、双端 SHA-256、命令、退出码、逐项结果和产物路径写入 `docs/testing-batches.md`，冻结报告与像素证据供视觉共用。
4. **原生走查。** `task_0c9c276a` 使用同一 Editor 与冻结报告，按 UE §5.2 回填 RGI-02～08 的筛选、剔除、生命周期、槽复用、双向跳转、键盘焦点、窄窗、无图、失效重捕。逐项记录原生操作及实际覆盖。

本轮核对了提交顺序、主线冻结报告入口和 SG-02 已有断言。候选构建、双端 GPU 捕获和原生走查待执行。

## 走查回填（`task_6b925492`，接续 `task_0c9c276a`）

按 [UE §5.2](render-graph-inspection-ue.md) 核对固定 Windows x86_64 Release `594b0a8ccf281a7bfa550e09b3ab6e7a082e30b1`。`target/render-graph-release-594b0a8/bin/me-editor.exe` 的实算 SHA-256 为 `bcaaa3df82b35d30e1c6956a5450e9e5e8c2d5614310b58d25aeebfee7fbe5ea`。复用 `576b1f7` Player 和原 SG／RGI 回执，重新核对相关程序及回执指纹。两提交只差 Editor 无头混合场景探针与台账，沿用 `67683f5` 的取证范围。 [冻结候选](../../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/candidate.json) · [复用依据](../../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/reuse.json)

以下结果来自 RX 6800 XT／Vulkan、固定 QA 的 `--nographics --verify-frame-debugger`（两计时档）及 Player 捕获入口。原 Editor 每档 14 条 RGI 断言通过，独立同配置 RON 回读通过。原 16 组为同宿主常规画面与捕获末步对照。新 `594b0a8` 混合路径增加同宿主 2 组，末步 `193`，本轮重新解码四张 `1280×720 RGBA8` PNG，计时启用／关闭两组最大通道差均为 `0`、变化像素均为 `0`。原生停靠、焦点、DPI 与 DX12／WARP 均未执行。 [原执行回执](../../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/receipt.json) · [混合场景命令与结果](../../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/receipt.json)

| 用例 | 复现与已覆盖结果 | 原生余项及证据 |
| --- | --- | --- |
| RGI-02 | 注入 SG-01，切 Live／Culled／Aliased／External，搜索节点、格式和剔除原因后清空。离屏覆盖 `NoDeclaredWrites`、`DownstreamCulled`、`OutputsUnconsumed` 及闲置资源 `OnlyCulledNodes`／`NeverReferenced`，闲置资源无物理槽。 | 离屏通过。实际鼠标筛选、搜索录入与滚动待人工。`capture/editor-hw.log`、`capture/editor-disabled.log` 与 `graph/release-cross-package.log`。 |
| RGI-03 | 打开 1280×720 PBR 冻结报告，选节点、槽 2、`main_depth`，切换资源分组和读写依赖详情。两档均为 7 节点、5 槽。半分 SSAO 的 `ssao_raw [2,3]` 与 `bloom_mip0 [4,5]` 共槽，节省 `1,843,200 B`；全分与 `tonemapped_color [5,6]` 共槽，节省 `7,372,800 B`。`main_depth` 为外部资源，无池槽。 | 离屏通过。本轮直接核对两份 RON 的节点数、槽数及节省字节。原生点击及泳道滚动待人工。`capture/reports/editor-hw-rgi-pbr-half.ron`、`editor-hw-rgi-pbr-full-request.ron`。 |
| RGI-04 | 从图定位阴影、Bloom 子 Pass 及 Resolve，再从事件树定位 PBR 节点；点击零 Pass／剔除仅更新详情，原步与附件保留。切入混合场景的 2D Submit 时保留 3D 图并显示图外提示，重放截断期间冻结图不变。新两组常规／末步全帧均零差异。 | 离屏通过。原生双击及事件焦点切换待人工。`retest-594b0a8/{hardware,timestamps-disabled}/rgi-mixed.ron` 和同目录 `live`／`last` PNG，像素结果见证据索引。 |
| RGI-05 | `G` 切换，Tab／Shift+Tab 在图与树间切换焦点。步进键、箭头、Space、Enter 完成选行、展开与跳步。`/` 聚焦搜索，首次 Esc 清空退出搜索，第二次 Esc 保留冻结，Delete 不删除场景实体。 | 后台输入路由通过。实体键盘、跨窗焦点返还和文本输入隔离待人工。两份 Editor 日志的 RGI-05。 |
| RGI-06 | 用 Split View 检查预览和图区域，Compact／Std／Wide 泳道列宽 `28／56／92 px`。离屏覆盖 `1024×720 / 690 px`、`880×640 / 380 px`、`880×640 / 300 px`，三页签保留，窄栏缩并筛选、Nodes／Slots 可切，泳道局部滚动；改变布局后冻结尺寸保持。 | 离屏通过。原生停靠拖拽、DPI 变化后的实际逻辑栏宽、中心点击、文字裁切与焦点环待人工。两份 Editor 日志的 RGI-06。 |
| RGI-07 | 纯 2D 报告为 `NotApplicable(PureOrtho2DBypass)`，引导按钮聚焦现有 2D Pass 树。v1 缺图字段回读为 `NotCaptured`，可重捕。禁用时间戳时 GPU 耗时为空，界面显示 `N/A`。 | 离屏通过。本轮复查 Editor／Player 纯 2D RON；原生引导按钮、提示与重捕焦点待人工。`capture/reports/editor-hw-canvas_report.ron`、`player-canvas-disabled.ron`、`compat/typed-reports-r2.log`。 |
| RGI-08 | 冻结态展开 Bloom、选槽 2 后依次触发 Resume Live、加载场景、Play／Stop 与资源代际变更。各路径释放旧会话、预览和图选择；被动失效显示原因。Capture Again 和 F5 均重新生成图，清掉失效条。 | 离屏通过。原生实时画面恢复、失效条点击与 F5 焦点归属待人工。两份 Editor 日志的 RGI-08。 |

以上简写证据均相对 `tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/`。本轮复核索引保存在 `tmp/docs-artifacts/testing-batches/render-graph-inspection/task_6b925492/evidence-index.json`，SHA-256 为 `19234728f234364674b1c3b47dc40d49264246e6a795e1d8ca66948907847ff2`。 [原硬件日志](../../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/editor-hw.log) · [原禁用计时日志](../../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/editor-disabled.log) · [本轮证据索引](../../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_6b925492/evidence-index.json)

**原生补验条件**。使用同指纹 Editor，在隔离工程按 UE §5.2 重新捕获 PBR、混合和纯 2D 场景，记录各用例的输入方式、捕获代际、定位前后步号与附件。停靠验收记录实际窗口客户区、DPI、逻辑栏宽和焦点控件，在 300 px 停靠栏复核裁切与中心命中。跨 DPI 后复查窄窗和焦点。未取得原生采样的用例保留未执行判定。

### 制作人退回复验（`task_6b925492`）

固定 `594b0a8` Windows x64 Release Editor，SHA-256 `bcaaa3df82b35d30e1c6956a5450e9e5e8c2d5614310b58d25aeebfee7fbe5ea`。本轮复算候选程序和六份冻结 RON，独立解码 RGI-04 的硬件计时／禁用计时两对 `1280×720 RGBA8`，各从实时到末步 193 的最大通道差和变化像素均为 `0`。用固定提交的 PBR 和 Canvas 2D 资产准备隔离工程，两个 Main 场景分别以 `--project <工程> --scene <场景> --hub-result <回执> --nographics` 启动，均退出 `0`、返回 Editor Ready，237 个工程文件指纹保持。 [工程、冻结报告及校验索引][rgi-recheck-index] · [QA 复验回执][rgi-recheck-qa]

| 门禁 | 现场补验及采证 | 本轮判定 |
| --- | --- | --- |
| RGI-02 | 在 PBR 冻结图逐点 Live／Culled／Aliased／External，录入节点名、格式并清空搜索，记录焦点及滚动位置。SG-01 的剔除和闲置原因沿用注入探针。 | 原生筛选、输入及滚动未执行。 |
| RGI-03 | 对照半分／全分 SSAO 冻结报告，点槽 2、`main_depth` 和读写依赖，核对两种分组切换、外部资源无池槽及两段寿命条。 | 原生点击未执行。已核对 RON，节省为 `1,843,200 B`／`7,372,800 B`。 |
| RGI-04 | 在 PBR 双击图节点后返回事件树，记步号、附件和焦点。混合场景按 QA 探针的初态，在 PBR 副本增加默认 Sprite 后重捕；从 3D Pass 切至 2D Submit，核对图外提示、图快照和原有定位。SG 的零 Pass 与剔除路径保留离屏证据。 | 原生双向定位及焦点未执行。新复算两组全帧零差异。 |
| RGI-05 | 实体键盘验证 G、Tab／Shift+Tab、步进与选行，记录搜索首次 Esc 返还焦点、第二次 Esc 保留冻结、Delete 保留实体。另记外窗失焦后返回的焦点目标。 | 原生键盘、跨窗返焦未执行。内部输入路由沿用 QA。 |
| RGI-06 | 以 `1600×900`、`1024×720`、`880×640` 测停靠与缩放。实拖至逻辑 `300 px`，点三页签、快筛下拉、Nodes／Slots、详情按钮及泳道局部滚动，记录裁切、中心目标及焦点环。混合 DPI 迁移后重做命中，登记物理客户区、实际 DPI、逻辑栏宽。 | 原生停靠、300 px 实际命中及跨 DPI 未执行。离屏布局沿用 QA。 |
| RGI-07 | 在隔离工程切 `canvas-2d-mvp` 捕获，并点 Focus 2D Pass Tree 记录焦点。禁用时间戳时核对 `N/A`。`v1 NotCaptured` 与重捕使用已有注入回执。 | 原生提示与焦点未执行。原 Editor／Player 纯 2D 报告仍为 `PureOrtho2DBypass`。 |
| RGI-08 | 依次触发 Resume Live、换场景、Play／Stop 和资源失效，记录目标视口恢复、失效原因、旧选择清理。点击 Capture Again、再用 F5，记新捕获与焦点。 | 原生恢复和重捕未执行，离屏四路沿用 QA。 |

当前会话仅具备后台无头／离屏验收条件。原生操作、停靠宽度及实际 DPI 无本轮数据。跨 DPI 需要不同显示缩放的 Windows 显示器。现场证据写入 `tmp/docs-artifacts/testing-batches/render-graph-inspection/task_6b925492/producer-recheck/`。 [复验索引][rgi-recheck-index]

[rgi-recheck-index]: ../../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_6b925492/producer-recheck/evidence-index.json
[rgi-recheck-qa]: ../../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/receipt.json

## 原接续轮检查

`python -B scripts/check-arch.py` 退出 `0`，检查 23 个 crate，报告 17 项文件尺寸软告警。SG-02 按声明读写步静态推算得到 2 个物理槽及 `2,097,152 B` 节省，与修订验收口径一致。当前仅完成接续大纲和静态检查，候选编译、引擎级 SG／RGI、双端 GPU 捕获和原生走查待执行。
