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

## 原接续轮检查

`python -B scripts/check-arch.py` 退出 `0`，检查 23 个 crate，报告 17 项文件尺寸软告警。SG-02 按声明读写步静态推算得到 2 个物理槽及 `2,097,152 B` 节省，与修订验收口径一致。当前仅完成接续大纲和静态检查，候选编译、引擎级 SG／RGI、双端 GPU 捕获和原生走查待执行。
