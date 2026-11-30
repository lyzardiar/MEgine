# 实时 GPU Profiler 连续帧与 Pass 采样规格

- **文档路径**：`docs/designs/gpu-profiler-live.md`
- **关联任务**：`task_2678d8d0`
- **状态**：Approved Specification（供程序实现、界面走查与批次验收执行）
- **上游对齐基线**：`scripts/check-arch.py` · `crates/me-gpu/src/{device.rs, timestamp.rs, graph.rs}` · `crates/me-render/src/{frame_debugger/timing.rs, frame_2d.rs, pbr_pipeline/urp.rs, pbr_pipeline/frame_debug_3d.rs}` · `crates/me-editor/src/{profiler_panel.rs, tool_state.rs, compositor.rs}` · `docs/designs/{frame-debugger.md, render-graph-inspection.md, particles-2d-gpu.md}`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨模块统一契约

现有 [timestamp.rs](file:///G:/work/github/MEgine/crates/me-gpu/src/timestamp.rs)（`GpuTimestampCollector`）与 [timing.rs](file:///G:/work/github/MEgine/crates/me-render/src/frame_debugger/timing.rs)（`PassTiming::finish`）面向 Frame Debugger 单帧冻结捕获设计，在帧尾调用 `GpuTimestampReadback::wait`（`PollType::wait_indefinitely()`）同步阻塞 CPU，无法用于 `60/120 FPS` 实时连续采样；同时现有 [profiler_panel.rs](file:///G:/work/github/MEgine/crates/me-editor/src/profiler_panel.rs) 仅统计 CPU 阶段耗时。

本规格定义双端（`me-editor` 与 `me-player`）共享的**实时非阻塞 GPU Profiler 帧与 Pass 采样体系**，强制锁定以下六项核心契约：
1. **CPU 与 GPU 双独立时钟域**：CPU 单调时钟（`me_base::time::Instant`）与 GPU 硬件命令队列计数器（`u64` tick × `timestamp_period_ns`）完全解耦，严禁跨时钟域相减或混加。
2. **4 槽环形非阻塞回读与严格 `frame_no` 归属**：全程禁止调用阻塞等待；每帧仅执行 1 次 `PollType::Poll`，将延迟 $1..3$ 帧返回的 GPU 结果按 `(session_epoch, frame_no)` 精确回填至 `300` 帧历史缓冲的对应槽位，杜绝跨帧错贴。
3. **显式迟到淘汰与四类样本丢失记账**：超世代或滑出 `300` 帧窗口的迟到回读立即 `unmap` 丢弃；槽位耗尽、超 `128` Pass 池截断、映射中止与硬件计数器异常各自独立计数，且严禁当作 `0.0 ms` 混入均值与分位数。
4. **轻量钩子零逐 Draw 开销与编辑器自观测隔离**：在 `FrameDebug3d` 增加 `captures_draw_events() -> bool`（实时采样返回 `false`），跳过逐 Draw `Instant::now()` 与 2D 图元调试源分配；Editor 下仅采集选定目标视口（默认 `Game`，可切 `Scene`），严格排除编辑器壳层 UI 合成 Pass。
5. **停采与禁用模式零开销**：未打开 Profiler、处于 `Paused / Frozen` 或处于 `DisabledByFlag / AdapterFeatureMissing` 时，渲染热路径保持 `0` 次时间戳写入、`0` 次 `resolve_query_set`、`0` 次 `map_async` 与 `0 B/frame` 堆分配。
6. **架构行数门禁合规**：[profiler_panel.rs](file:///G:/work/github/MEgine/crates/me-editor/src/profiler_panel.rs) 当前已达 `593` 行（紧邻 `check-arch.py` 的 `600` 行软上限），全部新增采样与 UI 逻辑必须拆入独立新模块。

---

## 1. 模块切分、CPU／GPU 独立时钟与异步采样时序契约

### 1.1 跨 Crate 模块拆分与行数预算（对齐 `scripts/check-arch.py`）

| 所属 Crate | 模块路径 | 行数预算 | 核心职责与隔离边界 |
| :--- | :--- | :---: | :--- |
| `me-gpu` | `crates/me-gpu/src/timestamp.rs`（扩展） | `<= 360` 行 | 保留现有 2 槽同步接口兼容 Frame Debugger；新增 `GpuTimestampRing`（`LIVE_RING_SLOTS = 4`，每槽独立 `QuerySet` + `AtomicU8` 无通道分配状态位、支持 `RenderPassTimestampWrites` 与 `ComputePassTimestampWrites`、输出原始 `[u64; 2]` tick 对） |
| `me-render` | `crates/me-render/src/pbr_pipeline/frame_debug_3d.rs`（微调） | `<= 220` 行 | 在 `trait FrameDebug3d` 新增默认方法 `fn captures_draw_events(&self) -> bool { true }`；当返回 `false` 时跳过 `encode_draw` 内的 `Instant::now()` 与 `frame_2d.rs` 内的逐 Quad 源标签收集 |
| `me-render` | `crates/me-render/src/gpu_profiler.rs` + `gpu_profiler_stats.rs`（新增） | 各 `<= 380` 行 | 实现 `LiveGpuProfiler`、`LiveGpuTimingSink`、在途队列 `InFlightGpuSlot`、`frame_no` 精确回填、区间并集求解、窗口统计（`Mean / P50 / P95 / Max`）及 `A/B/C/B/A` 开销基准采样器 |
| `me-editor` | `crates/me-editor/src/gpu_profiler_ui.rs` + `headless_gpu_profiler.rs`（新增） | 各 `<= 420` 行 | 渲染 Profiler `GPU Usage` 模块、视口选择器、异常／禁用徽标、Pass 聚合与时间线表；实现 `--nographics --verify-gpu-profiler`（`profiler_panel.rs` 仅用 `<= 10` 行转发调用） |
| `me-player` | `crates/me-player/src/args.rs` + `gpu_profile_runner.rs`（扩展／新增） | 各 `<= 280` 行 | 放开全局 `--no-gpu-timestamps` 标志（不再局限于 `--frame-debug-capture`），新增 `--gpu-profile-report <out_json>` 无窗口连续帧采样与开销基准导出 |

---

### 1.2 CPU 与 GPU 独立时钟域及时间单位转换规则

1. **双时钟域物理隔离铁律**：
   - **CPU 时钟域**：采用宿主单调时钟 `me_base::time::Instant`，度量主线程帧间隔 `cpu_frame_ms`、各 ECS 阶段耗时、渲染编码提交耗时 `cpu_render_submit_ms` 及采样器自身开销 `profiler_cpu_overhead_us`。
   - **GPU 时钟域**：采用 WGPU 命令队列硬件时间戳寄存器 `u64` tick，硬件步进周期为 `period_ns: f32 = gpu.queue.get_timestamp_period()`（单位：纳秒／tick；例如常见桌面显卡为 `1.0 ns`、`8.0 ns` 或 `10.0 ns`）。
   - **禁止混算**：CPU `Instant` 与 GPU `u64` tick 拥有各自独立的零点、晶振频率与提交排队延迟，**严禁将任何 CPU 时间戳与 GPU 时间戳直接相减、相加或拼入同一绝对时间轴**。Profiler 双轨视图分别展示“Frame `K` 的 CPU 阶段耗时”与“归属于同一逻辑 `frame_no = K` 的 GPU 执行耗时”。
2. **标准时间单位与精度规则**：
   - **原始层**：保留每 Pass 起止硬件计数器对 `(start_tick: u64, end_tick: u64)`。
   - **内部计算层（`f64` 纳秒 `ns`）**：先以 64 位无符号环绕减法求 tick 差值，再转为双精度纳秒与毫秒：
     $$\Delta \text{ticks} = \text{end\_tick}.\text{wrapping\_sub}(\text{start\_tick}), \qquad t_{\text{ns}} = (\Delta \text{ticks} \text{ as } f64) \times (\text{period\_ns} \text{ as } f64), \qquad t_{\text{ms}} = t_{\text{ns}} \times 10^{-6}$$
   - **外部导出与 UI 展示层**：JSON 回执输出 `f64` 毫秒（保留完整双精度）与整数/双精度微秒；UI 面板统一格式化为毫秒小数点后 **3 位**（`0.001 ms = 1 µs`；当 $0 < t_{\text{ms}} < 0.0005$ 时显示 `<0.001 ms`）。
3. **计数器回绕与驱动乱序异常守卫**：
   - 正常无符号 64 位计数器跨 `u64::MAX -> 0` 回绕时，`wrapping_sub` 结果严格精确（例如 `start = u64::MAX - 399, end = 600` 得 `Δticks = 1_000`）。
   - 若底层驱动偶发乱序写入导致 `end_tick < start_tick`（表现为 `Δticks > (1u64 << 62)`）或换算单 Pass 耗时非有限／超过合理上界 `MAX_SANE_PASS_MS = 10_000.0 ms`，采样器立即将该帧标记为 `FrameGpuState::Dropped(GpuDropReason::AnomalousCounterDelta)`，递增 `anomalous_counter_frames: u64`，**严禁将天量回绕伪值写入历史记录或污染 `Max / P95`**。

---

### 1.3 4 槽非阻塞环形回读、严格帧归属（`frame_no`）与迟到／丢样契约

```mermaid
sequenceDiagram
    participant CPU as CPU Render Loop (Frame K..K+2)
    participant Ring as GpuTimestampRing (4 Slots)
    participant GPU as WGPU Queue & Async Map
    participant Hist as Profiler History (300 Frames)

    Note over CPU,Hist: Frame K 开始
    CPU->>GPU: 1. device.poll(PollType::Poll) (非阻塞检查旧槽)
    CPU->>Hist: 2. 推入 Frame K (CPU 指标就绪, gpu_state = Pending, epoch = E)
    CPU->>Ring: 3. acquire_free_slot(epoch=E, frame_no=K) -> Slot #0
    CPU->>GPU: 4. 录制各 Pass timestamp_writes + resolve_query_set + copy_to_readback + map_async
    Note over CPU,Hist: Frame K+1 (Slot #1) 正常异步并发提交...
    Note over CPU,Hist: Frame K+2 帧首收割
    GPU-->>Ring: Slot #0 AtomicU8 状态置为 SLOT_MAPPED_OK
    CPU->>Ring: harvest_ready_slots() 读取 Slot #0 原始 ticks 并立即 unmap() 归还槽位
    CPU->>Hist: 按 (epoch == E, frame_no == K) 精确回填 Hist[Frame K].gpu_state = Ready(report)
```

#### 1.3.1 4 槽无分配环形采集池（`GpuTimestampRing`）

针对三缓冲交换链下 GPU 普遍滞后 CPU `1..3` 帧的特征，实时采样池固定配置 **`LIVE_RING_SLOTS = 4`**：
- **槽位独立性（消除跨帧 Query 覆写风险）**：每个槽位 `s ∈ 0..4` 拥有独立的 `QuerySet`（`256` 个 `u64` 时间戳查询 = `2 KiB`）、独立的 `MAP_READ | COPY_DST` 回读缓冲（`128 * 16 B = 2,048 B`）以及复用的 `state: Arc<AtomicU8>`（`0 = Idle`, `1 = PendingMap`, `2 = MappedOk`, `3 = MappedErr`），另配单个队列顺序复用的 `32 KiB` `QUERY_RESOLVE | COPY_SRC` 解析缓冲。
- **零阻塞收割**：每帧在 `begin_frame_capture` 入口执行 **1 次** `gpu.device.poll(wgpu::PollType::Poll)`，按提交先后扫描 `in_flight` 队列：
  - `state == PendingMap (1)`：保留在 `in_flight` 队列等待后续帧，**绝不阻塞等待**；
  - `state == MappedOk (2)`：读取 `0..(pass_count * 16)` 字节切片解析 `(start_tick, end_tick)`，当场 `drop(mapped_view)` + `buffer.unmap()` 并将槽位置回 `Idle (0)`；
  - `state == MappedErr (3)`：调用 `buffer.unmap()` 回收槽位，记为 `GpuDropReason::ReadbackAborted`。

#### 1.3.2 严格帧归属、迟到结果（Late Arrival）与样本丢失分类矩阵

| 运行场景 | 精确触发条件 | `ProfilerFrameSample.gpu_state` 与缓冲处置 | 统计计数器更新与 UI 表现 |
| :--- | :--- | :--- | :--- |
| **正常异步就绪** | 槽位 `MappedOk`，`slot.epoch == current_epoch`，且 `slot.frame_no` 位于当前 `300` 帧环形历史缓冲内 | 按 `frame_no` O(1) 偏移定位原历史帧，将其从 `Pending` 原地更新为 `Ready(GpuFrameReport)`；更新 `latest_completed_frame = max(..., frame_no)` | `completed_gpu_frames += 1`；概览卡读取 `latest_completed_frame`（不因最新 1–2 帧 `Pending` 而闪烁 `N/A`） |
| **迟到结果：跨世代失效** | 返回时 `slot.epoch < current_epoch`（用户在飞行途中执行了 `Clear`、切换了目标视口或切换了场景） | 立即 `unmap()` 归还槽位，**丢弃数据，严禁写入新世代历史窗口** | `late_discarded_frames += 1` |
| **迟到结果：滑出历史窗** | 返回时 `slot.epoch == current_epoch`，但 `slot.frame_no < history.front().frame_no`（滞后超过 `300` 帧） | 立即 `unmap()` 归还槽位，不修改当前 `300` 帧历史 | `late_discarded_frames += 1` |
| **样本丢失 1：槽位耗尽** | 帧首请求新槽时全部 `4` 个槽位均处于 `PendingMap` | 当前帧不写入任何 GPU 查询，历史槽直接记为 `Dropped(SlotExhausted)`，渲染零阻塞继续 | `dropped_slot_exhausted_frames += 1`；帧柱条底部显示灰色缺样标记，统计窗口跳过该帧 |
| **样本丢失 2：Pass 超池截断** | 单帧实际编码 Pass 数 $N > \text{MAX\_TIMESTAMP\_PASSES}\ (128)$ | 前 `128` 个 Pass 正常采样计时；第 `128..N` 个 Pass 的 `timestamp_writes = None`（`gpu_ms = None`），帧报告记 `truncated_passes = N - 128` | `truncated_pass_frames += 1`；单次去重 `WARN` 并在面板显示琥珀色条 `Timestamp pool truncated after 128 passes` |
| **样本丢失 3：回读中止** | `map_async` 返回 `Err`、GPU 设备丢失或用户点击 `Pause` / 关闭面板冲刷未决槽 | 调用 `buffer.unmap()` 置回 `Idle`，对应历史帧记为 `Dropped(ReadbackAborted)` | `aborted_readback_frames += 1` |
| **样本丢失 4：计数器异常** | `Δticks > (1u64 << 62)` 或单 Pass `> 10_000 ms` | 丢弃该帧异常时间戳，历史帧记为 `Dropped(AnomalousCounterDelta)` | `anomalous_counter_frames += 1`（单次去重 `WARN`） |

---

### 1.4 停采、冻结检视与生命周期状态机

```mermaid
stateDiagram-v2
    [*] --> Inactive : 启动默认 (Profiler 面板关闭且无 CLI 采样标志)
    Inactive --> DisabledOrUnsupported : 打开 Profiler 但 GpuTimingMode != Hardware
    Inactive --> LiveRecording : 打开 Profiler (Record=true) 或 Player --gpu-profile-report
    LiveRecording --> Paused : 点击 Record 切换为 Paused
    Paused --> LiveRecording : 再次点击 Record 恢复录制
    LiveRecording --> FrozenInspect : 点击历史帧柱条 (锁定 prof_selected_frame)
    FrozenInspect --> FrozenInspect : 点击 ◄ / ► 前后单帧步进检视
    FrozenInspect --> LiveRecording : 点击 Current 按钮恢复实时跟随
    LiveRecording --> LiveRecording : 点击 Clear / 切视口 (current_epoch += 1, 清空历史)
    LiveRecording --> Inactive : 关闭 Profiler 标签页
    Paused --> Inactive : 关闭 Profiler 标签页
    FrozenInspect --> Inactive : 关闭 Profiler 标签页
```

- **进入 `Paused` 或 `FrozenInspect` 的收尾动作**：在刚切入停采或冻结后的 `1..3` 帧内，仍允许帧首 `harvest_ready_slots()` 将停采**之前**已发出的最后几帧 `Pending` 结果回填完毕，但**立即停止为新帧分配槽位和写入 `timestamp_writes`**（新帧 GPU 开销降为 `0`）。

---

## 2. 全管线采样覆盖范围、编辑器隔离与帧／Pass 统计模型

### 2.1 2D／3D／Compute Pass 采样覆盖与剔除规则

实时采样器通过实现 `LiveGpuTimingSink`（`impl FrameDebug3d` 且 `captures_draw_events(&self) -> bool { false }`）并扩展 Compute 钩子，统一采集以下全部实际提交的业务 Pass：

| 管线域 | 标准 `pass_label` | Pass 类型 | `GpuPassCategory` | 采样与剔除规则 |
| :--- | :--- | :---: | :---: | :--- |
| **3D URP (`RenderGraph`)** | `shadow_directional` / `shadow_local_{i}` | `RenderPass` | `Shadow3D` | 仅在实际存在投影光源且节点未被 `RenderGraph` 剔除时分配 `pass_index` |
| **3D URP (`RenderGraph`)** | `forward_pbr_opaque_transparent` | `RenderPass` | `Opaque3D` | 主前向 PBR 几何与材质着色 Pass |
| **3D URP (`RenderGraph`)** | `ssao_raw` / `ssao_blur` | `RenderPass` | `PostFx3D` | 若质量档关闭 SSAO 被 `RenderGraph` 剔除，标记 `Culled` 且消耗 `0` 个查询槽 |
| **3D URP (`RenderGraph`)** | `bloom_pyramid_mip_{k}` | `RenderPass` | `PostFx3D` | 同帧多级 Bloom Mip 子 Pass，支持在聚合视图合并为 `bloom_pyramid (Calls = K)` |
| **3D URP (`RenderGraph`)** | `tonemap_sky_resolve` / `post_resolve` | `RenderPass` | `PostFx3D` | HDR 色调映射、环境天空与最终目标解析 |
| **3D Overlay** | `scene_skybox_gizmo_overlay` | `RenderPass` | `GizmoOverlay` | 仅当 `TargetViewport::Scene`（或开启 `Game` Gizmos）时纳入 |
| **2D Compute VFX** | `particle_compute_2d` | `ComputePass` | `ComputeVfx` | 通过 `GpuTimestampFrame::compute_pass_writes` 采集 GPU 粒子模拟调度（`particles-2d-gpu.md`） |
| **2D Lighting** | `lightmap_shadow_2d` / `lightmap_accum_2d` | `RenderPass` | `Light2D` | 仅当 `LightingPlan2D` 非空时触发；无 2D 光源场景 `0` 槽消耗 |
| **2D World** | `clear_pixel_perfect_ref` / `clear_2d_target` | `RenderPass` | `World2D` | 正交或像素完美参考目标清屏 Pass |
| **2D World** | `world_sprites_2d` | `RenderPass` | `World2D` | 保序合并的 Sprite、2D 蒙皮与分块 Tilemap 主场景批次 |
| **2D Composite** | `pixel_perfect_upscale` / `srgb_world_resolve` | `RenderPass` | `Upscale2D` | 仅在启用 `PixelPerfectCamera` 或粒子线性转 sRGB 时触发 |
| **2D Canvas UI** | `canvas_overlay_2d` | `RenderPass` | `CanvasUi` | 游戏业务 `UiCanvas`（`ScreenSpaceOverlay / Camera / WorldSpace`）图元与字形批次 |

### 2.2 编辑器自观测物理隔离铁律（Editor Self-Observation Isolation）

在 `me-editor` 中，每帧除渲染场景／游戏离屏纹理（`me-editor-viewport-rt`）外，还会执行宿主编辑器 UI 树排版与 `me-editor-ui-composite`（含 Hierarchy、Inspector、Console 及 **Profiler 自身高密度柱状图与文本表格**）和交换链 `viewport_blit`：
1. **默认目标视口**：`TargetViewport::Game`（当 `Game` 视口不可见而 `Scene` 可见时自动回退 `Scene`，并在 Profiler 顶栏提供 `Target: Game ▾` 显式切换 `Game | Scene`）。
2. **严格排除宿主 UI**：`LiveGpuTimingSink` **仅挂载于选定单个 `TargetViewport` 的渲染调用栈**，`me-editor-ui-composite`、未选中的另一视口及浮动工具窗一律传 `debug = None`。这保证拖拽放大 Profiler 窗口或展开百行调用树时，被测游戏帧的 Pass 数量与 GPU 耗时保持物理正交零污染。

---

### 2.3 帧总耗时区间并集公式与滑动窗口分位数统计

1. **三项单帧 GPU 总耗时指标（消除流水线重叠百分比溢出）**：
   设某已完成帧包含 $M$ 个有效计时 Pass，原始硬件 tick 区间为 $\{[s_i, e_i]\}_{i=0}^{M-1}$（满足 $M \ge 1$）。取帧基准起点 $t_0 = \min_i s_i$，转换相对无符号偏移区间 $I_i = [s_i.\text{wrapping\_sub}(t_0),\ e_i.\text{wrapping\_sub}(t_0)]$：
   - **Pass 累加和 `gpu_pass_sum_ms`** $=\frac{\text{period\_ns}}{10^6} \sum_{i=0}^{M-1} (e_i.\text{wrapping\_sub}(s_i))$：作为单 Pass 占比分母 $\text{Share}_i = \frac{\text{pass\_ms}_i}{\text{gpu\_pass\_sum\_ms}} \times 100\%$，保证全部 Pass 占比之和恒等于 **`100.0%`**。
   - **GPU 活跃墙钟跨度 `gpu_frame_span_ms`（主预算指标）**：将 $\{I_i\}$ 按左端点升序排列并合并所有相交／相接区间（若 $a_{k+1} \le b_{\text{cur}}$ 则 $b_{\text{cur}} \leftarrow \max(b_{\text{cur}}, b_{k+1})$），对合并后互不相交区间求长度和乘 $\text{period\_ns} / 10^6$。当 Compute Pass 与 RenderPass 在硬件异步并发重叠时，`gpu_frame_span_ms <= gpu_pass_sum_ms`，精确反映真实 GPU 忙碌时长以对照 `16.67 ms (60 FPS)` / `8.33 ms (120 FPS)` 预算线。
   - **首末包络跨度 `gpu_envelope_span_ms` 与管线空泡 `gpu_bubble_ms`**：$\text{envelope} = (\max_i I_i.\text{end}) \cdot \text{period\_ns} / 10^6$，$\text{gpu\_bubble\_ms} = \text{gpu\_envelope\_span\_ms} - \text{gpu\_frame\_span\_ms}$（度量多提交间的屏障空闲间隙）。
   - 若某空场景帧 $M == 0$（无任何提交 Pass），上述三项确定性记为 `0.000 ms`。
2. **滑动窗口统计模型（严格排除 `Pending` 与 `Dropped`）**：
   - 在历史缓冲最近 $W = 120$ 帧内筛选状态严格为 **`FrameGpuState::Ready`** 的有效样本序列 $X = [x_0, \dots, x_{N-1}]$（对 `gpu_frame_span_ms` 及各分组规范名 `pass_label` 分别统计）：
     - 若 $N == 0$：统计值全为 `None`（显示 `N/A`）。
     - 若 $N \ge 1$：将 $X$ 升序排列得 $X_{\text{sorted}}[0..N]$：
       - `Latest` = 最新已就绪帧耗时；`Mean` $= \frac{1}{N}\sum_{k=0}^{N-1} x_k$；`Min` $= X_{\text{sorted}}[0]$；`Max` $= X_{\text{sorted}}[N-1]$；
       - **确定性最近秩分位数（Nearest-Rank）**：
         $$P_{50} = X_{\text{sorted}}\!\left[\lceil 0.50 \times N \rceil - 1\right], \qquad P_{95} = X_{\text{sorted}}\!\left[\lceil 0.95 \times N \rceil - 1\right]$$
   - 窗口有效率指标：$\text{drop\_rate\_pct} = \frac{N_{\text{dropped}}}{N_{\text{ready}} + N_{\text{dropped}}} \times 100\%$（`Pending` 在途帧不计入分母）。

---

## 3. 支持状态、禁用模式零开销保证与定向开销测量方法

### 3.1 硬件支持三态与禁用模式行为矩阵

| `GpuTimingMode` 状态 | 判定条件 | GPU 资源分配与热路径动作 | CPU Profiler 状态 | `GPU Usage` UI 与导出 JSON 表现 |
| :--- | :--- | :--- | :--- | :--- |
| **`Hardware`**<br/>`{ timestamp_period_ns, supports_compute_timestamps }` | `!gpu.caps.timestamp_query_disabled_by_config && gpu.caps.supports_timestamp_query` | 仅在进入 `LiveRecording` 时惰性创建 `48 KiB` `GpuTimestampRing`；关闭面板时销毁 | 100% 正常采集 | 正常绘制 GPU 帧柱条、预算线、`Mean/P50/P95/Max` 与逐 Pass 明细表（若后端仅支持 RenderPass 时间戳而不支持 ComputePass，则为 Compute 行标注 `Unsupported on Backend`） |
| **`Unsupported { DisabledByFlag }`** | 启动传入 `--no-gpu-timestamps` 或 `GpuDeviceConfig.disable_timestamp_query == true` | **0 分配**（`ring == None`）；每帧 `0` 查询、`0` 解析、`0` 映射 | **100% 正常采集与冻结检视** | 顶部显示青灰提示条 `GPU Timestamps disabled by --no-gpu-timestamps`；所有 GPU 耗时字段输出 `null` / 显示 `N/A`（**严禁伪造 `0.000 ms`**） |
| **`Unsupported { AdapterFeatureMissing }`** | 适配器 `features()` 不含 `wgpu::Features::TIMESTAMP_QUERY` | **0 分配**（`ring == None`）；每帧 `0` 查询、`0` 解析、`0` 映射 | **100% 正常采集与冻结检视** | 顶部显示信息提示条 `Adapter '<name>' (<backend>) does not support TIMESTAMP_QUERY`；所有 GPU 耗时字段输出 `null` / 显示 `N/A` |

---

### 3.2 资源硬预算与热路径开销上限

1. **固定常驻显存／映射内存硬上限（`<= 48 KiB`）**：
   - `4` 个 `QuerySet`：`4 × 256 × 8 B = 8,192 B (8 KiB)`；
   - `1` 个共享队列解析缓冲 `resolve`：`128 × 256 B (QUERY_RESOLVE_BUFFER_ALIGNMENT) = 32,768 B (32 KiB)`；
   - `4` 个紧凑 `MAP_READ` 回读缓冲：`4 × (128 × 16 B) = 8,192 B (8 KiB)`；
   - 合计固定 GPU／Staging 缓冲精确为 **`48 KiB`**，稳态帧循环期间 `wgpu::Device::create_buffer` 与 `create_query_set` 调用次数恒等于 **`0`**。
2. **CPU 稳态零堆分配与耗时硬预算**：
   - 每个 `InFlightGpuSlot` 预分配容量为 `128` 的 `Vec<RecordedPassMeta>`（循环内 `clear()` 复用容量）并以 `Arc<AtomicU8>` 替代每帧 `mpsc::channel()` 分配，稳态采样循环每帧新增堆分配为 **`0` 次**（仅历史环形缓冲在复用槽位上原地覆盖）。
   - Release 构建下，每帧采样钩子录制 + 非阻塞回读收割 + 窗口统计刷新的总 CPU 插桩开销硬预算为：**`P50 <= 50 µs (0.050 ms)`、`P95 <= 150 µs (0.150 ms)`**。

---

### 3.3 定向开销测量方法论（Tri-Mode Interleaved A/B/C/B/A Benchmark）

为消除着色器首次编译、OS 调度毛刺与显卡热降频漂移对微秒级开销测量的干扰，规定标准无窗口可复现测量规程（由 `me-player --gpu-profile-report <out_json> --benchmark-overhead` 自动执行）：

1. **固定负载与环境控制**：
   - 使用无窗口离屏目标 `OffscreenCaptureTarget`（固定 `1280×720`，彻底消除桌面交换链 VSync 阻塞与窗口合成器抖动）；
   - 加载多 Pass 基准场景（默认 2D 光照+精灵+UI 场景 `assets/lighting-2d-mvp/scenes/Main.mscene.ron` 或 3D PBR 场景 `assets/pbr-showcase/scenes/Main.mscene.ron`），固定时间步长 `dt = 1.0 / 60.0 s`。
2. **三工况定义**：
   - **工况 A（`HardDisabled`）**：以 `disable_timestamp_query = true` 初始化设备，测量完全无时间戳特性的纯渲染基准；
   - **工况 B（`SupportedInactive`）**：以 `disable_timestamp_query = false` 初始化设备，但 `LiveGpuProfiler` 处于 `Inactive` 关闭态，验证“支持特性但未打开 Profiler”时的零退化保证；
   - **工况 C（`LiveActive`）**：`LiveGpuProfiler` 处于 `LiveRecording` 全速采集态，每帧录制全部活跃 Pass、提交解析拷贝、非阻塞轮询回读并更新 `120` 帧分位数统计。
3. **预热与对称交错采样协议**：
   - 每个设备实例先运行 **`Warmup = 60` 帧** 并丢弃数据（预热管线缓存、图集与纹理上传）；
   - 执行 **`R = 5` 轮对称交错测量 `B -> C -> C -> B`**（每段连续 `N = 300` 帧，共 `1,500` 帧 `SupportedInactive` 与 `1,500` 帧 `LiveActive`；另独立采集 `5 × 300 = 1,500` 帧工况 A 对照），抵消线性温升趋势。
4. **四大定量输出指标与准出判据**：
   - **指标 1（直接插桩 CPU 开销 `direct_profiler_cpu_us`）**：围绕每帧 `begin_frame_capture`、各 `begin_pass / end_submit` 及 `harvest_ready_slots` 累加 `Instant` 耗时，要求 **`P50 <= 50.0 µs` 且 `P95 <= 150.0 µs`**；
   - **指标 2（未激活态零退化差值 `inactive_delta_us`）**：工况 B 与工况 A 的中位单帧 CPU 录制提交耗时差 $|\text{P50}(B) - \text{P50}(A)| \le 15.0\ \mu\text{s}$，且工况 B 的 `query_writes_encoded == 0`、`buffer_maps_requested == 0`；
   - **指标 3（整帧端到端 CPU 增量 `active_vs_inactive_cpu_delta_us`）**：$\text{P50}(\text{CPU}_C) - \text{P50}(\text{CPU}_B) \le 100.0\ \mu\text{s}$；
   - **指标 4（稳态零新建缓冲与正常负载零丢样）**：测量轮 `1,500` 帧内 `runtime_buffer_creations == 0` 且 `dropped_slot_exhausted_frames == 0`。

---

## 4. 确定性测试夹具、定量真值表与无窗口后台验证规程

### 4.1 确定性虚拟回读源单测夹具（`GP-UT-01 .. GP-UT-06`）

在 `crates/me-render/src/gpu_profiler.rs` 单元测试中注入可控延迟与任意 `u64` tick 的 `MockTimestampBackend`（不依赖物理显卡型号，在任意 CI 节点 100% 逐位可复现）：

| 用例编号 | 注入输入参数（`period_ns`、帧序与原始 `u64` ticks） | 精确预期输出真值（误差容限 `1e-9`） |
| :--- | :--- | :--- |
| **`GP-UT-01`**<br/>跨 2 帧异步延迟精确归属 | `period_ns = 10.0`；录制 `F10`（2 个 Pass：`[1_000, 51_000]`, `[51_000, 151_000]`）、`F11`、`F12`；在 `F12` 帧首仅令 `F10` 完成映射 | `history[F10]` 变为 `Ready`（Pass 0 = `0.500 ms`，Pass 1 = `1.000 ms`，`gpu_frame_span_ms = 1.500 ms`）；`history[F11]` 与 `history[F12]` 保持 `Pending`；`latest_completed_frame == Some(10)` |
| **`GP-UT-02`**<br/>并发重叠区间并集 vs 求和 | `period_ns = 10.0`；同帧 4 个 Pass：`particle_compute_2d [1_000, 101_000]`、`lightmap_2d [51_000, 201_000]`（重叠 `50_000` ticks）、`world_sprites_2d [251_000, 351_000]`（前有 `50_000` ticks 间隙）、`canvas_overlay_2d [351_000, 401_000]` | 各 Pass 耗时 `[1.000, 1.500, 1.000, 0.500] ms`；`gpu_pass_sum_ms = 4.000 ms`（占比 `[25.0%, 37.5%, 25.0%, 12.5%]`，总和 `100.0%`）；**`gpu_frame_span_ms = 3.500 ms`**；`gpu_envelope_span_ms = 4.000 ms`；`gpu_bubble_ms = 0.500 ms` |
| **`GP-UT-03`**<br/>超窗迟到与 `Clear` 世代隔离 | 情况 A：`F1` 挂起期间推进至 `F305`（`F1` 已滑出 `300` 帧窗）后返回 `F1`；<br/>情况 B：`F20` 挂起期间调用 `clear()`（`epoch: 1 -> 2`）后返回 `F20` | 两种情况下槽位均立即回收到 `Idle`，`late_discarded_frames == 2`，当前历史缓冲与统计窗口 **0 污染** |
| **`GP-UT-04`**<br/>4 槽耗尽非阻塞丢样与自愈 | 连续录制 `F1..F4` 且均保持 `PendingMap`；录制 `F5`；随后释放 `F1` 并录制 `F6` | `F5` 零阻塞立即返回 `Dropped(SlotExhausted)`，`dropped_slot_exhausted_frames == 1`；`F6` 成功复用释放出的 Slot #0 进入 `Pending` |
| **`GP-UT-05`**<br/>`u64` 正常回绕与负跳变拦截 + `130` Pass 截断 | `period_ns = 8.0`；Pass A 正常跨界 `start = u64::MAX - 399, end = 600`；另注入异常帧 `start = 5_000, end = 4_900`；另注入单帧 `130` 个 Pass | Pass A 精确解出 `Δticks = 1_000`、`gpu_ms = 0.008000 ms`；负跳变帧被拦截记 `anomalous_counter_frames == 1`；`130` Pass 帧保留前 `128` 个计时且 `truncated_passes == 2` |
| **`GP-UT-06`**<br/>含 `Pending`／`Dropped` 的分位数计算 | 窗口内共 `24` 帧：`20` 帧 `Ready`（`1.0, 1.1, ..., 2.8, 4.5 ms`）、`2` 帧 `Pending`、`2` 帧 `Dropped(SlotExhausted)` | `valid_count = 20`、`drop_rate_pct = 9.09%`；`Min = 1.000 ms`、`Mean = 2.030 ms`、**`P50 = 1.900 ms`**（索引 `9`）、**`P95 = 2.800 ms`**（索引 `18`）、`Max = 4.500 ms` |

---

### 4.2 双端真实无窗口 GPU 验收矩阵（`GP-01 .. GP-08`）

复用仓库既有场景资产（`assets/lighting-2d-mvp/scenes/Main.mscene.ron` 与 `assets/pbr-showcase/scenes/Main.mscene.ron`），零新增大体积二进制资产：

| 检查项 | 覆盖场景与执行入口 | 通过判据 |
| :--- | :--- | :--- |
| **`GP-01` 2D 多 Pass 连续采样覆盖** | `me-editor --nographics --verify-gpu-profiler <out>` 加载 `lighting-2d-mvp` 连续跑 `180` 帧 | 硬件支持时：`completed_gpu_frames >= 176`，每就绪帧包含 `lightmap_*`、`world_sprites_2d`、`canvas_overlay_2d` 且 `gpu_frame_span_ms > 0.0` |
| **`GP-02` 3D RenderGraph 与被剔除节点验证** | 同上切换加载 `pbr-showcase`（分别在开启与关闭 SSAO 档位下各跑 `60` 帧） | 开启时捕获 `shadow_*`、`forward_pbr_*`、`ssao_*`、`bloom_*`、`tonemap_*`；关闭 SSAO 时被剔除 Pass 标记 `Culled` 且不占查询槽 |
| **`GP-03` 编辑器视口隔离验证** | 在 `1600×900` 与 `880×640` 两种编辑器窗口尺寸下固定 `Game` 离屏尺寸为 `1280×720` | 捕获的 Pass 集合完全一致，严格不包含 `me-editor-ui-composite` 壳层 Pass |
| **`GP-04` 停采、帧冻结步进与恢复** | 自动触发 `Live -> Pause (跑 20 帧) -> 点击历史柱条 Frozen -> Prev/Next -> Current -> Clear` | `Pause` 期间新帧零查询写入；`Frozen` 精确锁定目标帧 Pass 明细；`Clear` 后 `epoch` 递增且无残留旧帧串入 |
| **`GP-05` `--no-gpu-timestamps` 禁用模式** | `me-editor --nographics --verify-gpu-profiler <out> --no-gpu-timestamps` 与 `me-player --no-gpu-timestamps` | `mode == DisabledByFlag`，全部 GPU 耗时为 `None`（UI 显示禁用徽标与 `N/A`），CPU Profiler 帧历史与调用树 100% 正常 |
| **`GP-06` 适配器缺失特性降级模拟** | 清除 `caps.supports_timestamp_query = false` 运行无头编辑器检查 | `mode == AdapterFeatureMissing`，`ring` 未分配，零崩溃、零验证层错误 |
| **`GP-07` 三工况定向开销基准** | `me-player --project assets/lighting-2d-mvp --gpu-profile-report <out>/bench.json --benchmark-overhead` | 满足 §3.3 判据：`direct_profiler_cpu_us` `P50 <= 50 µs`、`P95 <= 150 µs`，`runtime_buffer_creations == 0` |
| **`GP-08` 窄矮面板 UI 布局命中** | 在 `880×640` 布局下打开底部 Profiler（高度 `180px`） | `ProfRecordBtn`、`ProfTargetViewportBtn`、`GPU Usage` 模块行与 Pass 表格列头无重叠、无越界且 100% 可点击 |

---

### 4.3 无窗口后台验证与临时目录零残留规程

遵循 `AGENTS.md` 红线，任何性能采样 JSON、日志与离屏截图仅允许输出至 `tmp/docs-artifacts/`，并在脚本退出前通过 `try ... finally` 自动清理大体积中间产物：

```powershell
# 1. 单任务轻量按包单元测试（验证 GP-UT-01..06 确定性时序与禁用模式，秒级完成）
cargo test -p me-gpu -p me-render --locked
python scripts/check-arch.py

# 2. 批次集成双端无窗口后台验证与定向开销基准（零前台抢占 + 强制自清理）
$RunDir = Join-Path $PWD "tmp/docs-artifacts/testing-batches/gpu-profiler-live/run-$PID"
New-Item -ItemType Directory -Force -Path $RunDir | Out-Null
try {
    cargo build --release -p me-editor -p me-player --locked
    if ($LASTEXITCODE -ne 0) { throw "Release build failed" }

    # Step A: Editor 硬件启用态全链路验证 (GP-01..04, GP-06, GP-08)
    & target/release/me-editor.exe --nographics --verify-gpu-profiler (Join-Path $RunDir "editor-hw")
    if ($LASTEXITCODE -ne 0) { throw "Editor hardware GPU profiler verification failed" }

    # Step B: Editor --no-gpu-timestamps 禁用模式验证 (GP-05)
    & target/release/me-editor.exe --nographics --verify-gpu-profiler (Join-Path $RunDir "editor-disabled") --no-gpu-timestamps
    if ($LASTEXITCODE -ne 0) { throw "Editor disabled-mode GPU profiler verification failed" }

    # Step C: Player 三工况对称交错定向开销基准 (GP-07)
    $BenchJson = Join-Path $RunDir "player-overhead-bench.json"
    & target/release/me-player.exe --project assets/lighting-2d-mvp `
        --scene assets/lighting-2d-mvp/scenes/Main.mscene.ron `
        --gpu-profile-report $BenchJson --benchmark-overhead
    if ($LASTEXITCODE -ne 0) { throw "Player GPU profiler overhead benchmark failed" }

    $env:ME_GPU_BENCH_JSON = $BenchJson
    @'
import json, os, pathlib
r = json.loads(pathlib.Path(os.environ["ME_GPU_BENCH_JSON"]).read_text(encoding="utf-8"))
assert r["runtime_buffer_creations"] == 0, f"unexpected buffer creations: {r}"
assert r["inactive_mode_b"]["query_writes_encoded"] == 0
if r["gpu_timing_mode"] == "Hardware":
    assert r["direct_profiler_cpu_us"]["p50"] <= 50.0, f"P50 overhead exceeded 50us: {r['direct_profiler_cpu_us']}"
    assert r["direct_profiler_cpu_us"]["p95"] <= 150.0, f"P95 overhead exceeded 150us: {r['direct_profiler_cpu_us']}"
    assert r["live_mode_c"]["dropped_slot_exhausted_frames"] == 0
print("GPU Profiler overhead & zero-allocation assertions: PASSED")
'@ | python -
    if ($LASTEXITCODE -ne 0) { throw "Overhead assertion script failed" }
}
finally {
    Remove-Item Env:ME_GPU_BENCH_JSON -ErrorAction SilentlyContinue
    if (Test-Path $RunDir) { Remove-Item -Recurse -Force $RunDir }
}
```
