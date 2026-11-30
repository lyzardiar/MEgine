# RenderGraph 依赖与资源生命周期检视规格

- **任务编号**：`task_9ea64bd6`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 4A（渲染图可观测性、瞬态显存复用审计与逐 Draw 诊断联动）
- **前置规格**：[frame-debugger.md](frame-debugger.md) · [frame-debugger-ue.md](frame-debugger-ue.md) · [canvas-image-mask.md](canvas-image-mask.md)
- **源码与门禁基线**：`crates/me-gpu/src/graph.rs`（`531` 行） · `crates/me-render/src/{frame_debugger.rs, passes.rs, passes/geometry.rs, passes/post.rs, pbr_pipeline/urp.rs}` · `crates/me-editor/src/{frame_debugger_panel.rs, frame_debugger_actions.rs, headless_frame_debugger.rs}` · `crates/me-player/src/{main.rs, presentation.rs}` · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 范围、设计原则与模块职责切分

### 1.1 范围与非目标边界

本规格在已合入的 `Frame Debugger` 单视口冻结会话（`FrozenFrameSession`）与 `me-gpu::RenderGraph` 真实可执行有向无环图（DAG）基线之上，定义编译期节点与资源唯一身份、显式读写依赖边、存活生命周期闭区间、瞬态物理槽位（`TransientTexturePool`）贪心复用表、确定性死节点／闲置资源剔除原因、编译图节点到实际 `wgpu::RenderPass`（`PassGroupRecord`）及绘制事件（`FrameDebugEvent`）的双向映射、截断回放期间的图快照不变性、纯 2D 无图捕获状态，以及合成图套件（`SG-01..SG-06`）与实际 7 节点 PBR URP 候选场景的可失败硬性断言。

以下内容不在本规格范围：
- 可视化拖拽编辑或运行时手改连接 `RenderGraph` 管线资产（检视图为只读诊断视图）；
- 子通道级（Subpass / Tile Memory）硬件片上别名（当前 WGPU 后端以 `TextureView` 级 `TransientTexturePool` 物理槽为单位复用）；
- 改变 `RenderGraph::compile` 既有的拓扑排序或贪心槽位分配语义（检视器必须 `100%` 如实镜像真实编译产出，零行为干扰）。

### 1.2 模块职责切分（遵守 `scripts/check-arch.py` 六项红线）

鉴于当前 `crates/me-gpu/src/graph.rs`（`531` 行）与 `crates/me-render/src/frame_debugger.rs`（`536` 行）均已接近 `600` 行软上限，检视数据结构与映射构建必须拆入独立子模块，保持 `me-gpu` 物理零 ECS、零 `serde`/`serde_json`，以及 `me-render` 零 `serde_json`（统一使用 `ron` 序列化）：

| Crate 与模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-gpu/src/{graph.rs, graph_inspect.rs}` | 各 `<= 560` / `<= 280` 行 | 在 `GraphNodeInfo` 暴露声明 `GraphNodeId(u32)` 与拓扑步 `exec_step: u32`；在 `graph_inspect.rs` 提供无序列化依赖的 `RenderGraph::inspect(&self, compiled: &CompiledGraph) -> GraphInspection`，精确导出全量声明节点、资源、读写边、剔除原因、生命周期与物理槽占用表。 |
| `crates/me-render/src/frame_debugger/{mod.rs, graph_report.rs}` | 子模块 `<= 320` 行 | 定义 RON 可序列化的 `RenderGraphCaptureState`、`CompiledGraphReport`、`GraphNodeRecord`、`GraphResourceRecord`、`TransientSlotRecord` 及回放进度派生函数 `GraphNodeReplayState`；完成节点与 `PassGroupRecord` / `FrameDebugEvent` 的双向索引回填。 |
| `crates/me-render/src/pbr_pipeline/{urp.rs, frame_debug_3d.rs}` | 单文件 `<= 480` 行 | `FrameDebug3d::graph_compiled` 由仅传 `usize` 升级为传递 `&GraphInspection`（常规非捕获帧 `debug.is_none()` 时**不调用 `graph.inspect`**，保持运行期零额外堆分配）。 |
| `crates/me-editor` / `crates/me-player` | 新增检视子模块 `<= 450` 行 | Editor 在 `Frame Debugger` 面板展示编译图节点、资源生命周期条与槽位复用视图，支持点击图节点联动定位首个事件步，并扩展 `--verify-frame-debugger` 断言；Player `--frame-debug-capture` 将完整 `render_graph` 字段写入 `capture.ron`。 |

---

## 2. 编译图检视数据契约（身份、生命周期、复用与剔除原因）

### 2.1 节点与资源唯一身份及确定性排序

所有集合在 `CompiledGraphReport` 中均按**确定性升序主键**存储（严禁直接迭代无序 `HashMap` 输出，确保双端多次抓帧导出的 `capture.ron` 文本逐行稳定）：

1. **节点身份 `GraphNodeId(pub u32)`（按 `node_id = 0..declared_node_count` 升序存储于 `nodes: Vec<GraphNodeRecord>`）**：
   - `node_id: u32`：`RenderGraph::add_pass` 分配的声明下标（唯一主键，即使两个节点 `name()` 相同亦由 `node_id` 唯一区分）。
   - `name: String`：`RenderNode::name(&self)` 非空标识符（如 `"shadow_csm"`、`"bloom_5mip_kawase"`）。
   - `status: GraphNodeStatus`：
     - `Live { exec_step: u32 }`：节点存活，`exec_step` 为 `CompiledGraph.pass_order` 中的拓扑执行序号（`0..live_node_count`，满足双射 `pass_order[exec_step] == node_id`）；
     - `Culled { reason: GraphCullReason }`：节点在编译期被反向可达性剪枝剔除，不进入 `execute_with_context` 循环。
   - `reads: Vec<u32>` 与 `writes: Vec<u32>`：按 `add_pass` 传入 `accesses` 的首次出现顺序去重保留的 `GraphResourceId` 列表。

2. **显式依赖边 `GraphDependencyEdge`（按 `(from_exec_step, to_exec_step, resource_id, kind)` 升序存储于 `edges: Vec<GraphDependencyEdge>`）**：
   仅在存活节点之间生成两类有向拓扑约束边（`from_node -> to_node`，必满足 `exec_step(from_node) < exec_step(to_node)`）：
   - **`GraphEdgeKind::ReadAfterWrite`**：`from_node` 在 `writes` 中包含 `resource_id`，`to_node != from_node` 在 `reads` 中包含同一 `resource_id`；
   - **`GraphEdgeKind::WriteAfterWrite`**：同一 `resource_id` 存在多个存活写者时，按声明顺序相邻的一对存活写者 `(live_writers[i], live_writers[i + 1])`（对应 `graph.rs:327-336` 多写者保序边）。

3. **资源身份 `GraphResourceId(pub u32)`（按 `resource_id = 0..declared_resource_count` 升序存储于 `resources: Vec<GraphResourceRecord>`）**：
   - `resource_id: u32`：`create_transient` 或 `import_external` 分配的递增下标。
   - `label: String`：若作者调用了 `label_resource` 则取该静态标签；否则生成确定性回退名 `"unnamed_resource_{resource_id}"`（同时置布尔位 `has_explicit_label: bool`）。
   - `kind: GraphResourceKind`：`Transient`（由图与 `TransientTexturePool` 托管分配）\| `External`（宿主外部传入 `TextureView`，不进瞬态池）。
   - `is_terminal_output: bool`：是否被 `RenderGraph::mark_output` 标记为图终端输出。
   - `desc: GraphResourceDescRecord`：`width: u32`、`height: u32`、`format: String`（`Debug` 格式名，如 `"Rgba16Float"`）、`usage_bits: u32`、`usage_flags: Vec<String>`（按位序输出 `["RENDER_ATTACHMENT", "TEXTURE_BINDING", ...]`）、`sample_count: u32` 及单层未压缩理论字节估算值：
     $$\text{estimated\_bytes} = \max(w, 1) \times \max(h, 1) \times \max(\text{samples}, 1) \times \operatorname{bytes\_per\_texel}(\text{format})$$
     （其中 `Rgba32Float -> 16`，`Rgba16Float / Rg32Float -> 8`，`Rgba8* / Bgra8* / Depth32Float / R32Float / Depth24PlusStencil8 -> 4`，`R16Float / Depth16Unorm -> 2`，`R8Unorm / Stencil8 -> 1`；未知压缩格式记 `0`。）
   - `declared_writers: Vec<u32>` / `declared_readers: Vec<u32>`（声明节点 ID 升序）与 `live_writers: Vec<u32>` / `live_readers: Vec<u32>`（按存活节点 `exec_step` 升序）。

### 2.2 资源生命周期闭区间与瞬态物理槽复用契约

1. **存活生命周期闭区间 `live_lifetime: Option<(u32, u32)>`**：
   - 设存活节点集合在拓扑步 `step ∈ 0..live_node_count` 上访问（`Read` 或 `Write`）资源 $R$ 的步号非空集合为 $S(R)$：
     - 当 $S(R) \ne \varnothing$ 时，**无论 $R$ 是 `Transient` 还是 `External`**，均记录闭区间 `live_lifetime = Some((min(S(R)), max(S(R))))`（即 `[first_step, last_step]`）；
     - 当 $S(R) = \varnothing$（无任何存活节点读写 $R$）时，`live_lifetime = None`。
2. **物理槽绑定 `physical_slot: Option<u32>` 铁律**：
   - 当且仅当 `kind == GraphResourceKind::Transient && live_lifetime.is_some()` 时，`physical_slot = Some(slot_idx)`（对应 `CompiledGraph.resource_to_slot[&id].0`）；
   - 若 `kind == External`（含终端输出与外部导入阴影／Bloom Mip），或该瞬态资源 `live_lifetime == None`（其关联节点已全部被剔除），**`physical_slot` 必须为 `None`**，严禁为被剔除分支或外部纹理分配瞬态池槽位。
3. **瞬态物理槽记录 `TransientSlotRecord`（按 `slot_index = 0..physical_slot_count` 升序存储于 `transient_slots`）**：
   - `slot_index: u32`：对应 `TransientTexturePool` 槽位下标。
   - `desc: GraphResourceDescRecord`：该物理槽的精确规格（池内共享同一槽位的所有瞬态资源 `ResourceDesc` 必须 **五元组全等**：`(width, height, format, usage, sample_count)` 逐字段相等）。
   - `occupants: Vec<SlotOccupantSpan>`：按时间先后排列的占用区间列表 `{ resource_id: u32, label: String, first_step: u32, last_step: u32 }`，必须满足**严格非重叠偏序不变式**：
     $$\forall k \in [0,\; \text{occupants.len}() - 2]: \quad \text{occupants}[k].\text{last\_step} < \text{occupants}[k + 1].\text{first\_step}$$
     （注意是严格小于 `<` 而非 `<=`：若同一节点在步 $s$ 同时 `Read(A)` 且 `Write(B)`，则 `A.last_step == s == B.first_step`，绝不允许共享同一物理槽覆盖在读输入！）
   - `reused: bool`：`occupants.len() >= 2`。
   - **池级显存统计汇总**：
     - `unaliased_transient_bytes: u64` = 全部 `live_lifetime.is_some()` 的 `Transient` 资源 `estimated_bytes` 之和；
     - `aliased_pool_bytes: u64` = 全部 `transient_slots` 的 `desc.estimated_bytes` 之和；
     - `saved_transient_bytes: u64` = `unaliased_transient_bytes - aliased_pool_bytes`（恒 $\ge 0$；当且仅当存在至少一个 `slot.reused == true` 且像素字节非零时 `> 0`）。

### 2.3 死节点与闲置资源的确定性原因枚举

对每个未进入 `live_passes` 的声明节点 $p$，按以下**互斥优先级从高到低**唯一裁决 `GraphCullReason`：

| 优先级 | `GraphCullReason` 变体 | 精确判定谓词 | 诊断含义 |
| --- | --- | --- | --- |
| **1** | **`NoDeclaredWrites`** | `passes[p].writes.is_empty()` | 节点未声明任何 `PassAccess::Write` 输出，在纯数据流 DAG 中无副作用出口。 |
| **2** | **`OutputsUnconsumed`** | `!passes[p].writes.is_empty()`，所写资源均非 `mark_output` 终端，且全图没有任何其它节点 `q != p` 读取 `p.writes` 中的任一资源 | 节点写出的中间产物无任何下游消费者（直接死叶节点）。 |
| **3** | **`DownstreamCulled`** | 至少存在一个下游节点 `q != p` 读取 `p.writes` 中的资源，但从 `p` 出发的全部下游有向路径均未能抵达任何写入 `mark_output` 终端资源的存活节点 | 节点自身有下游读取者，但所有下游消费者均已被剔除，触发反向可达性级联剪枝。 |

对每个 `live_lifetime == None` 的声明资源 $R$，按以下互斥规则赋 `unused_reason: Option<UnusedResourceReason>`（存活资源该字段为 `None`）：
1. **`NeverReferenced`**：全图无任何声明节点 `Read(R)` 或 `Write(R)`（且非存活写者写入的终端）；
2. **`UnreadTerminalExternal`**：`R` 被 `mark_output` 标记为终端输出，但全图无任何声明节点 `Write(R)`；
3. **`OnlyCulledNodes`**：存在声明节点访问 `R`，但所有访问 `R` 的节点均处于 `Culled` 状态。

---

## 3. 冻结会话生命周期、实际 Pass／Event 映射与无图状态

### 3.1 `FrameCaptureReport` 增量扩展与无图捕获状态（No-Graph State）

在 `crates/me-render/src/frame_debugger.rs` 的 `FrameCaptureReport` 中保持既有字段（含 `culled_graph_passes`）兼容，新增 `#[serde(default)] pub render_graph: RenderGraphCaptureState`（旧版 `schema_version == 1` 报告缺省反序列化为 `NotCaptured`；新生成报告写 `schema_version = 2`）：

```rust
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub enum RenderGraphCaptureState {
    #[default]
    NotCaptured,
    NotApplicable { reason: NoGraphReason },
    Captured { graphs: Vec<CompiledGraphReport> },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum NoGraphReason {
    /// 纯正交 2D 路径（Orthographic + SolidColor + draws.is_empty()）直接走 me-render-2d-frame，不构建 3D RenderGraph。
    PureOrtho2DBypass,
    /// 仅执行编辑器叠加层等无 RenderGraph 编码路径。
    NoGraphSubmitted,
}
```

- **采集收口规则**：
  - `CaptureRun::Capture` 启动时初始化临时列表 `captured_graphs: Vec<CompiledGraphReport>`；
  - 每次 `SceneRenderer::render_urp_with_debug` 完成 `graph.compile()` 并调用 `capture.begin_submit(ENCODER_LABEL)` 时，将 `graph.inspect(&compiled)` 连同当前 `submit_index` 与 `encoder_label` 压入 `captured_graphs`；
  - 帧编码结束收口时：若 `!captured_graphs.is_empty()`，置 `report.render_graph = RenderGraphCaptureState::Captured { graphs: captured_graphs }`；否则若当前帧满足纯正交 2D 旁路条件（`Orthographic && SolidColor && scene.draws.is_empty()`），置 **`RenderGraphCaptureState::NotApplicable { reason: NoGraphReason::PureOrtho2DBypass }`**（其余无图情形置 `NoGraphSubmitted`）。
- **Editor 面板与 CLI 无图表现**：当 `render_graph` 为 `NotApplicable { reason: PureOrtho2DBypass }` 时，Frame Debugger 的 `RenderGraph` 页签显示非错误状态说明 `"Pure 2D Orthographic frame bypasses 3D RenderGraph (0 graph nodes, 0 transient pool slots)"`，事件树与附件预览照常工作，**严禁报错、崩溃或伪造空 3D 节点**。

### 3.2 编译图节点与实际 `PassGroupRecord` / `FrameDebugEvent` 双向映射

单个 `RenderGraph` 存活节点在运行期 `RenderNode::execute` 中可能开启 **`0` 个、`1` 个或多个（`1 -> M`）** 实际 `wgpu::RenderPass`，且同一帧中还存在不属于任何 `RenderGraph` 的提交（如 `submit_index = 1` 的 `"me-render-2d-frame"` 与 `"editor_overlay"`）：

1. **`PassGroupRecord` 强类型反向外键（消除纯同名字符串歧义）**：
   在 `PassGroupRecord` 保留既有 `graph_node: Option<String>` 的同时，增量追加三个可选强类型索引字段：
   - `#[serde(default, skip_serializing_if = "Option::is_none")] pub graph_submit_index: Option<u32>`
   - `#[serde(default, skip_serializing_if = "Option::is_none")] pub graph_node_id: Option<u32>`
   - `#[serde(default, skip_serializing_if = "Option::is_none")] pub graph_exec_step: Option<u32>`
   当 `DebugPass.graph` 为 `Some(node_info)` 时，三者精确记录所属图提交序号、`node_info.id.0` 与 `node_info.exec_step`；当 `DebugPass.graph` 为 `None`（2D 精灵、像素相机放大、Canvas Overlay、Editor Gizmo Overlay）时，四项 `graph_*` 字段全为 **`None`**。

2. **`GraphNodeRecord` 正向执行聚合字段（在 `end_submit` 与时间戳回读完成后回填）**：
   - `pass_indices: Vec<u32>`：按实际编码顺序列出归属该 `(submit_index, node_id)` 的全部 `PassGroupRecord.pass_index`：
     - `Culled` 节点：恒为 `[]`；
     - **`1 -> 0`（存活但运行期未开 Pass）**：`status == Live { .. }` 且 `pass_indices == []`；
     - **`1 -> 1`（单 Pass 节点）**：如 `forward_pbr`、`ssao_half`、`ssao_blur`、`tonemap_agx`、`resolve_cas_fxaa`，`pass_indices.len() == 1`；
     - **`1 -> M`（多子 Pass 节点）**：如 `shadow_csm`（`pass_indices.len() == 1 + active_local_shadows`）与 `bloom_5mip_kawase`（固定展开为 **`9`** 个连续 `pass_index`：`bloom_prefilter`, `bloom_down1..4`, `bloom_up3..0`）。
   - `event_span: Option<(u32, u32)>`：半开事件区间 `Some((first_pass.event_range.0, last_pass.event_range.1))`（因空 Pass 亦至少记录 1 条 `ClearPass`，凡 `!pass_indices.is_empty()` 必有 `start < end`；`pass_indices.is_empty()` 时为 `None`）。
   - `cpu_encode_us: f64`：`pass_indices` 对应各子 Pass `cpu_encode_us` 之和（无 Pass 时为 `0.0`）。
   - `gpu_time_ms: Option<f64>`：硬件计时有效且非 `Culled` 时为子 Pass `gpu_time_ms` 之和（`1 -> 0` 存活节点记 `Some(0.0)`）；`gpu_timing_mode` 为 `Unsupported` 或节点为 `Culled` 时恒为 **`None`**。
   - **全帧完备划分不变式**：全部 `GraphNodeRecord.pass_indices` 与图外 `unmapped_pass_indices`（`graph_node_id.is_none()` 的 Pass）两两互不相交，且并集精确等于 `0..report.passes.len() as u32`。

### 3.3 截断回放期间的图快照不变性与派生进度态

1. **快照只读不变性铁律**：
   - `FrozenFrameSession.report.render_graph` 在首次进入 `Frozen` 时一次性固化；
   - 用户在 `Frozen` 态切换 `selected_step = K`（`0 <= K < events.len()`）、切换 `Color0 / Depth`、通道掩码或曝光 `EV` 触发 `replay_frame_debug` 时，底层 `CaptureRun::Replay` **绝不修改 `report.render_graph`**（严禁因 `DrawTruncateCursor` 在步 `K` 提前调用 `ctx.stop()` 而将后续未执行的存活节点篡改为 `Culled` 或缩短资源 `live_lifetime`）。
2. **基于选中事件步 `K` 的纯函数进度态 `node.replay_state_at(K) -> GraphNodeReplayState`**（供 UI 高亮节点与槽位当前占用者）：
   - `CulledAtCompile(GraphCullReason)`：`status == Culled`；
   - `LiveZeroPasses`：`status == Live` 且 `event_span == None`（按前后相邻有事件节点的 `exec_step` 定位其在时间轴上的位置）；
   - `PendingAfterStep`：`event_span == Some((start, _))` 且 `K < start`（当前截断步尚未执行到该节点）；
   - `ActiveAtStep`：`event_span == Some((start, end))` 且 `start <= K && K < end`（当前截断步正处于该节点内部；同时可由该节点的 `exec_step` 在 `TransientSlotRecord.occupants` 中唯一反查每个物理槽在步 `K` 的当前驻留资源）；
   - `CompletedBeforeStep`：`event_span == Some((_, end))` 且 `K >= end`（该节点已在步 `K` 之前完整执行完毕）。
3. **会话失效与生命周期清理**：点击 `Disable`、加载／新建场景、`Play <-> Stop` 模式切换或 `SceneRenderer::invalidate_frame_debug_resources` 触发时，同步销毁 `FrozenFrameSession` 及其持有的 `FrameCaptureReport.render_graph`；重新点击 `Capture` 时重新采集全新编译图快照。

---

## 4. 合成 RenderGraph 六组验证套件与可失败硬性断言（`SG-01..SG-06`）

在 `crates/me-gpu/src/graph_inspect.rs` 与 `crates/me-render/src/frame_debugger_tests.rs` 建立零外部资产依赖的 6 组合成图测试，每条断言均针对特定退化实现（如漏判级联剔除、边界步误复用、忽略 `usage` 差异、外部纹理入池）具备直接可失败性：

| 用例编号 | 合成图拓扑构造 | 必须通过的可失败硬性断言（Falsifiable Assertions） |
| --- | --- | --- |
| **`SG-01`**<br/>三类死节点与闲置资源分类 | 声明 5 个节点与 5 个资源：<br/>• `N0("live_gbuf")`: `Write(R0)`<br/>• `N1("live_out")`: `Read(R0), Write(R_out[External, mark_output])`<br/>• `N2("probe_nowrite")`: `Read(R0)`（无写）<br/>• `N3("dead_upstream")`: `Write(R1)`<br/>• `N4("dead_leaf")`: `Read(R1), Write(R2)`<br/>另建未引用瞬态 `R3` | 1. `live_node_count == 2`，`culled_node_count == 3`：`N0 -> Live(0)`，`N1 -> Live(1)`；<br/>2. **精确剔除原因**：`N2 == Culled(NoDeclaredWrites)`，`N4 == Culled(OutputsUnconsumed)`，**`N3 == Culled(DownstreamCulled)`**（若简单把所有非空写死节点标为同一原因则断言失败）；<br/>3. **死分支零显存分配**：`R0.physical_slot == Some(0)`，而 `R1, R2` 的 `unused_reason == Some(OnlyCulledNodes)` 且 **`physical_slot == None`**，`R3.unused_reason == Some(NeverReferenced)`，`physical_slot_count == 1`。 |
| **`SG-02`**<br/>非重叠贪心复用与重叠隔离 | 5 个线性存活节点 `S0..S4`，3 个完全同规格（`512×512 Rgba16Float`，单张 `2,097,152 B`）瞬态资源：<br/>• `R_a`: `S0` 写、`S1` 读 $\implies [0, 1]$<br/>• `R_b`: `S1` 写、`S3` 读 $\implies [1, 3]$<br/>• `R_c`: `S2` 写、`S3` 读 $\implies [2, 3]$<br/>• `S4`: `Read(R_b), Read(R_c), Write(R_out)` | 1. `physical_slot_count == 2`（若未复用得 `3` 或错误全合并得 `1` 均失败）；<br/>2. `slot 0`: `reused == true`，`occupants == [(R_a, 0, 1), (R_c, 2, 3)]`（严格满足 `1 < 2`）；<br/>3. `slot 1`: `reused == false`，`occupants == [(R_b, 1, 3)]`；<br/>4. `unaliased_transient_bytes == 6_291_456`，`aliased_pool_bytes == 4_194_304`，**`saved_transient_bytes == 2_097_152`**。 |
| **`SG-03`**<br/>同节点读写边界严禁同槽自覆写 | 3 个存活节点 `S0 -> S1 -> S2`，同规格瞬态 `R_in` 与 `R_out`：<br/>• `S0`: `Write(R_in)`<br/>• `S1`: **`Read(R_in), Write(R_out)`**<br/>• `S2`: `Read(R_out), Write(Term)` | 1. `R_in.live_lifetime == Some((0, 1))`，`R_out.live_lifetime == Some((1, 2))`；<br/>2. **边界危害断言**：因 `R_in.last_step (1) == R_out.first_step (1)`（不满足 `<`），必须有 **`R_in.physical_slot != R_out.physical_slot`** 且 `physical_slot_count == 2`（若将 `<` 误写为 `<=` 立即失败）。 |
| **`SG-04`**<br/>五元组规格差异阻断与外部资源隔离 | 生命周期完全不重叠的 5 个瞬态资源（分别位于 `[0,0], [1,1], [2,2], [3,3], [4,4]`），依次相对基准改 `width`、`format`、`usage`、`sample_count`，外加 1 个在 `[0, 5]` 读写的 `External` 资源 | 1. 5 个瞬态资源虽时间互不重叠，因 `ResourceDesc` 五元组两两不等，**`physical_slot_count == 5`** 且无一槽位 `reused`；<br/>2. `External` 资源 `live_lifetime == Some((0, 5))`，但 **`physical_slot == None`** 且不计入 `unaliased_transient_bytes`。 |
| **`SG-05`**<br/>多写者 WAW 保序、`1->0` 与 `1->3` 映射及截断不变性 | 含同资源双写者 `W0(Write R_acc)` -> `W1(Write R_acc)`、`N_skip`（存活但 `execute` 内开 `0` 个 Pass）、`N_pyramid`（开 `3` 个子 Pass 共 `3` 条 Draw）及终端 `Resolve` | 1. `edges` 必含 `(W0 -> W1, R_acc, WriteAfterWrite)` 且 `exec_step(W0) < exec_step(W1)`；<br/>2. `N_skip.pass_indices == []` 且 `event_span == None`（`replay_state_at(_)` 为 `LiveZeroPasses`）；`N_pyramid.pass_indices.len() == 3`；<br/>3. 捕获后依次调用 `replay(step = 0)` 与 `replay(step = 2)`：断言 `report.render_graph` 与捕获初态 **`PartialEq` 全等**，且在 `step = 2` 时前序节点为 `CompletedBeforeStep`、`N_pyramid` 为 `ActiveAtStep`、`Resolve` 为 `PendingAfterStep`。 |
| **`SG-06`**<br/>非法图拒绝伪造报告 | 分别构造无 `mark_output` 图、越界 `GraphResourceId(99)` 图及 `A <-> B` 双节点环路图 | 依次精确返回 `Err(GraphError::NoOutput)`、`Err(GraphError::UnknownResource(GraphResourceId(99)))` 与 `Err(GraphError::Cycle(_))`。 |

---

## 5. 实际 PBR 管线候选、混合／纯 2D 对照真值与双端可失败断言

### 5.1 7 节点 PBR URP 候选场景精确编译图真值表（`1280 × 720`）

基于 `crates/me-render/src/pbr_pipeline/urp.rs`、`passes/{geometry,post}.rs` 与 `frame_debugger.rs:298` 实装逻辑，在 `FrozenFrameSession` 捕获 3D PBR 场景（`1280×720`，设激活局部阴影数为 $K \in 0..=8$，半分辨率尺寸 `640×360`，硬件默认半分辨率 SSAO `ssao_full_resolution == false`）时，`submit_index = 0`（编码器 `"me-render-frame-encoder"`）产出的编译图真值如下：

1. **7 个存活节点与实际 `PassGroupRecord` 映射真值（`culled_node_count == 0`）**：

| `node_id` / `exec_step` | `name` | `reads`（标签） | `writes`（标签） | 展开子 Pass 数与精确 `pass_label` 序列 |
| --- | --- | --- | --- | --- |
| `0` / `0` | `"shadow_csm"` | `[]` | `shadow_csm_depth`, `shadow_local_depth[0..K)` | **`1 + K` 个**：`"shadow_csm_pass"` + `"shadow_local_pass[0..K)"` |
| `1` / `1` | `"forward_pbr"` | `shadow_csm_depth`, `shadow_local_depth[0..K)` | `main_depth`, `hdr_color` | **`1` 个**：`"forward_pbr_pass"` |
| `2` / `2` | `"ssao_half"` | `main_depth` | `ssao_raw` | **`1` 个**：`"ssao_half_pass"` |
| `3` / `3` | `"ssao_blur"` | `ssao_raw` | `ssao_blurred` | **`1` 个**：`"ssao_blur_pass"` |
| `4` / `4` | `"bloom_5mip_kawase"` | `hdr_id (hdr_color)` | `bloom_mip0`, `bloom_mip1..4` | **`9` 个**：`"bloom_prefilter"`, `"bloom_down1..4"`, `"bloom_up3..0"` |
| `5` / `5` | `"tonemap_agx"` | `hdr_color`, `bloom_mip0`, `ssao_blurred` | `tonemapped_color` | **`1` 个**：`"tonemap_agx_pass"` |
| `6` / `6` | `"resolve_cas_fxaa"` | `tonemapped_color` | `viewport_color` | **`1` 个**：`"resolve_cas_fxaa_pass"` |

2. **资源生命周期与瞬态物理槽精确复用真值**：
   - **关键外部深度事实（对齐 `frame_debugger.rs:298`）**：`FrozenFrameSession` 为支持叠加层深度测试，向 `FrameTarget.depth` 传入会话持有的 `Depth32Float` 视图，故捕获会话内 `"main_depth"` 为 **`External`**（`live_lifetime = Some((1, 2)), physical_slot = None`）；而在无外部深度直接调用 `render_urp(..., None, ...)` 的单测中，`"main_depth"` 为 **`Transient`**（`live_lifetime = Some((1, 2))`，独立占 1 个 `Depth32Float` 槽位）。
   - **会话捕获下的 6 个瞬态资源与 5 个物理槽（默认半分辨率 SSAO，`saved_transient_bytes == 640 × 360 × 8 == 1,843,200 B`）**：
     - `slot 0`（`S × S Depth32Float`，硬件按管线阴影分辨率如 `2048×2048`、软件适配器 `1024×1024`）：`[(0, "shadow_csm_depth", 0, 1)]`（`reused = false`）；
     - `slot 1`（`1280×720 Rgba16Float`）：`[(2, "hdr_color", 1, 5)]`（`reused = false`）；
     - **`slot 2`（`640×360 Rgba16Float`，真实复用槽！）**：**`[(3, "ssao_raw", 2, 3), (5, "bloom_mip0", 4, 5)]`**（`reused = true`，满足 `3 < 4`）；
     - `slot 3`（`640×360 Rgba16Float`）：`[(4, "ssao_blurred", 3, 5)]`（因步 `3` 与 `ssao_raw` 重叠，禁止与 `slot 2` 合并）；
     - `slot 4`（`1280×720 Rgba16Float`）：`[(6, "tonemapped_color", 5, 6)]`（因步 `5` 与 `hdr_color [1, 5]` 重叠，**严禁复用 `slot 1`**！）。
   - **全分辨率 SSAO 变体（`urp.ssao_full_resolution == true && !gpu.caps.is_software`）**：`"ssao_raw"` 升为 `1280×720 Rgba16Float`（`[2, 3]`），此时 **`slot 2`（`1280×720 Rgba16Float`）由 `"ssao_raw" [2, 3]` 与 `"tonemapped_color" [5, 6]` 共享复用**（`3 < 5`，节省 **`7,372,800 B`**），而 `"bloom_mip0"`（`640×360`）独占 `slot 4`。
   - **外部导入资源（`physical_slot == None`）**：`"main_depth" [1, 2]`、终端输出 `"viewport_color" [6, 6]`、`"shadow_local_depth[0..K)" [0, 1]`，以及 `bloom_pyramid` 导入的 `"bloom_mip1..4"`（均为 `[4, 4]`，`1280×720` 下尺寸依次为 `320×180`、`160×90`、`80×45`、`40×22`）。

### 5.2 3D+2D 混合场景、纯 2D 场景与双端可失败断言清单

在 `me-editor --nographics --verify-frame-debugger` 与 `me-player --frame-debug-capture` 中强制执行以下 7 条可失败断言（任一不满足立即 `panic!` 非零退出）：

1. **PBR 节点与 `1 -> M` 映射断言**：3D PBR 候选场景捕获报告的 `render_graph` 必为 `Captured { graphs }` 且 `graphs.len() == 1`；7 个节点名称与 `exec_step = 0..=6` 精确匹配；`"bloom_5mip_kawase"` 的 `pass_indices.len() == 9` 且子 Pass 标签严格等于 `["bloom_prefilter", "bloom_down1", .., "bloom_up0"]`；`"shadow_csm"` 的 `pass_indices.len() == 1 + K`；`submit_index == 0` 的总 Pass 数精确等于 `15 + K`。
2. **PBR 瞬态槽位复用与防冲突硬断言**：半分辨率 SSAO 下断言 `slot_of("ssao_raw") == slot_of("bloom_mip0")`、`transient_slots.len() == 5`、`saved_transient_bytes == 1_843_200`（`1280×720`）；同时硬性断言 `slot_of("hdr_color") != slot_of("tonemapped_color")` 与 `slot_of("ssao_raw") != slot_of("ssao_blurred")`。全分辨率 SSAO（非软件适配器）切换复验断言 `slot_of("ssao_raw") == slot_of("tonemapped_color")` 且 `saved_transient_bytes == 7_372_800`。
3. **3D + 2D 混合提交边界断言**：当 3D PBR 场景叠加 2D 世界精灵或 `UiCanvas` 时，`submit_index == 0` 的全部 Pass 拥有非空 `(graph_submit_index: Some(0), graph_node_id: Some(0..=6))`，而 `submit_index == 1`（`"me-render-2d-frame"`）与 `EditorOverlay` 的全部 Pass 满足 **`graph_node_id == None && graph_node == None`**，且全帧 `PassGroupRecord` 划分无遗漏、无重入。
4. **纯 2D 正交场景无图状态断言**：捕获纯 2D 候选夹具（如 `assets/canvas-2d-mvp/scenes/Main.mscene.ron`）时，硬性断言 `report.render_graph == RenderGraphCaptureState::NotApplicable { reason: NoGraphReason::PureOrtho2DBypass }`、`report.culled_graph_passes == 0`、全部 `passes` 的 `graph_node_id == None`，且首末步截断预览正常产出非空图像。
5. **逐步截断重放快照不变性断言**：在 PBR 冻结会话上依次重放 `step = 0`（阴影 Pass）、`ssao_half` 步、`bloom_down2` 步与末步 `last_step`，每步比对 `session.report().render_graph` 与初始快照逐字段相等，且 `slot 2` 的像素预览在 `ssao_half` 步与 `bloom_up0` 步互不串扰。
6. **计时模式一致性断言**：传入 `--no-gpu-timestamps` 时，全部 `GraphNodeRecord.gpu_time_ms` 必为 `None`，且 `cpu_encode_us >= 0.0`。
7. **双端 RON 往返与同构断言**：`me-player --frame-debug-capture` 落盘的 `capture.ron` 经 `ron::from_str::<FrameCaptureReport>` 无损回读，其编译图 7 节点拓扑、资源生命周期与物理槽分配在同分辨率下与 `me-editor` `GameView` 捕获结果 `100%` 同构。

### 5.3 双端后台一键复现命令

所有临时诊断产物统一写入 `tmp/docs-artifacts/testing-batches/render-graph-inspection/`（严禁写入 `docs/`）：

```powershell
$ErrorActionPreference = 'Stop'
$proof = 'tmp/docs-artifacts/testing-batches/render-graph-inspection'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
cargo test --locked -p me-gpu -p me-render -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

.\target\release\me-editor.exe --nographics --verify-frame-debugger "$proof/editor-hw" | Tee-Object "$proof/editor-hw.log"
.\target\release\me-editor.exe --nographics --verify-frame-debugger "$proof/editor-notime" --no-gpu-timestamps | Tee-Object "$proof/editor-notime.log"
.\target\release\me-player.exe --width 1280 --height 720 --frames 2 --frame-debug-capture "$proof/player-pbr" | Tee-Object "$proof/player-pbr.log"
.\target\release\me-player.exe --project . --scene assets/canvas-2d-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --frames 1 --frame-debug-capture "$proof/player-2d" | Tee-Object "$proof/player-2d.log"
```
