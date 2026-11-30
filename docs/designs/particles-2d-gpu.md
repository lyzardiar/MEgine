# 2D GPU Compute 粒子规格

- **任务编号**：`task_25b623e0`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 3C（WGPU Compute 粒子后端与十万级性能闭环）
- **实现基线**：`rewrite/v2`（含 `me-gpu::GpuDevice`、`BindlessTextureTable`、`OrderedQuadRenderer` 及正在实施的 2D CPU 粒子契约）
- **前置规格**：[particles-2d.md](particles-2d.md) · [particles-2d-ue.md](particles-2d-ue.md) · [frame-debugger.md](frame-debugger.md) · [testing-batches.md](../testing-batches.md)

---

## 1. 范围、模块切分与后端选择契约

### 1.1 范围与模块职责

本规格以 [particles-2d.md](particles-2d.md) 定义的 `ParticleSystem2D` 作者字段、固定步长时序、32 位 PCG 随机抽样、容量淘汰、直通线性 Alpha／Additive 混合及世界 2D 画家排序为唯一语义基准，定义 **WGPU Compute 模拟后端** 的后端选择、支持字段边界、设备能力探测与显存预算、零同步回读的四阶段 Compute 管线、保序间接绘制（`draw_indirect`）合批、确定性与像素容差、自动 CPU 回退及设备缓冲生命周期。粒子物理碰撞、子发射器与 3D 网格粒子不在本规格范围。

| Crate | 模块职责与 `scripts/check-arch.py` 合规边界 |
| --- | --- |
| `me-gpu` | 新增单文件 `<= 600` 行的无 ECS 模块 `particle_compute.rs` 与 `particle_compute.wgsl`：封装 Compute 能力与预算探测、分级懒分配 Storage／Vertex／Indirect 缓冲池、四阶段 WGSL Compute 调度器、异步统计回读环及 `OrderedQuadRenderer` 的 `Additive` 混合管线与间接实例绘制段（`OrderedParticleIndirect`）。保持物理零 ECS 依赖、零 `serde_json`。 |
| `me-vfx` | 扩展 `ParticleSystem2D` 增加 `simulation_backend` 字段；由 CPU 统一驱动会话时钟、发射相位、Burst 计划与 `ordinal` 分配区间，按发射器实际解析后端分流至 CPU 固定步内核或 `me-gpu` Compute 调度输入包，维护统一的生命周期状态机与回退诊断。 |
| `me-scene` | 序列化 `ParticleSystem2D.simulation_backend`（`#[serde(default)]`），保持全部历史 RON／二进制归档无损兼容与单事务撤销。 |
| `me-render` | 在 `frame_2d.rs` 将 CPU 粒子 `OrderedQuad` 段与 GPU 粒子 `IndirectQuadSegment` 按统一世界 2D 排序键交错编入同一个世界 `RenderPass`，接入硬件 `TimestampQuery` 计时与 Frame Debugger 事件源标注。 |
| `me-editor` / `me-player` | Inspector Rendering 分组与 Scene `Particle Preview` 展示配置后端、**实际运行后端**及回退原因；提供双端一致的 `--particle-backend <respect|cpu|gpu>` 验证覆盖开关、Editor `--nographics --verify-particles-2d-gpu <输出目录>` 及 `me-player --frames <N>` 复现入口。 |

### 1.2 后端选择枚举与旧场景默认行为

在 `ParticleSystem2D` 新增字段 `#[serde(default)] pub simulation_backend: ParticleSimulationBackend`：

| 枚举变体 | 序列化与默认值 | 运行时解析行为 |
| --- | --- | --- |
| `Cpu` | **`#[default]`（旧场景默认值）** | 固定使用 `me-vfx` CPU 确定性内核模拟，不分配发射器专属 GPU 模拟状态槽。**未声明该字段的全部历史场景与既有 `assets/particles-2d/` 夹具反序列化后自动为 `Cpu`，确保首帧、逐帧日志与像素零回归。** |
| `GpuCompute` | 显式指定 GPU 后端 | 优先绑定 GPU Compute 管线；当且仅当设备能力不足、显存预算超限或管线创建失败时，自动无损降级至 `Cpu` 并记录一次结构化回退诊断。 |
| `Auto` | 自动按规模与能力路由 | 当设备满足 GPU Compute 能力预算且发射器 `max_particles >= 512` 时解析为 `GpuCompute`；当 `max_particles < 512`（小规模发射器免除 Compute Dispatch 固定开销）或设备不支持 Compute 时静默解析为 `Cpu`（因策略阈值选 `Cpu` 不记警告；因硬件不支持降级时记 `Info` 提示）。 |

- **双端验证覆盖参数**：`me-editor`（验证模式）与 `me-player` 支持可选命令行参数 `--particle-backend <respect|force-cpu|force-gpu>`（默认 `respect` 遵循场景字段），允许对同一套场景资产免改盘直接执行 CPU／GPU 双后端交叉比对。

### 1.3 支持字段边界矩阵

GPU Compute 后端对 [particles-2d.md](particles-2d.md) 第 1 节定义的全部作者属性提供 **100% 对等支持**，禁止在切至 `GpuCompute` 时静默忽略任何曲线、形状或排序属性：

| 功能域 | 作者字段 | `GpuCompute` 支持状态与执行位置 |
| --- | --- | --- |
| 会话与发射节奏 | `enabled`, `play_on_awake`, `duration`, `looping`, `rate_per_second`, `bursts[0..=64]`, `max_particles[1..=16384]` | **完全支持**：CPU 计算每子步精确请求数 `requested_step` 与起始单调 `request_base_ordinal: u64`；GPU 依据实际存活空余名额截断尾部并原子累加计数。 |
| 形状、运动与空间 | `shape`（`Point / Box / Disk`）, `direction_degrees`, `start_speed`, `lifetime`, `acceleration`, `seed`（`Fixed / RandomOnPlay`）, `simulation_space`（`Local / World`） | **完全支持**：GPU Compute 着色器内联完全相同的 32 位 PCG 抽样器与 `Local / World` 出生基向量烘焙逻辑。 |
| 生命周期外观 | `start_size`, `size_curve[1..=32]`, `start_color`, `color_gradient[1..=32]` | **完全支持**：关键点数组上传至只读 Storage 缓冲，GPU 按 `t = f32(age_ticks) / f32(life_ticks)` 执行精确分段线性插值（禁止降采样为低分辨率 8-bit 纹理导致渐变色阶断层）。 |
| 纹理、排序与混合 | `sprite_guid`, `sprite_path`, `sprite_slice_id`, `sorting_layer`, `order_in_layer`, `sort_mode`（`OldestFirst / YoungestFirst`）, `blend_mode`（`Alpha / Additive`） | **完全支持**：GPU 直接生成与 `OrderedQuadRenderer` 二进制兼容的 96 字节 `QuadInstance`，复用 `BindlessTextureTable` 采样、图集 UV 钳制、缺页源图回退及洋红缺图占位。 |
| 编辑器独立 `Scrub` | 时间轴拖拽重放（`0..=18000` 步） | **完全支持**：当目标步数 `<= 240` 时直接在当前后端步进；当跨度 `> 240` 步后台分段重放时，允许在独立工作缓存上运行同一确定性算子并在完成后提交冻结快照，不阻塞编辑器主线程 UI。 |

---

## 2. 设备能力探测、显存预算与零回读 Compute 管线

### 2.1 设备能力探测契约（`ParticleGpuSupport`）

在 `GpuDevice` 初始化后首次请求 GPU 粒子会话时，执行一次性能力探测并缓存结果 `ParticleGpuSupport`（单元测试与无头验证支持注入模拟 `SimulatedGpuLimits` 强制触发任意回退分支）：

1. **硬性硬件与驱动门槛（全部满足方可启用 `GpuCompute`）**：
   - `adapter.get_downlevel_capabilities().flags` 同时包含 `DownlevelFlags::COMPUTE_SHADERS` 与 `DownlevelFlags::INDIRECT_EXECUTION`；
   - `device.limits().max_compute_workgroup_size_x >= 64` 且 `max_compute_workgroups_per_dimension >= 4096`；
   - `device.limits().max_storage_buffers_per_shader_stage >= 6`（仅 Compute 阶段绑定 Storage；渲染阶段通过 `BufferUsages::STORAGE | BufferUsages::VERTEX` 将粒子实例作为标准顶点缓冲输入 `OrderedQuadRenderer`，**顶点着色器零 Storage 槽占用**）；
   - `device.limits().max_storage_buffer_binding_size >= 32 * 1024 * 1024`（`32 MiB`）且 `device.limits().max_buffer_size >= 64 * 1024 * 1024`（`64 MiB`）；
   - WGSL Compute 管线编译且通过设备校验（非 Panic 捕获错误作用域 `ErrorScope::Validation`）。
2. **Windows 无头 CI（DX12 + WARP）约定**：Windows DX12 硬件适配器与 WARP 软件光栅适配器均完整支持 Compute 与 `draw_indirect`，故默认不因 `caps.is_software == true` 禁用 `GpuCompute`，保证无头服务器也能实测真实 WGSL Compute 路径。

### 2.2 缓冲结构与显存预算（Buffer Budget）

会话总活粒子硬上限保持与 CPU 规格一致：**`MAX_SESSION_PARTICLES = 262,144`**，单会话同时交由 GPU 调度的活跃发射器槽上限为 **`MAX_GPU_EMITTERS = 256`**。

1. **每粒子状态布局 `GpuParticleState`（`80` 字节，`16` 字节对齐，全 `f32 / u32` 零 `f16` 精度损失）**：
   - `pos: [f32; 2]`（`0..8`）、`vel: [f32; 2]`（`8..16`）、`accel: [f32; 2]`（`16..24`）；
   - `birth_axis_x: [f32; 2]`（`24..32`）、`birth_axis_y: [f32; 2]`（`32..40`）；
   - `start_color: [f32; 4]`（`40..56`）；
   - `age_ticks: u32`（`56..60`）、`life_ticks: u32`（`60..64`）；
   - `ordinal_lo: u32`（`64..68`）、`ordinal_hi: u32`（`68..72`）；
   - `start_size: f32`（`72..76`）、`birth_z: f32`（`76..80`）。
2. **分级按需扩容与总预算上限**：
   - **零发射器零分配**：当场景内无解析为 `GpuCompute` 的活跃发射器时，GPU 粒子缓冲池占用严格为 **`0` 字节**。
   - **按需 2 的幂次分级扩容**：按会话内活跃发射器 `sum(max_particles).clamp(4096, 262_144)` 的向上取整 2 幂次档位（`4K -> 16K -> 64K -> 256K`）分配缓冲：
     - 双缓冲粒子池 `state_ping / state_pong`：`2 × N × 80 B`（满载 `256K` 时 `40.0 MiB`）；
     - 渲染实例缓冲 `particle_quads`（`STORAGE | VERTEX`）：`N × 96 B`（满载 `256K` 时 `24.0 MiB`）；
     - 发射器描述符、曲线关键点表（`256 × 64` 键）、前缀和扫描工作区、`DrawIndirectArgs`（`256 × 16 B`）与 3 帧环形异步回读缓冲 `stats_staging`（`MAP_READ | COPY_DST`）：合计 `<= 2.5 MiB`。
   - **硬性显存预算护栏**：单会话 GPU 粒子总缓冲上限为 **`72 MiB`**（满载实占约 `66.5 MiB`）。若某发射器请求加入后超出当前设备 `max_storage_buffer_binding_size` 或超出 `MAX_GPU_EMITTERS (256)`，仅将该溢出发射器回退至 `Cpu` 模拟（已分配发射器保持正常运行），记录一次 `GpuBudgetExceeded` 诊断。

### 2.3 固定步四阶段保序 Compute 管线（零排序开销、零主链同步回读）

每个活跃 GPU 发射器 $e$ 在粒子池中拥有独立容量切片 `[base_e, base_e + max_particles_e)`。在同一帧执行的每个固定子步 $s \in \{1..K\}$ 中，向同一个 `CommandEncoder` 依次编码 3 个模拟 Compute Pass，并在最后一子步追加第 4 个实例生成 Pass：

1. **Pass 1：`cs_age_and_integrate`（存量老化、到期标记与积分）**：
   - 对每个发射器当前 `alive_prev` 个槽位并行执行：`age_ticks += 1u`；
   - 若 `age_ticks >= life_ticks` 或 `pos / vel` 出现非有限值：置 `survive_flag = 0u`，原子递增本步 `expired_step`；
   - 若仍存活：置 `survive_flag = 1u`，按 `f32` 执行 `vel = vel + eff_accel * dt; pos = pos + vel * dt`。
2. **Pass 2：`cs_compact_survivors`（保序前缀和流式压实）**：
   - 对各发射器切片内的 `survive_flag` 执行确定性排他前缀和（Workgroup Blelloch Scan + 块间累加），得到存活粒子的新紧凑下标 `dst_idx ∈ [0, survivor_count)`，将存活粒子从 `state_ping` 拷入 `state_pong[base_e + dst_idx]`。
   - **核心保序不变量**：因初始为空且前缀和严格保持原有相对次序，压实后的存活序列满足 **`ordinal` 严格单调递增**。
3. **Pass 3：`cs_budget_and_spawn`（层级先序全局配额裁剪与 PCG 出生写入）**：
   - 第一步（单工作组串行前缀仲裁）：按 CPU 上传的发射器**场景层级先序列表**依次读取各发射器 `survivor_count`，先汇总全局存量 `global_alive = sum(survivor_count)`，计算全局剩余额度 `global_free = 262144 - global_alive`；对每个发射器计算可分配出生数：
     $$\text{spawned}_e = \min\!\big(\text{requested}_e,\; \text{max\_particles}_e - \text{survivor\_count}_e,\; \text{global\_free}\big)$$
     扣减 `global_free -= spawned_e`，尾部丢弃数 `dropped_e = requested_e - spawned_e`，更新发射器新的 `alive_e = survivor_count_e + spawned_e`、累计统计量 `(requested, spawned, expired, dropped_capacity)` 以及首尾存活序号 `(first_ordinal, last_ordinal)`。
   - 第二步（并行出生抽样）：线程 $k \in [0, \text{spawned}_e)$ 计算自身唯一单调序号 `ordinal = request_base_ordinal_e + u64(k)`，直接运行与 [particles-2d.md](particles-2d.md) 第 2 节完全相同的 `u32` 回绕 PCG 哈希函数抽取槽 `0..=5`，初始化 `age_ticks = 0u` 并写入 `state_pong[base_e + survivor_count_e + k]`。由于新粒子的 `ordinal` 严格大于所有存量粒子，写入后整个 `[0, alive_e)` 切片**天然维持 `ordinal` 严格升序，无需任何 GPU 排序 Pass**；最后交换 `ping / pong` 绑定。
4. **Pass 4：`cs_build_quads_and_indirect`（仅在当前帧最后一个固定子步后执行一次）**：
   - 对 `[0, alive_e)` 内每颗活粒子采样 `size_curve` 与 `color_gradient`；若最终边长 `<= 0.0` 或最终 `alpha <= 0.0`，标记 `visible_flag = 0u`（仍保留在粒子池中计入 `alive`，与 CPU 规则完全一致），否则标记 `visible_flag = 1u`。
   - 经单趟可见前缀和得到总绘制数 `quads_e = visible_count` 及可见次序 `vis_rank ∈ [0, quads_e)`：
     - 当 `sort_mode == OldestFirst` 时，写入槽位 `out_slot = base_e + vis_rank`；
     - 当 `sort_mode == YoungestFirst` 时，写入槽位 `out_slot = base_e + (quads_e - 1u - vis_rank)`（$O(1)$ 逆序映射，零排序开销）；
   - 将展开后的世界空间 96 字节 `QuadInstance` 写入 `particle_quads[out_slot]`，并向 `indirect_args[e]` 写入 `DrawIndirectArgs { vertex_count: 6u, instance_count: quads_e, first_vertex: 0u, first_instance: base_e }`。

---

## 3. Alpha／Additive 混合、世界保序合批与确定性容差

### 3.1 直通线性混合与单流交错间接绘制

1. **管线与混合公式**：扩展 `me-gpu::OrderedQuadRenderer` 支持 `ParticleBlendMode::{Alpha, Additive}` 双管线键（共享同一顶点／片元着色器与 Bindless 纹理布局）：
   - `Alpha`（直通线性混合）：`color = SrcAlpha * Src + OneMinusSrcAlpha * Dst`，`alpha = One * Src + OneMinusSrcAlpha * Dst`；
   - `Additive`（线性发光叠加，保留目标 Alpha）：`color = SrcAlpha * Src + One * Dst`，`alpha = Zero * Src + One * Dst`。
   - 像素相机（`PixelPerfectCamera2D`）开启时，CPU 与 GPU 粒子统一绘制到低分辨率参考 RT 后再整幅放大合成，与世界 Sprite／Tilemap 严格同流。
2. **跨 CPU／GPU 与世界图元的画家序交错提交**：
   - 所有世界 2D 图元（Tilemap 块、Sprite、CPU 粒子发射器、GPU 粒子发射器）按统一主键 `(sorting_layer_rank, order_in_layer, round(world_z * 10000.0), hierarchy_order, sub_kind)` 升序排列（同实体同键时 `Tilemap < Sprite < Particle`）。
   - 在同一个世界 `wgpu::RenderPass` 中遍历排序后的绘制流：
     - 遇到普通 Sprite／Tilemap／CPU 粒子连续段且混合与绑定页兼容时，绑定共享 CPU 实例顶点缓冲执行 `render_pass.draw(0..6, range)`；
     - 遇到 GPU 粒子发射器 $e$ 时，按其 `blend_mode` 切换（或复用当前）管线，绑定 `particle_quads` 顶点缓冲执行 **`render_pass.draw_indirect(&indirect_args, e * 16)`**（当 `quads_e == 0` 时 GPU 硬件自动零开销跳过光栅化，无需 CPU 提前预知 `quads_e`）。

### 3.2 CPU 与 GPU 确定性边界及像素容差契约

在相同的作者配置、解析后的固定 `seed: u32`、固定步长 `fixed_dt`、相同的父级世界变换序列与相同步数 $F$ 下，CPU 后端与 GPU Compute 后端必须满足以下量化一致性标准：

| 校验维度 | 允许误差／一致性要求 | 技术依据 |
| --- | --- | --- |
| **生命周期与容量整数计数** | **`Δ == 0`（逐帧 100% 精确相等）** | `requested`、`spawned`、`expired`、`dropped_capacity`、`alive`、`first_ordinal`、`last_ordinal` 全程由精确整数步 `age_ticks / life_ticks`、确定性 PCG `u32` 抽样与相同层级先序预算算法决定，无任何浮点分支漂移。 |
| **可见 Quad 提交数（`quads`）** | **`Δ == 0`（精确相等）** | 曲线线性插值端点 `0.0` 判定一致。 |
| **粒子中心世界坐标与尺寸** | **`<= 1e-4` 世界单位** | GPU WGSL `sin / cos / sqrt / fma` 与宿主机 CPU IEEE-754 单精度存在 `1–3 ULP` 硬件超越函数舍入差，经 300 秒积分累积远小于 `1e-4`（对齐 [particles-2d.md](particles-2d.md) 第 5 节容差）。 |
| **内部像素颜色（`0..=255` sRGB）** | **每通道 `|ΔC| <= 1`** | 覆盖 Quad 内部非边缘像素（距几何边界 `>= 1.5 px`）的直通 Alpha 与 Additive 8-bit 量化舍入容差。 |
| **光栅化几何边缘（`1 px` 轮廓带）** | 包围盒外扩不超过 `1 px` | 当粒子边界恰好落在像素半整数中心附近时，允许因 `< 1e-4` 世界坐标微差产生至多 `1 px` 栅格归属边界差，内部主采样点必须逐点通过 `|ΔC| <= 1`。 |

---

## 4. 自动 CPU 回退、诊断与设备资源生命周期

### 4.1 自动回退触发矩阵与结构化诊断

任何 GPU 限制或运行时非致命资源异常均不得导致崩溃、黑屏或丢失发射器，必须按以下规则透明回退至 `Cpu` 内核：

| 故障／受限原因码（`FallbackReason`） | 触发条件 | 回退粒度与恢复策略 | 日志级别与去重策略 |
| --- | --- | --- | --- |
| `CapabilityUnsupported` | 缺少 `COMPUTE_SHADERS`、`INDIRECT_EXECUTION` 或 Storage／Workgroup 硬件限额不足。 | 整进程粒子系统标记回退 `Cpu`；后续新会话直接走 `Cpu`。 | 进程级记 `1` 次 `WARN`（含适配器名、后端与缺失项）。 |
| `PipelineUnavailable` | WGSL 着色器编译或设备校验作用域报错。 | 整进程回退 `Cpu`，销毁半初始化管线对象。 | 进程级记 `1` 次 `WARN`。 |
| `EmitterSlotLimitExceeded` | 同一会话活跃 GPU 发射器数超过 `MAX_GPU_EMITTERS (256)`。 | 前 `256` 个按层级先序保持 `GpuCompute`，仅第 `257+` 个发射器回退 `Cpu`。 | 按发射器实体记 `1` 次 `WARN`，槽位释放后新会话可恢复 `GpuCompute`。 |
| `BufferBudgetExceeded` | 请求扩容超出 `72 MiB` 预算护栏或设备 `max_storage_buffer_binding_size`／OOM。 | 保持现有池大小，仅将触发超限的发射器回退 `Cpu`。 | 按发射器实体记 `1` 次 `WARN`。 |
| `AutoSmallThreshold` | `simulation_backend == Auto` 且 `max_particles < 512`。 | 正常路由至 `Cpu` 省去小批次调度开销。 | 不报警告（调试日志记 `fallback=auto_small`）。 |

### 4.2 会话、停止重启、重复加载与设备丢失生命周期

1. **实时窗口帧 vs 离屏验收回读**：
   - 窗口交互模式（Editor 实时预览／Play 与窗口化 Player）采用 **3 槽环形异步 `map_async` 回读**：GPU 每帧末尾将 `256 × 48 B`（仅 `12 KiB`）的发射器统计摘要拷入空闲 Staging 槽，下一帧或上上次完成后非阻塞读取供 Inspector／Scene 预览面板展示，**主渲染链 `0` 同步等待**。
   - 无头验收模式（`--verify-particles-2d-gpu` 与 `me-player --headless-capture`）在目标捕获帧编码完成后精确 `poll(Maintain::Wait)` 一次，读取该帧精确 GPU 计数写入标准输出日志。
2. **停止重启（Stop／Restart）与编辑器 Play／Stop**：
   - 发射器调用 `Stop` 或组件／祖先失活时：立即将该发射器槽归零（`alive = 0, quads = 0`）并归还 `MAX_GPU_EMITTERS` 配额；调用 `Restart` 时保留已分配缓冲切片，重置子步计数器与相位为 `0`，以同一解析 `seed` 从 `F0` 重新发射。
   - Editor 执行全局 `Stop` 时：立即释放 Play 会话占用的全部 GPU 粒子缓冲池（显存回落至仅保留独立预览所需或 `0` 字节），还原编辑态快照、撤销栈、`scene_dirty` 及挂起的 Scene 独立预览状态（与 [particles-2d.md](particles-2d.md) 第 4 节严格一致）。
3. **重复加载场景（Repeated Scene Reload）零泄漏契约**：
   - 每次切换或重新加载场景时，随旧粒子会话代际递增立即销毁或整体重置旧池句柄，丢弃在途异步 `map_async` 回调（按 `session_generation: u64` 校验忽略过期回执）。连续重开同一含 GPU 粒子的场景 `N` 次（验收测试 `N = 10`），存活 GPU 粒子缓冲字节数必须保持恒定，严禁线性累加泄漏。
4. **GPU 设备丢失（Device Lost）恢复**：
   - 捕获 `wgpu` 设备丢失通知时，立即清空派生缓冲池与管线句柄；设备重建后，活跃会话使用已记录的实际 `seed` 从 `F0` 重建并记 `1` 条 `INFO` 重置日志。

---

## 5. 报告协议、固定夹具与双端后台可复现验收

### 5.1 统一后端与粒子计数报告格式

为使自动化验收精确核查请求后端、实际运行后端、回退原因、粒子计数与显存占用，离屏诊断日志在 [particles-2d.md](particles-2d.md) 第 5 节格式基础上规范化输出以下单行记录（每个发射器在捕获帧输出一行）：

```text
Particle2D frame=<u32> emitter=<name> requested_backend=<Cpu|GpuCompute|Auto> actual_backend=<Cpu|GpuCompute> fallback=<none|auto_small|CapabilityUnsupported|EmitterSlotLimitExceeded|BufferBudgetExceeded|PipelineUnavailable> seed=<u32> requested=<u64> spawned=<u64> expired=<u64> dropped_capacity=<u64> alive=<u32> quads=<u32> first_ordinal=<u64|none> last_ordinal=<u64|none> gpu_pool_bytes=<u64>
```

### 5.2 原创固定验收夹具（`assets/particles-2d-gpu/`）

实现提交提供 `assets/particles-2d-gpu/scenes/` 下的三套场景及配对 `.meta` 侧车（基准分辨率 `320 × 180` sRGB，正交相机 `(0, 0, 10)` 朝 `-Z`，`orthographic_size = 4.5`，清屏 `#000000`，`1` 世界单位 `= 20 px`）：

| 夹具场景 | 发射器配置与核心参数 | 验收覆盖点 |
| --- | --- | --- |
| **`DualParity.mscene.ron`** | 左右对称双发射器（除 `simulation_backend` 与 X 偏移外参数完全一致）：<br/>1) 左侧 `CpuRef_Emitter` 位于 `(-3.0, 0.0)`，`simulation_backend = Cpu`；<br/>2) 右侧 `GpuTest_Emitter` 位于 `(+3.0, 0.0)`，`simulation_backend = GpuCompute`。<br/>共同参数：`duration = 0.1`（6 步），`looping = false`，`rate_per_second = 30.0`，`bursts = [(0.0, 2), (0.0333333333333333, 3)]`，**`max_particles = 3`**，`shape = Point`，`direction = (90.0, 90.0)`（朝 `+Y`），`start_speed = (40.0, 40.0)`，`lifetime = (0.0666666666666667, 0.0666666666666667)`（4 步），`start_size = (0.8, 0.8)`，`size_curve = [(0, 1.0), (1, 0.5)]`，`color_gradient = [(0, (1,0.2,0.1,1)), (1, (0.1,0.6,1,1))]`，`seed = Fixed(7)`。另含 `AutoSmall_Probe`（`simulation_backend = Auto`, `max_particles = 64, rate = 0, bursts = [(0.0, 4)]`）。 | 同屏直接对照 **CPU 与 GPU 两种后端**、**容量截断（`max_particles = 3`）**、PCG 抽样、曲线插值与 `Auto` 小规模路由（`actual_backend=Cpu fallback=auto_small`）。 |
| **`BlendAndSortGpu.mscene.ron`** | 全部设为 `simulation_backend = GpuCompute`：<br/>1) 左组 `GpuAlpha_Red` + `GpuAlpha_Green` 位于 `(-2.0, 0.0)`（层序 `0` 与 `1`，均为 `Alpha`，`a = 0.5`）；<br/>2) 中组 `GpuOrder_Probe` 位于 `(0.0, 0.0)`（`YoungestFirst`，F1 与 F2 各发射 1 颗重叠纯色粒子验证新粒子盖在旧粒子之上，与世界 `Sprite` 层序穿插）；<br/>3) 右组 `GpuAdd_Red` + `GpuAdd_Green` 位于 `(+2.0, 0.0)`（`Alpha` 底 + `Additive` 叠加）。 | 验证 GPU `draw_indirect` 在世界保序流中与普通 `Sprite` 的穿插顺序、`OldestFirst / YoungestFirst` 零排序逆序映射以及线性 `Alpha / Additive` 像素结果。 |
| **`Scale100k.mscene.ron`** | 10 个 `simulation_backend = GpuCompute` 发射器 `Swarm_0..Swarm_9`（每个 `max_particles = 10000`，`t = 0.0` Burst `10000`，`lifetime = 300.0`，`seed = Fixed(100..109)`），在 `F1` 即稳定维持 **`100,000` 活粒子**。 | 供功能容量核对（总 `alive = 100000`）与 `2560 × 1440` 硬件 `TimestampQuery` 性能基准复用。 |

### 5.3 分步计数、后端与像素真值预期

1. **`DualParity.mscene.ron` 中 `CpuRef_Emitter` 与 `GpuTest_Emitter` 在 `F0..F10` 的逐帧真值（两端必须完全相等）**：
   - `CpuRef_Emitter` 报告 `requested_backend=Cpu actual_backend=Cpu fallback=none gpu_pool_bytes=0`；
   - `GpuTest_Emitter` 报告 `requested_backend=GpuCompute actual_backend=GpuCompute fallback=none gpu_pool_bytes>0`；
   - `AutoSmall_Probe` 在 `F1` 报告 `requested_backend=Auto actual_backend=Cpu fallback=auto_small alive=4 quads=4`；
   - `CpuRef_Emitter` 与 `GpuTest_Emitter` 的计数序列在 `F0, F1, F2, F3, F4, F5, F6, F10` 严格等于：
     - `requested`: `0, 2, 3, 6, 7, 7, 8, 8`；
     - `spawned`: `0, 2, 3, 3, 3, 3, 4, 4`；
     - `expired`: `0, 0, 0, 0, 0, 2, 3, 4`；
     - `dropped_capacity`: `0, 0, 0, 3, 4, 4, 4, 4`；
     - `alive` / `quads`: `0/0, 2/2, 3/3, 3/3, 3/3, 1/1, 1/1, 0/0`；
     - `F6` 唯一存活粒子的 `first_ordinal == last_ordinal == 7`；
   - **左右对称像素一致性断言**：在 `320 × 180` 捕获图中，将左半场 `CpuRef` 采样列 `X = 100`（世界 `x = -3.0`）与右半场 `GpuTest` 采样列 `X = 220`（世界 `x = +3.0`）沿 `Y ∈ [10, 170]` 逐像素比对，内部区域每通道差值 `|C_cpu - C_gpu| <= 1`！
2. **`BlendAndSortGpu.mscene.ron` 在 `F2` 的像素真值**：
   - 左组 Alpha 中心 `(120, 90)` 为 `(137, 188, 0) ± 1`；右组 Additive 中心 `(200, 90)` 为 `(188, 188, 0) ± 1`（与 CPU `Blend.mscene.ron` 真值完全一致）；中组 `(160, 90)` 显示 `F2` 新出生粒子颜色，切换为 `OldestFirst` 后变为 `F1` 旧粒子颜色。

### 5.4 Editor 无窗口验收（`--nographics --verify-particles-2d-gpu`）与 Player 复现命令

Editor 验证器依次执行并断言以下 6 项检查（全部通过返回退出码 `0`）：

1. **双后端同屏一致性与容量截断**：运行 `DualParity.mscene.ron` 的 `F0..F10` 单步序列，断言 `CpuRef_Emitter` 与 `GpuTest_Emitter` 的全部 7 项整数计数器逐帧完全相等，左右采样列像素差 `<= ±1`。
2. **混合、排序与世界 Sprite 穿插**：运行 `BlendAndSortGpu.mscene.ron`，核对 `Alpha`、`Additive`、`OldestFirst / YoungestFirst` 及与同坐标世界 `Sprite` 的前后遮挡像素。
3. **停止重启（Stop／Restart）与编辑器 Play／Stop 恢复**：在 `GpuTest_Emitter` 运行至 `F3`（`alive = 3, dropped = 3`）时执行发射器 `Stop`（断言 `alive == 0, quads == 0`），再执行 `Restart` 并推进 3 步至 `F3`（断言恢复完全相同的 `alive == 3`、序号与像素）；测试全局 `Play -> Stop` 后 GPU Play 缓冲池释放为 `0`、`scene_dirty == false` 且挂起的编辑态预览完整恢复。
4. **重复加载（Repeated Reload 10 次）零显存泄漏**：连续 10 次重新打开并运行 `DualParity.mscene.ron` 至 `F3`，断言第 1 次与第 10 次的 `gpu_pool_bytes` 完全相等且无悬挂 Staging 映射错误。
5. **故障注入 CPU 回退验证**：在验证器中注入模拟能力受限（`COMPUTE_SHADERS = false`）与模拟预算超限（预算上限压至 `16 KiB`），加载 `DualParity.mscene.ron` 运行至 `F4`，断言 `GpuTest_Emitter` 自动报告 `actual_backend=Cpu` 与对应 `fallback=CapabilityUnsupported`／`BufferBudgetExceeded`，且计数与渲染画面与 `CpuRef_Emitter` 一致、无崩溃。
6. **旧 CPU 粒子场景与旧 Canvas／3D 回归**：加载既有 `assets/particles-2d/scenes/Main.mscene.ron`，断言 `simulation_backend` 缺省解析为 `Cpu`、`gpu_pool_bytes == 0`，输出与原规格逐字一致。

```powershell
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/particles-2d-gpu' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed ($LASTEXITCODE)" }

cargo test --locked -p me-gpu -p me-vfx -p me-scene -p me-render -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "unit tests failed ($LASTEXITCODE)" }

cargo build --locked --release -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "release build failed ($LASTEXITCODE)" }

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

& $editor --nographics --verify-particles-2d-gpu "$proof/editor" 2>&1 | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-particles-2d-gpu failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
$scenes = 'assets/particles-2d-gpu/scenes'
foreach ($f in 0, 1, 2, 3, 4, 5, 6, 10) {
    & $player --project $project --scene "$scenes/DualParity.mscene.ron" --width 320 --height 180 --frames $f `
        --headless-capture "$proof/dual-f$f.png" 2>&1 | Tee-Object -FilePath "$proof/dual-f$f.log"
    if ($LASTEXITCODE -ne 0) { throw "DualParity F$f failed ($LASTEXITCODE)" }
}

& $player --project $project --scene "$scenes/BlendAndSortGpu.mscene.ron" --width 320 --height 180 --frames 2 `
    --headless-capture "$proof/blend-gpu-f2.png" 2>&1 | Tee-Object -FilePath "$proof/blend-gpu-f2.log"
if ($LASTEXITCODE -ne 0) { throw "BlendAndSortGpu F2 failed ($LASTEXITCODE)" }

& $player --project $project --scene "$scenes/Scale100k.mscene.ron" --width 2560 --height 1440 --frames 2 `
    --headless-capture "$proof/scale-100k-f2.png" 2>&1 | Tee-Object -FilePath "$proof/scale-100k-f2.log"
if ($LASTEXITCODE -ne 0) { throw "Scale100k F2 failed ($LASTEXITCODE)" }
```
