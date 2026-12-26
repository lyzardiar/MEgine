# Frame Debugger 单帧采集与逐 Draw 回放规格

- **任务编号**：`task_24f72941`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 4A（渲染可观测性与逐 Draw 诊断工具）
- **前置盘点基线**：`task_12b82e42`（引擎 QA 审查员渲染采集入口只读盘点）
- **实现基线**：`rewrite/v2` 提交 `c00eea8`（含 `me-gpu::RenderGraph`、`OrderedQuadRenderer`、7-Pass URP PBR、`EditorCompositor` 与独立 `me-player`）
- **关联规格**：[canvas-2d-mvp.md](canvas-2d-mvp.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [unity-editor-alignment.md](unity-editor-alignment.md) · [testing-batches.md](../testing-batches.md)

---

## 1. 设计原则与模块职责

依据 `task_12b82e42` 对实际渲染提交链路的盘点结论，首版 Frame Debugger 遵循以下四条核心原则：

1. **真实编码点采集**：仅在 `wgpu::RenderPass` 的真实清屏、`draw` 与 `draw_indexed` 调用点记录事件，严禁按场景实体伪造未发生的 GPU Draw，也不因开启调试而改变正常合批规则。
2. **三级层次串联**：以 **目标视口（Target Viewport）** 为捕获边界，以 **`queue.submit` 提交序号（`submit_index`）** 串起多编码器链路，以 **`RenderGraph` 节点及实际 `RenderPass`（`pass_index`）** 组织分组。
3. **重放与计时解耦**：单帧事件采集／截断重放接口与硬件 GPU 时间戳接口完全独立；缺少 `Features::TIMESTAMP_QUERY` 的适配器仍完整支持单帧捕获、逐步骤截断重放与渲染目标检视。
4. **编辑器壳层永不截断**：在 `me-editor` 中仅冻结并截断目标视口（`Game` 或 `Scene`）的离屏渲染，编辑器自身的停靠面板、菜单与工具栏始终保持实时全量绘制。

| Crate | 模块职责与 `scripts/check-arch.py` 合规边界 |
| --- | --- |
| `me-gpu` | 保持物理零 ECS、零 `serde_json`，单文件 `<= 600` 行。公开 `CompiledGraph` 的节点名称、读写依赖与物理槽映射；新增 `GpuDeviceConfig::disable_timestamp_query`；新增 `GpuTimestampCollector`（管理 `QuerySet(Timestamp)` 与双缓冲回读）与 `DrawTruncateCursor`（控制编码器级截断与 WGPU Debug Group 标记）。 |
| `me-render` | 保持零 `serde_json`（报告统一使用 `ron` 序列化）。新增 `frame_debugger.rs` 与 `frame_debug_preview.rs`：定义 `FrameCaptureReport`、`PassGroupRecord`、`FrameDebugEvent`、`FrozenFrameSession`；在 `passes.rs`、`frame_2d.rs`、`pixel_perfect.rs` 与 `overlay.rs` 接入真实事件记录与截断停止；提供将任意格式颜色／HDR／深度附件归一化输出到独立 `FrameDebugPreviewRT` 的预览通道。 |
| `me-editor` | 新增第 12 类可停靠面板 `Frame Debugger`（`Window > Analysis > Frame Debugger`，拆分为 `frame_debugger_panel.rs` 与 `frame_debugger_actions.rs`），管理捕获／步进／附件通道切换／退出恢复状态机，并提供后台验收入口 `--nographics --verify-frame-debugger <输出目录> [--no-gpu-timestamps]`。 |
| `me-player` | 在 `args.rs` 增加可选 `--frame-debug-capture <输出目录> [--replay-step <u32>] [--no-gpu-timestamps]`，与 Editor 复用同一套 `SceneRenderer` 采集与截断重放内核。 |

---

## 2. 目标视口、Pass 分组与实际 Draw 事件顺序

### 2.1 目标视口定义与隔离范围

| 目标枚举 (`FrameDebugTarget`) | 对应视图 ID | 采集包含的编码范围 | 明确排除的编码范围 |
| --- | --- | --- | --- |
| **`GameView`（默认）** | Editor `view_id = 2` / Player 主目标 / Headless 离屏目标 | `SceneRenderer::render_frame`（3D URP `RenderGraph` + 2D 清屏／精灵／像素相机合成／Canvas Overlay）；仅当 `game_show_gizmos == true` 时包含 `view_id = 2` 的 `EditorOverlayRenderer`。 | Editor 主界面 `me-editor-ui-composite`、Scene 视口（`view_id = 0`）、材质球预览（`view_id = 1`）、Sprite／Atlas 检视器预览视口。 |
| **`SceneView`（Editor 可选）** | Editor `view_id = 0` | `SceneRenderer::render_frame`（编辑器相机视角）+ `EditorOverlayRenderer`（地面／2D 网格、选中包围盒、灯光相机线框与变换 Gizmo）。 | Editor 主界面壳层、`Game` 视口及资产预览视口。 |

- 若请求捕获时所选目标视口未打开、最小化或宽高任一为 `0`，不分配零尺寸纹理，状态机进入可恢复提示态 `TargetViewportUnavailable`（后台命令直接返回明确错误码）。

### 2.2 提交序号、Pass 分组与真实 Draw 顺序矩阵

单帧内按 GPU 实际提交顺序依次分配 `submit_index`（每调用一次 `gpu.queue.submit` 加 `1`）、`pass_index`（每开启一个 `wgpu::RenderPass` 加 `1`）与全局连续的 `event_id`（`0..N`）：

1. **路径 A —— 纯正交 2D 路径（`CameraProjection::Orthographic && ClearFlags::SolidColor && scene.draws.is_empty()`）**：
   - **`submit_index = 0`（编码器 `"me-render-2d-frame"`）**：
     1) **清屏 Pass**（无像素相机时为 `"clear_2d_target"`，启用像素相机时为 `"clear_pixel_perfect_ref"`）：无几何绘制，记录 **1 条 `ClearPass` 事件**（`event_id = 0`），使第 `0` 步可精确检视纯清屏背景。
     2) **世界精灵 Pass（`"world_sprites_2d"`，`OrderedQuadSpace::World`）**：在 `OrderedQuadRenderer::render` 的内层循环 `pass.draw(0..4, start..end)` 处逐次记录 `Draw` 事件。
        - *合批真实性约定*：精灵输入已按 `(SortingLayer, order_in_layer, quantized_world_z, hierarchy_order)` 升序排列。当适配器支持无绑定纹理数组（`bindless_slots_per_page > 1`）且纹理同页时，GPU 实际执行 **1 次**实例化 `draw(0..4, 0..K)`；当适配器退化为单槽分页（`bindless_slots_per_page == 1`）时，按连续同纹理段拆分为多次 `draw(0..4, start..end)`。两种硬件下均如实记录实际发生的 `pass.draw` 调用，禁止篡改合批逻辑。
     3) **像素相机整数放大 Pass（`"pixel_perfect_upscale"`，仅启用 `PixelPerfectCamera2D` 时存在）**：记录 `PixelPerfectRenderer::composite` 的实际 `draw` 事件。
     4) **屏幕画布合成 Pass（`"canvas_overlay_2d"`，`OrderedQuadSpace::Screen`）**：在 `OrderedQuadRenderer::render` 处按纹理页分段如实记录 `pass.draw(0..4, start..end)` 事件（内部按画布排序与节点先序包含圆角纯色、UI 精灵与文本字形）。

2. **路径 B —— 3D URP 及 3D+2D 混合路径（`!pure_ortho`）**：
   - **`submit_index = 0`（编码器 `"me-render-frame-encoder"`，由 `RenderGraph::compile` 拓扑序驱动）**：
     1) 节点 `"shadow_csm"` 包含主光 `"shadow_csm_pass"` 和各局部阴影槽的 `"shadow_local_pass[slot]"`。点光的六面共用该槽的一层深度附件和一个 Pass。每次实际的 `draw_indexed` 提交各记录一条 `DrawIndexed`，同一投影网格可在多个面各提交一次。没有网格提交的清深度 Pass 记录一条 `ClearPass`。
     2) 节点 `"forward_pbr"`（Pass `"forward_pbr_pass"`）：若场景无可见网格则记 1 条 `ClearPass`；否则严格按代码执行顺序依次记录：① 全部**不透明／Alpha Cutout 网格**的 `DrawIndexed`（`stage_tag = "pbr_opaque"`）→ ② 全部**半透明网格**的 `DrawIndexed`（`stage_tag = "pbr_transparent"`）→ ③ 调试线框模式下的线框 `DrawIndexed`（`stage_tag = "wireframe"`）。
     3) 节点 `"ssao_half"`（Pass `"ssao_half_pass"`）：记录 1 条全屏三角形 `Draw(0..3, 0..1)`。
     4) 节点 `"ssao_blur"`（Pass `"ssao_blur_pass"`）：记录 1 条全屏三角形 `Draw(0..3, 0..1)`。
     5) 节点 `"bloom_5mip_kawase"`：按实际开启的 **9 个子 `RenderPass`**（`bloom_prefilter` → `bloom_down1..4` → `bloom_up3..0`）依次记录 9 个分组与各自的 `Draw(0..3, 0..1)`。
     6) 节点 `"tonemap_agx"`（Pass `"tonemap_agx_pass"`）：记录 1 条全屏三角形 `Draw(0..3, 0..1)`（合成天空盒、SSAO、Bloom 并执行 AgX 色调映射）。
     7) 节点 `"resolve_cas_fxaa"`（Pass `"resolve_cas_fxaa_pass"`）：记录 1 条全屏三角形 `Draw(0..3, 0..1)` 输出至视口目标纹理。
   - **`submit_index = 1`（仅当存在 2D 世界精灵或 Canvas 图元时开启 `"me-render-2d-frame"`）**：按路径 A 的 2)–4) 追加 `world_sprites_2d` 与 `canvas_overlay_2d` 事件。
   - **附加 Overlay 提交（仅 `SceneView` 或开启 `game_show_gizmos` 时）**：追加 `"editor_overlay"` Pass 内的网格与 Gizmo `draw` 事件。

---

## 3. 事件字段与捕获报告结构

所有结构置于 `me-render::frame_debugger` 并派生 `Serialize`、`Deserialize`（RON 输出，零 `serde_json`）：

| 结构与字段 | 类型 | 含义与约束 |
| --- | --- | --- |
| `FrameCaptureReport.schema_version` | `u32` | 固定为 `1`。 |
| `FrameCaptureReport.target_viewport` / `target_size` / `target_format` | `FrameDebugTarget` / `[u32; 2]` / `String` | 捕获视口标识、物理像素尺寸与 WGPU 纹理格式名。 |
| `FrameCaptureReport.adapter_name` / `backend` / `bindless_slots_per_page` | `String` / `String` / `u32` | GPU 适配器名称、后端（`Vulkan / Dx12 / Metal` 等）及每页纹理绑定上限（用于区分无绑定单次合批与单槽分页拆批）。 |
| `FrameCaptureReport.gpu_timing_mode` | `GpuTimingMode` | `Hardware { timestamp_period_ns: f32 }` \| `Unsupported { reason: AdapterFeatureMissing \| DisabledByFlag }`。 |
| `FrameCaptureReport.total_gpu_time_ms` / `total_cpu_encode_us` | `Option<f64>` / `f64` | 硬件模式下为各实测 Pass GPU 耗时之和，不支持硬件计时时**必须为 `None`**；CPU 编码耗时始终有实测微秒值。 |
| `FrameCaptureReport.culled_graph_passes` | `usize` | 3D `RenderGraph` 编译期剔除的死节点数（纯 2D 路径为 `0`）。 |
| `PassGroupRecord` | 结构体 | 含 `pass_index: u32`、`submit_index: u32`、`graph_node: Option<String>`、`pass_label: String`、`color_target: Option<AttachmentMeta>`、`depth_target: Option<AttachmentMeta>`、`event_range: (u32, u32)`、`gpu_time_ms: Option<f64>`、`cpu_encode_us: f64`。 |
| `FrameDebugEvent.event_id` / `pass_index` / `submit_index` | `u32` / `u32` / `u32` | 全局单调步骤号（`0..events.len()`）及所属 Pass 与提交批次。 |
| `FrameDebugEvent.kind` | `FrameEventKind` | `ClearPass` \| `Draw { vertices: (u32, u32), instances: (u32, u32) }` \| `DrawIndexed { indices: (u32, u32), base_vertex: i32, instances: (u32, u32) }`。 |
| `FrameDebugEvent.pipeline_label` / `stage_tag` | `String` / `String` | 绑定管线标签与阶段分类码（`"clear" / "shadow_caster" / "pbr_opaque" / "pbr_transparent" / "wireframe" / "post_fullscreen" / "world_sprite_batch" / "pixel_perfect_blit" / "canvas_quad_batch" / "editor_overlay"`）。 |
| `FrameDebugEvent.source` | `EventSourceSummary` | `MeshDraw { obj_idx, mesh_id, vertex_count, triangle_count, double_sided, transparent }` \| `QuadBatch { space, texture_page, instance_count, solid_quads, sprite_quads, glyph_quads, missing_quads }` \| `FullscreenOrClear { label }`。 |
| `FrameDebugEvent.state` | `PipelineStateSummary` | 记录 `blend_mode`、`depth_compare`、`depth_write`、`cull_mode`、`target_size` 及已绑定资源摘要。 |
| `FrameDebugEvent.inspectable_attachments` | `Vec<InspectAttachmentKind>` | 当前步骤完成后可检视的输出附件列表（`Color0`、`Depth`；如阴影 Pass 仅含 `[Depth]`，`forward_pbr` 含 `[Color0, Depth]`）。 |

---

## 4. 帧冻结、截断回放、预览生命周期与计时语义

### 4.1 捕获与回放状态机

```mermaid
stateDiagram-v2
    [*] --> Disabled : 默认实时渲染 (零额外分配)
    Disabled --> ArmedCapture : 点击 Enable / Capture (若处于 Play 态则记录 pre_debug_paused 并自动暂停仿真)
    ArmedCapture --> Frozen : 目标视口完成 1 次冻结快照采集 + 默认重放末步 (event_id = N - 1)
    ArmedCapture --> Unavailable : 目标视口未打开或零尺寸
    Unavailable --> ArmedCapture : 恢复打开目标视口后重试
    Frozen --> Frozen : 切换 event_id (0..N-1) / 切换 Color0|Depth / 通道 R|G|B|A / 曝光 EV -> 按需触发 1 次截断重放更新 PreviewRT
    Frozen --> ArmedCapture : 点击 Capture Current Scene 重新抓帧
    Frozen --> Disabled : 点击 Disable / 切换加载新场景 / Play↔Stop 切换 / 网格贴图槽重导入失效 -> 释放调试资源并恢复实时视口
    Unavailable --> Disabled : 点击 Disable
```

### 4.2 截断回放与跨格式渲染目标预览规则

1. **输入冻结快照（`FrozenFrameSession`）**：
   - 进入 `ArmedCapture` 时深拷贝目标视口当帧的 `ExtractedScene`、`OrderedQuad` 切片及叠加层描述；若存在文本字形，将当前 `GlyphAtlas` 纹理拷贝至调试会话私有的只读快照纹理（防止用户在调试期间操作编辑器 UI 触发字形图集扩页或覆写，导致冻结画布文字花屏）。
2. **精确截断执行（Truncate at `K`）**：
   - 给定选中步骤 `K`（`0 <= K < events.len()`）：
     - 所有包含事件号 `<= K` 的前置 Pass 照常执行；
     - 在包含事件 `K` 的目标 `RenderPass` 内，依次编码至第 `K` 条事件后**立即终止该循环并结束当前 `RenderPass`**，本 Pass 内 `> K` 的剩余绘制一律不编码；
     - 所有排在该 Pass 之后的后续 `RenderGraph` 节点及后续 `submit_index` 编码器**全部跳过不执行**。
   - *瞬态纹理池兼容保证*：由于 `TransientTexturePool` 仅在非重叠生命周期 `[first_step, last_step]` 之间复用物理槽，在步骤 `K` 处截断停止后，后续原本会复用同一物理槽的晚辈 Pass 根本不会运行，因此事件 `K` 刚刚写入的颜色或深度附件在当前编码器末尾 100% 保持完好。
3. **预览归一化通道（`FrameDebugPreviewBlit` → `FrameDebugPreviewRT`）**：
   - 为支持采样任意中间结果，确保所有离屏目标（含 `OffscreenCaptureTarget`、`bloom_mip_views` 的单 Mip 视图及 `local_shadow_layer_views` 的单层 `D2` 视图）均具备 `RENDER_ATTACHMENT | TEXTURE_BINDING` 标志。
   - 截断 Pass 结束后，在同一提交末尾运行一次 `FrameDebugPreviewBlit` 将事件 `K` 的选中附件绘制到会话持有的 `FrameDebugPreviewRT`（`Rgba8UnormSrgb` / 宿主 sRGB 格式）：
     - **标准 8-bit `Color0`**：按 `RGBA / RGB / R / G / B / A` 通道掩码与 $2^{\text{ev}}$ 曝光缩放输出；
     - **线性浮点 `Rgba16Float`（如 `forward_pbr` 未色调映射 HDR、`ssao`、`bloom` 各级 Mip）**：乘 $2^{\text{ev}}$ 后做线性→sRGB 转换显示（低分辨率 Mip 使用 `Nearest` 放大以便观察像素块，不叠加后续未执行的 AgX 或 Bloom）；
     - **深度附件 `Depth32Float`（当事件仅含深度附件如 `shadow_csm`，或用户手动切到 `Depth` 页签时）**：将硬件深度值映射为可视化单通道灰度输出（支持 `[near_plane, far_plane]` 线性化或 `[min_range, max_range]` 对比度拉伸）。
   - 在用户未改变选中 `event_id` 或预览参数期间，后续编辑器 UI 帧直接复用已生成的 `FrameDebugPreviewRT` 贴入目标视口槽位，**不每帧重复跑截断回放**。

### 4.3 资源生命周期与退出恢复规则

- **零常驻泄漏**：`FrameDebugPreviewRT`、冻结字形纹理副本、时间戳回读缓冲均归属 `Option<FrozenFrameSession>`；退出调试态（置为 `None`）时立即释放全部调试专用 GPU 资源。
- **失效自动退出保护**：当发生**场景切换／重载**、**Play↔Stop 状态转换**或 **`MegaBuffer`／纹理表槽位重建**时，旧 `DrawPacket` 中的缓冲偏移已失效，编辑器必须自动清理 `FrozenFrameSession` 退回 `Disabled` 实时渲染并记录一条 `INFO` 提示，严禁拿旧偏移读取新缓冲。
- **实时渲染无缝恢复**：退出 `Disabled` 后，`EditorCompositor` 立即恢复将实时 `ViewportRenderTarget` 输出至视口；若捕获前 Play 正在运行且捕获期间用户未手动点击主工具栏暂停，退出调试后恢复实时仿真步进（若用户在调试期间主动切换了暂停，则尊重用户暂停状态）。

### 4.4 支持与缺少 `TimestampQuery` 时的计时语义

1. **硬件支持且未禁用时（`gpu.caps.supports_timestamp_query && !config.disable_timestamp_query`）**：
   - 按 `RenderPass` 粒度采集硬件时间戳：在每个实际开启的 `wgpu::RenderPassDescriptor` 填入 `RenderPassTimestampWrites`（起止各占 1 个查询槽，单帧上限 `128` 个 Pass = `256` 个查询槽，超出上限的尾部 Pass 记 `gpu_time_ms = None` 并告警，绝不越界崩溃）。
   - 在提交前调用 `encoder.resolve_query_set` 并拷贝至 `MAP_READ` 暂存缓冲；等待捕获帧队列完成后读取 `u64` tick 差值，按 `delta_ticks.wrapping_sub(...) * queue.get_timestamp_period() / 1_000_000.0` 计算每个 Pass 的真实硬件耗时 `gpu_time_ms: Some(ms)`。
   - **严禁伪造单条 Draw GPU 耗时**：因标准 WGPU `TIMESTAMP_QUERY` 作用在 `RenderPass` 起止边界（不含非可移植的 Pass 内部逐指令查询），单条 `FrameDebugEvent` 仅展示所属 Pass 的硬件 `Pass GPU ms` 与该事件自身的 `CPU Encode µs`，绝不按三角形数或经验系数均摊伪造单 Draw GPU 毫秒数。
2. **适配器不支持或显式禁用时（`!gpu.caps.supports_timestamp_query || config.disable_timestamp_query`）**：
   - 严禁创建 `QueryType::Timestamp` 的 `QuerySet`，所有 `RenderPassDescriptor.timestamp_writes` 保持 `None`（确保零 WGPU 校验错误）。
   - `FrameCaptureReport.gpu_timing_mode` 设为 `Unsupported { reason: AdapterFeatureMissing }`（或命令行传入 `--no-gpu-timestamps` 时的 `DisabledByFlag`），`total_gpu_time_ms` 与全部 `PassGroupRecord.gpu_time_ms` 一律为 **`None`**。
   - 编辑器面板顶栏显示明确状态徽标 `"GPU Timing: N/A (TimestampQuery unsupported)"`，耗时列显示 `"N/A"`，同时保留实测 `CPU Encode µs`、完整 Pass／Draw 顺序树与全部步骤截断回放预览。

---

## 5. 异常边界行为汇总

| 异常或边界场景 | 规定行为 |
| --- | --- |
| 空场景或全部物体被视锥／失活剔除 | 捕获正常完成：至少包含清屏 `ClearPass` 事件（`events.len() >= 1`），预览显示清屏色，不报空数组越界。 |
| 请求的 `--replay-step K` 超出 `events.len() - 1` | CLI 参数校验报错退出非零并打印有效范围 `0..=last`；编辑器 UI 在树刷新时自动钳制至 `events.len() - 1`。 |
| 单帧 `RenderPass` 数量超过时间戳槽上限（`128`） | 前 `128` 个 Pass 正常输出硬件 `gpu_time_ms`，超出部分 `gpu_time_ms = None` 并输出一次 `TimestampPoolExhausted` 提示，截断回放不受影响。 |
| 捕获冻结期间调整编辑器窗口大小 | `FrameDebugPreviewRT` 保持捕获瞬间的原始 `frozen_target_size` 不重跑仿真，仅由 `ViewportBlitRenderer` 自适应缩放到新面板槽位；点击 `Recapture` 时按新尺寸重新采集。 |

---

## 6. 两组后台夹具可复现验收（Canvas／Sprite 与旧 3D）

所有验证报告（`.ron`）、步骤重放截图（`.png`）与日志统一写入 `tmp/docs-artifacts/testing-batches/frame-debugger/`，禁止写入 `docs/`。

### 6.1 夹具一：Canvas／Sprite 2D 链路（复用 `assets/canvas-2d-mvp/scenes/Main.mscene.ron`）

1. **预期 Pass 分组与实际 Draw 顺序**：
   - `submit_index == 0`，`culled_graph_passes == 0`（纯正交 2D 路径不构建 3D URP Graph）。
   - Pass 顺序固定为 **`["clear_2d_target", "world_sprites_2d", "canvas_overlay_2d"]`**：
     - **Step `0`**：`ClearPass`（`stage_tag == "clear"`）。重放图像全屏均为清屏深蓝 `[0.08, 0.10, 0.15]`。
     - **`world_sprites_2d` 末步 `K_world`**（Bindless 适配器下 `K_world = 1`，单槽分页下 `K_world = 4`；Pass 内累计 `sprite_quads == 4`）：重放图像在世界中心 `(640, 360)` 已渲染出青蓝色 `Sprite_Hero`、右下 `(679, 407)` 已渲染出金色 `Sprite_FgBadge`，但**底部按钮位 `(640, 666)` 与左上信息卡 `(120, 60)` 仍为清屏背景色**（证明 `canvas_overlay_2d` 被精确截断未执行）。
     - **`canvas_overlay_2d` 末步 `K_last`**：重放图像底部 `(640, 666)` 出现蓝色按钮、左上出现信息卡与文字，且与常规非调试 `--headless-capture` 输出图像逐像素完全相等（最大通道差 `0`）。

### 6.2 夹具二：旧 3D URP 链路（Editor `assets/pbr-showcase/scenes/Main.mscene` + Player 内置 3D 场景）

1. **预期 Pass 分组与实际 Draw 顺序**：
   - `RenderGraph` 编译节点顺序严格为 **`["shadow_csm", "forward_pbr", "ssao_half", "ssao_blur", "bloom_5mip_kawase", "tonemap_agx", "resolve_cas_fxaa"]`**（其中 `bloom_5mip_kawase` 展开 `bloom_prefilter`、`bloom_down1..4`、`bloom_up3..0` 共 `9` 个子 Pass）。
   - 在 `assets/pbr-showcase/scenes/Main.mscene` 的 `"forward_pbr_pass"` 内，全部 `stage_tag == "pbr_opaque"` 的 `DrawIndexed` 事件序号严格小于全部 `stage_tag == "pbr_transparent"`（飞行头盔透明镜片）的事件序号。
   - **指定步骤截断渲染结果核对（以 3 网格 3D 场景 `Ground -> Sphere -> Cube` 及 `pbr-showcase` 核验）**：
     - 截断在 `"shadow_csm_pass"` 末步：自动预览 `Depth` 附件，图像为非全白（存在 `< 1.0` 的投影轮廓像素）的灰度深度图；
     - 截断在 `"forward_pbr_pass"` 第 `1` 个网格 `DrawIndexed`（仅地面绘制完成）：`Color0` 预览中地面区域非黑，而球体 `(-1.0, 0.6, 0.0)` 与方块 `(1.2, 0.55, 0.2)` 对应屏幕采样点尚未出现这两个物体的着色，且天空背景尚未叠加 HDRI 天空盒；
     - 截断在 `"forward_pbr_pass"` 最后一个网格 `DrawIndexed`：三个网格全部出现在预览图中；
     - 重放至最后一步 `"resolve_cas_fxaa_pass"`：预览图与正常实时渲染 3D 画面逐像素一致。
   - **退出恢复实时渲染核验**：Editor 验证器执行 `Disable` 退出调试态后将相机平移或修改物体颜色再抓一帧，断言视口画面立即反映新机位／新颜色，不再停留在旧冻结帧。

### 6.3 后台无窗口复现命令（含无硬件计时反馈验证）

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/frame-debugger'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

cargo test --locked -p me-gpu -p me-render -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

# 1) Editor 自动化验收：覆盖 Canvas 2D MVP、旧 3D JSON (pbr-showcase) 捕获、逐步骤截断重放与退出恢复实时渲染（默认开启硬件计时探测）
& $editor --nographics --verify-frame-debugger "$proof/editor-hw" | Tee-Object -FilePath "$proof/editor-hw.log"
if ($LASTEXITCODE -ne 0) { throw "editor frame-debugger hw verify failed ($LASTEXITCODE)" }

# 2) Editor 无硬件计时路径验收：显式关闭设备 TIMESTAMP_QUERY 特性，核对 Unsupported 反馈、零校验报错及完全一致的 Draw 序列
& $editor --nographics --verify-frame-debugger "$proof/editor-no-ts" --no-gpu-timestamps | Tee-Object -FilePath "$proof/editor-no-ts.log"
if ($LASTEXITCODE -ne 0) { throw "editor frame-debugger no-ts verify failed ($LASTEXITCODE)" }

# 3) Player 夹具一（Canvas / Sprite 2D）：导出完整帧报告并分别重放 Step 0 (仅清屏)、世界精灵末步与最终步
$canvasScene = 'assets/canvas-2d-mvp/scenes/Main.mscene.ron'
& $player --project . --scene $canvasScene --width 1280 --height 720 --frame-debug-capture "$proof/player-2d-step0" --replay-step 0 |
    Tee-Object -FilePath "$proof/player-2d-step0.log"
if ($LASTEXITCODE -ne 0) { throw "player 2d step0 failed" }

& $player --project . --scene $canvasScene --width 1280 --height 720 --frame-debug-capture "$proof/player-2d-sprites" --replay-step 1 |
    Tee-Object -FilePath "$proof/player-2d-sprites.log"
if ($LASTEXITCODE -ne 0) { throw "player 2d sprites step failed" }

# 4) Player 内置 3D URP 夹具。先捕获完整帧，再重放 Forward Pass 的首个网格事件。
& $player --width 1280 --height 720 --frame-debug-capture "$proof/player-3d-no-ts-full" --no-gpu-timestamps
if ($LASTEXITCODE -ne 0) { throw "player 3d no-ts capture failed" }
$report = Get-Content -LiteralPath "$proof/player-3d-no-ts-full/report.ron" -Encoding UTF8 -Raw
if ($report -notmatch '(?s)pass_label:\s*"forward_pbr_pass",(?:(?!pass_label:).)*?event_range:\s*\(\s*(\d+)\s*,') {
    throw "forward_pbr_pass event range missing"
}
$forwardStep = [uint32]$Matches[1]
& $player --width 1280 --height 720 --frame-debug-capture "$proof/player-3d-no-ts" --replay-step $forwardStep --no-gpu-timestamps |
    Tee-Object -FilePath "$proof/player-3d-no-ts.log"
if ($LASTEXITCODE -ne 0) { throw "player 3d no-ts failed" }
```

- **定量通过判据**：
  1. `editor-hw/canvas_report.ron` 与 `editor-no-ts/canvas_report.ron` 的 `passes` 名称序列及 `events` 的 `(event_id, kind, stage_tag)` 列表 **100% 相等**。
  2. 在支持 `TIMESTAMP_QUERY` 的硬件（如 RX 6800 XT）上，`editor-hw` 报告 `gpu_timing_mode == Hardware(..)` 且 `total_gpu_time_ms` 为有限非负实数；在 `--no-gpu-timestamps`（或无硬件计时的软件适配器）下，`editor-no-ts` 与 `player-3d-no-ts/report.ron` 严格满足 `gpu_timing_mode == Unsupported(..)`、`total_gpu_time_ms == None`、所有 `PassGroupRecord.gpu_time_ms == None` 且 `total_cpu_encode_us > 0.0`。
  3. `player-2d-step0/preview.png` 全图等于清屏色；`player-2d-sprites/preview.png` 含世界精灵像素且不含底部 `(640, 666)` 蓝色按钮；末步重放与实时抓图逐像素一致；退出调试后实时视口正常刷新。
