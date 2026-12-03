# 2D 粒子发射、生命周期与渲染规格

任务 `task_88841aac`，对应 Phase 3C CPU 粒子首版。交付世界 XY 粒子发射、生命周期曲线、Sprite 采样、Alpha／Additive 混合、Editor 独立预览及双端运行。GPU Compute、粒子碰撞、子发射器、预热、序列帧及 3D 粒子在后续阶段接入。 [能力路线图](unity-capability-roadmap.md) · [批次台账](../testing-batches.md)

CPU 固定步噪声见 [2D 粒子噪声扰动](particles-2d-noise.md)。

## 1. 作者数据与默认值

`ParticleSystem2D` 挂接场景实体，序列化字段为 `particle_system_2d: Option<SerializedParticleSystem2D>`。新组件采用 `serde(default)`。时长、寿命、Burst 时间和发射率使用 `f64`，几何、颜色及曲线值使用 `f32`，曲线关键点为 `(t, value)`。参数编辑、添加和移除走场景事务，可撤销。每粒子的运行状态、时钟、缓存和实际随机种子属于会话数据。

| 字段 | 缺省值 | 规则 |
| --- | --- | --- |
| `enabled`、`play_on_awake` | `true`、`true` | 两者及层级启用决定会话开始时是否发射。`play_on_awake=false` 等待运行时 `Play`，Editor 独立预览可手动播放。 |
| `duration`、`looping` | `5.0` 秒、`true` | 发射窗口 `[0,duration)`。`duration` 有限，`(0,300]` 秒。结束后已出生粒子继续存活到各自生命周期结束。 |
| `rate_per_second` | `10.0` | 有限，`[0,100000]`。`0` 停止连续发射，Burst 仍有效。 |
| `bursts` | `[]` | 至多 64 项 `(time_seconds, count)`。时间有限且 `0 ≤ time_seconds < duration`，计数为 `u32` 且 `0..=16384`。同一时刻按数组原序，循环每轮触发一次。 |
| `max_particles` | `256` | 每发射器活粒子上限，`1..=16384`。每个会话总活粒子上限 `262144`。 |
| `shape` | `Point` | `Point` 位于原点。`Box { half_extents: [f32; 2] }` 在各轴对称区间均匀采样。`Disk { inner_radius: f32, radius: f32 }` 按面积在圆盘或圆环均匀采样。尺寸有限且 `0..=1024` 局部单位，内半径不得超过外半径。零尺寸允许退化为点、线段或圆周。 |
| `direction_degrees`、`start_speed` | `[0,360]` 度、`[1.0,1.0]` | 从局部 +X 逆时针取方向，角度区间有限、升序、跨度不超过 `360`。收窄区间形成定向喷射。速度为均匀范围，`0..=1000` 局部单位／秒。 |
| `lifetime`、`acceleration` | `[1.0,1.0]` 秒、`[0.0,0.0]` | 生命周期均匀范围，有限且 `(0,300]`。加速度为局部 XY 常量，每轴有限且绝对值不超过 `1000`。 |
| `start_size`、`size_curve` | `[0.25,0.25]`、`[(0,1),(1,1)]` | 大小为均匀范围，`0..=64` 局部单位，表示方形边长。曲线值在 `[0,16]`，作为倍率。 |
| `start_color`、`color_gradient` | `[1,1,1,1]`、`[(0,白),(1,白)]` | 直通 Alpha 的线性 RGBA，每分量 `[0,1]`。曲线结果与起始色逐分量相乘。 |
| `seed`、`simulation_space` | `Fixed(1)`、`Local` | `Fixed(u32)` 允许 `0`，`RandomOnPlay` 在每次创建会话时取一次并记录实际 seed。空间也可选 `World`。 |
| `sprite_guid`、`sprite_path`、`sprite_slice_id` | `None`、空串、`0` | 复用 Sprite 的源 GUID、项目相对路径、稳定子图 ID 和图集解析。全部为空时绘制纯色 Quad。 |
| `sorting_layer`、`order_in_layer`、`sort_mode`、`blend_mode` | `"Default"`、`0`、`OldestFirst`、`Alpha` | 排序层沿用 Sprite，`order_in_layer` 为 `i32`。内部排序可选 `YoungestFirst`，混合可选 `Additive`。 |

所有数值范围的下界必须小于等于上界。每条曲线 1 至 32 个关键点，`t` 在 `[0,1]` 且严格递增，逐段线性插值，区间外取最近端点。单点为常量。Inspector 和场景写入校验以上约束。手写 RON 结构正确但参数非法时，场景保留配置，发射器停用并报告实体和首个错误字段。有效但缺失的 Sprite 引用在 Editor 标记失效，以洋红 Quad 定位，Player 复用 Sprite 的严格启动错误。图集缺页、过期或上传失败时沿用源图回退。 [Sprite 资产解析](sprite-atlas-pixel-perfect.md#22-场景引用与解析顺序)

以下为验收主发射器字段节选。省略字段取上表默认值。

```ron
particle_system_2d: Some((
    duration: 0.1,
    looping: false,
    rate_per_second: 30.0,
    bursts: [(time_seconds: 0.0, count: 2), (time_seconds: 0.0333333333333333, count: 3)],
    max_particles: 3,
    shape: Point,
    direction_degrees: (0.0, 0.0),
    start_speed: (60.0, 60.0),
    lifetime: (0.0666666666666667, 0.0666666666666667),
    start_size: (1.0, 1.0),
    size_curve: [(t: 0.0, value: 1.0), (t: 1.0, value: 0.0)],
    color_gradient: [(t: 0.0, value: (1.0, 0.0, 0.0, 1.0)), (t: 1.0, value: (0.0, 0.0, 1.0, 1.0))],
    seed: Fixed(7),
)),
```

场景缺该字段时保持 `None`，现有 v2 及后续已发布归档走各自冻结解码器，读取不写盘。粒子合入时在实际集成版基础上递增 schema／二进制魔数一次，默认安排在 v6 物理、Tilemap 和脚本组件都合入之后。两份上游独立规格均以 v7 为起点，集成时应以实际落地提交的版本分配下一号，保留独立归档结构。显式保存保留场景 `.meta` 及 GUID。旧 3D JSON 使用原导入入口，零发射器时渲染走原路径。 [场景格式](../../crates/me-scene/src/format.rs) · [Tilemap 规格](tilemap-grid-and-rendering.md) · [脚本组件规格](script-component-lifecycle.md)

## 2. 固定步长与发射顺序

全局 Play 和 Player 在 `Stage::FixedUpdate` 使用公共粒子模拟。读取 `Time.fixed_dt` 的会话值，默认 `1/60 s`。默认值换算作者时序时使用精确的 `1.0_f64/60.0`。会话步长在创建时固定，支持 `[0.0001,0.25]` 秒，非法步长报告配置错误。实时主循环沿用 `Time` 的 `0.25 s` 输入截断和默认最多 8 个子步，粒子跟随执行的实际子步数。Editor 与 Player 窗口使用单调时钟提供真实帧间隔。Player 当前窗口的 `1/60` 每次重绘驱动应由共享时钟取代，最小化再恢复时重置取样起点。固定脚本命令和 2D 物理写回完成后，同步该子步的发射器层级变换，再步进粒子。`RenderExtract` 只提取最后完成的子步快照。 [现有时钟](../../crates/me-app/src/lib.rs) · [Player 帧驱动](../../crates/me-player/src/main.rs) · [物理步进](physics-2d.md#3-固定步进变换同步与实体生命周期)

1. 启动得到固定子步编号 `0`、空粒子列表、`ordinal=0` 和发射余量 `0`。持续时长与抽取的寿命按 `max(1,round(seconds/dt))` 转整数步，非负数的舍入为半值向上。Burst 转 `min(round(time_seconds/dt),duration_ticks-1)`。每轮局部窗口含 `0..duration_ticks-1`。控制事件恰好落在轮起点时只由新轮处理一次。
2. 第 `n≥1` 步先处理所有发射器的存量。存量 `age_ticks += 1`，达到 `age_ticks >= life_ticks` 的先释放名额。仍存活的更新 `v += acceleration × dt`，再 `pos += v × dt`。非有限动态状态回收并报告。之后才执行所有发射请求。新粒子 `age_ticks=0`，本步直接进入绘制，首次移动在下一个固定步。
3. 当前发射索引为本会话从启用起累计固定子步数减一。非循环只在索引小于 `duration_ticks` 请求发射。循环取模得到 Burst 索引。处理 Burst 后再处理连续发射。连续发射使用整数相位 `increment = round(rate_per_second × dt × 2^32)`，本步 `phase += increment`，请求 `phase / 2^32` 个，再仅保留 `phase % 2^32`。每轮保留相位，容量不足的整粒请求不积压。`rate=0` 且无有效 Burst 时保持空。在很短的循环窗内，即使前几轮未积累到整粒，连续发射也会在后续轮产生。
4. 先释放全部死亡粒子，再按层级先序分配全局预算，同发射器内先 Burst 后连续发射。每个请求按产生顺序取单调 `u64 ordinal`，包括被容量拒绝的请求。达到发射器或会话上限即丢弃当前尾部请求，既存粒子保留。对被丢弃的区间直接推进计数与序号。记录 `requested`、`spawned`、`expired`、`dropped_capacity`、`alive`。失活、停用、移除组件、销毁实体或替换场景时清除对应列表与时钟。重新启用按 `play_on_awake` 开启新会话。运行时 `Play` 仅启动空闲发射器，`Restart` 清零并按会话 seed 重放，`Stop` 立即清除该发射器。非循环自然耗尽进入空闲并保留本次统计，下一次启动清零。作者参数发生运行时变更时在下一个固定边界重建受影响发射器，以免混用两代寿命与曲线。

### 确定性抽样和空间

使用按请求索引的 32 位 PCG 哈希。每个初始变量有固定抽样槽，`0`／`1` 为形状，`2` 为方向，`3` 为速度，`4` 为寿命，`5` 为起始尺寸。未使用的槽跳过，分支和批次顺序均不改变其余槽。用 `u=(h>>8)×2⁻²⁴` 取 `[0,1)`，范围值为 `min + (max-min)×u`。以下所有乘加使用 `u32` 回绕，右移为逻辑右移。

```text
x = seed ^ (low32(ordinal) * 0x9E3779B9) ^ (high32(ordinal) * 0x85EBCA6B) ^ ((slot + 1) * 0xC2B2AE35)
s = x * 747796405 + 2891336453
w = ((s >> ((s >> 28) + 4)) ^ s) * 277803737
h = (w >> 22) ^ w
```

Box 每轴取 `half_extent × (2u-1)`。Disk 用 `r=sqrt(lerp(inner_radius²,radius²,u0))`、`θ=2πu1`。方向槽按角度范围取样；速度矢量为 `[cosθ,sinθ]×speed`。每步绘制按 `t=age_ticks/life_ticks` 求大小和颜色。零大小或 Alpha 为零的粒子仍参与生命周期和容量计数，绘制时可滤掉。

发射器使用世界矩阵的 XY 平面基向量及平移。`Local` 在局部模拟，绘制时将中心与 Quad 轴变换到当前世界平面，父级移动和缩放影响存量。`World` 出生时变换中心、初始速度、加速度和 Quad 基向量，随后保留该出生基准及 Z，父级后续移动只影响新粒子。XY 平面允许绕 Z 旋转、非均匀缩放及镜像。非有限、退化或倾离 XY 平面的变换停用该发射器并提示，恢复后重新创建会话。相同作者数据、seed、变换序列和固定步数的双端序号及计数一致，浮点运动与像素容差见第 5 节。

## 3. 渲染排序、混合与后端边界

粒子为世界 XY 的中心对齐 Quad，按尺寸乘曲线后的边长和所选空间的基向量展开。Sprite 子图区域只参与采样及颜色，像素相机启用时同世界 Sprite／Tilemap 进入参考 RT，再按整数视口合成。复用现有 Sprite 的 sRGB 解码、采样过滤和图集边界限制。`URP／正交清屏 → 世界 Sprite、Tilemap、粒子保序流 → Canvas`，世界 2D 粒子采用画家顺序，无深度读写。 [当前渲染入口](../../crates/me-render/src/frame_2d.rs) · [保序 Quad](../../crates/me-gpu/src/ordered_quad.rs)

- 发射器整组按 `(sorting_layer rank, order_in_layer, 量化发射器世界 Z, 层级先序号)` 与现有世界项升序合并。量化用 Sprite 的 `round(z×10000)`。在同实体同键时依次 Tilemap、Sprite、粒子。同组按 `ordinal`，`OldestFirst` 升序，`YoungestFirst` 降序。World 存量空间位置用出生坐标，排序仍随当前发射器组。裁切或分批不得改变剩余提交项的相对顺序。
- 使用直通 Alpha 在线性工作色空间混合。片元 `S.rgb`、`S.a` 是颜色曲线、初始色和纹理采样相乘后的通道。`Alpha` 用 `out.rgb = S.rgb × S.a + D.rgb × (1-S.a)`、`out.a = S.a + D.a × (1-S.a)`。`Additive` 用 `out.rgb = S.rgb × S.a + D.rgb`，保留 `D.a`。最终输出按目标格式转换，sRGB 目标由 GPU 转换。只有需手动 sRGB 编码的目标且实际存在粒子时才启用等效线性中间合成，避免在编码后的通道上做混合。
- GPU 保序流只在相邻混合状态、纹理绑定页或设备缓冲限制变化时拆段，混合状态与目标格式作为管线键。无有效 Quad 时早退，零粒子旧场景无需粒子缓冲或管线。后端通过粒子绘制段交付同一排序、实际数量、混合、SpriteKey 对应采样和实例缓冲，`me-gpu` 保持零 ECS 依赖。

| 位置 | 接入 |
| --- | --- |
| `me-vfx` | 新增作者配置、状态、可独立调用的 CPU 固定步内核、会话计数及 ECS 调度。依赖基础数学、ECS、App 调度，渲染与 GPU 由下游消费。 |
| `me-scene`、`me-render`、`me-gpu` | Scene 持久化并提供事务和快照恢复；Render 抽取并合并世界项、复用 Sprite 解析；GPU 提供保序 Alpha／Additive 管线及粒子实例提交。 |
| `me-editor`、`me-player` | 双端注册同一粒子插件，用共同的步进、渲染和调试计数。Editor 独立预览直接调用同一 CPU 内核，后台驱动共用编辑器操作。 |

## 4. 编辑预览、Play／Stop 与 Player

| 场景 | 状态规则 |
| --- | --- |
| Edit 独立预览 | 选择发射器后在 Scene 视口提供 Play、Pause、Step、Restart、Scrub。预览使用单独的时钟和粒子列表，只向 Scene 提供绘制段。显式 Play 从空态开始，Pause 保持当前画面，Step 推进恰好一个固定步，Restart 使用本预览实际 seed 回到第 0 步。修改作者参数、变换或选择对象后清理旧预览。 |
| Scrub | 按目标时间量化到固定步，使用当前编辑参数、同一 seed 和同一作者位姿从第 0 步重放，最多 `18000` 步。后台分段执行，只有最新请求完成才发布对应画面。时间轴显示实际冻结步数，来回拖动到同一步的结果一致。 |
| 进入全局 Play | 先保存编辑场景、选中项、脏状态、事务与独立预览状态，然后挂起预览，重置运行时 `Time` 和粒子派生数据。传播初始层级，按 `play_on_awake` 创建会话。Game 画面只使用 Play 会话。 |
| Play Pause／Step | Pause 使用 `tick_edit_only` 继续提取画面，粒子年龄、相位和请求序号均冻结。Step 通过公共单步入口保证一次完整应用帧和恰好一次 `Stage::FixedUpdate`。该入口不受渲染帧迟到或旧累加器影响，Resume 重置真实时钟的取样起点。 |
| 全局 Stop | 清除 Play 粒子、计数、GPU 段和时钟，恢复场景及事务、选中项、脏状态。用现有实体映射重绑悬挂的独立预览，恢复其 seed、步数、画面及播控状态。原预览在暂停时恢复为暂停，同步恢复正在播放的预览时以新的墙钟起点继续。再次 Play 的固定 seed 从第 0 步重放。 |
| 独立 Player | 加载场景后从干净的时钟和粒子会话启动，窗口按实际固定子步推进。离屏沿用 `--headless-capture`，与物理、脚本共用 `--frames N`。缺省 `1`，`0` 只执行用于首帧的变换传播和渲染提取。已有 `--simulate-click` 仍按脚本规格在这 N 步后为每次点击执行两个应用帧，报告最终实际固定步数。粒子验收命令只传 `--frames`。 |

挂起的编辑预览是编辑器内存快照，资产保存、显式场景重开和关闭编辑器只持久化作者组件。停止或换场景时，按会话代际废弃迟到的预览任务和 GPU 提交引用。 [现有 Play／Stop](../../crates/me-editor/src/scene_ops.rs) · [脚本帧数契约](script-component-lifecycle.md#63-player-后台无窗口复现命令)

## 5. 无窗口验收

实现候选提供 `assets/particles-2d/` 场景及侧车、Editor `--nographics --verify-particles-2d <输出目录>`，以及 Player 共用的 `--frames`。验证器使用正式配置、会话和离屏绘制，复制工程到 `<输出目录>/project/` 后再保存。统一使用同一候选、同 GPU 适配器、`320×180` sRGB，记录二进制哈希、场景、实际 seed、固定步数、各发射器 `requested/spawned/expired/dropped_capacity/alive`、提交 Quad 数和抓图。

### 固定夹具与预期

`Main.mscene.ron` 正交相机半高 `4.5`，位于 `(0,0,10)` 朝 `-Z`，黑色清屏。世界 `(x,y)` 映射为 `(160+20x,90-20y)`。`MainEmitter` 在原点使用第 1 节的字段。`SeedProbe` 在 `(5,2)`，`rate=0`、仅时间 `0` 的 Burst 1，Box 半轴 `[1,1]`、寿命 4 步、无速度、边长 `0.2`、白色、种子 `Fixed(7)`。`ZeroProbe` 速率为 0 且没有 Burst，应全程 0。`Blend.mscene.ron` 有两组互不重叠的点发射器，均为 `rate=0`、时间 `0` Burst 1、白 Quad 基底、速度 0。左组位于 `(-2,0)`，按层内序先以 Alpha 混合红色 `a=0.5`，再以 Alpha 混合绿色 `a=0.5`。右组位于 `(2,0)`，同序但绿色用 Additive。

| 固定步数 | Main 请求累计 | Main 出生累计 | Main 到期累计 | Main 容量丢弃累计 | Main 存活／绘制 |
| --- | --- | --- | --- | --- | --- |
| `0` | 0 | 0 | 0 | 0 | 0／0 |
| `1` | 2 | 2 | 0 | 0 | 2／2 |
| `2` | 3 | 3 | 0 | 0 | 3／3 |
| `3` | 6 | 3 | 0 | 3 | 3／3 |
| `4` | 7 | 3 | 0 | 4 | 3／3 |
| `5` | 7 | 3 | 2 | 4 | 1／1 |
| `6` | 8 | 4 | 3 | 4 | 1／1 |
| `10` | 8 | 4 | 4 | 4 | 0／0 |

- Main F1 在 `(160,90)` 采到红色；F2 在 `(180,90)` 采到约 `(225,0,137)` 且像素宽度从 F1 的 20 变为 15；F4 在 `(200,90)` 采到约 `(188,0,188)`；F6 在 `(160,90)` 再次为红，且存活序号为 `7`；F10 为清屏。比较纯色区，混色每通道允许 `±1`。CPU 浮点位置与尺寸允许 `1e-4` 世界单位误差，跨平台栅格边缘只对覆盖范围比较。
- SeedProbe F1 首两槽应为 `0.1817077994`、`0.2101742029`，白块覆盖 `(247,62)`；仅改 seed 为 `8` 的 `Seed8.mscene.ron` 应覆盖 `(255,37)`，原点位回到黑色。两个版本从 F5 起均因到期清空。ZeroProbe 在所有帧无请求、无 Quad。
- Blend F1 左组中心 `(120,90)` 为 `(137,188,0)`，右组 `(200,90)` 为 `(188,188,0)`。单独将左组前后排序互换应得 `(188,137,0)`。使用透明 RT 定向检查 Additive 保留目标 Alpha。另用同一发射器的两颗重叠、不同年龄颜色验证 `OldestFirst`／`YoungestFirst`。

### Editor 与 Player 复现

1. Editor 打开夹具，保存到验收副本后重开。对一个无渲染实体做一次可撤销的 Inspector 修改，保留脏标记供 Stop 复验。选中主发射器，手动预览到 F3 并暂停。记录 Scene 粒子图与种子，Scrub 到 F1 再回 F3，断言结果一致。处于 Edit 时断言 Game 粒子计数为 0。
2. 进入全局 Play，按表分别通过生产单步入口取 Game F0、F1、F2、F3、F4、F5、F6、F10。Pause 后执行多次 Edit Only Tick，结果保持；再按 Step 恰好前进一格。在一次演练里临时改 Play 世界位姿和组件参数，Stop 后还原编辑快照、撤销栈、选中项、脏标记及处于 F3 的暂停预览。再次 Play 从 F0 起以相同 seed 重放。另做一对 Local／World 发射器，F1 后移动共同父级 `+3` 世界单位，Local 存量随父级移 `+3`，World 存量保留出生基础，新出生均采用新变换。
3. 用以下 PowerShell 运行 Player，在相同尺寸和步数比对 Editor 的状态与取样。实现约定每个发射器在离屏日志输出 `Particle2D frame=<步数> emitter=<夹具实体名> seed=<seed> requested=<累计> spawned=<累计> expired=<累计> dropped_capacity=<累计> alive=<数量> quads=<数量> first_ordinal=<最小存活序号> last_ordinal=<最大存活序号>`。空列表的序号写 `none`。正常运行检查退出 `0` 和 PNG 存在。

```powershell
$base = 'tmp/docs-artifacts/testing-batches/particles-2d'
$run = Join-Path $base ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null
function Invoke-CheckedNative {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with $LASTEXITCODE" }
}
Invoke-CheckedNative -Exe 'cargo' -Arguments @('build','--locked','--release','-p','me-editor','-p','me-player')
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-particles-2d',"$run/editor") |
    Tee-Object -FilePath "$run/editor.log"
$project = "$run/editor/project"
$sceneRoot = 'assets/particles-2d/scenes'
function Capture-Particles {
    param([string]$SceneName, [int]$Frame)
    $label = "$SceneName-f$Frame"
    Invoke-CheckedNative -Exe $player -Arguments @('--project',$project,'--scene',"$sceneRoot/$SceneName.mscene.ron",
        '--width','320','--height','180','--frames',"$Frame",'--headless-capture',"$run/$label.png") |
        Tee-Object -FilePath "$run/$label.log"
    if (-not (Test-Path -LiteralPath "$run/$label.png" -PathType Leaf)) { throw "Missing capture $label" }
}
foreach ($frame in 0,1,2,3,4,5,6,10) { Capture-Particles -SceneName Main -Frame $frame }
Capture-Particles -SceneName Seed8 -Frame 1
Capture-Particles -SceneName Blend -Frame 1
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-canvas-editor',"$run/legacy-regression")
```

4. 定向内核检查覆盖 `duration=2` 步、每轮时间 `0` Burst 1 的循环在 F1／F2／F3／F4 累计为 `1/1/2/2`。独立用例 `duration=1` 步、每秒 15 粒且循环，首次连续发射在 F4。测试全局预算时在内核测试配置将预算设 `4`，两个顺序发射器各请求 `3`，期望先者出生 `3`、后者出生 `1` 并丢 `2`。验证零尺寸／零 Alpha 仍计入存活、非法参数停用、祖先停用清池、恢复时重启，以及一次多子步与逐步调度在静态位姿下的状态一致。回归旧 Canvas 和 3D 场景，确认渲染序与粒子空路径。实现后在批次台账附执行命令、退出码、计数与像素对照，不以规格中的计算值替代实际结果。 [现有抓图参数](../../crates/me-player/src/args.rs) · [旧 Canvas 样例](../../assets/canvas-2d-mvp/README.md)

## 6. GPU Compute 接入及性能对照

- CPU 保留作者配置、会话、发射定额、步序与命令输入。GPU 后端接受同一规范化步参数、实际 seed、每发射器的变换及发射区间，使用相同的 32 位整数抽样。GPU 用粒子状态缓冲、存活扫描与稳定压实、实例缓冲及间接绘制参数提交。先完成死亡统计及容量分配，再写新粒子记录，顺序和丢弃尾部的规则与 CPU 相同。用固定区间或扫描结果决定写入位置，工作组执行顺序不影响 `ordinal`。粒子 Quad 进入第 3 节保序流，资源以设备限制检查与代际退休为准。
- 首次创建后端时检查 Compute、Storage Buffer 和间接绘制能力及预算，能力不足使用 CPU，记录实际后端。调试采样与计数异步回读，只在离屏对照或诊断中等待，不放到窗口帧的主提交链。先在相同固定种子下逐步比对出生序号、计数、裁切、混合和像素，位置与颜色按第 5 节容差。设备丢失时回收派生缓冲，重建会话使用已记录 seed 从第 0 步启动，日志记录重置。
- 性能夹具用 `0/10,000/100,000` 稳定活粒子三档。单发射器最多 10,000，十万档用十个发射器。每个仅在 F1 Burst，寿命 300 秒，固定种子与同一相机，尺寸、混合、纹理、分辨率及布局保持一致。`2560×1440`、关闭 VSync 或采用离屏，固定每帧一步。预热 120 帧、采样 600 帧，至少三轮 CPU/GPU 交替，确认每轮实测存活数、覆盖像素与提交粒子数量相同。
- 报告 CPU 固定步模拟、实例提取与上传耗时，GPU Compute 与世界粒子绘制用支持 `TimestampQuery` 的实际 Pass 时间，另记整帧时间、峰值缓冲及上传字节、draw calls。每档报告中位数与 P95，列出设备、驱动、后端和构建。路标的 `100,000 @ 1440p < 1 ms` 对照 Compute 模拟、压实和生成绘制参数的 GPU 总时间，另列绘制及整帧耗时。无 timestamp 用主机时间注明口径并留待硬件计时复验。 [Phase 3C 性能目标](unity-capability-roadmap.md#phase-3脚本创作调试3d-补全与粒子系统目标二三运行时突破)
