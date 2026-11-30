# RenderGraph 节点、依赖与资源生命周期检视界面 UE 规格

- **关联任务**：`task_b246ebcf`（设计 RenderGraph 节点与资源检视交互）
- **上游技术规格**：[render-graph-inspection.md](render-graph-inspection.md)（`task_9ea64bd6`，基线提交 `a9714f1`）
- **前置宿主面板基线**：[frame-debugger-ue.md](frame-debugger-ue.md) · [frame-debugger.md](frame-debugger.md) · [unity-editor-alignment.md](unity-editor-alignment.md)
- **对齐源码基线**：`crates/me-editor/src/{frame_debugger_panel.rs, frame_debugger_tree.rs, frame_debugger_actions.rs, frame_debugger_input.rs, frame_debugger_view.rs, headless_frame_debugger.rs}` · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 宿主面板集成、模块拆分与自绘 UI 铁律

### 1.1 沿用 `Frame Debugger` 面板的接入原则

本设计完全承载于既有第 12 类 Dock 分析面板 **`Frame Debugger`**（`tab.id = "frame_debugger"`，菜单 `Window > Analysis > Frame Debugger`，全局热键 `Ctrl + 8`）内部，不新增独立顶层浮动窗或菜单项：

1. **共享单次冻结会话**：直接读取 `FrozenFrameSession` 固化的 `FrameCaptureReport.render_graph`（`RenderGraphCaptureState`），与左栏 `Submit -> Pass -> Event` 树、内嵌附件预览槽（`PREVIEW_VIEW_ID = 6`）及右栏管线状态卡共享同一 `selected_step = K` 截断游标；非捕获帧 `0` 额外分配、对 `RenderGraph::compile` 拓扑与物理槽贪心分配 `0` 行为干扰。
2. **三栏与双栏统一视图切换**：
   - **宽栏态（`panel_w >= 860 px`）**：左栏保持 `FdTreePane`、右栏保持 `FdStatePane`；中栏顶部新增 `26 px` 视图切换条 `FdCenterModeBar`，提供 **`[Attachment Preview]`（`Tab_FdViewPreview`，默认）**、**`[RenderGraph]`（`Tab_FdViewGraph`，热键 `G`）** 与 **`[Split View]`（`Tab_FdViewSplit`，`panel_w >= 960 px` 时启用，上预览下渲染图同屏联动）**。
   - **中栏与窄栏态（`panel_w < 860 px`）**：原二级页签条 `FdTabs` 扩展为三页签：**`[Attachment Preview]`（`Tab_FdPreview`） | `[RenderGraph]`（`Tab_FdGraph`） | `[State & Details (#K)]`（`Tab_FdState`）**（窄栏 `< 560 px` 缩写为 `Preview | Graph | State (#K)`）。
3. **截断回放快照只读不变性**：切换 `selected_step = K`、通道或曝光触发 `replay_frame_debug` 时，UI 仅重算纯派生进度 `node.replay_state_at(K)` 与物理槽当步驻留高亮，底层 `report.render_graph` 保持 `100%` 只读不变。

### 1.2 单文件 `<= 600` 行架构拆分方案（`scripts/check-arch.py`）

当前 `frame_debugger_panel.rs` 为 `420` 行、`frame_debugger_actions.rs` 为 `355` 行、`controls.rs` 为 `974` 行。新增渲染图检视交互拆入以下专用子模块，保证 `controls.rs` 净增 `0` 行（命中与滚轮继续由 `frame_debugger_input.rs` 在 `"FrameDebuggerBody"` 域内统一收口）：

| 模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/frame_debugger_graph_panel.rs` | `<= 420` 行 | 构建 `FdGraphPane`：池显存节省摘要条、快筛与列宽缩放栏、编译节点与 `RAW/WAW` 依赖列表、资源生命周期闭区间泳道与 `TransientTexturePool` 槽位复用甘特图、选中项详情抽屉及三类无图状态卡。 |
| `crates/me-editor/src/frame_debugger_graph_actions.rs` | `<= 280` 行 | 维护 `FrameDebuggerGraphUiState`（子视图、筛选器、搜索草稿、缩放档位、`RgSelection`、`follow_step`），处理图节点 ↔ `Pass / Event` 双向跳转与 `FdGraphPane` 键盘导航。 |
| `crates/me-editor/src/frame_debugger_panel.rs` & `frame_debugger_tree.rs` | `<= 480` / `<= 210` 行 | 接入 `Tab_FdViewGraph / Tab_FdGraph` 页签、左树 Pass 行 `[G#{exec_step}]` 微章、树底槽位节省摘要及右栏 `Card_FdGraphBindings` 的 `[Inspect in RenderGraph]` 入口。 |
| `crates/me-editor/src/headless_frame_debugger_graph.rs` | `<= 380` 行 | 扩展 `--nographics --verify-frame-debugger`，执行 `RGI-01 ~ RGI-08` 筛选、选中、双向定位、键盘、窄窗、无图与失效恢复自动化校验。 |

### 1.3 自绘 UI 渲染铁律与语义色板

1. **装饰子节点 `"::"` 命中冒泡**：所有节点行（`FdRgNodeRow_*`）、子 Pass 胶囊（`FdRgSubPass_*`）、物理槽行（`FdRgSlotRow_*`）、占用区间块（`FdRgOcc_*`）、快筛胶囊与无图引导按钮内的文本、图标与进度条节点，命名必须带 `"::"`（如 `FdRgNodeRow_4::Name`、`FdRgOcc_3::SpanLabel`），杜绝点击死区。
2. **细几何显式 `corner_radius: 0.0`**：时间轴网格竖线（`1 px`）、当前步游标线（`2 px`）、槽位复用间隔分界刻度（`1 px`）、节点 GPU 耗时比例条（`6 px` 高）及紧凑模式下的生命周期细条（`<= 4 px`）必须显式设置 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 丢弃片元。
3. **语义色板令牌**：

| 视觉元素 | 色板令牌／常量 | 用途说明 |
| --- | --- | --- |
| 当前截断步命中节点／驻留资源 | `pk::SEL` 底 + `pk::PINK` `2 px` 边框 | `ActiveAtStep`（`start <= K < end`）节点行、步游标列及该步在物理槽内的当前驻留资源块 |
| 已完成节点／物理槽复用徽章 | `GREEN`（`0x173326`）底 + `pk::OK` 字 | `CompletedBeforeStep`（`K >= end`）勾选标、`reused == true` 的 `[REUSED ×N]` 与 `Saved MiB` 胶囊 |
| 截断后待执行节点 | `pk::EDITOR` 底 + `pk::DIM` 字 | `PendingAfterStep`（`K < start`）节点与尚未进入首次写入步的生命周期块（对齐左树 `> K` 降权） |
| 存活零 Pass（`1 -> 0`）／外部资源／无图说明 | `BLUE`（`0x1C314A`）底 + `pk::INFO` 字 | `LiveZeroPasses` 节点、`GraphResourceKind::External` 标签、`PureOrtho2DBypass` 非错误状态卡 |
| 编译剔除节点／闲置资源／`WAW` 边 | `AMBER`（`0x332718`）底 + `pk::WARN` 字 | `Culled` 三类原因胶囊、`UnusedResourceReason` 标签、`WriteAfterWrite` 保序边与无硬件计时 `N/A` |
| `RAW` 数据流边与瞬态槽位块 | `pk::IC_CANVAS`（亮青） | `ReadAfterWrite` 读写依赖高亮、常规存活 `Transient` 生命周期条 |

---

## 2. 节点列表、依赖边、资源生命周期与物理槽复用视图

### 2.1 `FdGraphPane` 整体分区与信息层级

```text
┌ FdCenterModeBar: [Attachment Preview] [● RenderGraph (7 Live · 5 Slots)] [Split]        Key: G ┐
├ FdRgSummaryBar ────────────────────────────────────────────────────────────────────────────────┤
│ [Submit #0 · me-render-frame-encoder]  Nodes: 7 Live · 0 Culled   Pool: 5 Slots · Saved 1.76M │
├ FdRgFilterBar ─────────────────────────────────────────────────────────────────────────────────┤
│ [🔍 Filter node / resource / format... ] [All][Live][Culled 0][Aliased 1][Ext 6]  Zoom:[-][Std][+]│
├ FdRgNodeSection (编译节点与实际 Pass 映射列表) ─────────────────────────────── [Follow #K: On] ┤
│ ● [S4 · N4] bloom_5mip_kawase    R:1 W:5  [RAW←S1] [RAW→S5]   [▼ 9 Passes #4..#12]   0.42 ms   │
│     ├─ Pass #4 bloom_prefilter (#18)   ├─ Pass #5 bloom_down1 (#19)  ...  └─ Pass #12 bloom_up0 │
│ ○ [S5 · N5] tonemap_agx          R:3 W:1  [RAW←S1,S3,S4]      [1 Pass #13 (#27)]     0.15 ms   │
│ ○ [S6 · N6] resolve_cas_fxaa     R:1 W:1  [RAW←S5] [Output]   [1 Pass #14 (#28)]     0.11 ms   │
├ FdRgLifetimeSection (资源生命周期闭区间 [first..last] 与物理槽复用泳道 · 列 S0..S6) ───────────┤
│ Slot / Resource                  Spec                       │ S0 │ S1 │ S2 │ S3 │▌S4▐│ S5 │ S6 │
│ Slot #1 [1×]                     1280×720 Rgba16F (7.03M)   │    │[═══ hdr_color (1..5) ══]│    │
│ Slot #2 [REUSED ×2 · -1.76 MiB]  640×360 Rgba16F (1.76M)    │    │    │[ssao_raw]│ │[bloom_mip0]│
│ Slot #3 [1×]                     640×360 Rgba16F (1.76M)    │    │    │    │[═ ssao_blur ═]│    │
│ Slot #4 [1×]                     1280×720 Rgba16F (7.03M)   │    │    │    │    │    │[tonemap]│
│ [Ext] main_depth                 1280×720 Depth32F (NoSlot) │    │[═ 1..2 ═]│    │    │    │    │
│ [Ext·Out] viewport_color         1280×720 Bgra8Srgb(NoSlot) │    │    │    │    │    │    │[6] │
├ FdRgDetailCard (当前选中节点 / 资源 / 物理槽检视抽屉) ─────────────────────────────────────────┤
│ Node N4 "bloom_5mip_kawase" · Live(exec_step = 4) · ActiveAtStep (#20 in event_span 18..27)    │
│ Reads: R2 hdr_color (Slot #1) · Writes: R5 bloom_mip0 (Slot #2), R7..R10 bloom_mip1..4 (Ext)   │
│ [|◄ First Event #18]  [🎯 Output Event #26]                        CPU: 38.4 µs · GPU: 0.42 ms │
└────────────────────────────────────────────────────────────────────────────────────────────────┘
```

### 2.2 顶栏摘要、搜索筛选与分组控件契约

| 区域 | 固定 Widget ID | 控件行为与确定性筛选规则 |
| --- | --- | --- |
| 多图提交选择器 | `Drop_FdRgSubmit` | 当帧内 `graphs.len() == 1` 时渲染只读标签 `Submit #{submit_index} · {encoder_label}`；当 `graphs.len() > 1`（多 3D 相机／反射探针）时开放下拉切换目标 `CompiledGraphReport`。 |
| 池显存统计徽章 | `Badge_FdRgPoolSaved` | 展示 `{slot_count} Slots · {aliased_pool_bytes} ({saved_transient_bytes} saved)`。当 `saved_transient_bytes > 0` 时采用翠绿 `GREEN` 高亮（如 `1280×720` 半分 SSAO 显示 `Saved 1.76 MiB`，全分 SSAO 显示 `Saved 7.03 MiB`）。 |
| 图内搜索框 | `Input_FdRgSearch` | 聚焦置 `FocusedInput::FrameDebugGraphSearch`；大小写不敏感匹配 `node.name`、`node_id`、`resource.label`、`desc.format`、子 `pass_label`、剔除原因名或 `slot #{k}`。非空搜索自动展开命中的 `1 -> M` 子 Pass 与 `Culled / Unused` 折叠组。 |
| 五态快筛胶囊 | `Chip_FdRgAll`<br/>`Chip_FdRgLive`<br/>`Chip_FdRgCulled`<br/>`Chip_FdRgAliased`<br/>`Chip_FdRgExternal` | • `All`：展示全部存活节点、物理槽、外部资源，并在底部保留可折叠的 `Culled ({n})` 与 `Unused ({m})` 分组；<br/>• `Live`：仅显示存活节点与 `live_lifetime.is_some()` 的资源；<br/>• `Culled`：聚焦展示 `GraphNodeStatus::Culled` 节点（标明 `NoDeclaredWrites / OutputsUnconsumed / DownstreamCulled`）与 `unused_reason.is_some()` 资源（标明 `NeverReferenced / UnreadTerminalExternal / OnlyCulledNodes`）；<br/>• `Aliased`：仅过滤 `slot.reused == true` 的复用物理槽及其关联读写节点；<br/>• `External`：仅过滤 `GraphResourceKind::External` 及 `is_terminal_output == true` 资源与关联节点。 |
| 泳道视角切换 | `Btn_FdRgGroupSlots`<br/>`Btn_FdRgGroupResources` | • **`By Pool Slot`（默认）**：按 `slot_index = 0..P` 排列瞬态复用泳道，下接 `External` 与 `Unused` 行，直观审计 `occupants[k].last_step < occupants[k+1].first_step` 非重叠复用；<br/>• **`By Resource ID`**：按声明 `resource_id = 0..R` 升序逐行展示单资源 `[first_step, last_step]` 区间与每步 `R / W / R+W` 单元格标记（直观审计如 `SG-03` 同步读写禁止同槽覆盖）。 |
| 时间轴缩放档位 | `Btn_FdRgZoomCompact`<br/>`Btn_FdRgZoomStd`<br/>`Btn_FdRgZoomWide` | 三档步列宽：`Compact`（`28 px/步`）、`Std`（`56 px/步`，默认）、`Wide`（`92 px/步`，完整显示每格资源名与 `R/W` 角标）；在 `FdRgLifetimeScroll` 上按 `Ctrl + 滚轮` 可顺滑切换三档。 |
| 自动跟随步开关 | `Btn_FdRgFollowStep` | 默认 `On`：当用户在左树或顶栏单步改变 `selected_step = K` 时，自动滚动节点与泳道视口以保持 `ActiveAtStep` 节点及当前步列居中可见。 |

### 2.3 节点、依赖边、剔除原因与资源槽位视觉编码

1. **节点身份与同距无歧义展示**：每行固定前缀 `[S{exec_step} · N{node_id}]`（剔除节点显示 `[CULLED · N{node_id}]`），即使两节点 `name` 相同亦可通过 `N{node_id}` 唯一识别。
2. **`RAW` 与 `WAW` 显式依赖边联动高亮**：
   - 选中任一存活节点 `N` 时，遍历 `report.edges`：凡 `edge.to_node == N` 的上游生产者行亮起左向青色徽章 `[RAW → R{id}]`（若为 `GraphEdgeKind::WriteAfterWrite` 则亮起琥珀虚线框徽章 `[WAW → R{id}]`），凡 `edge.from_node == N` 的下游消费者行亮起 `[← RAW R{id}]`／`[← WAW R{id}]`，并在详情抽屉完整列出有向依赖链。
3. **三类死节点与三类闲置资源精确标签**：
   - `Culled` 节点绝不笼统显示 `"Culled"`，固定渲染对应枚举徽章与悬浮诊断说明：
     - `[Culled: NoDeclaredWrites]` —— `"Node declared 0 PassAccess::Write outputs"`;
     - `[Culled: OutputsUnconsumed]` —— `"Written transient outputs have 0 readers and are not marked terminal"`;
     - `[Culled: DownstreamCulled]` —— `"All downstream consumer nodes were pruned before reaching any terminal output"`.
   - `live_lifetime == None` 的闲置资源固定渲染 `[Unused: NeverReferenced]`、`[Unused: UnreadTerminalExternal]` 或 `[Unused: OnlyCulledNodes]`，且物理槽列固定显示 `Slot: None (0 B allocated)`。
4. **物理槽复用安全边界与未命名资源提示**：
   - 在 `By Pool Slot` 泳道中，同一 `TransientSlotRecord` 内相邻两段占用 `occupants[k]` 与 `occupants[k + 1]` 之间绘制 `1 px` 翠绿安全分隔刻度（悬停提示 `"Safe alias handoff: last_step {a} < first_step {b} · Identical 5-tuple ResourceDesc"`）；
   - 当 `resource.has_explicit_label == false` 时，回退标签 `"unnamed_resource_{id}"` 以斜体次级色渲染并附 `[Unnamed]` 微标。

---

## 3. 编译图与冻结帧实际 `Pass / Event` 双向定位交互

```mermaid
flowchart LR
    subgraph Tree["左栏 FdTreePane · 顶栏 Step 滑轨"]
        E["选中事件 selected_step = K · FdEventRow_K 或 FdPassRow_P"]
    end
    subgraph Graph["中栏 FdGraphPane · RenderGraph 检视图"]
        N1["1 -> 1 或 1 -> M 存活节点 · event_span = start..end"]
        N0["1 -> 0 存活无 Pass 节点 · LiveZeroPasses"]
        NC["编译剔除节点 · CulledAtCompile"]
        R["资源或物理槽占用块 · SlotOccupantSpan"]
    end

    E -- "pass.graph_node_id == Some(nid)" --> N1
    E -- "pass.graph_node_id == None (2D 或 Overlay)" --> OUT["显示 Badge_FdRgOutsideGraph · 保持 3D 图快照只读不变"]
    N1 -- "双击行或点 Output Event" --> E1["定位至末事件 K = end - 1 · 刷新预览 RT"]
    N1 -- "点 First Event 或子 Pass 胶囊" --> E2["定位至首事件 start 或子 Pass 末事件"]
    N0 -- "点击检视" --> KEEP1["仅切换 RgSelection · 保持 K 与预览画面不变"]
    NC -- "点击检视" --> KEEP2["仅展开剔除原因链 · 保持 K 与预览画面不变"]
    R -- "点击 Jump Producer / Reader" --> N1
```

### 3.1 从 `RenderGraph` 定位至冻结帧事件（Graph → Event）

| 用户在 `FdGraphPane` 的操作 | 节点／资源类别 | 确定性定位与预览响应规则 |
| --- | --- | --- |
| **单击**存活节点行 `FdRgNodeRow_{nid}` | 任意节点 | 将详情抽屉切换为 `RgSelection::Node(nid)`，高亮关联 `RAW / WAW` 依赖边与读写资源泳道，**单击本身不强制跳步**（允许在不打断当前画面对比的前提下先查阅任意节点规格）。 |
| **双击**存活节点行，或点击抽屉 **`[🎯 Output Event #{end-1}]`（`Btn_FdRgJumpEnd`）** | `1 -> 1` 或 `1 -> M`（`event_span == Some((start, end))`） | 调用 `fd.set_step(end - 1)`：定位至该图节点最后一个子 Pass 的末尾事件，自动展开左树对应 `Submit` 与 `Pass` 并滚入可视区，触发截断重放展示该节点执行完毕后的附件画面（若在窄栏单页签模式，顶栏同步提示跳至 `Event #{end-1}`）。 |
| 点击抽屉 **`[|◄ First Event #{start}]`（`Btn_FdRgJumpStart`）** | `1 -> 1` 或 `1 -> M` | 调用 `fd.set_step(start)`，定位至该节点首个子 Pass 的首条事件（通常为 `ClearPass` 或首条 `Draw`）。 |
| 展开 `1 -> M` 节点（如 `bloom_5mip_kawase` 9 子 Pass 或 `shadow_csm` `1+K` 子 Pass）并点击子胶囊 `FdRgSubPass_{pass_index}` | `1 -> M` 多子 Pass 节点 | 直接调用 `fd.set_step(passes[pass_index].event_range.1 - 1)`，精准检视任意单级 Mip（如 `bloom_down2`）或指定局部阴影贴图（自动按规则切换 `Depth` 预览）。 |
| 单击或双击 `1 -> 0` 节点（`LiveZeroPasses`）或 `Culled` 节点 | `event_span == None` | 仅更新 `RgSelection::Node(nid)` 展示“运行期未开启 GPU RenderPass”或具体剔除原因，跳转按钮置灰，**保持当前 `selected_step = K` 与附件预览画面不变**。 |
| 单击物理槽占用块 `FdRgOcc_{res_id}` 后点击 **`[Producer S{w}]`** / **`[Last Reader S{r}]`** | 存活资源（`Transient` / `External`） | 选中对应写者／最后读者节点并跳至其输出事件步，一键核验物理槽复用前后两阶段（如 `Slot #2` 在 `S2 ssao_raw` 与 `S4 bloom_mip0`）各自写入的真实纹理画面。 |

### 3.2 从冻结帧事件／左树反向同步至 `RenderGraph`（Event → Graph）

1. **左树与右栏快捷入口**：
   - 左树 `FdPassRow_{pass_index}`：当 `pass.graph_node_id == Some(nid)` 时，在 Pass 标题旁显示紧凑微章 `[S{exec_step}]`；当 `pass.graph_node_id == None`（2D 精灵、Canvas Overlay、Editor Gizmo）时显示 `[Direct]`。
   - 右栏 `Card_FdGraphBindings`：对图内 Pass 展示 `Graph Node: [S{exec_step} · N{nid}] {name} ({sub_idx}/{total_sub} passes)` 及每个读写资源所属 `[Slot #{s}]`／`[External]`，并提供 **`[◈ Inspect in RenderGraph]`（`Btn_FdOpenInGraph`）** 按钮，点击立即切至 `RenderGraph` 视图并选中 `N{nid}`。
2. **跨步实时进度映射**：
   - 当 `selected_step = K` 落在图内 Pass（`graph_node_id == Some(nid)`）时：对应节点标为 `ActiveAtStep`（品红高亮），拓扑序在其前的节点标 `CompletedBeforeStep`（`✓`），在其后的节点标 `PendingAfterStep`（暗灰降权）；同时在 `By Pool Slot` 泳道中，凡满足 `first_step <= exec_step(nid) <= last_step` 的占用块亮起高对比边框 `Resident @ Step #K`。
   - **3D + 2D 混合场景图外步处理**：当 `selected_step = K` 推进至 `submit_index = 1`（`"me-render-2d-frame"` 或 `"editor_overlay"`，`graph_node_id == None`）时，`Submit #0` 的 7 个 3D 节点全部呈现 `CompletedBeforeStep`（`✓`），`FdGraphPane` 顶部浮现非错误蓝底说明条 `Badge_FdRgOutsideGraph`：`"Step #K ({pass_label}, Submit #{submit}) runs outside 3D RenderGraph — showing completed Submit #0 graph"`，绝不清空或篡改已采集的 3D 图报告。

---

## 4. 键盘导航、三档窄窗紧凑布局与无图／失效状态

### 4.1 键盘快捷键与跨区域焦点隔离规则

在完整保留 [frame-debugger-ue.md §4](frame-debugger-ue.md) 全部既有热键的前提下，于 `FocusPanel::FrameDebugger` 内扩充渲染图键盘流转：

| 按键 | 激活条件 | 行为约定 |
| --- | --- | --- |
| **`G`** | `FocusedInput::None` 且无修饰键 | 在 `Attachment Preview` 与 `RenderGraph` 视图间一键往返切换（宽栏切中栏视图，中／窄栏切 `FdTabs`）。 |
| **`[` / `]`**、`PageUp / PageDown`、`Home / End` | `FocusedInput::None`（含 `FdGraphPane` 获焦时） | 始终驱动冻结帧 `selected_step = K` 单步、跨 Pass 末步与首末步跳转；研发人员可在打开 `RenderGraph` 时长按 `]` 实时观察品红步游标与槽位驻留资源沿 `S0..S6` 推进。 |
| **`Tab` / `Shift + Tab`** | `FocusedInput::None` | 在 `FdTreePane`（左树）→ `FdGraphPane`（图节点与泳道列表）→ `FdStatePane`（右栏详情）之间循环切换子焦点域（当前激活子域标题栏绘制 `1 px` `pk::PINK` 焦点指示线）。 |
| **`▲` / `▼`** | 子焦点位于 `FdGraphPane` 且 `FocusedInput::None` | 在当前筛选后的可见节点行／物理槽行间上下移动 `RgSelection` 并自动滚入可视区（当子焦点位于 `FdTreePane` 时仍保持单步切换 `selected_step`）。 |
| **`Enter`** | 子焦点位于 `FdGraphPane` 且选中 `1->1`／`1->M` 节点 | 将 `selected_step` 定位至选中节点的末尾输出事件 `event_span.end - 1`（同双击节点行）。 |
| **`Space`** | 子焦点位于 `FdGraphPane` | 展开／折叠选中 `1 -> M` 节点的子 Pass 列表（如 9 个 Bloom 子 Pass），或展开／折叠 `Culled / Unused` 分组。 |
| **`Ctrl + F`** 或 **`/`** | `FocusedInput::None` | 当前展示 `RenderGraph` 时聚焦 `Input_FdRgSearch`；否则聚焦左树 `Input_FdSearch`。 |
| **`Esc` 安全铁律** | `FocusPanel::FrameDebugger` 任意子态 | 优先级：① 若 `Input_FdRgSearch` 或 `Input_FdSearch` 聚焦，清空搜索词并释放文本焦点；② 若下拉菜单打开，关闭菜单；③ 其余情况**静默无操作，严禁按 `Esc` 销毁 `FrozenFrameSession` 丢失捕获现场**。 |
| **`Delete` 防误删铁律** | `FocusPanel::FrameDebugger` 任意子态 | 拦截并吞没 `Delete` 键，严禁在检视节点或资源时误删场景选中实体或工程资产。 |

### 4.2 三档宽度与 `880×640` 窄窗紧凑布局断点

| 面板可用宽度 `panel_w` | 整体栏位与页签排布 | `FdGraphPane` 内部紧凑自适应规则（面板级横向溢出恒为 `0 px`） |
| --- | --- | --- |
| **`panel_w >= 860 px`**<br/>（`1600×900` 通栏／`Shift+Space` 最大化） | 左树（`260..380 px`）+ 中栏 `[Preview \| RenderGraph \| Split]` + 右状态栏（`280..400 px`）；`>= 960 px` 可开 `Split` 上下同屏。 | 搜索框 + 五枚快筛胶囊 + 缩放钮单行展开；节点行同排展示 `[S·N]`、名称、`R/W`、`RAW/WAW` 徽章、Pass 范围与 GPU 耗时条；泳道默认 `Std (56 px/步)`。 |
| **`560 px <= panel_w < 860 px`**<br/>（`1024×720` 默认停靠／双开分栏） | 左树（`220 px`）+ 右侧 `FdTabbed` 三页签 `[Attachment Preview] \| [RenderGraph] \| [State & Details (#K)]`。 | 池摘要条简写为 `7N · 5 Slots (-1.76M)`；五枚快筛胶囊保留短标 `All / Live / Cull / Alias / Ext`；泳道时间轴区在 `FdRgLifetimeScroll` 内启用独立水平滚动（左侧资源名列 `156 px` 冻结固定）。 |
| **`panel_w < 560 px`（低至 `300 px`）**<br/>（`880×640` 最小窗口／侧边窄栏停靠） | 顶栏切双行（`52 px`），主体上下堆叠：上半 `FdTreePane`（`42%` 高），下半 `FdTabbed` 紧凑三页签 **`[Preview] \| [Graph] \| [State (#K)]`**。 | ① 五枚快筛胶囊自动折叠为单一下拉钮 `Drop_FdRgFilter`（`Filter: All ▾`）；<br/>② `Nodes` 与 `Lifetimes` 由上下并排改为子切换钮 `[Nodes] \| [Slots]` 独占可视高度；<br/>③ 泳道自动切入 `Compact (28 px/步)`，左侧冻结列收窄至 `112 px`（完整规格通过 `FdTooltip` 悬停／聚焦查看）；<br/>④ 详情抽屉按钮自动换行为两排，零文字重叠裁切。 |

### 4.3 无图捕获、无硬件计时与会话失效恢复矩阵

| 状态／异常场景 | 数据契约判定条件 | 界面呈现与一键可恢复动作（严禁报错弹窗或伪造空节点） |
| --- | --- | --- |
| **1. 纯正交 2D 旁路无图态** | `RenderGraphCaptureState::NotApplicable { reason: PureOrtho2DBypass }` | 页签标为 `RenderGraph (2D Bypass)`；点击进入后居中渲染蓝底说明卡 `Card_FdRgNotApplicable`：<br/>• 标题：`Pure 2D Orthographic Frame — 3D RenderGraph Bypassed`<br/>• 正文：`Pure 2D Orthographic frame bypasses 3D RenderGraph (0 graph nodes, 0 transient pool slots).`<br/>• 动作：提供 **`[◄ Focus 2D Pass Tree]`（`Btn_FdRgFocusTree`）** 与 **`[🖼 View Attachment Preview]`（`Btn_FdRgBackToPreview`）**。 |
| **2. 无图提交态（纯清屏／纯叠加）** | `NotApplicable { reason: NoGraphSubmitted }` | 同类非错误蓝底卡：`No 3D RenderGraph was submitted in this captured frame (0 graph nodes, 0 transient pool slots).` |
| **3. 历史 `v1` 报告未含图信息** | `RenderGraphCaptureState::NotCaptured`（`schema_version == 1`） | 提示卡：`RenderGraph inspection data was not recorded in this v1 capture.` + 一键按钮 **`[↻ Recapture Frame]`（`Btn_FdRgRecaptureV2`）**。 |
| **4. GPU 硬件计时不可用／禁用** | `Timing::Unsupported` 或 `--no-gpu-timestamps` | 所有 `GraphNodeRecord` 右侧耗时列固定显示 **`N/A`** 并隐藏比例条（`Culled` 节点显示 `—`），同时 `cpu_encode_us`、依赖边、生命周期区间与槽位复用节省字节 `100%` 照常展示。 |
| **5. 冻结期间窗口尺寸变化** | `live_size != report.target_size` | `FdRgSummaryBar` 右侧同步展示提示胶囊 `Frozen {fw}×{fh}` + **`[↻ Recapture {lw}×{lh}]`（`Btn_FdResizeCapture`）**，重捕后按最新分辨率刷新瞬态槽规格与节省字节（如半分辨率 `w/2 × h/2`）。 |
| **6. 捕获资源失效自动退出恢复** | 点击 `Disable`／`[Resume Live]`、加载或新建场景、`Play ↔ Stop` 切换、或 `invalidate_frame_debug_resources` 触发 | 立即释放 `FrozenFrameSession` 与 `CompiledGraphReport`，清空 `RgSelection` 与滚轮偏移，目标视口同帧恢复实时渲染；面板顶部保留 `Banner_FdInvalidated`（`ℹ Capture closed (<reason>) — live viewport restored.`），点击 **`[Capture Again]`（`Btn_FdCaptureAgain`）** 或按 **`F5`** 即刻重新抓帧并恢复检视。 |

---

## 5. 可复现走查步骤与实现后验收清单（`RGI-01 ~ RGI-08`）

### 5.1 后台无窗口端到端复现命令

> [!IMPORTANT]
> 所有验证日志、导出的 `capture.ron` 与多尺寸 UI 快照统一写入 `tmp/docs-artifacts/testing-batches/render-graph-inspection/`，严禁写入 `docs/`；批次验收结束后及时清理临时目录，测试台账 [testing-batches.md](../testing-batches.md) 仅记录结论、关键指标与复现命令。

```powershell
$ErrorActionPreference = 'Stop'
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/render-graph-inspection' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
npm run check:asset-meta
cargo test --locked -p me-gpu -p me-render -p me-editor -p me-player

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

# 1. Editor 全链路验证（硬件计时探测开启：覆盖 RGI-01 ~ RGI-08 筛选、选中、双向定位、键盘、1600x900/1024x720/880x640 窄窗、2D 无图与失效恢复）
& $editor --nographics --verify-frame-debugger "$proof/editor-hw" 2>&1 |
    Tee-Object -FilePath "$proof/editor-hw.log"
if ($LASTEXITCODE -ne 0) { throw "editor-hw verify failed ($LASTEXITCODE)" }

# 2. Editor 无硬件计时降级验证（--no-gpu-timestamps：核验图节点 GPU 列显示 N/A 且零 WGPU 校验错误）
& $editor --nographics --verify-frame-debugger "$proof/editor-notime" --no-gpu-timestamps 2>&1 |
    Tee-Object -FilePath "$proof/editor-notime.log"
if ($LASTEXITCODE -ne 0) { throw "editor-notime verify failed ($LASTEXITCODE)" }

# 3. Player 1280x720 3D PBR 与纯 2D 正交场景 capture.ron 导出同构核验
& $player --width 1280 --height 720 --frames 2 --frame-debug-capture "$proof/player-pbr" 2>&1 |
    Tee-Object -FilePath "$proof/player-pbr.log"
if ($LASTEXITCODE -ne 0) { throw "player-pbr capture failed ($LASTEXITCODE)" }

& $player --project . --scene 'assets/canvas-2d-mvp/scenes/Main.mscene.ron' --width 1280 --height 720 --frames 1 `
    --frame-debug-capture "$proof/player-2d" 2>&1 |
    Tee-Object -FilePath "$proof/player-2d.log"
if ($LASTEXITCODE -ne 0) { throw "player-2d capture failed ($LASTEXITCODE)" }
```

### 5.2 逐项走查与可失败验收检查表（`RGI-01 ~ RGI-08`）

| 编号 | 走查维度 | 可复现操作步骤 | 验收通过判据 |
| :---: | --- | --- | --- |
| **`RGI-01`** | 架构门禁与自绘三铁律 | 运行 `python scripts/check-arch.py`；在 `--verify-frame-debugger` 中遍历 `FdGraphPane` 全部交互控件与细几何节点。 | 全仓单文件行数与依赖门禁 `0` 错误（`controls.rs` 净增 `0` 行）；所有交互行／胶囊子节点带 `"::"` 中心与边缘点击零死区；所有 `<= 4 px` 网格线、游标线、比例条显式 `corner_radius: 0.0`；非捕获常规帧 `0` 次 `graph.inspect` 调用。 |
| **`RGI-02`** | **筛选与搜索**（覆盖死节点与闲置资源） | 1. 注入合成图 `SG-01` 快照并在 3D PBR 冻结帧打开 `RenderGraph`；<br/>2. 依次点击 `Chip_FdRgLive`、`Chip_FdRgCulled`、`Chip_FdRgAliased`、`Chip_FdRgExternal`；<br/>3. 在 `Input_FdRgSearch` 输入 `"bloom"`、`"Rgba16Float"` 与 `"DownstreamCulled"`，测试匹配与清空。 | `SG-01` 在 `Culled` 筛选下精确呈现 `N2 [NoDeclaredWrites]`、`N4 [OutputsUnconsumed]`、`N3 [DownstreamCulled]` 及 `R1/R2 [OnlyCulledNodes]`、`R3 [NeverReferenced]`（死分支资源 `physical_slot == None`）；搜索 `"bloom"` 自动展开 `N4` 及其 `9` 个子 Pass；清空搜索立即还原完整列表。 |
| **`RGI-03`** | **选中与槽位复用审计**（PBR & `SG-02..04`） | 1. 在 `1280×720` 3D PBR（默认半分 SSAO 与全分 SSAO 变体）捕获帧切至 `RenderGraph`；<br/>2. 依次点击 `N4 ("bloom_5mip_kawase")`、`Slot #2`、`main_depth` 与 `viewport_color`，并切换 `By Pool Slot / By Resource ID`。 | 半分 SSAO 下 `Badge_FdRgPoolSaved` 显示 `5 Slots · Saved 1.76 MiB`（`1,843,200 B`），`Slot #2` 准确展示 `[ssao_raw: S2..S3]` 与 `[bloom_mip0: S4..S5]` 两段非重叠复用（`hdr_color` 与 `tonemapped_color` 严禁同槽）；全分 SSAO 下 `Slot #2` 由 `ssao_raw` 与 `tonemapped_color` 复用省 `7,372,800 B`；`main_depth` 标为 `[External · No Pool Slot]`；详情卡读写与 `RAW/WAW` 边完整准确。 |
| **`RGI-04`** | **双向定位与截断不变性** | 1. 在 PBR 冻结帧双击 `N0 ("shadow_csm")`、展开 `N4` 点击子胶囊 `"bloom_down2"`、双击 `N6 ("resolve_cas_fxaa")`；<br/>2. 在 `SG-05` 点击 `1 -> 0` 节点 `N_skip` 与 `SG-01` `Culled` 节点；<br/>3. 在 3D+2D 混合场景从左树依次点击 `Pass #1 (forward_pbr)` 与 `Submit #1 (me-render-2d-frame)` 事件。 | 双击 `N0` 跳至阴影末事件并自动切 `Depth` 预览，点 `"bloom_down2"` 精确跳至对应子 Pass 末事件；点击 `1 -> 0` 或 `Culled` 节点仅刷新详情抽屉，**`selected_step` 与预览纹理保持不变**；左树步进期间 `report.render_graph` 与捕获初态 `PartialEq` 全等，五种 `GraphNodeReplayState` 与 `Slot #2` 当步驻留高亮准确切换；进入 `Submit #1` 2D 事件时显示 `Badge_FdRgOutsideGraph` 且不丢失 3D 图。 |
| **`RGI-05`** | **键盘交互与防误操作保护** | 聚焦 `Frame Debugger`（`Ctrl+8`）：按 `G` 切入 `RenderGraph`；按 `[` / `]` / `PageUp` / `PageDown` / `Home` / `End` 跨步；按 `Tab` 聚焦 `FdGraphPane`，用 `▲ / ▼` 选至 `N4`，按 `Space` 展开子 Pass，按 `Enter` 定位输出步；按 `/` 输入过滤词后连按两次 `Esc`，再按 `Delete`。 | `G` 顺畅切换视图；`[`/`]` 在图视图下实时驱动步游标推进；`▲/▼` + `Space` + `Enter` 完成纯键盘选行、展开与跳步；第 1 次 `Esc` 清空并退出 `Input_FdRgSearch`，**第 2 次 `Esc` 绝不关闭 `FrozenFrameSession`**；`Delete` 被安全吞没，场景选中实体完好无损。 |
| **`RGI-06`** | **时间轴缩放与 `880×640` 窄窗布局** | 切换 `Compact / Std / Wide` 三档列宽；依次在 `1600×900`（含 `Split View`）、`1024×720`（双栏三页签）与 `880×640` 窗口（及 `300 px` 宽窄栏停靠）渲染并校验控件包围盒。 | 三档缩放列宽准确无抖动；`< 860 px` 呈现三页签，`< 560 px` 自动切双行工具栏 + `[Filter: All ▾]` 收纳 + `[Nodes \| Slots]` 子切换 + `Compact` 泳道局部横滚，面板级横向溢出 `overflow_x == 0 px`，全部控件无重叠、无文字裁切死区。 |
| **`RGI-07`** | **无图状态与无硬件计时降级** | 1. 打开纯 2D 场景 `assets/canvas-2d-mvp/scenes/Main.mscene.ron` 捕获并切至 `RenderGraph` 页签，点击 `[◄ Focus 2D Pass Tree]`；<br/>2. 反序列化 `v1` 旧报告核对 `NotCaptured` 卡片；<br/>3. 以 `--no-gpu-timestamps` 运行 3D PBR 核对节点耗时列。 | 纯 2D 场景 `report.render_graph == NotApplicable { PureOrtho2DBypass }`，展示蓝底非错误引导卡（`0` 节点、`0` 物理槽、`0` 报错），点击引导钮正常聚焦左树 2D Pass；`v1` 报告提供一键重捕；`--no-gpu-timestamps` 下节点 GPU 列诚实显示 `N/A` 且隐藏比例条。 |
| **`RGI-08`** | **捕获失效与实时恢复** | 在 3D PBR 冻结态切至 `RenderGraph` 展开 `N4` 并选中 `Slot #2`，依次执行：① 点击 `[Resume Live]`；② 重新捕获后加载另一场景；③ 重新捕获后执行 `Play -> Stop`；④ 触发 `clear_custom_assets` 资源失效，再点击 `Banner_FdInvalidated` 上的 `[Capture Again]`（及 `F5`）。 | 四类退出／失效路径均同帧销毁 `FrozenFrameSession` 与旧图快照、重置 `RgSelection`、立即恢复目标视口实时画面；被动失效时准确展示 `Banner_FdInvalidated` 原因说明，点击 `[Capture Again]` 或按 `F5` 无缝采集新帧并重建最新 `RenderGraph` 视图。 |
