# 2D GPU Compute 粒子后端配置、运行预览与回退诊断界面 UE 规格

- **关联任务**：`task_0536329f`（设计粒子后端配置与回退反馈）
- **上游技术规格**：[particles-2d-gpu.md](particles-2d-gpu.md)（`task_25b623e0`，Phase 3C）
- **前置视觉基线**：[particles-2d-ue.md](particles-2d-ue.md) · [particles-2d.md](particles-2d.md) · [frame-debugger-ue.md](frame-debugger-ue.md)
- **对齐源码基线**：`crates/me-editor/src/{inspector_particle_2d.rs, inspector_particle_2d_ui.rs, particle_preview.rs, particle_preview_ui.rs, viewport_tabs.rs, console_panel.rs, frame_debugger_panel.rs}`

---

## 1. 设计目标、现有面板接入与模块拆分契约

### 1.1 核心交互原则

1. **严格区分「作者配置后端」与「实际运行后端」**：`ParticleSystem2D.simulation_backend`（`Cpu | GpuCompute | Auto`）属于持久化的场景作者意图；运行时因 `Auto` 阈值（`< 512`）、硬件不支持、超出 `72 MiB` 缓冲预算、超出 `256` 发射器槽位或 `--particle-backend` 命令行覆盖产生的实际执行路径（`Effective Backend`）属于瞬态运行状态，**严禁因运行期回退或 CLI 覆盖反向改写作者字段、污染 `scene_dirty` 或产生撤销记录**。
2. **旧场景 100% 零回归与全属性对等**：历史未声明 `simulation_backend` 的场景默认显示并运行在 `CPU`（GPU 缓冲池保持 `0 B`）；切换 `CPU / GPU Compute / Auto` 时，既有 `Main`、`Emission`、`Shape & Motion`、`Appearance & Lifetime`（含 32 键曲线／渐变）与 `Rendering` 全部字段保持 100% 可编辑与行为对等，禁止因切至 `GPU Compute` 隐藏或禁用任何既有作者参数。
3. **非阻塞异步遥测与确定性预览复位**：窗口实时预览／Play 通过 3 槽环形 `map_async` 非阻塞读取统计摘要（主渲染链 `0` 同步等待）；编辑态修改后端配置或触发影响 `Auto` 路由的容量阈值变化时，独立预览立即递增世代号复位至 `Ready · F0` 并安全废弃在途回读。

### 1.2 单文件 `<= 600` 行架构门禁拆分方案（`scripts/check-arch.py`）

当前 `crates/me-editor/src/inspector_particle_2d.rs` 已达 `494` 行，`viewport_tabs.rs`、`state.rs` 与 `scene_ops.rs` 已触及软上限。新增 GPU 后端配置与回退反馈必须按以下独立模块落位：

| 模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/inspector_particle_2d_backend.rs` | `<= 240` 行 | 新增子模块：封装 `BackendStatusView`（配置值 vs 实际值）、五类 `FallbackReason` 诊断卡、72 MiB 预算水位条及 Console 去重定位逻辑，保持 `inspector_particle_2d.rs <= 530` 行、`inspector_particle_2d_ui.rs <= 380` 行。 |
| `crates/me-editor/src/particle_preview.rs` & `particle_preview_ui.rs` | 各 `<= 360` 行 | 接入预览会话实际后端解析、后端变更 `generation` 复位、异步统计槽回读状态及右下角／底部停靠条紧凑后端徽章。 |
| `crates/me-editor/src/viewport_tabs/game_stats.rs` & `frame_debugger_panel.rs` | 各 `<= 300` 行 | 在 `GameStatsOverlay` 增补双后端活粒子与 GPU 池字节读数；在 `Frame Debugger` 标注 `OrderedParticleIndirect (draw_indirect)` 事件。 |
| `crates/me-editor/src/headless_particles_2d_gpu.rs` | `<= 420` 行 | 承载 `--nographics --verify-particles-2d-gpu <dir>`，执行 `PGPU-01 ~ PGPU-10` 离屏 UI 布局、回退注入、预览复位与双端计数像素校验。 |

### 1.3 自绘 UI 两项强制渲染铁律

1. **装饰子节点 `"::"` 零死区冒泡**：所有新增选择器、状态胶囊与诊断修复按钮内部的子文本和图标节点，命名必须包含 `"::"`（例如 `Particle2DBackend::label`、`Particle2DBackendRuntime::badge`、`Particle2DFixSwitchCpu::text`），确保 `resolve_hit` 点击穿过装饰子节点准确命中交互父控件。
2. **细进度条与水位线 `corner_radius: 0.0` 防片元丢弃**：`ParticlePreviewTimeline::Range / Elapsed`（高 `3.0 px`）及新增的 GPU 粒子缓冲池水位条 `Particle2DGpuPoolBar::track / fill`（高 `4.0 px`）必须显式设置 `corner_radius: 0.0`，严禁沿用 `UiStyle::default()` 的 `6.0` 圆角导致 SDF 着色器丢弃细长片元。

---

## 2. Inspector 后端配置、配置值与实际运行后端区分规范

### 2.1 面板布局与折叠态速览徽章

在既有 `Particle System 2D` 组件面板中，保持六大折叠结构不变，通过**组件头速览胶囊 + `Rendering` 分组首部双行对照**呈现后端状态：

```text
▾ [✓] Particle System 2D                  [GPU · 4K]  ⋮
  ▸ Main
  ▸ Emission
  ▸ Shape & Motion
  ▸ Appearance & Lifetime
  ▾ Rendering
      Simulation Backend   [ GPU Compute             ▾ ]
      Effective Runtime    [● GPU Compute]  Pool 0.7 / 72.0 MiB (Tier 4K)
      Sprite               [▣ spark_sheet / flare #1 ▾ ]
                           [ Ping ]
      Sorting Layer        [ Default                 ▾ ]
      Order in Layer       [ 0                         ]
      Sort Mode            [ Oldest First            ▾ ]
      Blend                [ Additive                ▾ ]
```

- **组件标题栏右侧速览徽章（`Particle2DFoldComponent::backend_badge`）**：即使 `Rendering` 分组处于默认折叠态，美术与策划也可在组件标题栏 `[⋮]` 菜单左侧直接看到紧凑只读胶囊（`CPU` / `GPU` / `Auto→GPU` / `Auto→CPU` / `GPU→CPU !`），当发生非预期回退时胶囊切为琥珀色 `pk::WARN`，点击胶囊自动展开 `Particle2DFoldRendering` 并滚动至诊断卡。

### 2.2 字段规格与固定 Widget ID 全表

| 位置 | 字段标签 | 固定 Widget ID | 控件类型与选项 | 读写与锁定规则 |
| --- | --- | --- | --- | --- |
| 组件标题栏 | 后端速览胶囊 | `Particle2DFoldComponent::backend_badge` | 只读状态胶囊（点击展开 `Rendering`） | 全时段可见（含 Edit、Play、Pause 与参数修复态）。 |
| `Rendering` 第 1 行 | `Simulation Backend` | `Particle2DBackend` | 下拉选择器（`OpenMenu::CanvasPicker`）：<br/>`0`: `CPU`<br/>`1`: `GPU Compute`<br/>`2`: `Auto` | 绑定 `ParticleSystem2D.simulation_backend`。默认 `CPU`。Edit 合法态与 `Repair Parameters` 草稿态可编辑；全局 `Play / Pause` 期间锁定只读（`WidgetKind::Panel`）。 |
| `Rendering` 第 2 行 | `Effective Runtime` | `Particle2DBackendRuntime` | 只读状态行（含 `::badge` 胶囊与 `::summary` 文本） | 实时读取当前活跃会话（Play 优先，否则取 Scene 独立预览会话；尚未创建会话时按静态能力预判）的实际后端与分级池档位。 |
| `Rendering` 动态子区 | 预算水位条 | `Particle2DGpuPoolBar` | `4 px` 高进度条（`corner_radius: 0.0`）+ 等宽读数 | 仅当 `Effective == GpuCompute` 或发生 `BufferBudgetExceeded` 时显示：`Pool <used_mib:.1> / 72.0 MiB · Tier <4K|16K|64K|256K> · Slots <k>/256`。 |
| `Rendering` 动态子区 | 回退／覆盖诊断卡 | `Particle2DFallbackCard` | 结构化多行提示卡 + 可选快捷动作按钮 | 仅当发生回退、`Auto` 路由说明或 `--particle-backend` CLI 覆盖时显示（详见 §2.3 与 §3.1）。 |

### 2.3 「作者配置值」与「实际运行后端」七态对照真值表

| 序号 | 作者配置 `simulation_backend` | 运行时条件 | `Particle2DBackend` 显示值 | `Particle2DBackendRuntime` 徽章与摘要文案 | 视觉色板 |
| :---: | --- | --- | --- | --- | --- |
| **1** | `Cpu`（旧场景默认） | 常规运行 | `CPU` | `[CPU]` · `Deterministic CPU kernel · 0 B GPU pool` | 中性灰蓝 `pk::TEXT` |
| **2** | `GpuCompute` | 硬件与预算满足 | `GPU Compute` | `[GPU Compute]` · `Active · Tier <4K..256K> (<X.X> / 72.0 MiB)` | 亮青 `pk::IC_CANVAS` |
| **3** | `GpuCompute` | 触发四类异常回退之一（见 §3.1） | **`GPU Compute`（保持原值不变）** | `[GPU → CPU Fallback]` · `Running on CPU · <FallbackSummary>` | 琥珀告警 `pk::WARN` |
| **4** | `Auto` | `max_particles >= 512` 且硬件／预算满足 | `Auto` | `[Auto → GPU]` · `Max Particles >= 512 · Tier <4K..256K>` | 亮青 `pk::IC_CANVAS` |
| **5** | `Auto` | `max_particles < 512`（`AutoSmallThreshold`） | `Auto` | `[Auto → CPU]` · `Below 512-particle GPU threshold (saves dispatch overhead)` | 次级灰 `pk::MUTED`（**非警告**） |
| **6** | `Auto` | `max_particles >= 512` 但设备不支持 Compute 或池满 | `Auto` | `[Auto → CPU]` · `Compute unavailable or pool full · using CPU` | 蓝灰提示（`Info`） |
| **7** | 任意值 | 启动传入 `--particle-backend force-cpu\|force-gpu` | **保持原作者值不变** | `[CLI Override: CPU\|GPU]` · `Forced by --particle-backend (scene value preserved)` | 品红强调 `pk::PINK` |

### 2.4 单事务撤销、旧场景兼容与保存重开契约

1. **单笔原子撤销**：在下拉菜单选择 `CanvasPick_Particle2DBackend_{0|1|2}` 时，若新枚举与当前作者值相同则无操作（不标脏、不写历史、不断预览）；若值改变，提交单笔 `TransactionBatch`（标签 `"Change Particle Simulation Backend"`），`Ctrl+Z` 与 `Ctrl+Y` 一步往返切换并同步刷新组件头胶囊与 Scene 预览状态。
2. **`Reset` 组件菜单对齐**：点击 `Particle2DReset` 将 `simulation_backend` 一并重置回默认值 `Cpu`（记 1 笔事务）。
3. **历史归档零改动与显式保存**：
   - 打开未包含 `simulation_backend` 键的历史 `.mscene.ron` 或旧版 `.mscene.bin` 时，`#[serde(default)]` 自动反序列化为 `ParticleSimulationBackend::Cpu`，GPU 粒子缓冲池保持 **严格 `0 B` 分配**，只读打开绝不置位 `scene_dirty`；
   - 显式执行 `Ctrl+S` 保存后重开（及二进制归档往返），精确还原 `Cpu / GpuCompute / Auto` 作者值，且 `.mscene.ron.meta` 侧车 `AssetGuid` 与原字节保持 100% 不变。

---

## 3. 五类回退与设备异常诊断反馈、恢复引导及 Console 联动

### 3.1 自动回退与运行异常视觉反馈矩阵

任何硬件能力缺失、显存超限或着色器异常均透明降级至 `me-vfx` CPU 内核继续确定性模拟，**严禁弹出模态报错窗、黑屏、丢失粒子或中断帧率**：

| 原因码 / 异常类型 | 触发条件 | Inspector 诊断卡文案（`Particle2DFallbackCard`）与可选动作 | Console 日志级别、去重键与定位行为 |
| --- | --- | --- | --- |
| **`CapabilityUnsupported`** | 缺少 `COMPUTE_SHADERS`、`INDIRECT_EXECUTION`，或 Workgroup／Storage 硬件限额不足 | 琥珀边框卡：`GPU Compute unsupported on <AdapterName> (<MissingCap>). Falling back to CPU.`<br/>可选按钮：`Particle2DFixSwitchCpu`（`[Set Authored Backend to CPU]`，单步 Undo；不点则保留 `GPU Compute` 供高配目标机使用）。 | **进程级 `1` 次 `WARN`**：`Particle2D GPU unavailable on <adapter>: <missing> -> fallback=Cpu` |
| **`PipelineUnavailable`** | WGSL Compute 管线编译或 `ErrorScope::Validation` 校验失败 | 琥珀边框卡：`GPU particle pipeline validation failed. Running safely on CPU.` | **进程级 `1` 次 `WARN`**（附首条设备校验摘要），自动销毁半初始化管线对象。 |
| **`EmitterSlotLimitExceeded`** | 单会话活跃 GPU 发射器超过 `MAX_GPU_EMITTERS (256)` | 琥珀边框卡：`GPU emitter limit reached (256 / 256 active in scene preorder). This emitter runs on CPU until an earlier slot stops.`<br/>可选按钮：`Particle2DFixUseAuto`（`[Switch to Auto]`）。 | **按 `(session_gen, entity)` 去重 `1` 次 `WARN`**；前 `256` 个发射器保持 `GpuCompute` 不受影响，槽位释放后新会话自动恢复。 |
| **`BufferBudgetExceeded`** | 请求扩容超出 `72 MiB` 护栏或设备 `max_storage_buffer_binding_size`／OOM | 琥珀边框卡 + 满额水位条：`GPU particle buffer budget exceeded (requesting +<req_mib:.1> MiB over 72.0 MiB cap). Emitter running on CPU.`<br/>引导提示：`Reduce Max Particles or set Simulation Backend to Auto / CPU.` | **按 `(session_gen, entity)` 去重 `1` 次 `WARN`**；已分配发射器继续运行在 GPU，调小 `Max Particles` 后自动清除告警并恢复 `GpuCompute`。 |
| **`AutoSmallThreshold`** | `simulation_backend == Auto` 且 `max_particles < 512` | 无告警边框，仅渲染次级说明行：`Particle2D::note-autoSmall`：`Auto mode uses CPU below 512 Max Particles. Increase Max Particles >= 512 to use GPU Compute.` | **Console 零警告**（仅 `DEBUG`／无头报告记 `fallback=auto_small`）。 |
| **`DeviceLost`** | 运行期捕获 `wgpu` 设备丢失并重建 | 状态栏与预览条瞬态提示：`GPU device recovered · Particle session restarted from F0 (Seed <seed>).` | **每次恢复记 `1` 条 `INFO`**，清空旧缓冲池并以原解析 `seed` 从 `F0` 重建。 |

### 3.2 Console 告警去重与一键点击定位

- 在 `Console` 面板中，所有按发射器实体输出的粒子回退 `WARN`（`EmitterSlotLimitExceeded`、`BufferBudgetExceeded`）及非法作者参数 `WARN`（`Invalid particle settings`）均附带源实体句柄元数据。
- 用户双击或点击该日志行的定位动作时：自动在 `Hierarchy` 选中该发射器实体、将焦点切至 `FocusPanel::Inspector`、展开 `Particle2DFoldComponent` 与对应分组（后端回退展开 `Particle2DFoldRendering`，参数错误展开首错所在分组），确保多发射器大场景（如 `Scale100k` 10 发射器或 257+ 发射器场景）1 秒定位受限节点。

---

## 4. Scene 独立播控预览复位、异步回读、Play/Stop 与跨面板协同

### 4.1 后端切换与参数变更的预览复位契约

| 编辑动作 | `ParticlePreview` 状态转移与 GPU 资源行为 |
| --- | --- |
| 在 `Playing / Paused / Finished / Seeking` 态切换 `Particle2DBackend`（如 `CPU -> GPU Compute`） | `Target::same_inputs` 判定 `config` 变更 → 立即调用 `reset()` 将 `generation` 递增 `1`、销毁旧预览状态与 GPU 预览槽、废弃在途 `Replay` 与未完成 `map_async` 回调 → 预览条回到 **`Ready · F0 · 0.0 ms`**，画面清空旧粒子且不自动起播。 |
| 在 `Auto` 模式下修改 `Max Particles`（例如从 `256` 改为 `1024`，跨越 `512` 阈值） | 同样触发 `config` 变更复位至 **`Ready · F0`**，状态徽章即时从 `[Auto → CPU]` 更新为 `[Auto → GPU]`。 |
| 点击预览条 `[Play]` 或 `[Step]` | 按当前实际解析后端创建新预览会话（`RandomOnPlay` 抽取一次本会话 `seed`），`F0` 为空，`Step` 精确推进至 `F1` 暂停。 |
| 点击预览条 `[Restart]` | **保留**已分配 GPU 缓冲切片与当前预览会话 `seed`，将子步计数、发射相位与存活槽清零复位至 `F0` 并暂停，避免频繁重分配显存。 |
| 切换选中至普通非粒子实体、隐藏／禁用发射器或切换场景 | 立即释放预览会话占用的 GPU 发射器槽位；若会话内已无任何活跃 `GpuCompute` 发射器，GPU 粒子缓冲池按契约归零（`0 B`）。 |

### 4.2 Scene `Particle Preview` 浮窗后端指示与异步统计回读

在既有 [particle_preview_ui.rs](../../crates/me-editor/src/particle_preview_ui.rs) 布局基础上，保持控件层级与快捷键不变，扩展状态行与统计详情：

```text
┌ Particle Preview · GpuTest_Emitter ────────────── [▾] ┐
│ Playing · F3 · 50.0 ms · [GPU]                        │
│ [Pause] [Step] [Restart]                              │
│ F0 ────────●────────────────────── F10   Go to [F3  ] │
│ Seed 7 · Alive 3/3 · Dropped 3                        │
│ Requested 6 · Spawned 3 · Expired 0 · Pool 0.7 MiB    │  <-- 展开 Details [▴] 可见
└───────────────────────────────────────────────────────┘
```

1. **状态行紧凑后端后缀（`ParticlePreview::Status0`）**：
   - 在原 `"{state} · {ms:.1} ms"` 后追加当前实际后端短标：`· [CPU]`、`· [GPU]`、`· [Auto→GPU]`、`· [Auto→CPU]` 或回退态 `· [GPU→CPU !]`；
   - 当发生异常回退时，`ParticlePreview::Diagnostic0` 行以琥珀色 `pk::WARN` 显示精简回退原因（如 `!  GPU budget exceeded (72 MiB cap) · using CPU`）。
2. **3 槽环形异步 `map_async` 回读的无闪烁呈现规则**：
   - **实时 `Playing` 窗口帧**：读取最近一帧已完成映射的 `12 KiB` 统计槽并校验 `session_generation`；在刚起播首帧异步映射尚未就绪的 `1~2` 个渲染帧内，`Counts` 显示上一有效步（初态为 `0/Max`）而不阻塞主线程；
   - **`Paused`、`Step`、`Seeking` 完成帧与 `--nographics` 验收帧**：静止帧在异步槽落定后恒定显示目标固定步 `F` 的 **100% 精确整数计数**（与 CPU 后端在 `requested / spawned / expired / dropped_capacity / alive / quads` 上逐帧 `Δ == 0`）。
3. **跨度 `> 240` 步的 `Timeline Scrub` 重放**：
   - 目标步 `<= 240` 时直接在当前实际后端同步推进；目标步 `> 240`（最高 `F18000`）时进入 `Playback::Seeking(target)`，界面保持显示最近已完成画面与 `F<done> · Seeking F<target>`，每帧分段推进且校验 `(generation, sequence)`；拖拽途中按 `Esc` 立即丢弃未完成任务并无损还原拖拽前快照。

### 4.3 全局 `Play / Pause / Step / Stop` 与跨面板遥测联动

1. **全局运行与停止释放**：
   - 点击顶栏 `Play`：Scene 独立预览挂起（显示 `Scene Preview suspended · Use main toolbar`），运行世界按场景层级先序统一调度 CPU 与 GPU 发射器；
   - 点击顶栏 `Pause` / `Step`：冻结全部 CPU 与 GPU 粒子子步；每按一次顶栏 `Step`，整个应用精确执行 **1 次** `fixed_dt` 子步（同时兼容默认 `1/60 s` 与高频 `1/240 s`）；
   - 点击顶栏 `Stop`：**同帧销毁 Play 会话占用的全部 GPU 粒子缓冲池**（显存立即回落至 `0 B` 或仅保留挂起预览所需档位），完整还原作者态组件参数、`scene_dirty`、Undo 栈及挂起的 Scene 预览步数与种子。
2. **`Game Stats` 与 `Frame Debugger` 一致性**：
   - 开启 `GameStatsBtn` 时，`GameStatsOverlay` 新增／更新粒子统计行：`Particles 2D: <alive> (<gpu_n> GPU / <cpu_n> CPU · <mib:.1> MiB)`；
   - 打开 `Frame Debugger (Ctrl+8)` 捕获含活跃 GPU 粒子的帧时，世界 2D `RenderPass` 事件树清晰显示按画家序穿插的 `OrderedParticleIndirect` 绘制事件（右栏状态卡展示源发射器实体名、`ParticleBlendMode::{Alpha, Additive}`、`DrawIndirectArgs` 缓冲偏移及 Pass 级 GPU 硬件耗时；当无活跃 GPU 粒子时零间接绘制事件）。

---

## 5. 多档窗口与 `200 px` 极限窄栏自适应及可复现走查清单

### 5.1 三级响应式宽度断点规范

沿用 [particles-2d-ue.md §4](particles-2d-ue.md) 与现有 `Form` / `Density` 断点，确保在 `1600×900`、`1024×720`、`880×640` 最小窗口及手动收窄至 **`200 px`** 的极限侧栏下零横向越界、零控件重叠：

| 可用内容宽度 `w` | Inspector `Rendering` 后端区表现 | Scene `Particle Preview` 表现 |
| --- | --- | --- |
| **`w >= 300 px`**<br/>（如 `1600×900` 标准窗） | `Simulation Backend` 左标签（`120 px`）+ 右下拉框同行；`Effective Runtime` 胶囊与缓冲池摘要同行显示。 | `Density::Wide`：右下角悬浮面板（宽 `<= 378 px`），显示文字按钮 `[Play/Pause] [Step] [Restart]`、`Go to Step` 标签与完整后端后缀 `· [GPU]`。 |
| **`260 px <= w < 300 px`**<br/>（如 `1024×720` 紧凑窗） | `"Simulation Backend"` 与 `"Effective Runtime"` 标签自动置顶独占一行，下拉框与状态胶囊占满 `100%` 行宽；回退诊断卡按词折行。 | `Density::Icons`：播控切换为 `23×23 px` 图标钮（悬停／键盘聚焦弹出 `ParticlePreview::Tooltip`），隐藏 `"Go to Step"` 前缀标签保留 `63 px` 步数输入框。 |
| **`200 px <= w < 260 px`**<br/>（`880×640` 窄窗／`200 px` 极窄栏） | 全部属性、状态胶囊、预算水位条与快捷修复按钮（如 `[Set Authored Backend to CPU]`）改为全宽单列堆叠（每个可交互框宽 `>= 160 px`，数值对拆分为独立上下行 `>= 84 px`）；组件标题栏胶囊缩写为 `[G]` / `[C]` / `[A]` / `[G!]` 并配完整 Tooltip。 | `Density::Docked`（或视口高不足时）：自动转为 `Scene` 画布正下方的停靠专用行（宽 `= scene_width`，`corner_radius: 0.0`，绝不遮挡视口中央粒子与工具条）；默认仅展开状态行、图标播控行与时间轴行，将 `Seed / Counts / Pool MiB` 收纳进 `Details [▾]` 折叠区。 |

### 5.2 后台无窗口端到端走查命令

> [!IMPORTANT]
> 所有验证工程副本、日志与抓图统一输出至 `tmp/docs-artifacts/testing-batches/particles-2d-gpu/`，严禁向 `docs/` 写入任何截图、JSON 或临时快照；批次验收结束后及时回收临时构建产物与大体积抓图。

```powershell
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/particles-2d-gpu' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
npm run check:asset-meta

cargo build --locked --offline --release -p me-editor -p me-player
Get-FileHash -Algorithm SHA256 .\target\release\me-editor.exe, .\target\release\me-player.exe |
    Tee-Object -FilePath "$proof/hashes.txt"

# 1. 执行 Editor GPU 粒子 Inspector、预览复位、故障注入回退、10 次重载与 200px 窄栏全链路验证
.\target\release\me-editor.exe --nographics --verify-particles-2d-gpu "$proof/editor" 2>&1 |
    Tee-Object -FilePath "$proof/editor-verify.log"

# 2. 执行 Player 双后端对称计数/像素（DualParity F0..F10）、混合排序（BlendAndSortGpu F2）与十万级容量（Scale100k F2）复验
$project = "$proof/editor/project"
foreach ($f in 0, 1, 2, 3, 4, 5, 6, 10) {
    .\target\release\me-player.exe --project $project --scene assets/particles-2d-gpu/scenes/DualParity.mscene.ron `
        --width 320 --height 180 --frames $f --headless-capture "$proof/dual-f$f.png" 2>&1 |
        Tee-Object -FilePath "$proof/dual-f$f.log"
}
.\target\release\me-player.exe --project $project --scene assets/particles-2d-gpu/scenes/BlendAndSortGpu.mscene.ron `
    --width 320 --height 180 --frames 2 --headless-capture "$proof/blend-gpu-f2.png" 2>&1 |
    Tee-Object -FilePath "$proof/blend-gpu-f2.log"
```

### 5.3 实现后界面走查逐项检查表（`PGPU-01 ~ PGPU-10`）

| 编号 | 走查维度 | 操作与复现场景 | 通过判据 |
| :---: | --- | --- | --- |
| **`PGPU-01`** | 架构门禁与自绘规范 | 运行 `python scripts/check-arch.py`；检查新增控件子节点命名与细条圆角。 | 全部新增与修改文件符合行数预算（退出码 `0`）；按钮／胶囊子标签均带 `"::"` 中心与边缘点击零死区；`Particle2DGpuPoolBar` 与时间轴细条显式 `corner_radius: 0.0`。 |
| **`PGPU-02`** | 配置值与实际后端严格隔离 | 在 `DualParity.mscene.ron` 分别选中 `CpuRef_Emitter`（`Cpu`）、`GpuTest_Emitter`（`GpuCompute`）与 `AutoSmall_Probe`（`Auto`, `max=64`）；再以 `--particle-backend force-cpu` 启动核对。 | `Particle2DBackend` 始终显示场景作者值（`CPU` / `GPU Compute` / `Auto`）；`Particle2DBackendRuntime` 分别准确显示 `[CPU]`、`[GPU Compute]`、`[Auto → CPU]`（无警告）与 `[CLI Override: CPU]`，且 `scene_dirty == false`。 |
| **`PGPU-03`** | 切换后端预览复位与单步撤销 | 将 `CpuRef_Emitter` 预览播放至 `F3`（`Alive 3/3`），在 Inspector 将 `Simulation Backend` 切为 `GPU Compute`，随后执行 `Ctrl+Z` 与 `Ctrl+Y`。 | 切换瞬间 Scene 预览递增 `generation` 回到 `Ready · F0 · 0.0 ms` 并清空旧画面；`Ctrl+Z` 单步恢复 `CPU`、`Ctrl+Y` 恢复 `GPU Compute`，每次切换均安全回到 `Ready · F0`。 |
| **`PGPU-04`** | 双后端同屏计数与像素对等 | 运行 `DualParity.mscene.ron` 的 `F0, F1, F2, F3, F4, F5, F6, F10` 单步序列并比对左右半场像素列（`X=100` vs `X=220`）。 | `CpuRef` 与 `GpuTest` 在 8 个采样帧的 `requested / spawned / expired / dropped_capacity / alive / quads / ordinal` **100% 精确相等**（`F6` 存活序号均为 `7`），左右列内部像素每通道差 `<= ±1`。 |
| **`PGPU-05`** | 硬件不支持与预算超限无损回退 | 注入模拟 `COMPUTE_SHADERS = false` 与 `16 KiB` 极小预算加载 `DualParity.mscene.ron` 运行至 `F4`。 | `GpuTest_Emitter` 自动报告 `actual_backend=Cpu` 与 `CapabilityUnsupported` / `BufferBudgetExceeded`；Inspector 显示琥珀 `Particle2DFallbackCard` 且保留作者字段 `GPU Compute`；Console 去重仅记 `1` 条 `WARN` 且点击可定位实体；计数与像素零崩溃无损。 |
| **`PGPU-06`** | 混合、排序与世界 Sprite 穿插 | 运行 `BlendAndSortGpu.mscene.ron` 至 `F2`，并在 Inspector 切换 `Youngest First <-> Oldest First` 与 `Alpha <-> Additive`。 | `F2` 左组 Alpha `(120,90)` 为 `(137,188,0)±1`、右组 Additive `(200,90)` 为 `(188,188,0)±1`；中组 `draw_indirect` 与世界 `Sprite` 前后遮挡及新旧粒子叠放次序精确符合预期。 |
| **`PGPU-07`** | 局部 `Restart`、`Scrub` 与全局 `Play/Stop` 释放 | 在 `GpuTest_Emitter` `F3` 执行局部 `Restart`、拖拽 `Timeline` 往返 `F1 -> F1000 -> F3`（含 `Esc` 取消），随后执行顶栏 `Play -> Pause -> Step -> Stop`。 | `Restart` 复用缓冲与 `seed` 回 `F0`；`Scrub` 往返计数一致且 `Esc` 还原拖前帧；全局 `Stop` 后 Play 会话 `gpu_pool_bytes` 清零，`scene_dirty`、Undo 栈与挂起局部预览 `100%` 恢复。 |
| **`PGPU-08`** | 旧场景零分配兼容与保存重开 | 打开旧版 `assets/particles-2d/scenes/Main.mscene.ron` 检查默认状态；在副本将后端改为 `Auto`（`max=1024`）执行 `Ctrl+S` 保存重开与 `.mscene.bin` 往返。 | 旧场景默认解析为 `Cpu` 且 `gpu_pool_bytes == 0`、文件未标脏；新配置保存重开与二进制归档往返后 `simulation_backend == Auto` 完整保留，`.meta` 侧车字节与 GUID 不变。 |
| **`PGPU-09`** | 重复加载 10 次与 `Frame Debugger` 检查 | 连续 10 次重开并运行 `DualParity.mscene.ron` 至 `F3`；打开 `Frame Debugger` 捕获 `F2` 帧。 | 第 1 次与第 10 次 `gpu_pool_bytes` 完全相等、零异步 `map_async` 悬垂报错；`Frame Debugger` 准确展示 `OrderedParticleIndirect` 事件与 GPU 计时，全关 GPU 发射器时零间接事件。 |
| **`PGPU-10`** | `200 px` 窄栏与 `880×640` 窗口自适应 | 在 `1600×900`、`1024×720`、`880×640` 及 `200 px` 宽 Inspector／窄矮 Scene 下布局并测试命中与键盘 `Tab` 流转。 | `200 px` 下标签置顶、水位条与按钮单列全宽无横向溢出，Scene 预览自动下沉为底部停靠专用行 `Density::Docked`，全部交互控件中心命中准确、零文字截断重叠。 |
