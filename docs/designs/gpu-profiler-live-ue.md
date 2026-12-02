# 实时 GPU Profiler 双轨时间线、迟到回填与采样状态界面规范（`LiveGpuProfiler` UE）

- **文档路径**：`docs/designs/gpu-profiler-live-ue.md`
- **关联任务**：`task_2d1c8574`（前置界面 UE 设计与实现后走查基准）
- **本轮校准**：`task_1479e26e`，对齐 `task_959d7904` 的系统规格 §4.4，供固定候选 `task_35205c5e` 与原生走查 `task_87127957` 共用。
- **权威系统规格**：[gpu-profiler-live.md](gpu-profiler-live.md)（提交 `80e84d4`，`task_2678d8d0`）
- **关联设计与门禁基线**：[frame-debugger.md](frame-debugger.md) · [render-graph-inspection.md](render-graph-inspection.md) · [particles-2d-gpu.md](particles-2d-gpu.md) · [unity-editor-alignment.md](unity-editor-alignment.md) · `scripts/check-arch.py`
- **源码衔接锚点**：[profiler_panel.rs](../../crates/me-editor/src/profiler_panel.rs) · [tool_state.rs](../../crates/me-editor/src/tool_state.rs) · [tool_actions.rs](../../crates/me-editor/src/tool_actions.rs) · [frame_debugger_panel.rs](../../crates/me-editor/src/frame_debugger_panel.rs) · [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs) · `crates/me-gpu/src/timestamp.rs` · `crates/me-render/src/`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与六条核心界面红线

本规范以 `80e84d4` 的 [gpu-profiler-live.md](gpu-profiler-live.md) 为输入，沿用现有 MEngine `Profiler` 可停靠面板（`profiler_panel.rs`），定义 CPU 与 GPU 双轨连续帧时间线、按逻辑帧号（`frame_no`）联动 Pass 明细、异步迟到回填时的选中保持，以及等待回读、四类丢样、禁用／不支持、停采与恢复的完整视觉反馈。

全篇强制执行以下六条界面与数据不变量：

1. **CPU 与 GPU 双独立时钟与独立纵轴铁律**：CPU 轨道度量主线程单调时钟（`me_base::time::Instant`，单位 `ms`），GPU 轨道度量硬件队列计数器差值乘步进周期（`Δticks × timestamp_period_ns`，单位 `ms`）。两轨道仅按**同一逻辑帧号 `frame_no` 纵向对齐列位**，各自拥有独立纵轴量程与预算参考线，**严禁将 CPU 与 GPU 时间戳相减、相加或画在同一绝对时间轴上**。
2. **稳定 `(session_epoch, frame_no)` 选帧与迟到原地回填铁律**：将现有按切片下标选帧（`prof_selected_frame: Option<usize>`）升级为按稳定帧号锁定 **`prof_selected_frame_no: Option<u64>`**。当 GPU 异步回读滞后 `1..3` 帧完成时，结果按 `(epoch, frame_no)` 原地写入对应帧槽：**绝不移动用户当前冻结选中的 `frame_no`、绝不重置 Pass 表格滚动条或排序状态**；若用户正冻结在刚变为 `Ready` 的那一帧，表格当帧无闪烁原地填充真实 Pass 明细。
3. **有效值格式化与严禁伪造 `0.000 ms` 铁律**：所有 GPU 帧与 Pass 耗时统一以 **`f64` 转 3 位小数毫秒（`0.001 ms = 1 µs`，`0 < t < 0.0005 ms` 显示 `<0.001 ms`）** 展示；采样器自身开销使用 **`µs`**，硬件时钟周期标注 **`ns/tick`**。凡处于 `Pending`、`Dropped`、`DisabledByFlag`、`AdapterFeatureMissing`、后端不支持 Compute 时间戳或超 `128` Pass 池截断的项，UI 一律显示语义标签或 **`N/A`**（导出 JSON 为 `null`），**严禁显示 `0.000 ms` 或混入 `Mean / P50 / P95 / Max` 统计分母**。
4. **三项 GPU 帧总指标消歧展示**：同时区分并展示 **GPU 活跃并集跨度 `gpu_frame_span_ms`（主柱高与帧率预算对比指标）**、**Pass 累加和 `gpu_pass_sum_ms`（单 Pass `Share %` 分母）** 与 **首末包络／管线空泡 `gpu_envelope_span_ms` / `gpu_bubble_ms`**。Pass 和大于零时占比基于未舍入值计算，总计为 `100.0%`；Pass 和为零或未知时，占比为 `N/A`。
5. **编辑器自观测隔离可视可控**：顶栏显式提供 `Target: Game ▾`（`Game | Scene`）切换钮并标明已物理排除编辑器自身 UI 合成（`me-editor-ui-composite`），切换视口或点击 `Clear` 立即递增 `session_epoch` 阻断跨世代迟到帧串入。
6. **架构门禁与自绘 UI 细线纪律**：现有 `profiler_panel.rs` 已达 `593` 行（紧邻 `600` 行软上限），新增界面与无头校验必须拆入独立模块 `gpu_profiler_ui.rs` 与 `headless_gpu_profiler.rs`（各 `<= 420` 行，`profiler_panel.rs` 仅留 `<= 10` 行转发）；所有帧柱条、分段块、`1 px` 预算线、`1.5 px` 选中游标与 `<= 4 px` 状态条必须显式设置 `corner_radius: 0.0`，按钮内部装饰子节点命名必须包含 `"::"`。

---

## 1. 模块边界、面板整体布局与工具栏控制契约

### 1.1 `me-editor` 模块拆分与行数预算

| 模块路径 | 行数上限 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/gpu_profiler_ui.rs`（新） | **`<= 420` 行** | 构建左侧 `ProfMod_Gpu` 模块卡、顶栏 `ProfTargetViewportBtn`、右上双轨时间线中的 `GPU Usage` 独立轨道（含 `Pending`／`Dropped`／`Truncated` 柱体编码）、状态提示横幅、`120` 帧滑动统计条及右下 `[GPU Passes]` 明细表／区间条视图。 |
| `crates/me-editor/src/headless_gpu_profiler.rs`（新） | **`<= 420` 行** | 实现 `--nographics --verify-gpu-profiler <out>`（含 `--no-gpu-timestamps` 对照），自动驱动 `GP-01 .. GP-08` 场景切换、停采步进、视口隔离与 `880 × 640`（`h = 180 px`）几何命中断言。 |
| `crates/me-editor/src/profiler_panel.rs`（精简挂接） | 总行 `<= 585` 行 | 升级选帧索引为 `prof_selected_frame_no: Option<u64>`，修正矮栏阈值使 `h = 180 px` 完整显示图表与明细表，通过 `<= 10` 行委托调用 `gpu_profiler_ui`。 |
| `crates/me-editor/src/{tool_state.rs, tool_actions.rs, keyboard.rs}` | 各增量 `<= 25` 行 | 新增 `FocusPanel::Profiler`、300 帧环形缓冲同步、`ProfTargetViewportBtn` / `ProfDetailTab_*` 命令路由与键盘帧步进／停采热键。 |

### 1.2 沿用 MEngine Profiler 的四区整体布局结构

```text
┌─ ProfilerBar (height: 28..30 px) ──────────────────────────────────────────────────────────────┐
│ [● Record] [◄] [►] [Current] [Clear] [Target: Game ▾] [60 FPS (16.7ms)]   LIVE GPU #140 · 2.030ms │
├──────────────────┬─────────────────────────────────────────────────────────────────────────────┤
│ PROFILER MODULES │ CPU Usage Timeline (Instant · ms · Scale: 0..20.8 ms)   [Render][Scripts]…  │
│ ┌──────────────┐ │ ┌─ ProfCpuChartPlot (独立 CPU 纵轴 + 16.67ms 预算线) ─────────────────────┐ │
│ │ ● CPU Usage  │ │ │  ▄▄  ▄▄  ▄▄  ██  ▄▄  ▄▄  ▄▄  ▄▄┃▄▄  ▄▄   (点击任一帧列同步锁定 frame_no)│ │
│ │   4.12 ms    │ │ └─────────────────────────────────╂───────────────────────────────────────┘ │
│ ├──────────────┤ │ GPU Usage Timeline (Queue Ticks · Period: 10.00 ns/tick · Span ms)          │
│ │ ● GPU Usage  │ │ ┌─ ProfGpuChartPlot (独立 GPU 纵轴 + 16.67ms 预算线 · 排除 Editor UI) ────┐ │
│ │   1.900 ms   │ │ │  ▂▂  ▂▂  ▂▂  ▆▆  ▂▂  ▂▂  ▪   ▂▂┃▂▂  ◌   ◌  (▪=Dropped, ◌=Pending 1..2f) │ │
│ ├──────────────┤ │ └─────────────────────────────────╂───────────────────────────────────────┘ │
│ │ ● Rendering  │ ├───────────────────────────────────┴─────────────────────────────────────────┤
│ │ ● VRAM/Pool  │ │ [CPU Call Tree] [● GPU Passes]  Span: 3.500ms | Sum: 4.000ms | Bubble: 0.500│
│ │ ● Physics    │ │ Window(120f Ready): Mean 2.030 · P50 1.900 · P95 2.800 · Max 4.500 · Drop 0%│
│ │ ● Audio      │ │ Pass Label                 Type        Calls  Share %   GPU ms   Win P95 ms │
│ └──────────────┘ │ ▸ bloom_pyramid (Grouped)  PostFx3D        5    37.5%    1.500        1.820 │
│                  │   forward_pbr_opaque       Opaque3D        1    25.0%    1.000        1.240 │
│                  │   particle_compute_2d      ComputeVfx      1    25.0%    1.000        1.150 │
│                  │   canvas_overlay_2d        CanvasUi        1    12.5%    0.500        0.610 │
└──────────────────┴─────────────────────────────────────────────────────────────────────────────┘
```

### 1.3 顶栏控件（`ProfilerBar`）与目标视口隔离交互

| 固定控件 ID | 文案与图标 | 启用状态与精确交互语义 |
| :--- | :--- | :--- |
| `ProfRecordBtn` | 录制中：`● Record`（`pk::ERR` `#F04D58`）<br/>已暂停：`⏸ Paused`（`pk::MUTED` `#8B8B8B`） | 切换 `LiveRecording <-> Paused`。切入 `Paused` 立即停止为新帧分配槽位与编码 `timestamp_writes`。最多 3 个后续宿主渲染 tick 非阻塞收割既有未决请求，每 tick 至多轮询一次。再次点击恢复实时采集并清空 `prof_selected_frame_no`。 |
| `ProfPrevFrameBtn`<br/>`ProfNextFrameBtn` | `◄` / `►`（`ic::ARROW_LEFT / RIGHT`） | 在当前 `300` 帧环形历史缓冲内按逻辑帧单步回退／前进 `prof_selected_frame_no`，自动切入 `FrozenInspect`（`profiler_recording = false`）；到达缓冲首／尾边界时置灰 `pk::DIM`。 |
| `ProfCurrentBtn` | 冻结态：`▶ Current`（高亮 `pk::PINK` 提示可点）<br/>跟随态：`Current`（激活蓝 `pk::INFO`） | 一键解除 `FrozenInspect`（置 `prof_selected_frame_no = None` 且 `profiler_recording = true`），立即恢复双轨实时滚动跟随。 |
| `ProfClearBtn` | `🗑 Clear` | 清空 CPU 与 GPU `300` 帧历史缓冲与统计滑窗，重置 `prof_selected_frame_no = None`，并**强制递增 `session_epoch += 1`**（使仍在途的旧世代异步映射返回时直接 `unmap` 丢弃，记入 `late_discarded_frames`）。 |
| `ProfTargetViewportBtn` | `Target: Game ▾` 或 `Target: Scene ▾` | 下拉选项 `ProfTargetVp_Game`（默认）与 `ProfTargetVp_Scene`。Game 不可用时回退 Scene，并显示实际目标与回退原因。仅有效目标改变时递增 `session_epoch` 并清空旧视口历史，手动切换与自动回退使用相同规则。悬停说明 `"Samples only the selected viewport; Editor UI & Profiler composite passes are excluded"`。 |
| `ProfTargetBtn` | `60 FPS (16.7ms)` / `120 FPS (8.3ms)` | 切换帧耗时参考预算线（`16.667 ms` $\leftrightarrow$ `8.333 ms`），同步更新 CPU 轨道与 GPU 轨道各自的水平预算虚／细线纵坐标。 |
| `ProfInspectFrameDbgBtn` | `🔍 Frame Debug`（紧凑辅钮） | 将当前实际目标移交 `Frame Debugger`，捕获该目标下一次可用的实时提交。该提交由冻结捕获优先占用，Profiler 标为 `NotSampled(FrameDebuggerCapture)`；从历史帧打开也按当前目标取新捕获。 |
| `ProfilerBar::status` | 右侧等宽状态胶囊（`FontKind::Mono`） | • **跟随态（硬件启用）**：`LIVE CPU #<K> (<cpu:.2>ms) · GPU #<K_ready> (<gpu:.3>ms)`（`pk::OK`）<br/>• **冻结态**：`❄ FROZEN #<F> · CPU <cpu:.2>ms · GPU <gpu_or_state>`（`pk::WARN`）<br/>• **暂停态**：`⏸ PAUSED · 0 GPU queries/f`（`pk::MUTED`）<br/>• **禁用／不支持态**：`LIVE CPU #<K> (<cpu:.2>ms) · GPU N/A`（`pk::INFO`） |

---

## 2. CPU／GPU 独立单位、双轨连续时间线与分类色标规范

### 2.1 双时钟域物理量、单位与精度对照表

| 维度 | **CPU 采样域** | **GPU 采样域** | 跨轨红线约束 |
| :--- | :--- | :--- | :--- |
| **底层时钟源** | `me_base::time::Instant`（宿主 OS 单调时钟） | WGPU 队列硬件计数器 `u64` tick × `period_ns: f32` | 零点与晶振独立，**严禁跨轨相减求排队延迟** |
| **轨道标题元数据** | `CPU Usage (Main Thread · ms)` | `GPU Usage (Target: <Game\|Scene> · Period: <p:.2> ns/tick · Span ms)` | 标题实时回显适配器硬件 `timestamp_period_ns` |
| **展示精度与小值规则** | 帧总计 `0.01 ms`（2 位小数），调用树 `0.001 ms`（3 位小数） | **全链路统一 `0.001 ms`（3 位小数）**；`0 < t < 0.0005 ms` 显示 **`<0.001 ms`**。真实零 Pass 帧总量为 `0.000 ms`；已编码 Pass 全无有效计时时帧总量为 `N/A`。 | 采样器自身 CPU 开销徽标固定以微秒 **`µs`** 显示（如 `Overhead: 22 µs`） |
| **帧柱高度驱动指标** | `cpu_frame_ms`（按 `Render / Scripts / Physics / Anim / UI` 5 色堆叠） | **`gpu_frame_span_ms`**（区间并集活跃跨度；内部按各 `GpuPassCategory` 占 `gpu_pass_sum_ms` 比例折算堆叠高度） | 消除异步 Compute 与 RenderPass 重叠时柱高虚高超出真实忙碌时间的问题 |
| **独立纵轴量程公式** | `max_cpu = max(budget_ms * 1.25, peak_cpu_ms * 1.15, 6.0)` | `max_gpu = max(budget_ms * 1.25, peak_gpu_span_ms * 1.15, 2.0)` | GPU 轻负载（如 `1.5 ms`）在 `2.0..20.8 ms` 轴上依然具备清晰柱高可辨识度 |

### 2.2 `GpuPassCategory` 八类标准语义色标（与 CPU 色系协调区分）

| `GpuPassCategory` | 涵盖标准 `pass_label`（对齐权威规格 §2.1） | sRGB Hex / RGBA | 视觉语义 |
| :--- | :--- | :---: | :--- |
| **`Shadow3D`** | `shadow_directional`, `shadow_local_{i}` | `#8E7CC3` | 3D 方向光／局部光阴影贴图 |
| **`Opaque3D`** | `forward_pbr_opaque_transparent` | `#38BDF8`（`CAT_RENDER`） | 3D URP 主前向几何与 PBR 着色 |
| **`PostFx3D`** | `ssao_raw`, `ssao_blur`, `bloom_pyramid_mip_{k}`, `tonemap_sky_resolve`, `post_resolve` | `#C792EA`（`pk::IC_MESH`） | 3D 屏幕空间环境光遮蔽、泛光金字塔与色调映射 |
| **`ComputeVfx`** | `particle_compute_2d` | `#F5A524`（`pk::WARN`） | 2D GPU 粒子 ComputePass 模拟调度 |
| **`Light2D`** | `lightmap_shadow_2d`, `lightmap_accum_2d` | `#E8C547`（`pk::IC_LIGHT`） | 2D 光照阴影遮挡与光照贴图累积 |
| **`World2D`** | `clear_pixel_perfect_ref`, `clear_2d_target`, `world_sprites_2d` | `#4FC1A6`（`pk::IC_PHYSICS`） | 2D 清屏、保序精灵、2D 蒙皮与分块 Tilemap |
| **`Upscale2D`** | `pixel_perfect_upscale`, `srgb_world_resolve` | `#5AA9FF`（`pk::INFO`） | 像素相机整数倍放大与线性转 sRGB 解析 |
| **`CanvasUi` / `GizmoOverlay`** | `canvas_overlay_2d`, `scene_skybox_gizmo_overlay` | `#F0507A`（`pk::PINK`） | 游戏业务 `UiCanvas` 批次与 Scene 视口辅助叠层 |

### 2.3 `300` 帧环形缓冲列宽与全高命中设计

- 历史缓冲固定保留最近 **`300` 帧**（`MAX_PROFILER_FRAMES = 300`）。绘图区宽度为 `plot_w` 时，单列最小步进宽度钳制为 `slot_w = ((plot_w - 8.0) / 300.0).max(3.0)`：
  - 当 `plot_w >= 908 px` 时单屏完整铺展全部 `300` 帧；
  - 当 `plot_w < 908 px`（如紧凑窗或窄窗）时，默认对齐右端显示最新 `K_vis = floor((plot_w - 8.0) / 3.0)` 帧（在 `FrozenInspect` 下以 `prof_selected_frame_no` 为锚点自动保持选中列居中可见，并支持按 `◄ / ►` 或水平滚轮浏览整段 `300` 帧缓冲），保证每一帧柱条在任意窗口尺寸下均拥有 **`>= 3.0 px × plot_h` 的全高无死区点击热区**（`ProfCpuBar_<frame_no>` 与 `ProfGpuBar_<frame_no>`，`corner_radius: 0.0`）。

---

## 3. 按帧选择、Pass 明细联动与异步迟到回填状态契约

### 3.1 跨轨同帧联动选帧机制

1. **点击任一轨锁定同一 `frame_no`**：
   - 点击 `ProfCpuBar_<F>`：进入 `FrozenInspect`（`profiler_recording = false`），设置 `prof_selected_frame_no = Some(F)`，激活底部 `[CPU Call Tree]` 页签（若用户此前已手动停留在 `[GPU Passes]` 则保留 `[GPU Passes]` 不强切）；
   - 点击 `ProfGpuBar_<F>`：进入 `FrozenInspect`，设置 `prof_selected_frame_no = Some(F)` 并激活 **`[GPU Passes]`**（`ProfDetailTab_Gpu`）。Pending、Dropped 和 NotSampled 列均可选，明细保留该帧的真实状态；
   - 点击 `ProfMod_Gpu` 或页签只切换明细视图。冻结时 CPU／GPU 明细都使用锁定帧；实时跟随时 CPU 取最新宿主帧，GPU 取 `latest_completed_frame`，各自显示帧号。尚无 Ready 时显示等待或当前不可采样原因，禁止沿用旧世代数值；
   - **双轨贯通选中游标**：选中 `Frame #F` 时，在 `ProfCpuChartPlot` 与 `ProfGpuChartPlot` 的对应列中心同步绘制 `1.5 px` 亮白竖向游标（`::cur`，`corner_radius: 0.0`）与 `12%` 半透明白底高亮带，直观绑定同一逻辑帧的 CPU 提交阶段与 GPU 执行明细。

### 3.2 GPU 异步结果迟到回填的四类选中状态不变量

严格对齐权威规格 §1.3–§1.4，异步 `map_async` 完成回调通过 `harvest_ready_slots()` 回填至历史槽时，界面选中态严格遵循以下四条确定性规则：

| 迟到回填场景 | 触发时序条件 | `prof_selected_frame_no` 与时间线柱条行为 | 底部 `[GPU Passes]` 明细面板行为 |
| :--- | :--- | :--- | :--- |
| **场景 L1：用户恰好冻结在在途 `Pending` 帧 `F`** | 用户点击未完成的 `ProfGpuBar_<F>` 进入 `FrozenInspect`，有效回读在停采宽限内完成 | **`prof_selected_frame_no` 保持 `Some(F)`**，该列由待定短标原地变为彩色柱。 | 回填前显示 `ProfGpuPendingCard`，回填时只替换为 `Frame #F` 的 Pass 表格和 `Span / Sum / Bubble` 指标。 |
| **场景 L2：用户已冻结在较早的已完成帧 `F_old`** | 用户正在检视 `Frame #100`（`Ready`），此时停采前已发出的 `Frame #104, #105` 异步完成回填 | **`prof_selected_frame_no` 严格锁定 `Some(100)` 不动**；右侧边缘 `#104, #105` 柱条静默由 `Pending` 变为实心柱，`latest_completed_frame` 更新为 `105`。 | 表格内容、当前排序列、展开的 Mip 折叠行与垂直滚动偏移 `table_scroll` **100% 纹丝不动**，严禁被迟到回填的 `#105` 抢占刷新。 |
| **场景 L3：实时录制跟随态（`prof_selected_frame_no == None`）** | `LiveRecording` 持续运行：最新帧 `#K` 与 `#K-1` 处于 `Pending`，而 `#K-2` 在本帧首刚完成回填成为最新 `Ready` 帧 | CPU 轨道最右端实时绘制 `#K` 实心柱；GPU 轨道最右端 `1..2` 列绘制 `Pending` 浅青虚线底座，`#K-2` 列原地填满彩色柱。 | **防闪烁锚定规则**：实时跟随态下，`[CPU Call Tree]` 展示 `#K`，而 **`[GPU Passes]` 明细表与 `ProfMod_Gpu` 读数锚定 `latest_completed_frame`（`#K-2`）**，表头右侧标注 `Latest Ready: Frame #<K-2> (async lag: 2f)`，彻底杜绝 `60 Hz` 下闪烁 `Pending / N/A`。 |
| **场景 L4：跨世代或超 `300` 帧窗口迟到丢弃** | 回读完成时 `slot.epoch < current_epoch`（中途点了 `Clear` 或切了 `TargetViewport`），或 `slot.frame_no` 已滑出 `300` 帧左界 | 槽位当场 `unmap()` 回收，`late_discarded_frames += 1`，**当前时间线柱条零改动**。 | 明细表与 `120` 帧统计滑窗 **0 污染**；状态条次级计数器可查看 `Late Discarded: <n>`。 |

只有当前设备、目标及世代匹配、预留令牌有效且原帧仍为 `Pending` 时可回填。以 `F12 → F10` 的出序返回验证，两列分别原位更新，最新就绪帧保持 `F12`。冻结选中 `F10` 时，只在 `F10` 自身完成后替换等待卡，保留已有排序、分组偏好和焦点；焦点所在的等待卡消失时回 `GPU Passes` 页签。窗口淘汰、换场景、Clear 和有效目标切换后返回的数据只计迟到。设备失效或关闭面板立即结算中止。

### 3.3 底部 `[GPU Passes]` 明细区双视图、Mip 聚合与剔除节点展示

当激活 `ProfDetailTab_Gpu` 时，明细区自上而下由三部分构成：

1. **单帧三指标与 `120` 帧分位数摘要条（`ProfGpuSummaryStrip`，高 `22 px`）**：
   - 左侧展示当前检视帧（`GP-UT-02` 映射）：`Frame #<F> · Active Span: <span:.3> ms (<pct:.1>% budget) · Pass Sum: <sum:.3> ms · Bubble: <bubble:.3> ms`（悬停展开完整 `Envelope: <env:.3> ms` 公式说明）；
   - 右侧在最近 `W = 120` 个历史帧内取有有效数据的 `Ready` 样本（`GP-UT-06` Nearest-Rank 映射）：`120f Window (N=<valid>): Mean <mean:.3> · P50 <p50:.3> · P95 <p95:.3> · Max <max:.3> ms · Drop <drop:.1>%`。缺失指标不进入分位数。`Drop` 分母按系统 §2.3 取 `Ready + Dropped`，排除 Pending、未绘制、捕获让位及硬件禁用状态，分母为零显示 `N/A`。
2. **子工具栏开关（`ProfGpuSubBar`，高 `22 px`）**：
   - 视图模式切换：**`ProfGpuView_Table ("Pass Table")`**（默认排序表格） $\leftrightarrow$ **`ProfGpuView_Intervals ("Queue Intervals")`**（相对帧起点 $t_0 = \min s_i$ 的水平硬件 tick 区间甘特条 `[s_i - t_0, e_i - t_0]`，直观呈现 `particle_compute_2d` 与 `lightmap_2d` 的异步并发重叠段及屏障空泡 `gpu_bubble_ms`！）；
   - **`ProfGroupMipsToggle ("[✓] Group Mips")`**（默认开启）：将同帧连续多级 `bloom_pyramid_mip_{0..k-1}` 折叠为可展开父行 `▸ bloom_pyramid (Calls = K, GPU ms = Σ)`，点击行或按 `Enter` 展开查看各级 Mip 子行；
   - **`ProfShowCulledToggle ("[✓] Show Culled")`**：展示被 3D `RenderGraph` 剔除的未执行 Pass（如关闭 SSAO 时的 `ssao_raw`、`ssao_blur`），右侧以灰字胶囊标注 **`Culled (0 queries)`**，不消耗查询槽、不计入 `Share %`。
3. **可排序列头（`ProfGpuColHdr`）与数据行（`ProfGpuPassRow_<i>`）**：
   - 标准 6 列：`Pass Label`（左对齐，配分类圆点） | `Type`（`Render` / `Compute`） | `Calls`（可排序 `ProfGpuSort_Calls`） | `Share %`（有正分母时 `pass_ms / gpu_pass_sum_ms * 100%`，可排序 `ProfGpuSort_Share` [默认降序]） | `GPU ms`（3 位小数，可排序 `ProfGpuSort_Ms`） | `Win P50 / P95 ms`（该 `pass_label` 在 `120` 帧滑窗内的最近秩分位数）。`N/A` 行排在有值行之后，零和时占比为 `N/A`。

---

## 4. 等待回读、样本丢失、不支持／禁用与停采恢复可见反馈总表

下表将权威规格 §1.3.2 与 §3.1 定义的全部非就绪、降级与异常状态一一映射至精确 UI 组件与文案（所有异常态均严禁伪造 `0.000 ms`）：

| 状态类别 | 底层枚举 / 触发条件 | GPU 时间线柱位表现（`corner_radius: 0.0`） | 面板横幅与选中该帧时的 `[GPU Passes]` 明细区可见反馈 | 恢复条件与用户操作 |
| :--- | :--- | :--- | :--- | :--- |
| **1. 等待异步回读**<br/>（`Pending`） | `FrameGpuState::Pending`（槽位处于 `PendingMap`） | 具有全高点击区的 `6 px` 淡青待定短柱 | 跟随态读取 `latest_completed_frame`；选中 Pending 帧显示 `ProfGpuPendingCard`，文案 `Waiting for GPU readback (Frame #K)`。 | 完成后原位回填，UI 不承诺完成帧数。停采时最多收割 3 个宿主渲染 tick。 |
| **2. 4 槽耗尽丢样**<br/>（`SlotExhausted`） | `Dropped(GpuDropReason::SlotExhausted)`（帧首 4 个槽位全在途，`GP-UT-04`） | 柱底绘制 `5 px` 暗灰缺样短标 `pk::DIM` (`#5E5E5E`) | 滑窗 `Drop %` 递增（悬停列出四类明细计数）；选中该帧显示琥珀提示卡：`"⚠ GPU sample skipped (SlotExhausted): all 4 async ring slots were in-flight. Rendering continued without blocking; frame excluded from Mean/P50/P95."`，耗时显示 `N/A`。 | GPU 队列排空任意在途槽后，下一帧自动恢复正常采样（自愈零人工干预）。 |
| **3. 映射中止丢样**<br/>（`ReadbackAborted`） | 当前世代映射失败、关闭面板、设备失效或停采宽限耗尽 | `5 px` 暗琥珀短标 `with_alpha(pk::WARN, 0.55)` | 在仍存续的历史显示 `GPU readback canceled (ReadbackAborted)` 和原因，耗时为 `N/A`。 | 第 3 次收割后，仍未完成的当前世代请求各结算一次。关闭面板或设备失效立即中止。 |
| **4. 硬件计数器异常**<br/>（`AnomalousCounterDelta`） | 已按 `u64` 回绕计算 `Δticks`，结果 `> (1u64 << 62)` 或单 Pass `> 10,000 ms` | `6 px` 珊瑚红告警标 `pk::ERR` (`#F04D58`) | 红框诊断卡 `Invalid GPU timestamp delta (AnomalousCounterDelta)`，耗时 `N/A`，Console 单次去重 `WARN`。 | 单帧隔离，分位数跳过该帧。 |
| **5. 超 `128` Pass 池截断**<br/>（`truncated_passes > 0`） | 单帧活跃 Pass 数 $N > 128$（`GP-UT-05`） | 前 `128` 个 Pass 正常绘制彩色柱，**柱顶加绘 `2 px` 琥珀封顶横条 `pk::WARN`** | 明细表顶部展开琥珀提示条 `ProfTruncatedBanner`：`"⚠ Timestamp pool truncated after 128 passes (<N-128> passes untimed in Frame #K)"`；第 `128..N-1` 行保留 Pass 名称，耗时列标为 `Untimed (>128 cap)` (`N/A`)。 | 合并冗余子 Pass 或开启批处理使单帧活跃 Pass `<= 128` 后横幅自动消失。 |
| **6. 启动标志显式禁用**<br/>（`DisabledByFlag`） | 传入 `--no-gpu-timestamps` 或配置禁用（`GP-05`） | 隐藏空白 GPU 柱图，原位展示精简状态横幅（释放高度给 CPU 图表与调用树） | 左侧 `ProfMod_Gpu` 副标题显示 `"Disabled (Flag)"`；挂载青灰横幅 `ProfDisabledBanner`：`"⊘ GPU Timestamps disabled by --no-gpu-timestamps · 0 GPU queries & 0 KiB allocated · CPU Profiler active"`；全部 GPU 指标显示 `N/A`。 | 移除 `--no-gpu-timestamps` 启动参数重启进程后自动启用硬件采样。 |
| **7. 适配器不支持特性**<br/>（`AdapterFeatureMissing` 及半支持） | 适配器缺失 `Features::TIMESTAMP_QUERY`（`GP-06`），或仅缺 Compute 时间戳 | 全局缺失时同上隐藏空白 GPU 柱图并展示信息条；仅缺 Compute 时正常绘 Render 柱 | • 全局缺失：挂载蓝色信息条 `ProfUnsupportedBanner`：`"ℹ Adapter '<name>' (<backend>) does not support TIMESTAMP_QUERY · 0 KiB allocated · CPU Profiler fully available"`，全部 GPU 值显示 `N/A`。<br/>• 仅缺 Compute 时间戳：RenderPass 正常显示毫秒数，`ComputePass` 行右侧显示徽标 `Unsupported on Backend`（`N/A`）。 | 切换支持硬件时间戳的桌面 Vulkan / DX12 / Metal 适配器（CPU 分析功能在当前设备立即可用）。 |
| **8. 暂停与冻结检视**<br/>（`Paused` / `FrozenInspect`） | 点击 `ProfRecordBtn` 暂停，或点击帧柱／按 `◄ ►` 冻结（`GP-04`） | 暂停停止新增列，冻结保留双轨同帧游标。 | 顶栏显示 `PAUSED` 或 `FROZEN #<F>`。两态均立即停止新帧写查询，既有回读按最多 3 tick 收尾。 | `Record` 或 `Current` 恢复跟随，键盘按 §5.2。 |
| **9. 未采样**<br/>（`NotSampled`） | 所选目标本帧无绘制，或该目标的实际提交让给 Frame Debugger | 保留同帧占位并使用中性短标，与 Dropped 区分。 | `N/A` 并显示 `No target draw` 或 `Frame Debugger capture`。冻结回放没有新实时帧条目。 | 下一个实际绘制且可录制的目标帧自动恢复，这类帧不进入 GPU 分位数和丢样率分母。 |

显式禁用和适配器不支持分别保留可见原因，CPU 时间线、冻结与调用树均可操作。仅 Compute 不支持时保留 Render 数据，并对相关行显示 `Unsupported on Backend`。截断是部分计时，使用独立计数与提示；它与三类整帧 Dropped 各自登记。

---

## 5. 窄矮停靠窗适配（含 `880 × 640` / `h = 180 px`）与全键盘操作

### 5.1 修正 `180 px` 矮栏隐藏表格缺陷与三档响应式断点

> [!IMPORTANT]
> **既有代码缺陷修正必做项**：当前 `profiler_panel.rs` 第 173 行写死 `let show_table = content_h >= 190.0;`。在 `880 × 640` 默认底部停靠高度 **`h = 180 px`** 下，`content_h = 180 - 28 - 1 = 151 px < 190 px`，会导致整个底部 Pass 明细表被隐藏，直接违反权威规格 `GP-08` 验收要求。实现时必须将 `show_table` 阈值下调为 **`content_h >= 128.0`** 并启用紧凑矮栏配比。

| 面板尺寸档位 | 触发尺寸范围 | 左侧 `ProfilerModules` 侧栏 | 右侧双轨图表与底部 `[GPU Passes]` 表格自适应规则 |
| :--- | :--- | :--- | :--- |
| **标准宽敞态** | `w >= 720 px` 且 `h >= 250 px`<br/>（如 `1600×900` / 最大化页签） | 宽 `224 px`，展示 `36 px` 双行模块卡片（含 `CPU Usage`、`GPU Usage`、`Rendering`、`VRAM`、`Physics`、`Audio`）。 | `ProfCpuChartPlot` 与 `ProfGpuChartPlot` 上下分轨完整展开（各含标题、图例与预算线）；底部表格完整显示全部 6 列与摘要条。 |
| **底部紧凑矮栏态**<br/>（对应 **`GP-08`**） | `520 px <= w < 720 px` 或 **`160 px <= h < 250 px`**<br/>（典型：**`880 × 640` 底部停靠 `h = 180 px`**） | 侧栏缩窄至 **`168 px`**，模块卡片压缩为单行 **`22 px`** 紧凑胶囊（`● GPU Usage  1.90ms`），6 个模块总高 `150 px` 零裁切。 | • `ProfilerBar` 高 `28 px`（`ProfDeepToggle` 收入溢出或缩略为 `Deep`，确保 `ProfRecordBtn`、`ProfPrevFrameBtn`、`ProfNextFrameBtn`、`ProfCurrentBtn`、`ProfClearBtn`、`ProfTargetViewportBtn` 100% 完整可见可点）；<br/>• `content_h = 151 px` 精确切分：上方双轨紧凑区 **`64 px`**（CPU 轨 `26 px` + GPU 轨 `26 px` + 共享精简标尺 `12 px`）+ 分割线 `1 px` + 下方明细区 **`86 px`**（`ProfDetailBar` `20 px` + `ProfGpuColHdr` `20 px` + 可滚数据行 `46 px`，同屏清晰呈现 `>= 2` 行完整 Pass 记录并支持滚轮滚动）。 |
| **极窄分屏态** | `w < 520 px`（或极端矮态 `h < 160 px`） | 自动收起左侧独立侧栏，将 `[CPU 4.1ms]` 与 `[GPU 1.90ms]` 胶囊内联嵌入 `ProfDetailBar` 首部。 | 当右侧净宽 `< 460 px` 时，Pass 表格自动隐藏次要列 `Calls` 与 `Win P50/P95`，保留核心 4 列 `Pass Label | Type | Share % | GPU ms`，保证零水平截断、零重叠。 |

`180 px` 为逻辑停靠高度。明细区 `86 px` 的优先级为页签／状态、表头、两条完整数据行。单帧摘要、统计、分组及视图切换可收进同一明细头的 `Details` 浮层。异常帧的原因保留可见，在无行时占用数据区。有效行高度 `≤23 px`，表体独立纵向滚动；侧栏超高时独立滚动。核心按钮热区 `≥20×20 px` 且中心命中，窄栏零横向溢出、零重叠，长 Pass 名省略并支持悬停或聚焦读全名。极端矮态允许在同面板切换时间线和明细，保留锁定帧及键盘位置。

### 5.2 键盘无障碍与快速检视操作（`FocusPanel::Profiler`）

点击 `ProfilerBody` 任意区域将焦点置为 `FocusPanel::Profiler`（当 `state.focused_input == FocusedInput::None` 时生效，不干扰场景与检视器文本输入）：

| 按键 / 组合键 | 触发动作与状态流转 |
| :--- | :--- |
| **`Space`** | 面板空白处或时间线持有焦点时，录制中暂停；暂停／冻结时恢复实时跟随。按钮或选项获焦时，Space／Enter 优先激活该控件。 |
| **`ArrowLeft` / `ArrowRight`** | 在 `300` 帧缓冲内单帧步进 `prof_selected_frame_no`（`-1 / +1`，自动进入 `FrozenInspect`）；按住 **`Shift + ArrowLeft / Right`** 按 `10` 帧快速跨步定位峰值尖刺帧。 |
| **`Home` 或 `Escape`** | 当处于 `FrozenInspect` 且无浮层捕获输入时，等同点击 `ProfCurrentBtn`。打开浮层时，Esc 优先关闭并返焦入口；常态未冻结时不抢占全局 Esc。 |
| **`G` / `C`** | 快速切换底部明细页签：`G` 切至 `[GPU Passes]`（`ProfDetailTab_Gpu`），`C` 切至 `[CPU Call Tree]`（`ProfDetailTab_Cpu`）。 |
| **`ArrowUp` / `ArrowDown` / `Enter`** | 在当前激活的 `[GPU Passes]` 或 `[CPU Call Tree]` 表格内上下移动高亮行并自动滚入视口；在聚合行（如 `bloom_pyramid`）上按 `Enter` 展开／折叠子 Pass。 |
| **`Tab` / `Shift + Tab`** | 按工具栏 → 模块／时间线 → 明细页签 → 子工具栏 → 列头／行的顺序。跳过隐藏和禁用项，浮层打开时在其可操作项间循环。状态回填或调整停靠宽高后，保留仍可见的焦点键；控件被收起时返焦其入口并滚动到可见。 |

---

## 6. 可复现验收与实现后走查清单（映射 `GP-UT-01..06` 与 `GP-01..08`）

下游实现与实现后界面走查按下表逐项核验，严格对应权威规格 §4.1–§4.2 的全部测试场景，并在报告中区分 **无窗口后台自动化检查** 与 **独立 Windows 桌面会话交互复验**：

| 走查编号 | 映射权威规格场景 | 可复现操作与验证步骤 | 界面与数据验收硬判据 | 验证方式分类 |
| :---: | :--- | :--- | :--- | :--- |
| **`GPU-UE-01`** | 架构门禁与自绘细线纪律 | 执行 `python scripts/check-arch.py`；检查 `profiler_panel.rs`、`gpu_profiler_ui.rs`、`headless_gpu_profiler.rs` 行数，核验全部柱条／预算线／游标 `corner_radius` 与按钮子节点 `"::"`。 | `check-arch.py` 退出码 `0` 且零新增行数告警（`profiler_panel.rs < 600` 行，新增模块 `<= 420` 行）；细图元 `corner_radius == 0.0`；按钮子装饰节点 100% 含 `"::"`。 | 后台无窗口门禁 |
| **`GPU-UE-02`** | **`GP-UT-01`** · **`GP-01`**<br/>独立时钟、单位精度与迟到原地回填 | 在 `me-editor --nographics --verify-gpu-profiler <out>` 加载 `lighting-2d-mvp` 跑 `180` 帧。用虚拟源注入 F12 先于 F10 完成，分别锁定 Pending F10 与已就绪旧帧。 | 双轨各自以毫秒绘制，GPU 标注 `ns/tick`。两帧按原号回填，最新就绪仍为 F12。冻结 F10 的等待卡仅在 F10 完成后切换，已就绪旧帧的明细、排序、滚动和焦点保持。 | 后台无窗口回放 + 单测 |
| **`GPU-UE-03`** | **`GP-UT-02`**<br/>重叠区间并集 vs 求和与空泡展示 | 注入或运行含并发 `particle_compute_2d` 与 RenderPass 的帧，核对 `ProfGpuSummaryStrip`、`Share %` 列与 `Queue Intervals` 视图。 | `gpu_frame_span_ms`（如 `3.500 ms`）准确小于等于 `gpu_pass_sum_ms`（`4.000 ms`），`gpu_bubble_ms`（`0.500 ms`）准确显示；全部有效计时行 `Share %` 之和精确等于 **`100.0%`**；区间条直观显示重叠段与间隙。 | 后台无窗口单测／回放 |
| **`GPU-UE-04`** | **`GP-02`**<br/>3D `RenderGraph`、Mip 聚合与剔除 Pass | 加载 `pbr-showcase`，分别在开启与关闭 SSAO 质量档下各采样 `60` 帧；切换 `ProfGroupMipsToggle` 与 `ProfShowCulledToggle`。 | 开启 SSAO 时完整列出 `shadow_*`、`forward_pbr_*`、`ssao_*`、`bloom_*`、`tonemap_*`；`Group Mips` 折叠／展开 `bloom_pyramid (Calls = K)` 准确；关闭 SSAO 时 `ssao_raw / blur` 标为 `Culled (0 queries)` 且不占查询槽。 | 后台无窗口回放 |
| **`GPU-UE-05`** | **`GP-03`**<br/>编辑器自观测隔离与视口切换 | 固定 `Game` 离屏分辨率 `1280×720`，分别在 `1600×900` 与 `880×640` 宿主窗口下采样对比 Pass 列表；点击 `ProfTargetViewportBtn` 切换 `Game <-> Scene`。 | 两档宿主窗口捕获的 `Game` Pass 集合一致，**`0` 条 `me-editor-ui-composite` 壳层 Pass 混入**；切换 `Game <-> Scene` 立即递增 `epoch` 清空旧历史，迟到旧视口槽位零串入（`GP-UT-03`）。 | 后台无窗口回放 |
| **`GPU-UE-06`** | **`GP-04`** · **`GP-UT-03`**<br/>停采、帧步进检视、恢复与 `Clear` | 依次执行 `Live -> 点击 Record 暂停跑 20 帧 -> 点击历史柱条 Frozen -> ◄ / ► 步进 -> 点击 Current 恢复 -> 点击 Clear`。 | `Paused` 与 `Frozen` 后新帧 `query_writes_encoded == 0`，顶栏显示 `⏸ PAUSED` / `❄ FROZEN #<F>`；`◄ / ►` 精确同步双轨白游标与底部双表；`Current` 恢复跟随；`Clear` 后 `late_discarded_frames` 正确吸收在途旧帧且新窗口零残留。 | 后台无窗口回放 |
| **`GPU-UE-07`** | **`GP-UT-04 / 05 / 06`**<br/>丢样、`128` 截断与分位数 | 注入 4 槽耗尽、映射中止、异常 tick、合法回绕、`130` Pass 超限、真实零 Pass 和全无有效计时帧。用 `20 Ready + 2 Pending + 2 Dropped` 验证窗口。 | 三类整帧 Dropped 耗时为 `N/A`，截断帧后 2 项标 `Untimed`；合法回绕的 `Sum / Span / Envelope` 为 `0.0128 / 0.0112 / 0.0112 ms`，按界面精度格式化。仅真实零 Pass 帧总量为零；零和占比 `N/A`。窗口 `P50 = 1.900 ms, P95 = 2.800 ms, Drop = 9.1%`。 | 后台无窗口单测／回放 |
| **`GPU-UE-08`** | **`GP-05`** · **`GP-06`**<br/>`--no-gpu-timestamps` 与不支持降级 | ① 带 `--no-gpu-timestamps` 运行验证；② 模拟 `supports_timestamp_query = false`（及仅缺 Compute 时间戳）运行验证。 | ① 显示 `ProfDisabledBanner`；② 显示 `ProfUnsupportedBanner`；两种模式下 `GpuTimestampRing` 均为 **`0 KiB` 零分配**，全部 GPU 指标显示 `N/A`（JSON 为 `null`），而 CPU 时间线、冻结与调用树 100% 正常工作。 | 后台无窗口回放 |
| **`GPU-UE-09`** | **`GP-07`**<br/>三工况对称交错开销基准 | 执行 `me-player --project assets/lighting-2d-mvp --gpu-profile-report <out>/bench.json --benchmark-overhead` 核对 `A/B/C/B/A` 报告。 | 稳态 `runtime_buffer_creations == 0`、工况 B `query_writes_encoded == 0`；硬件启用态 `direct_profiler_cpu_us` 满足 **`P50 <= 50.0 µs`、`P95 <= 150.0 µs`** 且正常负载 `dropped_slot_exhausted_frames == 0`。 | 后台无窗口基准 |
| **`GPU-UE-10`** | **`GP-08`**<br/>`880×640`（`h = 180 px`）矮栏命中与键盘操作 | 在 `880×640` 布局下打开底部 Profiler（高 `180 px`）检查全部核心控件盒模型与 `hover_name`；测试 `Space`、`ArrowLeft/Right`、`Shift+Arrow`、`G/C`、`Home/Esc` 键盘导航。 | `h = 180 px` 下双轨紧凑图与底部 `[GPU Passes]` 列头及数据行同屏可见，**零隐藏、零重叠、零越界**，`ProfRecordBtn`、`ProfTargetViewportBtn`、`ProfMod_Gpu` 与列头 100% 可点击；键盘帧步进与停采恢复准确无误。 | 后台无窗口几何断言 + **独立桌面复验连续键鼠检视手感** |

> [!NOTE]
> **验证产物零残留要求**：所有 `--verify-gpu-profiler` 与 `--gpu-profile-report` 产出的临时 JSON、日志与离屏快照必须写入 `tmp/docs-artifacts/testing-batches/gpu-profiler-live/` 并在脚本 `finally` 中自动清理大图与临时目录；严禁将性能采样 JSON 或运行截图写入或提交至 `docs/`。

**交接断言**。`task_35205c5e` 记录同帧键、出序与跨世代回调、停采后的每 tick 轮询数及零新查询，覆盖第 3 tick 后中止、Clear、目标回退和设备失效。交替触发实时采样与 Frame Debugger，记录 `NotSampled` 占位和零双写，确认旧冻结帧保持，下一可录制帧恢复。显式禁用／全局不支持走零分配、零查询／解析／复制／映射／轮询，另测仅缺 Compute 时保留 Render 行。`task_87127957` 用同指纹候选复核 `880×640 / 180 px` 的真实停靠、双轨与两行 Pass 同屏、中心命中、遮挡、键盘焦点环及 Esc 优先返焦，记录实际 DPI 和逻辑尺寸。

### 6.1 固定候选走查回填（task_87127957）

复用 QA 冻结 Windows x64 Release Editor `target/gpu-profiler-release-0bab626/bin/me-editor.exe`。候选源码 `0bab626`，SHA-256 `fe392f6b4a98c15bf9a779cb8dbabf9b26ebfd63c2de18319b464c4a4f473adf`。`--engine-info` 退出 `0`，身份字符串与候选清单一致。无窗口验证沿用 QA 检出中的 `lighting-2d-mvp` 和 `pbr-showcase`，两套资产目录与候选提交无差异。受管队列中执行 `crew-build -- <Editor> --nographics --verify-gpu-profiler <证据目录>`，硬件档 8 项通过。追加 `--no-gpu-timestamps`，禁用档 1 项通过。两次均退出 `0`，设备为 AMD Radeon RX 6800 XT／Vulkan。[候选与证据索引][gpu-live-visual-index] · [QA 整单回执][gpu-live-visual-qa]

| 用例 | 同候选后台判定与操作 | 原生未执行项 |
| --- | --- | --- |
| GPU-UE-02／06 · GP-UT-01／GP-04 | 后台点击已就绪 GPU 柱，CPU／GPU 以同一个帧号冻结。`848593e` 的 UI 逻辑单测注入 F12 先于 F10 完成，F10 在原位置回填，双轨游标对齐，排序、焦点和滚动保留。到 `0bab626` 的 Editor 源码无差异。候选的 GP-UT-01 另验证乱序 GPU 回读归入原帧。 | 分别点击真实 CPU／GPU 柱验证同帧选择、Pending 原地回填和旧冻结帧无闪动。 |
| GPU-UE-06 · GP-04 | 后台执行 Record 暂停 20 帧，再点历史柱、Prev、Next、Current、Clear。暂停与冻结无新增查询写入，步进恢复到准确帧，F399 向前至 F398，再回到 F399。Current 恢复写入，Clear 使 epoch 从 17 变为 18，历史只含新 epoch。 | 实际按钮、键盘、双轨游标与两张明细表联动。 |
| GPU-UE-05 · GP-03 | `1600×900` 与 `880×640` 离屏宿主内的 `1280×720` Game Pass 序列一致，均无 Editor 合成 Pass。隐藏／恢复 Game 后自动回退／恢复，选 Scene 时旧 Game 帧不串入。 | 原生停靠、视口菜单输入和 Game／Scene 回切。 |
| GPU-UE-08 · GP-05 | 传入 `--no-gpu-timestamps`，断言禁用横幅显示 `N/A` 与 `0 KiB`，GPU 指标为 `null`、零查询和零缓冲，CPU 保留 12 帧且可冻结在 F11 查看调用树。 | 独立启动后的实际显示、焦点及 CPU 条目命中。 |
| GPU-UE-10 · GP-08 | 离屏 `880×640`、底栏 `180 px` 下双轨、列头和两行 Pass 均在可见区。Record、目标按钮、GPU Usage 和耗时列头中心命中。Left／Right、C／G、Esc 返焦、Home 跟随的后台事件均通过。 | 实际 `880×640` 客户区与 DPI、调整停靠高度、真实键鼠连续检视与滚轮。 |
| Frame Debugger · GP-04-FD | 对 Game 触发 F453 捕获时实时轨生成空 Pass 占位 `NotSampled(FrameDebuggerCapture)`，新增实时查询写入为 0。冻结重放维持输出，切到 Scene 继续实时采样时原冻结报告与预览 RGBA 一致。关闭 Frame Debugger 并切回 Game 后，F479 已恢复采样。 | 实际同目标触发、实时空栏可见状态、冻结预览与关闭后的恢复。 |

#### 原生补测条件

后台结果已签收。待可使用交互式 Windows 桌面人工走查时恢复本单。复用上文 SHA-256 匹配的 `0bab626` Release Editor，从 QA 检出复制同源 `lighting-2d-mvp` 隔离工程。保留常规启动和带 `--no-gpu-timestamps` 启动的实际参数记录。

每轮记录 Editor 指纹、实际 `880×640` 客户区像素尺寸、窗口所在屏幕 DPI 与缩放比例、Profiler 停靠栏实测逻辑高度，目标为 `180 px`。按 §5.2 与上表使用真实键鼠逐项取证。

1. 分别点 CPU／GPU 柱，记录选中帧号、双轨游标与 CPU 调用树／GPU Pass 明细对应关系。记录 Pending 帧回填前后的选帧和明细。若现场未捕获 Pending，登记该项未执行及原因。
2. 依次验证 Pause、历史帧 Frozen、Prev／Next、Current 和 Clear，记录前后状态与帧号。切换 `Game → Scene → Game`，检查旧目标明细是否串入。窄栏同时记录两行 Pass 的可见性、中心命中、滚动和 Esc 返焦。
3. 带 `--no-gpu-timestamps` 独立重启，记录禁用横幅、GPU `N/A` 与 CPU 调用树仍可检视。常规启动下让 Profiler 与 Frame Debugger 同以 Game 为目标，记录捕获帧的实时空栏、冻结报告与预览，再记录关闭后恢复采样的首个可见帧。

原生状态为未执行，实际尺寸和 DPI 留空。补测时按用例登记操作、实测判定和截图或录屏路径，产物写入 `tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_87127957/`。

[gpu-live-visual-index]: ../../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_87127957/evidence-index.json
[gpu-live-visual-qa]: ../../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/controlled-gp07-0bab626/receipt.json
