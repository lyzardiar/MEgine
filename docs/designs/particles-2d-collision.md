# 2D CPU 粒子碰撞与层过滤技术规格

本文档承接 [particles-2d.md](particles-2d.md) 首版 2D CPU 粒子规格与 `me-physics` 2D 空间查询管线，定义 2D CPU 粒子连续碰撞扫掠、32 层位掩码与传感器过滤、反弹与寿命折损消亡、`Stage::FixedUpdate` 精确时序、数值边界处理、每步采样预算、Editor 独立预览快照及双端确定性轨迹验收夹具。

---

## 1. 模块边界、`ParticleCollision2D` 作者模型与默认关闭兼容

### 1.1 模块职责切分与架构门禁契约

实现必须通过 `scripts/check-arch.py` 全部六项架构门禁。各 crate 的职责切分与依赖约束如下：

| Crate | 目标源码路径 | 新增与扩展职责 | 行数与依赖约束 |
| --- | --- | --- | --- |
| `me-physics` | `crates/me-physics/src/queries2d.rs`（或旁路子模块 `queries2d_sweep.rs`）及 `lib.rs` | 在 `PhysicsWorld2D` 上提供只读 2D 连续射线／圆盘扫掠（`sweep_particle_2d`）与初始重叠表面投影接口；复用 `QueryFilter2D` 与三级确定性同距决胜键。 | 单文件 `<= 600` 行；`me-physics` 仅依赖 `me-base`、`me-ecs`、`me-app`，严禁反向依赖 `me-vfx`。 |
| `me-vfx` | 新增 `crates/me-vfx/src/collision.rs`；扩展 `config.rs`、`simulation.rs`、`runtime.rs` | `collision.rs` 定义 `ParticleCollision2D`、只读查询特征 `ParticleCollisionQuery2D`（含 `NoopParticleCollisionQuery2D` 与 `&PhysicsWorld2D` 适配器）及单粒子多段扫掠求解器；`config.rs` 挂载并校验 `collision` 字段；`simulation.rs` 接入双层查询预算、统计与空间正逆映射；`runtime.rs` 在固定步只读借用 `Option<Res<PhysicsWorld2D>>`。 | 各文件 `<= 600` 行；`me-vfx` 单向依赖 `me-physics`，维持全仓 crate 有向无环图（DAG）；支持无 ECS／无 Rapier 注入 Mock 查询器执行纯内核单测。 |
| `me-scene` | `crates/me-scene/src/format.rs`、`format/binary.rs`、`format/legacy.rs`、新增 `format/legacy/v{N}.rs` | `SerializedParticleSystem2D` 自动携带 `collision: ParticleCollision2D`；冻结上一版二进制解码器 `legacy/v{N}.rs`，将 `SCENE_SCHEMA_VERSION` 与 `SCENE_BIN_MAGIC` 升版至 `N + 1`。 | 单文件 `<= 600` 行；历史迁移逻辑放入独立 `legacy/v{N}.rs`。 |
| `me-editor` | 粒子预览与检视器模块 | Inspector 暴露 `Collision` 折叠分组并接入单组件场景撤销事务；独立预览维护只读 `PreviewPhysicsSnapshot2D`；新增 `--verify-particles-2d-collision` 无窗口校验入口。 | 单文件 `<= 600` 行；Edit 态严禁写运行态 `PhysicsWorld2D` 或置脏场景。 |
| `me-render` / `me-gpu` | 无新增耦合 | 碰撞结果在 CPU 固定步直接写回存活粒子位姿与寿命，`ParticleSimulation2D::quads()` 输出的 `ParticleQuad2D` 保序流保持不变。 | `me-gpu` 保持零 ECS 依赖；热路径 crate 保持零 `serde_json` 依赖。 |

查询特征隔离遵循两条规则：
1. `ParticleSimulation2D` 新增 `step_with_collision(&mut self, query: &dyn ParticleCollisionQuery2D)`；原有无参 `ParticleSimulation2D::step(&mut self)` 内部委托给零开销 `NoopParticleCollisionQuery2D`（`has_active_colliders() == false`），保持既有调用点签名与行为不变。
2. `me-base`、`me-jobs`、`me-platform`、`me-asset`、`me-gpu`、`me-ui`、`me-project`、`me-hub` 均不直接或传递依赖 `me-vfx` 与 `me-physics`。

### 1.2 `ParticleCollision2D` 作者字段、默认值与参数校验

在 `crates/me-vfx/src/config.rs` 的 `ParticleSystem2D` 末尾新增字段：
`#[serde(default, skip_serializing_if = "ParticleCollision2D::is_default")] pub collision: ParticleCollision2D`

```rust
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleCollision2D {
    pub enabled: bool,
    pub collides_with: u32,
    pub radius_scale: f32,
    pub restitution: f32,
    pub dampen: f32,
    pub lifetime_loss: f32,
    pub max_bounces_per_step: u8,
    pub max_queries_per_step: u32,
}

impl ParticleCollision2D {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
```

全部作者字段、默认值、合法域与校验错误契约如下表所示：

| 声明序 | 字段名 | 类型 | 默认值 | 合法域 | 错误字段路径（`field`） | 非法原因（`ParticleValidationReason`） | 物理与运行时语义 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `enabled` | `bool` | `false` | `false` \| `true` | 无（恒合法） | 无 | 碰撞模块总开关。`false` 时跳过全部查询与逐粒子碰撞分支。 |
| 2 | `collides_with` | `u32` | `u32::MAX` (`0xFFFF_FFFF`) | 任意 `u32` 位掩码 | 无（恒合法） | 无 | 32 个 `SceneLayer` 位掩码，第 `k` 位对应 `SceneLayer(k)`。值为 `0` 时短路跳过查询。 |
| 3 | `radius_scale` | `f32` | `1.0` | 有限值，闭区间 `[0.0, 8.0]` | `"collision.radius_scale"` | 非有限报 `NonFinite`；越界报 `OutOfRange("[0, 8]")` | 碰撞圆半径相对粒子当前可见窄边半尺寸的倍率。`0.0` 退化为零半径连续射线扫掠。 |
| 4 | `restitution` | `f32` | `0.5` | 有限值，闭区间 `[0.0, 1.0]` | `"collision.restitution"` | 非有限报 `NonFinite`；越界报 `OutOfRange("[0, 1]")` | 法向速度反弹恢复系数。`0.0` 法向速度归零贴面滑行，`1.0` 法向速率无损反射。 |
| 5 | `dampen` | `f32` | `0.0` | 有限值，闭区间 `[0.0, 1.0]` | `"collision.dampen"` | 非有限报 `NonFinite`；越界报 `OutOfRange("[0, 1]")` | 每次碰撞的切向速度衰减比例，切向速度乘以 `(1.0 - dampen)`。 |
| 6 | `lifetime_loss` | `f32` | `0.0` | 有限值，闭区间 `[0.0, 1.0]` | `"collision.lifetime_loss"` | 非有限报 `NonFinite`；越界报 `OutOfRange("[0, 1]")` | 每次碰撞折损粒子总寿命的比例。`1.0` 表示首次碰撞当步立即消亡。 |
| 7 | `max_bounces_per_step` | `u8` | `2` | 闭区间 `1..=4` | `"collision.max_bounces_per_step"` | 越界报 `OutOfRange("[1, 4]")` | 单颗粒子在单个固定步内允许执行的最大碰撞反弹次数。 |
| 8 | `max_queries_per_step` | `u32` | `512` | 闭区间 `1..=65_536` | `"collision.max_queries_per_step"` | 越界报 `OutOfRange("[1, 65536]")` | 本发射器在单个固定步内允许发起的底层空间查询最大次数。 |

`ParticleSystem2D::validate(&self)` 按声明序执行校验：
1. 先按当前 `ParticleSystem2D::validate` 的原有顺序校验存量字段，含 `flipbook.validate()`。既有非法输入优先返回原字段名与原因，之后再校验碰撞字段。
2. 无论 `collision.enabled` 取何值，均依次校验 `collision.radius_scale` 至 `collision.max_queries_per_step`。浮点字段先验 `is_finite()` 再验闭区间边界。
3. 场景加载与快照恢复遇到手写越界参数时保留原始 `ParticleSystem2D` 供 Inspector 修复；运行时 `Emitter::sync` 标记 `ParticleDiagnostic2D::InvalidParameters(error)` 并停用该发射器，输出单次去重告警；显式保存场景与预制体实例化拒绝写出未修复的非法参数。

### 1.3 默认关闭零开销与场景归档兼容（`MSCENE12 ..= MSCENE{N} -> MSCENE{N+1}`）

1. **默认关闭运行时零损耗**：
   - `ParticleCollision2D::default().enabled == false`。当 `collision.enabled == false` 时，发射器在 `advance_particles` 外层直接走无碰撞积分循环：每固定步发起 `0` 次物理查询、执行 `0` 次逐粒子碰撞分支、执行 `0` 次 `Local <-> World` 碰撞矩阵往返映射。碰撞占用零 PCG 槽，保留粒子出生采样槽位 `0..=5` 与序列帧随机起相槽位 `6`。
   - 在 `collision.enabled == false` 下，以碰撞接入前的同配置候选为基线。既有粒子夹具（`Main`、`Seed8`、`Blend`）及序列帧随机起相的浮点坐标、Quad 尺寸、颜色、`ordinal`、可用帧索引与五项基础统计逐位一致。
2. **场景归档升版与往返兼容**：
   - 设合入时主线版本为 `N`。校准基线 `746624d` 当前写 `MSCENE24`，合入前若有其他升版则按当时版本顺延。在 `crates/me-scene/src/format/legacy/` 冻结版本 `N` 的实际 RKYV 布局，历史记录补 `ParticleCollision2D::default()`。保留无前缀 v2 与全部已发布解码路径，验证 `MSCENE22` Canvas、`MSCENE23` 粒子序列帧、`MSCENE24` 相机各自字段保真。写出 `SCENE_SCHEMA_VERSION = N + 1` 及其对应二进制魔数。
   - 保存 `.mscene.ron` 时：若 `collision.is_default() == true` 则省略 `collision` 键；若用户修改了任意子字段（即使 `enabled == false`，如 `restitution == 0.8`），`is_default() == false` 完整写出 `collision` 块，重开不丢参。

---

## 2. 固定步查询时序、模拟空间变换与 32 层过滤规范

### 2.1 `Stage::FixedUpdate` 跨系统管线与内核两阶段时序

在每个 `Stage::FixedUpdate` 子步（`dt = Time.fixed_step_seconds()`，默认 `1.0 / 60.0` 秒，合法域 `[0.0001, 0.25]` 秒）内，引擎严格按以下顺序执行：

1. **`ScriptFixedUpdate`（固定步脚本）**：在 `Stage::FixedUpdate` 内执行 `onFixedUpdate` 并应用本步命令。独立的 `Stage::ScriptUpdate` 对应可变帧脚本。
2. **`PhysicsFixedUpdate`（2D 物理步进）**：`me-physics/src/lib.rs` 在此集合内调度 `world2d::step_physics_2d_system`。它在 `world2d/step.rs` 同步本步刚体、普通碰撞体及瓦片轮廓，推进 2D 物理并完成位姿写回。粒子读取该子步完成后的世界快照，对运动碰撞体也使用其快照位姿，扫掠期间几何视为静止。
3. **发射器 `WorldTransform` 层级同步**：`ParticlePlugin2D` 在 `.after(PhysicsFixedUpdate)` 约束下运行 `propagate_transforms_system`，刷新所有发射器（含挂接在刚体或骨骼父节点下的子发射器）在当前子步的世界矩阵。
4. **`particle_fixed_update_2d`（2D 粒子步进）**：
   - `runtime.sync` 按 `(hierarchy_order, entity.to_bits())` 升序同步全部发射器；
   - 只读借用 `Option<Res<PhysicsWorld2D>>`，调用 `simulation.step_with_collision` 分两阶段推进单步模拟：
     - **阶段 A（存量推进、连续扫掠与即时释放）**：清零会话当步查询计数 `session_queries_used = 0`，按发射器排序遍历，每个发射器清零当步计数后按存活粒子 `ordinal` 严格升序（使用 `Vec::retain_mut` 保序）执行：① `age_ticks += 1`，若 `age_ticks >= life_ticks` 则递增 `stats.expired` 并立即回收（`0` 次查询）；② 半隐式积分 `velocity += acceleration * dt`；③ 快路径直推或碰撞路径多段扫掠，若因 `lifetime_loss` 达到 `age_ticks >= life_ticks`，**当场回收粒子并同步递增 `stats.expired` 与 `stats.collision.killed_collision`，立即释放本发射器 `max_particles` 与全局 `MAX_PARTICLES_PER_SESSION_2D`（`262,144`）容量名额**；④ `is_finite` 校验。
     - **阶段 B（新粒子发射）**：按同一发射器顺序分配剩余容量（直接包含阶段 A 自然到期与碰撞消亡刚刚释放的名额），依次处理当步 Burst 与连续发射。新出生粒子 `age_ticks = 0`，**在出生当步不积分速度、不发生位移、不发起碰撞查询**，直接进入本帧渲染提取，下一固定步首次移动。
   - `runtime.report_diagnostics()` 输出去重诊断日志。场景接线显式将粒子步排在同子步的 `ScriptPhysicsEvents` 回调之前。回调中的配置／几何变更在下一子步进入粒子查询视图；此约束在已有场景调度层建立，无需 `me-vfx` 依赖脚本。

```mermaid
flowchart TD
    A["Stage::FixedUpdate 子步开始 (dt = fixed_dt)"] --> B["1. ScriptFixedUpdate: 固定步回调与命令刷新"]
    B --> C["2. PhysicsFixedUpdate: 刚体与碰撞体同步 -> Rapier2D 步进与位姿写回"]
    C --> D["3. propagate_transforms_system: 刷新粒子发射器最新 WorldTransform"]
    D --> E["4. particle_fixed_update_2d: sync_inputs 按 (hierarchy_order, key) 排序"]
    E --> F["阶段 A: 清零本步查询预算, 按发射器序与粒子 ordinal 升序推进存量"]
    F --> G{"age_ticks += 1 是否 >= life_ticks?"}
    G -- "是 (自然到期)" --> H["expired += 1, 立即释放槽位 (0 次查询)"]
    G -- "否 (存活)" --> I["半隐式速度积分: v += a * dt"]
    I --> J{"碰撞开启、掩码非零且查询世界非空?"}
    J -- "否 (快路径)" --> K["无碰撞直线推进: p += v * dt"]
    J -- "是 (碰撞路径)" --> L["映射至世界 XY 平面; 在双层预算与反弹上限内执行连续扫掠"]
    L --> M{"因 lifetime_loss 触发 age_ticks >= life_ticks?"}
    M -- "是 (碰撞消亡)" --> N["expired += 1 且 killed_collision += 1, 当步立即释放容量名额"]
    M -- "否 (存活)" --> O["Local 粒子仅在发生命中/推出时经 f64 逆矩阵写回局部空间"]
    K --> P["有限性检查 is_finite -> 汇总存量 alive"]
    H --> P
    N --> P
    O --> P
    P --> Q["阶段 B: 按发射器序执行 Burst 与连续发射 (立即复用刚释放的名额)"]
    Q --> R["新出生粒子 age_ticks = 0 (当步零位移、零碰撞查询)"]
```

### 2.2 `Local`／`World` 空间正逆映射与有效碰撞半径

所有几何扫掠、圆盘度量与法向反射**统一在世界 XY 平面（欧氏直角坐标系）内执行**，禁止在可能含非均匀缩放或剪切的局部空间内直接做矢量点积反射。

1. **世界平面基底提取**：由 `Plane2D::from_matrix(emitter_world_transform)` 提取三维原点 $\vec{o}_{\text{3d}} = (o_x, o_y, o_z)$ 与二维线性变换矩阵：
   $$\mathbf{B} = \begin{bmatrix} b_{xx} & b_{yx} \\ b_{xy} & b_{yy} \end{bmatrix}, \qquad \Delta = \det(\mathbf{B}) = \operatorname{f64}(b_{xx})\operatorname{f64}(b_{yy}) - \operatorname{f64}(b_{xy})\operatorname{f64}(b_{yx}) \neq 0$$
   支持绕 Z 轴任意旋转、非均匀缩放及镜像翻转（$\Delta < 0$）；若矩阵非有限、偏离世界 XY 平面或 $\Delta = 0$，发射器停用并报告 `ParticleDiagnostic2D::InvalidTransform`。
2. **有效世界碰撞半径 $r_{\text{world}}$**：在通过自然寿命检查后、进入本步扫掠循环前计算一次，并在本步内保持恒定（即使步内 `lifetime_loss` 增加了 `age_ticks` 也不重算本步 $r_{\text{world}}$，防止增长型尺寸曲线导致刚推出安全间隙的粒子在二次子段重陷碰撞体）：
   $$\text{size} = \text{start\_size} \times \text{sample\_size\_curve}\!\left(\frac{\text{age\_ticks}}{\text{life\_ticks}}\right)$$
   $$\text{edge}_x = \text{basis}_p[0] \cdot \text{size}, \qquad \text{edge}_y = \text{basis}_p[1] \cdot \text{size}$$
   $$r_{\text{world}} = 0.5 \times \text{collision.radius\_scale} \times \min\!\left(\|\text{edge}_x.\text{xy}\|_2,\; \|\text{edge}_y.\text{xy}\|_2\right)$$
   其中 $\text{basis}_p$ 在 `Local` 空间取发射器当前步 `plane.basis`，在 `World` 空间取粒子出生时刻固化的 `birth_basis`。取窄边内切圆可防止长条拉伸粒子在窄轴外侧空白区发生悬空碰撞；等比缩放 $\sigma$ 下退化为 $0.5 \cdot \text{size} \cdot \sigma \cdot \text{radius\_scale}$。
3. **`Local` 与 `World` 正逆桥接对照**：
   - **`World` 空间**：直接取 $\vec{p} = \text{position.xy}()$、$\vec{v} = \text{velocity.xy}()$ 求解；存活后写回世界 XY 分量并严格保持出生深度 `position.z = z_birth` 不变。
   - **`Local` 空间**：扫掠前正向映射 $\vec{p} = \vec{o}_{\text{3d}}.\text{xy}() + \mathbf{B}\,\text{position.xy}()$、$\vec{v} = \mathbf{B}\,\text{velocity.xy}()$。若本步全程未发生任何碰撞命中或初始重叠处理，直接按局部增量 `position += velocity * dt` 更新，消除长寿命无碰撞粒子的往返矩阵浮点漂移；一旦发生至少一次命中或重叠处理且粒子存活，步末以 `f64` 精度执行伴随矩阵逆映射写回局部空间（局部 `z = 0.0`）：
     $$\text{position.xy} \leftarrow \mathbf{B}^{-1}(\vec{p} - \vec{o}_{\text{3d}}.\text{xy}()), \qquad \text{velocity.xy} \leftarrow \mathbf{B}^{-1}\vec{v}$$

### 2.3 32 层位掩码与传感器过滤矩阵

粒子碰撞查询固定构造 `crates/me-physics/src/queries2d.rs` 中的 `QueryFilter2D`：

```rust
QueryFilter2D {
    layer_mask: collision.collides_with,
    include_solids: true,
    include_sensors: false,
    exclude_entity: None,
}
```

| 目标实体与碰撞体配置 | `owner.group & collides_with` | 粒子是否命中 | 规范依据 |
| --- | --- | --- | --- |
| 独立静态实心 `Collider2D`（无 `RigidBody2D`，`is_sensor == false`） | `!= 0` | **命中** | `owner.group = 1u32 << layer.min(31)` 与 `collides_with` 按位与非零。 |
| 挂载于激活态 `Fixed`／`Kinematic`／`Dynamic` `RigidBody2D` 的实心 `Collider2D` | `!= 0` | **命中** | 已在 `PhysicsFixedUpdate` 同步至本步最新世界位姿。 |
| 激活态实心 `TilemapCollider2D` 瓦片碰撞块（`is_sensor == false`） | `!= 0` | **命中** | 已注册至 `PhysicsWorld2D` 的有效实心瓦片分块均参与查询。 |
| 任意层匹配但 `is_sensor == true`（Trigger 传感器）的 `Collider2D` 或 `TilemapCollider2D` | `!= 0` | **忽略** | `include_sensors: false` 强制剔除全部传感器。 |
| 实心碰撞体但层位未勾选（含 `collides_with == 0`） | `== 0` | **忽略** | 层掩码按位与为 `0`；`collides_with == 0` 在发射器入口直接短路。 |
| 实体 `SceneLayer(40)` 且 `collides_with` 第 `31` 位为 `1` | `!= 0` | **命中** | `SceneLayer >= 32` 按物理统一规则钳制至第 `31` 层（`0x8000_0000`）。 |
| 实体／祖先 `SceneActive(false)`，或 `Collider2D.enabled == false`／`RigidBody2D.enabled == false` | 任意 | **忽略** | 失活与禁用组件已在 `PhysicsFixedUpdate` 从 `PhysicsWorld2D` 移除。 |
| 挂载在发射器自身实体上的激活实心 `Collider2D` | `!= 0` | **命中** | `exclude_entity: None`，发射器自身 `SceneLayer` 不参与过滤。 |
| 目标 `Collider2D.collision_mask == 0`，但目标 `SceneLayer` 被 `collides_with` 包含 | `!= 0` | **命中** | 单向查询仅检验 `owner.group & collides_with`，不受刚体对 `collision_mask` 影响。 |

`Collider2D` 的单向接触策略属于刚体求解，粒子按现有空间查询语义对其有效实心几何从两侧扫掠。候选来自本步实际注册的 Collider `accepts_query` 过滤。没有物理资源或没有已注册实心几何时走空查询旁路；世界有实心几何但本掩码未命中时，实际发出的扫掠仍按一次计费。

### 2.4 单向只读物理隔离与动态变更规则

1. **单向只读四不变量**：粒子系统仅持有 `&PhysicsWorld2D` 共享引用：① **零动力学反作用**（不对任何刚体施加力、冲量或力矩，不唤醒休眠刚体）；② **零物理事件与回调**（不写入 `PhysicsEvents2D`，不触发脚本 `onCollision*2D`／`onTrigger*2D`）；③ **材质参数单源**（完全由发射器 `restitution` 与 `dampen` 决定，忽略 `Collider2D` 摩擦／弹性及刚体表面速度）；④ **无粒子间互碰**（不在 `PhysicsWorld2D` 注册粒子句柄）。
2. **动态变更响应**：修改 `ParticleSystem2D.collision` 作者字段触发该发射器会话按新参数从 `F0` 重建；移动刚体、绘制瓦片或切换障碍物 `Collider2D.enabled`／`is_sensor`／`SceneLayer`／`SceneActive` **不重置粒子发射器会话**，存活粒子在当步 `PhysicsFixedUpdate` 后立即感知最新几何状态。

---

## 3. 连续扫掠算子、初始重叠推出、同距决胜与反弹剩余步长规范

### 3.1 冻结数值阈值与三路连续扫掠算子

实现必须固定使用以下数值常量，严禁随帧率或发射器缩放动态放宽容差：

| 常量名称 | 固定数值 | 单位 | 规范用途 |
| --- | --- | --- | --- |
| `EPS_DISPLACEMENT` | `1e-6` ($10^{-6}$) | 世界长度 | 待扫掠位移长度静止跳过阈值（$L \le 10^{-6}$ 时消耗 `0` 次查询） |
| `EPS_RADIUS` | `1e-5` ($10^{-5}$) | 世界长度 | 零半径连续射线与有限半径圆盘连续扫掠切换阈值 |
| `EPS_TIE` | `1e-6` ($10^{-6}$) | 世界长度 | 同距命中候选收集容差窗口（对齐 `queries2d.rs`） |
| `EPS_SKIN` ($\varepsilon_{\text{skin}}$) | `1e-4` ($10^{-4}$) | 世界长度 | 碰撞接触与初始重叠推出的外法向安全皮肤间隙 |
| `EPS_NORMAL_PROJ` | `1e-6` ($10^{-6}$) | 世界长度 | `project_point` 表面点与球心退化重合判定阈值 |
| `MAX_PUSHOUT_FLOOR` | `0.25` | 世界长度 | `toi == 0.0` 允许浅层推出的最小深度下界（$\delta_{\max} = \max(2 r_{\text{world}}, 0.25)$） |
| `EPS_REM_TIME` | `1e-7` ($10^{-7}$) | 秒（`s`） | 反弹后剩余时间继续下一段扫掠的最小阈值 |

尺度分离关系 $\text{MAX\_PUSHOUT\_FLOOR}\;(0.25) \gg \varepsilon_{\text{skin}}\;(10^{-4}) > \text{EPS\_RADIUS}\;(10^{-5}) > \text{EPS\_TIE}\;(10^{-6}) = \text{EPS\_DISPLACEMENT}\;(10^{-6})$ 保证接触推出后的安全间隙 $\varepsilon_{\text{skin}}$ 为同距窗口的 $100$ 倍，避免贴面滑行时因浮点舍入重复触发伪零距命中。

对当前子段起点 $\vec{p}$、世界速度 $\vec{v}$ 与剩余时间 $t_{\text{rem}} \in (0, \text{fixed\_dt}]$，令 $\Delta\vec{P} = \vec{v} \cdot t_{\text{rem}}$。为避免大有限值平方溢出，取 $m = \max(|\Delta P_x|, |\Delta P_y|)$ 计算 $L = m \cdot \|\Delta\vec{P} / m\|_2$ 与单位方向 $\hat{d} = (\Delta\vec{P} / m) / \|\Delta\vec{P} / m\|_2$，按 $(L, r_{\text{world}})$ 三路分派：

1. **静止跳过分支（$L \le 10^{-6}$）**：保持 $\vec{p}$ 与 $\vec{v}$ 不变，消耗 `0` 次查询，结束本粒子本步循环。
2. **零半径连续射线分支（$L > 10^{-6}$ 且 $r_{\text{world}} \le 10^{-5}$）**：通过预算检查后计 `1` 次查询，调用 `intersect_ray(Ray::new(p, d_hat), max_toi = L, solid = true)`。`solid = true` 确保起点位于实心体内部时返回 `toi = 0.0`；$d_{\text{hit}} > 0$ 时接触外法线取单位向量 $\hat{n}$（对双面折线边定向使 $\hat{n}\cdot\hat{d} \le 0$），表面命中点为 $\vec{q}_{\text{hit}} = \vec{p} + \hat{d}\,d_{\text{hit}}$。
3. **圆形状连续扫掠分支（$L > 10^{-6}$ 且 $r_{\text{world}} > 10^{-5}$）**：通过预算检查后计 `1` 次查询，以 `Pose::translation(p.x, p.y)`、方向 $\hat{d}$ 与 `Ball::new(r_world)` 调用 `cast_shape`（`max_time_of_impact = L, target_distance = 0.0, stop_at_penetration = true, compute_impact_geometry_on_penetration = true`），100% 拦截任意高速粒子穿越任意薄墙或零厚度折线边。若 `QueryPipeline::cast_shape` 返回首个命中 `first_toi`，则在截断扫掠包围盒 $L_{\text{tie}} = \min(L, \text{first\_toi} + 10^{-6})$ 内收集所有满足 `hit.toi - earliest_toi <= 1e-6` 的过滤后候选子形状及世界单位外法线 $\hat{n}$，交由 3.3 节三级全序键决胜；$d_{\text{hit}} > 0$ 时表面命中点定义为 $\vec{q}_{\text{hit}} = (\vec{p} + \hat{d}\,d_{\text{hit}}) - \hat{n}\,r_{\text{world}}$。

### 3.2 初始重叠（`toi == 0.0`）确定性推出与防卡死算法

当获胜命中满足 `hit.toi == 0.0`（粒子出生在碰撞体内，或刚体在本步移入粒子位置）时，严禁按常规零推进继续循环，严格执行以下三步：

1. **命中记账与原位消亡短路**：递增 `collided_hits += 1`。若 `lifetime_loss > 0.0`，按 3.4 节公式累加 `penalty_ticks`；若 `age_ticks >= life_ticks`，以 $\vec{q}_{\text{hit}} = \vec{p}$ 记录 `last_hit`，同步递增 `killed_collision += 1` 与 `expired += 1`，当场回收粒子并退出循环（无需调用 `project_point`）。
2. **表面投影与二级法线回退链**：若粒子仍存活，对获胜碰撞体调用 `proj = shape.project_point(&collider_pose, p, solid = false)`（传入 `solid = false` 强制投影至最近外表面边界点 $\vec{q}_{\text{surf}} = \text{proj.point}$）。令未归一化分离向量：
   $$\vec{u} = \begin{cases} \vec{q}_{\text{surf}} - \vec{p}, & \text{若 } \text{proj.is\_inside} = \text{true} \\ \vec{p} - \vec{q}_{\text{surf}}, & \text{若 } \text{proj.is\_inside} = \text{false} \end{cases}, \qquad s = \|\vec{u}\|_2$$
   外法线优先级：① 若 $s > 10^{-6}$（`EPS_NORMAL_PROJ`），取 $\hat{n} = \vec{u} / s$；② 否则若 $L > 10^{-6}$，回退逆运动方向 $\hat{n} = -\hat{d}$；③ 否则回退固定向上法线 $\hat{n} = (0.0, 1.0)$。穿透深度定义为：
   $$\delta = \begin{cases} r_{\text{world}} + s, & \text{若 } \text{proj.is\_inside} = \text{true} \\ \max(0.0,\; r_{\text{world}} - s), & \text{若 } \text{proj.is\_inside} = \text{false} \end{cases}$$
3. **浅层推出、深埋限幅与单步强制终止**：令最大推出阈值 $\delta_{\max} = \max(2 r_{\text{world}},\; 0.25)$：
   - **浅层重叠（$\delta \le \delta_{\max}$）**：推出至外表面安全间隙处 $\vec{p} \leftarrow \vec{q}_{\text{surf}} + \hat{n}\cdot(r_{\text{world}} + \varepsilon_{\text{skin}})$；
   - **深埋限幅（$\delta > \delta_{\max}$）**：保持 $\vec{p}$ 原地不变，禁止将深埋于大体积地形内部的粒子跨屏瞬移穿出薄房间背面；
   - **单向反射与防死循环终止**：记录 `last_hit`（`hit_point = q_surf, hit_normal = n_hat`）。计算 $v_n = \vec{v}\cdot\hat{n}$，**仅当 $v_n < 0.0$ 时**施加 3.4 节法向反射与切向阻尼（若 $v_n \ge 0.0$ 则保留原分离速度 $\vec{v}$，防止将正在脱离的粒子弹回体内），随后**立即结束本粒子本步循环**（不消耗剩余 $t_{\text{rem}}$ 做二次扫掠），彻底杜绝狭窄夹缝或双运动学挤压面下的 `toi == 0.0` 死循环。

### 3.3 同距命中（`1e-6`）三级全序决胜与几何无伪边保障

对单次扫掠非空候选集合 $\mathcal{H}$，令 $\text{earliest\_toi} = \min_{h\in\mathcal{H}} h.\text{toi}$，在容差窗口 $\mathcal{H}_{\text{tie}} = \{h \in \mathcal{H} \mid h.\text{toi} - \text{earliest\_toi} \le 10^{-6}\}$ 内按以下**三级字典序全序键**取最小元（禁止在 `1e-6` 窗口筛选前按 `Entity` 提前以原始浮点 `toi` 去重）：

$$\mathcal{K}(h) = \Big(\text{order\_key}(\text{orders},\; h.\text{entity}),\; \text{sub\_key}(h),\; h.\text{handle}.\text{into\_raw\_parts}()\Big)$$

1. **主键 `order_key`**：直接沿用 `events2d::order_key` 的 `(orders.get(entity).unwrap_or(u32::MAX), entity.to_bits())`。无记录与显式最大值同档，按实体键决胜。双端夹具给同距的不同实体明确且相异的 `HierarchyOrder`；报告以场景稳定实体 ID 或夹具内唯一名称关联，运行时 Entity 和 Rapier 句柄仅作进程内诊断。
2. **次键 `sub_key`**：单体槽 `ColliderSlot::Single` 映射为 `(0u8, 0i32, 0i32, sub_shape_index: u32)`；瓦片分块槽 `ColliderSlot::Chunk([chunk_x, chunk_y])` 映射为 `(1u8, chunk_y, chunk_x, sub_shape_index: u32)`（分块坐标按 `(chunk_y, chunk_x)` 升序，后接 `Compound`／`Polyline` 子形状索引），使同实体跨块接缝决胜完全独立于 Rapier `ColliderSet` 历史增删顺序。
3. **末键 `handle.into_raw_parts()`**：`(u32, u32)` 原始句柄升序兜底，构成严格反对称全序。

`raycast_all` 已按实体压缩结果，现有 `raycast` 在由此生成的实体去重结果上挑选同距赢家。粒子新增的 `sweep_particle_2d` 从底层查询收集过滤后的原始命中，保留命中的注册槽和子形状直至同距决胜。注册槽使用 `world2d.rs` 的真实 `ColliderSlot` 绑定，同步更新、删除与重建元数据；Edit 快照沿用同一键规则。现有 `raycast`、`raycast_all`、`intersect_point` 及脚本查询的返回语义保持。无效、超出 `[0,L]` 的 TOI 先剔除；取全体有限候选的最早世界距离建立容差窗，随后从赢家读取 TOI 和法线。

该机制同时保障两类核心几何场景的确定性闭式行为：
- **平直跨格／跨块 `Tilemap` 接缝单次干净反射**：共面邻块 $C_L, C_R$ 在接缝处的外膨胀面光滑相接且内侧拼接竖边在 $10^{-6}$ 同距窗口内不可达（射线命中顶面或圆盘 $r_{\text{world}} > 10^{-5}$ 命中顶面膨胀线均返回一致顶面外法线 $\hat{n}$）；首段由 $\mathcal{K}(h)$ 唯一选定一块推进至表面外 $\varepsilon_{\text{skin}} = 10^{-4}$ 并使反射后法向速度 $v'_n = -\text{restitution}\cdot v_n \ge 0$，次段剩余扫掠全程与整个共面地面保持 $\ge 10^{-4}$ 正间隙，对邻块产生 **`0` 次误撞**。
- **90° 正交凹墙角两次正交轴反射弹出**：无论粒子以非对称角先后命中两墙，还是沿角平分线在 `1e-6` 窗口内同时触达两墙（首段由 $\mathcal{K}(h)$ 先选一墙反射，次段在 $t_{\text{hit},2} \approx 0^+$ 或浅层微推出处命中正交墙面），正交法线 $\hat{n}_x \perp \hat{n}_y$ 的反射算子完全可交换，两段反弹后速度恒为 $\vec{v}_2 = -(1 - \text{dampen})\cdot\text{restitution}\cdot\vec{v}_0$，位于安全自由象限 $[r_{\text{world}} + \varepsilon_{\text{skin}}, +\infty)^2$ 干净弹出。

### 3.4 接触推进、寿命折损消亡、速度分解与剩余步长终止铁律

当获胜命中满足 $d_{\text{hit}} = \text{hit.toi} > 0.0$ 时，严格按以下四步更新：

1. **安全接触点推进**：
   $$f = \operatorname{clamp}\!\left(\frac{d_{\text{hit}}}{L},\; 0.0,\; 1.0\right), \qquad t_{\text{hit}} = f \cdot t_{\text{rem}}, \qquad \vec{p}_{\text{contact}} = \vec{p} + \hat{d} \cdot d_{\text{hit}} + \hat{n} \cdot \varepsilon_{\text{skin}}$$
   令 $\vec{p} \leftarrow \vec{p}_{\text{contact}}$，递增 `collided_hits += 1` 并记录 `last_hit`。
2. **寿命折损量化与消亡守恒**：当 `lifetime_loss > 0.0` 时，向上取整扣除至少 `1` tick：
   $$\text{penalty\_ticks} = \max\!\big(1,\; \lceil \operatorname{f64}(\text{lifetime\_loss}) \times \operatorname{f64}(\text{life\_ticks}) \rceil \text{ as u64}\big)$$
   $$\text{age\_ticks} \leftarrow \text{age\_ticks}.\text{saturating\_add}(\text{penalty\_ticks as u64})$$
   若 `age_ticks >= life_ticks`，同步递增 `stats.expired += 1` 与 `stats.collision.killed_collision += 1`（保持 `spawned == alive + expired` 不变量，其中 `killed_collision <= expired` 为碰撞致死子集），立即回收槽位并结束该粒子循环。
3. **法向恢复与切向阻尼分解**：若粒子存活，计算 $v_n = \vec{v} \cdot \hat{n}$；仅当 $v_n < 0.0$ 时分解并更新速度：
   $$\vec{v}_t = \vec{v} - v_n \hat{n}, \qquad \vec{v} \leftarrow (1.0 - \text{dampen}) \cdot \vec{v}_t - \text{restitution} \cdot v_n \hat{n}$$
   若更新后 $(\vec{p}, \vec{v})$ 出现非有限值，标记 `ParticleDiagnostic2D::NonFiniteState` 并直接丢弃槽位。
4. **剩余步长递推与最大反弹上限安全停驻铁律**：更新 $t_{\text{rem}} \leftarrow \max(0.0,\; t_{\text{rem}} - t_{\text{hit}})$ 与 $b \leftarrow b + 1$：
   - 若 $b < \text{max\_bounces\_per\_step}$ 且 $t_{\text{rem}} > 10^{-7}$（`EPS_REM_TIME`），携带 $(\vec{p}, \vec{v}, t_{\text{rem}})$ 进入下一轮子段扫掠（若下一轮畅通未命中，则推进 $\vec{p} \leftarrow \vec{p} + \vec{v}\cdot t_{\text{rem}}$ 并结束本步）；
   - 若 $t_{\text{rem}} \le 10^{-7}$，正常结束本步；
   - **安全停驻铁律**：若 $b == \text{max\_bounces\_per\_step}$ 时仍有 $t_{\text{rem}} > 0.0$，粒子**必须严格停驻在当前安全接触点 $\vec{p}_{\text{contact}}$**（保留已反射速度 $\vec{v}$ 供下一固定步使用），**严禁追加未经连续扫掠检验的剩余位移 $\vec{v} \cdot t_{\text{rem}}$**，杜绝高频凹角或狭窄走廊在反弹上限处发生二次穿墙。

```rust
while bounces < collision.max_bounces_per_step && t_rem > EPS_REM_TIME {
    let delta = v * t_rem;
    let Some((dir, dist)) = safe_direction_and_length(delta, EPS_DISPLACEMENT) else { break };
    if is_budget_exhausted(emitter_queries_used, collision.max_queries_per_step, session_queries_used, session_limit) {
        if bounces == 0 {
            p += delta; // 分支 A：首扫前耗尽 -> 回退自由弹道
            stats.collision.record_budget_skipped();
        } else {
            // 分支 B：反弹后二次扫掠前耗尽 -> 安全钳制在当前接触点 p，保留已反射速度 v
            stats.collision.record_budget_clamped();
        }
        exhausted_this_step = true;
        break;
    }
    count_one_query(&mut emitter_queries_used, &mut session_queries_used, &mut stats.collision);
    let Some(hit) = query.sweep_particle_2d(p, dir, dist, r_world, filter) else {
        p += delta;
        break;
    };
    if hit.toi == 0.0 {
        return resolve_zero_toi_overlap(hit, &mut p, &mut v, dir, dist, r_world, particle, collision, query, stats);
    }
    let f = (hit.toi / dist).clamp(0.0, 1.0);
    p = p + dir * hit.toi + hit.normal * EPS_SKIN;
    stats.collision.record_hit(particle.ordinal, hit);
    if apply_lifetime_loss_killed(particle, collision.lifetime_loss, stats) {
        return false;
    }
    let vn = v.dot(hit.normal);
    if vn < 0.0 {
        let vt = v - hit.normal * vn;
        v = vt * (1.0 - collision.dampen) - hit.normal * (collision.restitution * vn);
    }
    t_rem = (t_rem - f * t_rem).max(0.0);
    bounces += 1;
}
```

---

## 4. 双层采样预算、耗尽降级、Editor 独立预览与会话恢复

### 4.1 双层每步查询采样预算与计费口径

每个固定步实施**发射器级**与**全局会话级**双层硬上限控制：

| 预算层级 | 字段／常量／方法 | 类型与默认值 | 生命周期与作用域规则 |
| --- | --- | --- | --- |
| 发射器级上限 | `ParticleCollision2D.max_queries_per_step` | `u32 = 512` | 作者持久化字段（范围 `1..=65_536`），不同发射器互不抢占发射器级配额。 |
| 发射器当步已用 | `emitter_queries_used` | `u32 = 0` | 每个固定步进入该发射器存量循环时清零。 |
| 全局会话默认上限 | `DEFAULT_MAX_COLLISION_QUERIES_PER_STEP_2D` | `u32 = 4_096` | `ParticleSimulation2D` 新建实例时的初始全局每步总查询上限。 |
| 全局上限读写接口 | `set_max_collision_queries_per_step(u32)` ／ `max_collision_queries_per_step() -> u32` | `u32` | 支持单测注入紧缩上限（含 `0`）与性能档位调节；`clear()` 保留已设上限。 |
| 全局当步已用 | `step_collision_queries_used() -> u32` | `u32 = 0` | 每次 `step_with_collision` 入口清零，步末保留供只读观测，`clear()` 清零。 |

计费铁律：
- 仅当粒子通过全部零开销短路条件（`collision.enabled == true`、`collides_with != 0`、`query.has_active_colliders() == true`、未自然到期、非出生当步、且待扫掠位移 $L > 10^{-6}$）并实际调用 `query.sweep_particle_2d` 时，计 **`1` 次查询**（无论命中与否；反弹后若仍有 $b < \text{max\_bounces\_per\_step}$、$t_{\text{rem}} > 10^{-7}$ 且剩余位移 $L_{\text{rem}} > 10^{-6}$，验证反射路径畅通的二次扫掠同样计 **`1` 次查询**）。
- 所有零开销短路必须在预算耗尽谓词求值之前执行，确保静止粒子、自然到期粒子与未开启碰撞的发射器绝不消耗预算、不计入跳过计数、不触发预算告警。
- 单段广相候选遍历、同距复核与获胜零距命中的一次表面投影均归入该段费用。成功触顶但无后续待扫掠时，跳过／钳制计数保持零。反弹次数上限先结束子段，单独触达该上限时预算诊断保持原状态。

### 4.2 预算耗尽双分支降级与去重诊断契约

配额按发射器 `(hierarchy_order, emitter_key)` 升序、同发射器内粒子 `ordinal` 升序确定性分配。当待扫掠子段满足 $L > 10^{-6}$ 且触发 `emitter_queries_used >= collision.max_queries_per_step || session_queries_used >= session_limit` 时，执行双分支降级：

| 耗尽发生时机 | 降级分支与位置／速度规则 | 统计与诊断行为 |
| --- | --- | --- |
| **首段扫掠前（`bounces == 0`）** | **【分支 A：自由弹道回退】**<br>执行 $\vec{p} \leftarrow \vec{p} + \vec{v}\,\Delta t$，保留 $\vec{v}$。禁止冻结粒子位置，禁止误删粒子或扣减寿命。 | 查询消耗 `0`；`budget_skipped_particles += 1`、`step_budget_skipped_particles += 1`；置位当步 `CollisionBudgetExhausted`。 |
| **反弹后二次／后续扫掠前（`bounces >= 1`）** | **【分支 B：安全接触点钳制】**<br>停驻在刚推出的安全接触点 $\vec{p}_{\text{contact}}$，保留已反射速度 $\vec{v}'$。**严禁在未扫掠前提下盲走 $\vec{v}'\,t_{\text{rem}}$ 穿透邻墙或地面。** | 额外查询消耗 `0`；`budget_clamped_substeps += 1`、`step_budget_clamped_substeps += 1`；置位当步 `CollisionBudgetExhausted`。 |

诊断与自动恢复规则：
- `ParticleDiagnostic2D` 新增变体 `CollisionBudgetExhausted`（`Display` 文案：`"particle 2D collision query budget exhausted; degraded remaining sweeps"`），快照暴露优先级为 `InvalidParameters > InvalidTransform > NonFiniteState > CollisionBudgetExhausted`。
- `CollisionBudgetExhausted` 为非致命当步状态，不停用发射器：每步进入存量推进前自动清除上一步该标记；若本步预算充足，快照 `diagnostic` 立即自动恢复为 `None`。
- `ParticleRuntime2D` 对每个发射器在同一活跃会话内维护独立的预算耗尽已告警锁存集，会话内波动仅打印一次 `tracing::warn!`，在 `restart`、`stop`、配置重建或场景切换时重置锁存。

### 4.3 碰撞统计结构与离屏结构化日志契约

`ParticleStats2D` 保留五项既有计数字段（维持 `requested == spawned + dropped_capacity` 与常规会话下 `spawned == alive + expired`），新增 `pub collision: ParticleCollisionStats2D`：

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleCollisionHit2D {
    pub particle_ordinal: u64,
    pub hit_entity: Entity,
    pub hit_point: [f32; 2],
    pub hit_normal: [f32; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParticleCollisionStats2D {
    pub queries_used: u64,
    pub collided_hits: u64,
    pub killed_collision: u64,
    pub budget_skipped_particles: u64,
    pub budget_clamped_substeps: u64,
    pub step_queries_used: u32,
    pub step_collided_hits: u32,
    pub step_killed_collision: u32,
    pub step_budget_skipped_particles: u32,
    pub step_budget_clamped_substeps: u32,
    pub last_hit: Option<ParticleCollisionHit2D>,
}
```

离屏结构化日志遵循双行零破坏契约：
1. **首行完全不变**：`Particle2D frame=<步数> emitter=<实体名> seed=<seed|none> requested=<u64> spawned=<u64> expired=<u64> dropped_capacity=<u64> alive=<usize> quads=<usize> first_ordinal=<u64|none> last_ordinal=<u64|none>` 保持原格式及已有的可选 `frame_indices` 后缀，既有粒子与序列帧解析器继续读取同一语义。
2. **次行碰撞诊断**：紧随其后输出独立碰撞统计行（浮点采用 `{:.4}` 且将 `-0.0` 归一化为 `0.0000`）：
   ```text
   Particle2DCollision frame=<步数> emitter=<实体名> enabled=<bool> step_queries=<u32> total_queries=<u64> step_hits=<u32> total_hits=<u64> step_killed=<u32> total_killed=<u64> step_skipped=<u32> total_skipped=<u64> step_clamped=<u32> total_clamped=<u64> hit_entities=<逗号分隔当步命中实体名|none> last_hit_point=<x,y|none> last_hit_normal=<nx,ny|none>
   ```

### 4.4 Editor 独立预览 `PreviewPhysicsSnapshot2D` 与 `Play / Pause / Step / Stop` 恢复

1. **Edit 态只读碰撞快照 `PreviewPhysicsSnapshot2D`**：
   - Editor 在 `Edit` 模式下选中发射器运行 Scene 局部预览（`Play / Pause / Step / Restart / Scrub`）时，采集当前编辑 `World` 中层级激活、变换合法且启用的 `Collider2D` 与 `TilemapCollider2D`（含 `ComputedTileColliderChunks2D` 静态块几何），按 `(hierarchy_order, entity.to_bits())` 升序构建独立只读 Rapier `ColliderSet` 与广相查询结构，实现 `ParticleCollisionQuery2D`。
   - **四不隔离铁律**：① 不步进任何 `RigidBody2D` 动力学；② 不改写场景实体 `LocalTransform`／`WorldTransform`；③ 不置位 `scene_dirty`、不写撤销历史；④ 不读写运行态 `PhysicsWorld2D` 与 `PhysicsEvents2D`。
2. **代际失效与 Scrub 确定性重放**：
   - 维护单调递增 `physics_snapshot_generation`。当编辑态下任意激活碰撞体新增／删除／改参、瓦片碰撞块更新、碰撞体或其祖先变换／层级／激活态／`SceneLayer` 变化，或选中发射器配置／变换变化（含 Undo/Redo）时，立即递增代际号、丢弃旧代际后台异步重放任务并重建 `PreviewPhysicsSnapshot2D`。
   - Scrub 拖动目标步 $F_k$（`0 <= k <= 18_000`）时，捕获不可变的 `Arc<PreviewPhysicsSnapshot2D>`、`actual_seed` 与作者配置从 `F0` 确定性重放至 $F_k$。在同一快照代际下，顺序播放至 $F_k$ 与跨步往返拖动（如 `F5 -> F1 -> F2`）得到的粒子坐标、速度、`ParticleCollisionStats2D` 与 Quad 流逐项完全一致。
3. **全局 `Play -> Pause -> Step -> Stop` 六要素恢复**：
   - **Play**：保存编辑态六要素快照（① 编辑场景作者数据与变换、② 撤销／重做栈、③ 选中项、④ `scene_dirty`、⑤ 局部预览播控态／步数 $F_k$／`actual_seed`、⑥ 局部预览最近已完成画面与碰撞统计），挂起局部预览，初始化全新运行态 `PhysicsWorld2D` 与 `ParticleRuntime2D`。
   - **Pause / Step**：`Pause` 期间冻结运行态物理与全部粒子位置、速度、`step_queries_used` 及碰撞统计；`Step` 经生产公共单步入口驱动恰好一次 `Stage::FixedUpdate`（物理先步进 1 步，粒子后以归零本步预算步进 1 步）。
   - **Stop**：调用 `reset_particle_simulation_2d` 与 `reset_physics_2d` 清空运行态粒子、查询计数、告警锁存与 GPU 缓冲，原子还原编辑态六要素，按还原后的编辑场景重建 `PreviewPhysicsSnapshot2D` 并重绑挂起的独立预览。

---

## 5. 原创轨迹夹具、逐步真值表与双端无窗口验收

### 5.1 全局验收冻结契约与资产清单

1. **画幅、相机与像素双射**：夹具工程位于 `assets/particles-2d-collision/`。离屏目标固定为 `320 × 180` sRGB（`Rgba8UnormSrgb`），清屏纯黑 `RGB(0, 0, 0)`。正交相机位于 `(0.0, 0.0, 10.0)` 朝 `-Z`，`orthographic_half_height = 4.5`（可视范围 `[-8.0, +8.0] × [-4.5, +4.5]`，`20.0 px / 世界单位`），世界坐标 `(x, y)` 映射至屏幕像素 `(round(160.0 + 20.0 * x), round(90.0 - 20.0 * y))`。粒子视觉边长统一设为 `0.40` 世界单位（`8 × 8 px` 纯色无纹理 Quad）。除 `SeamTilemap` 外，其余测试碰撞体均仅挂载 `Collider2D` 而不挂载 `SpriteRenderer`，避免遮挡像素断言。
2. **固定步长与误差容限**：`dt = 1.0_f64 / 60.0_f64` 秒；`F0` 不执行 `FixedUpdate`。CPU 坐标与速度容差为 `±1e-4` 世界单位；纯色通道像素容差为 `±1`（`0..=255`），反事实黑底采样点必须严格为 `RGB(0, 0, 0)`。
3. **资产与 `.meta` 侧车配对清单**（`schema_version: 2`，提交前通过 `npm run check:asset-meta`）：

| 资产相对路径 | 配对 `.meta` 侧车路径 | 固定 `AssetGuid` 字节元组 | 导入器与承载内容 |
| --- | --- | --- | --- |
| `assets/particles-2d-collision/scenes/SweepAndFilter.mscene.ron` | 同路径 `.meta` | `((140, 33, 212, 160, 91, 17, 78, 114, 154, 16, 63, 141, 113, 192, 1, 1))` | `Scene`：承载 **T1**（上跑道 `y = +2.0`）与 **T2**（下跑道 `y = -2.0`）。 |
| `assets/particles-2d-collision/scenes/TieAndCorner.mscene.ron` | 同路径 `.meta` | `((140, 33, 212, 160, 91, 17, 78, 114, 154, 16, 63, 141, 113, 192, 1, 2))` | `Scene`：四象限分区承载 **T3a**、**T3b**、**T4a**、**T4b**。 |
| `assets/particles-2d-collision/scenes/BudgetAndRegression.mscene.ron` | 同路径 `.meta` | `((140, 33, 212, 160, 91, 17, 78, 114, 154, 16, 63, 141, 113, 192, 1, 3))` | `Scene`：承载 **T6**（`HierarchyOrder(5)` 默认关闭）与 **T5**（`HierarchyOrder(10)` 预算降级）。 |
| `assets/particles-2d-collision/textures/seam_tile.png` | 同路径 `.meta` | `((140, 33, 212, 160, 91, 17, 78, 114, 154, 16, 63, 141, 113, 192, 2, 1))` | `Texture`：`4 × 4` RGBA8 暗石板纯色纹理 `RGB(48, 56, 68)`（`pixels_per_unit = 4.0`, `Point`）。 |
| `assets/particles-2d-collision/tiles/SeamBlock.tile.ron` | 同路径 `.meta` | `((140, 33, 212, 160, 91, 17, 78, 114, 154, 16, 63, 141, 113, 192, 2, 2))` | `Tile`：绑定 `seam_tile.png` 并启用 `[1.0, 1.0]` 满格实心碰撞轮廓。 |

### 5.2 六组确定性轨迹夹具配置（T1～T6 及内核补充 T5b）

以下发射器未显式列出的字段统一取：`simulation_space = World`，`shape = Point`，`acceleration = [0.0, 0.0]`，`rate_per_second = 0.0`，`looping = false`，`duration = 1.0`，`start_size = [0.40, 0.40]`，`size_curve = []`，`color_gradient = []`。

1. **轨迹 T1（有限半径圆扫掠高速跨越薄墙 + 反弹后剩余步长二次扫掠，场景 `SweepAndFilter`）**
   - `T1_Emitter`：位置 `(0.0000, 2.0000, 0.0)`，`HierarchyOrder(10)`，`bursts = [(0.0, 1)]`，`max_particles = 4`，`direction_degrees = [0.0, 0.0]`，`start_speed = [60.0, 60.0]`（单步位移 `1.0000`），`lifetime = [4.0/60.0; 2]`（`4` 步），`start_color = [0.0, 1.0, 1.0, 1.0]`（纯青 `RGB(0, 255, 255)`），`seed = Fixed(1)`。碰撞：`enabled = true, collides_with = u32::MAX, radius_scale = 0.5`（**有效圆半径 $r_{\text{world}} = 0.1000$，覆盖 `cast_shape(Ball)` 分支**），`restitution = 0.5, dampen = 0.0, lifetime_loss = 0.0, max_bounces_per_step = 2, max_queries_per_step = 64`。
   - `ThinWall`：位置 `(0.5200, 2.0000, 0.0)`，`SceneLayer(0)`，`HierarchyOrder(11)`，`Cuboid { half_extents: [0.0200, 0.6000] }`，`is_sensor = false`（墙厚 `0.0400` 远小于步长 `1.0000` 与直径 `0.2000`，左表面 `x = 0.5000`）。
   - 闭式真值：`F2` 第 1 次圆扫掠在圆心行进 `d_hit = 0.4000`（`f = 0.40`，表面触点 `(0.5000, 2.0000)`）命中 `ThinWall`，推出至 `(0.3999, 2.0000)`，反射速度 `(-30.0000, 0.0000)`；第 2 次扫掠验证剩余 `0.0100 s` 路径 `(-0.3000, 0.0000)` 畅通，落位 **`(0.0999, 2.0000)`**（当步 `queries = 2, hits = 1`）。

2. **轨迹 T2（32 层过滤 + 传感器穿透 + `lifetime_loss = 1.0` 当步消亡让位，场景 `SweepAndFilter`）**
   - `T2_Emitter`：位置 `(-3.0000, -2.0000, 0.0)`，`HierarchyOrder(20)`，`max_particles = 1`，`bursts = [(0.0, 1), (1.0/60.0, 1)]`（`F1` 与 `F2` 各请求 `1` 颗），`direction_degrees = [0.0, 0.0]`，`start_speed = [180.0, 180.0]`（单步位移 `3.0000`），`lifetime = [10.0/60.0; 2]`，`start_color = [0.0, 1.0, 0.0, 1.0]`（纯绿 `RGB(0, 255, 0)`），`seed = Fixed(2)`。碰撞：`enabled = true, collides_with = 1 << 1`（`0x0000_0002`），`radius_scale = 0.0`（覆盖零半径 `intersect_ray` 分支），`restitution = 0.5, dampen = 0.0, lifetime_loss = 1.0, max_bounces_per_step = 2, max_queries_per_step = 64`。
   - 沿途三道碰撞体（中心 `y = -2.0000`，`half_extents = [0.1000, 0.5000]`）：① `Layer2_Wall` 中心 `(-2.2000, -2.0000, 0.0)`，`SceneLayer(2), is_sensor = false`（层不匹配跳过）；② `Sensor_Zone` 中心 `(-1.4000, -2.0000, 0.0)`，`SceneLayer(1), is_sensor = true`（传感器跳过）；③ `Kill_Wall` 中心 `(-0.4000, -2.0000, 0.0)`，`SceneLayer(1), is_sensor = false`（左表面 `x = -0.5000`）。
   - 闭式真值：`F2` 存量阶段 `ord 0` 单次射线扫掠连续穿透前两道障碍后在 `(-0.5000, -2.0000)` 命中 `Kill_Wall` 立即消亡（`queries = 1, hits = 1, killed = 1, expired = 1`，无二次扫掠），释放唯一容量槽位；紧接着阶段 B 发射 `ord 1` 复用槽位出生在 `(-3.0000, -2.0000)`（`dropped_capacity = 0, alive = 1`）。

3. **轨迹 T3a（初始重叠 `toi == 0.0` 最近表面推出，场景 `TieAndCorner`）**
   - `OverlapBox`：中心 `(-3.0500, 0.0000, 0.0)`，`SceneLayer(0)`，`HierarchyOrder(5)`，`Cuboid { half_extents: [0.1000, 0.2500] }`（`x ∈ [-3.1500, -2.9500], y ∈ [-0.2500, +0.2500]`）。
   - `T3a_Emitter`：位置 `(-3.0000, 0.0000, 0.0)`（嵌入 `OverlapBox` 内，距右表面 `0.0500` 最近），`HierarchyOrder(6)`，`bursts = [(0.0, 1)]`，`direction_degrees = [180.0, 180.0]`，`start_speed = [6.0, 6.0]`（`v_0 = (-6.0000, 0.0000)`），`lifetime = [2.0/60.0; 2]`（`2` 步），`start_color = [1.0, 0.0, 0.0, 1.0]`（纯红 `RGB(255, 0, 0)`），`seed = Fixed(3)`。碰撞：`enabled = true, collides_with = 1 << 0, radius_scale = 0.0, restitution = 0.0, dampen = 0.0, lifetime_loss = 0.0`。
   - 闭式真值：`F2` 触发 `toi = 0.0`，`project_point(solid = false)` 求得最近表面点 `(-2.9500, 0.0000)` 与外法线 `(+1.0000, 0.0000)`，浅层推出（$\delta = 0.0500 \le 0.25$）至 **`(-2.9499, 0.0000)`**，向内速度钳零为 `(0.0000, 0.0000)` 并立即终止当步循环（`queries = 1, hits = 1`）。

4. **轨迹 T3b（同距共面双碰撞体 `HierarchyOrder` 全序决胜，场景 `TieAndCorner`）**
   - `TieWall_A`：中心 `(-6.2000, 1.4000, 0.0)`，`HierarchyOrder(10)`，`Cuboid { half_extents: [0.4000, 0.2000] }`（上表面 `y = 1.6000`）；`TieWall_B`：中心 `(-5.8000, 1.4000, 0.0)`，`HierarchyOrder(20)`，同尺寸（在 `x ∈ [-6.2000, -5.8000], y = 1.6000` 共面重叠）。
   - `T3b_Emitter`：位置 `(-6.0000, 2.0000, 0.0)`，`HierarchyOrder(25)`，`bursts = [(0.0, 1)]`，`direction_degrees = [270.0, 270.0]`，`start_speed = [60.0, 60.0]`，`lifetime = [4.0/60.0; 2]`，`start_color = [1.0, 1.0, 0.0, 1.0]`（纯黄 `RGB(255, 255, 0)`），`seed = Fixed(3)`。碰撞：`enabled = true, collides_with = 1 << 0, radius_scale = 0.0, restitution = 0.5, dampen = 0.0, lifetime_loss = 0.0, max_bounces_per_step = 2`。
   - 闭式真值：`F2` 第 1 次扫掠在 `y = 1.6000` 同时触达两墙（`Δtoi = 0`），按 `HierarchyOrder(10) < HierarchyOrder(20)` `100%` 选定 `TieWall_A`（内核单测同时验证逆序插入碰撞体时仍归属 `TieWall_A`）；第 2 次扫掠推进反射余量至 **`(-6.0000, 1.9001)`**（`queries = 2, hits = 1`）。

5. **轨迹 T4a（90° 凹墙角单步二次正交反弹，场景 `TieAndCorner`）**
   - `Corner_Right`：中心 `(2.5000, 2.1000, 0.0)`，`HierarchyOrder(31)`，`Cuboid { half_extents: [0.2000, 0.8000] }`（左表面 `x = 2.3000`）；`Corner_Top`：中心 `(1.9000, 2.7000, 0.0)`，`HierarchyOrder(32)`，`Cuboid { half_extents: [0.8000, 0.2000] }`（下表面 `y = 2.5000`）。
   - `T4a_Emitter`：位置 `(2.0000, 2.0000, 0.0)`，`HierarchyOrder(30)`，`bursts = [(0.0, 1)]`，`direction_degrees = [45.0, 45.0]`，`start_speed = [84.852814, 84.852814]`（`v_0 = (+60.0000, +60.0000)`），`lifetime = [4.0/60.0; 2]`，`start_color = [0.0, 1.0, 1.0, 1.0]`（纯青），`seed = Fixed(4)`。碰撞：`enabled = true, collides_with = 1 << 0, radius_scale = 0.0, restitution = 0.5, dampen = 0.2, lifetime_loss = 0.0, max_bounces_per_step = 3`（允许两次墙角反射后执行第 3 次畅通余量扫掠）。
   - 闭式真值：`F2` 第 1 次扫掠在 `f_1 = 0.30` 命中 `Corner_Right` 于 `(2.3000, 2.3000)`，推出至 `(2.2999, 2.3000)`，`v_1 = (-30.0000, +48.0000)`；第 2 次扫掠在 `f_2 = 5/14` 命中 `Corner_Top` 于 `(2.1749, 2.5000)`，推出至 `(2.1749, 2.4999)`，双轴反向得 `v_2 = (-24.0000, -24.0000)`；第 3 次扫掠验证剩余 `0.45/60 s` 位移 `(-0.1800, -0.1800)` 畅通，终点精确为 **`(1.9949, 2.3199)`**（`queries = 3, hits = 2`，命中序 `Corner_Right,Corner_Top`）。内核单测须附加验证：若将 `max_bounces_per_step` 降为 `2`，粒子在第 2 次反射后严格停驻在安全接触点 `(2.1749, 2.4999)`（`queries = 2, hits = 2`），不追加未扫掠余量。

6. **轨迹 T4b（有限半径圆扫掠跨分块 `Tilemap` 平直接缝单次反弹，场景 `TieAndCorner`）**
   - `SeamTilemap`：位置 `(3.0000, -2.5000, 0.0)`，`HierarchyOrder(41)`，挂载 `Tilemap`（`cell_size = [1.0, 1.0]`）与 `TilemapCollider2D`，在格子 `(-1, -1)`（分块 `[-1, -1]`，世界 `[2.0, 3.0] × [-3.5, -2.5]`）与格子 `(0, -1)`（分块 `[0, -1]`，世界 `[3.0, 4.0] × [-3.5, -2.5]`）放置 `SeamBlock.tile.ron`（占据屏幕 `u ∈ [200, 240], v ∈ [140, 160]`），在 `(3.0000, -2.5000)` 形成真实跨分块水平接缝。
   - `T4b_Emitter`：位置 `(2.6000, -2.0000, 0.0)`，`HierarchyOrder(40)`，`bursts = [(0.0, 1)]`，`direction_degrees = [315.0, 315.0]`，`start_speed = [84.852814, 84.852814]`（`v_0 = (+60.0000, -60.0000)`），`lifetime = [4.0/60.0; 2]`，`start_color = [0.0, 1.0, 0.0, 1.0]`（纯绿），`seed = Fixed(4)`。碰撞：`enabled = true, collides_with = 1 << 0, radius_scale = 0.5`（$r_{\text{world}} = 0.1000$），`restitution = 0.5, dampen = 0.2, lifetime_loss = 0.0, max_bounces_per_step = 2`。
   - 闭式真值：`F2` 第 1 次圆扫掠在 `f = 0.40`（圆心 `(3.0000, -2.4000)`，底点正中跨块接缝 `(3.0000, -2.5000)`）命中实际瓦片轮廓的顶面外法线 `(0.0000, +1.0000)`，推出至 `(3.0000, -2.3999)`，`v_1 = (+48.0000, +30.0000)`。第 2 次扫掠零误撞，终点为 **`(3.4800, -2.0999)`**（`queries = 2, hits = 1`）。若瓦片轮廓已连通，生产夹具只要求同一实体、顶面法线及一次反射；在几何单测中为同实体单独注入两条等距分块候选，验证左分块 `(chunk_y = -1, chunk_x = -1)` 获胜，逆序注入结果相同。

7. **轨迹 T5、T5b 与 T6（每步采样预算耗尽降级与自动恢复 + 默认关闭零开销，场景 `BudgetAndRegression`）**
   - `T6_LegacyEmitter`：`HierarchyOrder(5)`（排在 `T5_Emitter` 之前，验证未开启碰撞的发射器消耗 `0` 次预算），位置 `(0.0000, -2.5000, 0.0)`，省略 `collision` 字段（缺省 `enabled = false`），`bursts = [(0.0, 1)]`，`direction_degrees = [0.0, 0.0]`，`start_speed = [60.0, 60.0]`，`lifetime = [4.0/60.0; 2]`，`start_color = [1.0, 1.0, 1.0, 1.0]`（纯白），`seed = Fixed(1)`。前方放置实心墙 `T6_SolidWall`（中心 `(0.5000, -2.5000, 0.0)`，`half_extents = [0.1000, 0.6000]`），`T6` 粒子在 `F2` 无视该墙直穿至 `(1.0000, -2.5000)`，全程 `queries = 0`。
   - `T5_Emitter`：`HierarchyOrder(10)`，位置 `(0.0000, 1.8000, 0.0)`，`bursts = [(0.0, 4)]`，`shape = Box { half_extents: [0.0000, 1.5000] }`，`direction_degrees = [0.0, 0.0]`，`start_speed = [60.0, 60.0]`，`lifetime = [4.0/60.0; 2]`，`start_color = [1.0, 0.0, 1.0, 1.0]`（洋红 `RGB(255, 0, 255)`），`seed = Fixed(89)`（PCG 槽位 `1` 确定性生成四条分离跑道：`ord 0: y = 1.4764`、`ord 1: y = 0.7259`、`ord 2: y = 3.1930`、`ord 3: y = 2.4586`）。碰撞：`enabled = true, collides_with = 1 << 0, radius_scale = 0.0, restitution = 0.5, dampen = 0.0, lifetime_loss = 0.0, max_bounces_per_step = 2`，**`max_queries_per_step = 4`**。前方挡板 `BarrierWall` 中心 `(0.4200, 1.8000, 0.0)`，`half_extents = [0.0200, 1.8000]`（左表面 `x = 0.4000`）。
   - 闭式真值：`F2` 按 `ordinal` 升序，`ord 0`（主扫掠命中 + 余量扫掠畅通 = `2` 次）与 `ord 1`（主扫掠命中 + 余量扫掠畅通 = `2` 次）用满 `4` 次配额反弹至 `x = 0.0999`；`ord 2, 3` 触发**分支 A**（`budget_skipped_particles = 2`）回退自由弹道穿至 `x = 1.0000`，当步暴露 `CollisionBudgetExhausted`。`F3` 与 `F4` 中 4 颗粒子各自仅需 `1` 次畅通扫掠（共 `4 <= 4` 次），`step_skipped = 0`，快照 `diagnostic` 在 `F3` 自动恢复为 `None`。
   - **内核单测补充 `T5b`（分支 B 安全钳制真值）**：保持 `T5` 配置不变，仅将 `max_queries_per_step` 设为 `3`。断言 `F2` 中 `ord 0` 用 `2` 次到达 `(0.0999, 1.4764)`；`ord 1` 第 3 次扫掠命中 `BarrierWall` 后因预算耗尽触发**分支 B**（`budget_clamped_substeps = 1`），安全停驻在接触点 **`(0.3999, 0.7259)`** 且速度为 `(-30.0000, 0.0000)`；`ord 2, 3` 触发分支 A（`budget_skipped_particles = 2`）到达 `(1.0000, 3.1930)` 与 `(1.0000, 2.4586)`。

### 5.3 T1～T6 逐步精确计数、碰撞实体、世界坐标与像素真值大表

表格中生命周期记为 `req/spw/exp/drop/alive`，碰撞指标统一记为 **`当步/累计`**（除 `T5b` 外，场景 `T1..T6` 中 `clamped` 全程为 `0/0`）。

#### 表 5-1：场景 `SweepAndFilter`（轨迹 T1 + T2）

| 轨迹 | 步号 | `req/spw/exp/drop/alive` | `queries` | `hits` | `killed` | `skipped` | 当步命中实体 | 存活粒子世界坐标 `(x, y)` 与速度 `(vx, vy)` | `320×180` 像素断言 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **T1** | `F0` | `0/0/0/0/0` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `none` | `(160, 50) = (0, 0, 0)` |
| **T1** | `F1` | `1/1/0/0/1` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: `(0.0000, 2.0000)`, `v = (60.0000, 0.0000)` | `(160, 50) = (0, 255, 255)` |
| **T1** | `F2` | `1/1/0/0/1` | **`2/2`** | **`1/1`** | `0/0` | `0/0` | `ThinWall` | `ord 0`: **`(0.0999, 2.0000)`**, `v = (-30.0000, 0.0000)` | `(162, 50) = (0, 255, 255)`；穿墙 `(180, 50) = (0, 0, 0)` |
| **T1** | `F3` | `1/1/0/0/1` | `1/3` | `0/1` | `0/0` | `0/0` | `none` | `ord 0`: `(-0.4001, 2.0000)`, `v = (-30.0000, 0.0000)` | `(152, 50) = (0, 255, 255)`；`(162, 50) = (0, 0, 0)` |
| **T1** | `F4` | `1/1/0/0/1` | `1/4` | `0/1` | `0/0` | `0/0` | `none` | `ord 0`: `(-0.9001, 2.0000)`, `v = (-30.0000, 0.0000)` | `(142, 50) = (0, 255, 255)` |
| **T1** | `F5` | `1/1/1/0/0` | `0/4` | `0/1` | `0/0` | `0/0` | `none` | `none`（自然到期） | `(142, 50) = (0, 0, 0)` |
| **T2** | `F0` | `0/0/0/0/0` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `none` | `(100, 130) = (0, 0, 0)` |
| **T2** | `F1` | `1/1/0/0/1` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: `(-3.0000, -2.0000)` | `(100, 130) = (0, 255, 0)` |
| **T2** | `F2` | **`2/2/1/0/1`** | **`1/1`** | **`1/1`** | **`1/1`** | `0/0` | `Kill_Wall` | `ord 0` 穿透 `Layer2_Wall` 与 `Sensor_Zone` 后消亡；**`ord 1` 复用槽位出生在 `(-3.0000, -2.0000)`** | `(100, 130) = (0, 255, 0)`；`(114/130/150/160, 130)` 全为 `(0, 0, 0)` |
| **T2** | `F3` | `2/2/2/0/0` | `1/2` | `1/2` | `1/2` | `0/0` | `Kill_Wall` | `ord 1` 命中 `Kill_Wall` 消亡，`none` | `(100, 130) = (0, 0, 0)`；`(150, 130) = (0, 0, 0)` |
| **T2** | `F4..F5` | `2/2/2/0/0` | `0/2` | `0/2` | `0/2` | `0/0` | `none` | `none` | `(100, 130) = (0, 0, 0)` |

#### 表 5-2：场景 `TieAndCorner`（轨迹 T3a + T3b + T4a + T4b）

| 轨迹 | 步号 | `req/spw/exp/drop/alive` | `queries` | `hits` | `killed` | `skipped` | 当步命中实体序 | 存活粒子世界坐标 `(x, y)` 与速度 `(vx, vy)` | `320×180` 像素断言 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **T3a** | `F0` | `0/0/0/0/0` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `none` | `(100, 90) = (0, 0, 0)` |
| **T3a** | `F1` | `1/1/0/0/1` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: `(-3.0000, 0.0000)`（嵌入 `OverlapBox`） | `(100, 90) = (255, 0, 0)` |
| **T3a** | `F2` | `1/1/0/0/1` | **`1/1`** | **`1/1`** | `0/0` | `0/0` | `OverlapBox` | `ord 0`: **`(-2.9499, 0.0000)`**, `v = (0.0000, 0.0000)` | `(101, 90) = (255, 0, 0)` |
| **T3a** | `F3..F5` | `1/1/1/0/0` | `0/1` | `0/1` | `0/0` | `0/0` | `none` | `none` | `(101, 90) = (0, 0, 0)` |
| **T3b** | `F0` | `0/0/0/0/0` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `none` | `(40, 50) = (0, 0, 0)` |
| **T3b** | `F1` | `1/1/0/0/1` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: `(-6.0000, 2.0000)`, `v = (0.0000, -60.0000)` | `(40, 50) = (255, 255, 0)` |
| **T3b** | `F2` | `1/1/0/0/1` | **`2/2`** | **`1/1`** | `0/0` | `0/0` | **`TieWall_A`** | `ord 0`: **`(-6.0000, 1.9001)`**, `v = (0.0000, 30.0000)` | `(40, 52) = (255, 255, 0)`；穿墙 `(40, 70) = (0, 0, 0)` |
| **T3b** | `F3` | `1/1/0/0/1` | `1/3` | `0/1` | `0/0` | `0/0` | `none` | `ord 0`: `(-6.0000, 2.4001)`, `v = (0.0000, 30.0000)` | `(40, 42) = (255, 255, 0)` |
| **T3b** | `F4` | `1/1/0/0/1` | `1/4` | `0/1` | `0/0` | `0/0` | `none` | `ord 0`: `(-6.0000, 2.9001)`, `v = (0.0000, 30.0000)` | `(40, 32) = (255, 255, 0)` |
| **T3b** | `F5` | `1/1/1/0/0` | `0/4` | `0/1` | `0/0` | `0/0` | `none` | `none` | `(40, 32) = (0, 0, 0)` |
| **T4a** | `F0` | `0/0/0/0/0` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `none` | `(200, 50) = (0, 0, 0)` |
| **T4a** | `F1` | `1/1/0/0/1` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: `(2.0000, 2.0000)`, `v = (60.0000, 60.0000)` | `(200, 50) = (0, 255, 255)` |
| **T4a** | `F2` | `1/1/0/0/1` | **`3/3`** | **`2/2`** | `0/0` | `0/0` | **`Corner_Right,Corner_Top`** | `ord 0`: **`(1.9949, 2.3199)`**, `v = (-24.0000, -24.0000)` | `(200, 44) = (0, 255, 255)`；穿角 `(220, 30) = (0, 0, 0)` |
| **T4a** | `F3` | `1/1/0/0/1` | `1/4` | `0/2` | `0/0` | `0/0` | `none` | `ord 0`: `(1.5949, 1.9199)`, `v = (-24.0000, -24.0000)` | `(192, 52) = (0, 255, 255)` |
| **T4a** | `F4` | `1/1/0/0/1` | `1/5` | `0/2` | `0/0` | `0/0` | `none` | `ord 0`: `(1.1949, 1.5199)`, `v = (-24.0000, -24.0000)` | `(184, 60) = (0, 255, 255)` |
| **T4a** | `F5` | `1/1/1/0/0` | `0/5` | `0/2` | `0/0` | `0/0` | `none` | `none` | `(184, 60) = (0, 0, 0)` |
| **T4b** | `F0` | `0/0/0/0/0` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `none` | `(212, 130) = (0, 0, 0)` |
| **T4b** | `F1` | `1/1/0/0/1` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: `(2.6000, -2.0000)`, `v = (60.0000, -60.0000)` | `(212, 130) = (0, 255, 0)` |
| **T4b** | `F2` | `1/1/0/0/1` | **`2/2`** | **`1/1`** | `0/0` | `0/0` | **`SeamTilemap`** | `ord 0`: **`(3.4800, -2.0999)`**, `v = (48.0000, 30.0000)` | `(230, 132) = (0, 255, 0)`；伪竖边逆弹点 `(214, 132) = (0, 0, 0)` |
| **T4b** | `F3` | `1/1/0/0/1` | `1/3` | `0/1` | `0/0` | `0/0` | `none` | `ord 0`: `(4.2800, -1.5999)`, `v = (48.0000, 30.0000)` | `(246, 122) = (0, 255, 0)` |
| **T4b** | `F4` | `1/1/0/0/1` | `1/4` | `0/1` | `0/0` | `0/0` | `none` | `ord 0`: `(5.0800, -1.0999)`, `v = (48.0000, 30.0000)` | `(262, 112) = (0, 255, 0)` |
| **T4b** | `F5` | `1/1/1/0/0` | `0/4` | `0/1` | `0/0` | `0/0` | `none` | `none` | `(262, 112) = (0, 0, 0)` |

#### 表 5-3：场景 `BudgetAndRegression`（轨迹 T5 + T6）

| 轨迹 | 步号 | `req/spw/exp/drop/alive` | `queries` | `hits` | `killed` | `skipped` | 当步命中实体序 | 存活粒子世界坐标 `(x, y)` | `320×180` 像素断言 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **T5** | `F0` | `0/0/0/0/0` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `none` | `(160, 60/75/26/41)` 全为 `(0, 0, 0)` |
| **T5** | `F1` | `4/4/0/0/4` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: `(0.0000, 1.4764)`；`ord 1`: `(0.0000, 0.7259)`；`ord 2`: `(0.0000, 3.1930)`；`ord 3`: `(0.0000, 2.4586)` | `(160, 60/75/26/41)` 全为 `(255, 0, 255)` |
| **T5** | `F2` | `4/4/0/0/4` | **`4/4`** | **`2/2`** | `0/0` | **`2/2`** | `BarrierWall,BarrierWall` | 反弹组 `ord 0`: **`(0.0999, 1.4764)`**、`ord 1`: **`(0.0999, 0.7259)`**；降级组 `ord 2`: **`(1.0000, 3.1930)`**、`ord 3`: **`(1.0000, 2.4586)`** | 左侧 `(162, 60/75)` 为 `(255, 0, 255)` 且 `(180, 60/75)` 为黑；右侧 `(180, 26/41)` 为 `(255, 0, 255)` 且 `(162, 26/41)` 为黑 |
| **T5** | `F3` | `4/4/0/0/4` | `4/8` | `0/2` | `0/0` | **`0/2`** | `none` | `ord 0,1`: `x = -0.4001`；`ord 2,3`: `x = 2.0000`（当步预算充足，诊断恢复 `None`） | `(152, 60/75)` 与 `(200, 26/41)` 为 `(255, 0, 255)` |
| **T5** | `F4` | `4/4/0/0/4` | `4/12` | `0/2` | `0/0` | `0/2` | `none` | `ord 0,1`: `x = -0.9001`；`ord 2,3`: `x = 3.0000` | `(142, 60/75)` 与 `(220, 26/41)` 为 `(255, 0, 255)` |
| **T5** | `F5` | `4/4/4/0/0` | `0/12` | `0/2` | `0/0` | `0/2` | `none` | `none` | 四跑道全部回到 `(0, 0, 0)` |
| **T6** | `F0` | `0/0/0/0/0` | `0/0` | `0/0` | `0/0` | `0/0` | `none` | `none` | `(160, 140) = (0, 0, 0)` |
| **T6** | `F1` | `1/1/0/0/1` | **`0/0`** | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: `(0.0000, -2.5000)` | `(160, 140) = (255, 255, 255)` |
| **T6** | `F2` | `1/1/0/0/1` | **`0/0`** | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: **`(1.0000, -2.5000)`**（无视 `T6_SolidWall` 直穿） | `(180, 140) = (255, 255, 255)`；`(160, 140) = (0, 0, 0)` |
| **T6** | `F3` | `1/1/0/0/1` | **`0/0`** | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: `(2.0000, -2.5000)` | `(200, 140) = (255, 255, 255)` |
| **T6** | `F4` | `1/1/0/0/1` | **`0/0`** | `0/0` | `0/0` | `0/0` | `none` | `ord 0`: `(3.0000, -2.5000)` | `(220, 140) = (255, 255, 255)` |
| **T6** | `F5` | `1/1/1/0/0` | **`0/0`** | `0/0` | `0/0` | `0/0` | `none` | `none` | `(220, 140) = (0, 0, 0)` |

### 5.4 旧 `particles-2d` 基线零差异回归与双端无窗口复现脚本

1. **旧场景零差异回归断言**：加载未修改的 `assets/particles-2d/scenes/Main.mscene.ron`（无 `collision` 键），在 Editor 与 Player 双端跑完 `F0, F1, F2, F3, F4, F5, F6, F10`：`MainEmitter` 五元组计数保持 `F0=(0,0,0,0,0)`、`F1=(2,2,0,0,2)`、`F2=(3,3,0,0,3)`、`F3=(6,3,0,3,3)`、`F4=(7,3,0,4,3)`、`F5=(7,3,2,4,1)`、`F6=(8,4,3,4,1)`、`F10=(8,4,4,4,0)`；全部发射器碰撞计数恒为 `0`；像素颜色与 `particles-2d.md` 基线零差异。
2. **Editor `--verify-particles-2d-collision` 校验覆盖**：依次执行 ① 隔离副本 `.mscene.ron`／`.mscene.bin` 保存重开与 `.meta` GUID 不变性校验；② `Edit` 态 `PreviewPhysicsSnapshot2D` 碰撞预览、碰撞体移动代际刷新及 `F2 -> F1 -> F2` Scrub 往返一致性校验；③ 三份场景全局 Play `F0..F5` 计数、坐标与像素真值核对；④ Play 期间 `Pause` 冻结、热改参数与 `Stop` 六要素恢复核对；⑤ `Main.mscene.ron` `F0..F10` 回归核对。
3. **双端后台无窗口复现 PowerShell 脚本**（临时产物仅写入 `tmp/docs-artifacts/testing-batches/particles-2d-collision/`；`me-player` 使用 `--headless-capture` 时不传与之互斥的 `--nographics`）：

```powershell
$ErrorActionPreference = 'Stop'
$base = 'tmp/docs-artifacts/testing-batches/particles-2d-collision'
$run = Join-Path $base ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null

function Invoke-CheckedNative {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with code $LASTEXITCODE" }
}

Invoke-CheckedNative -Exe 'python' -Arguments @('scripts/check-arch.py')
Invoke-CheckedNative -Exe 'npm.cmd' -Arguments @('run', 'check:asset-meta')
Invoke-CheckedNative -Exe 'cargo' -Arguments @('test', '--locked', '-p', 'me-vfx')
Invoke-CheckedNative -Exe 'cargo' -Arguments @('build', '--locked', '--release', '-p', 'me-editor', '-p', 'me-player')

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$run/hashes.txt"

Invoke-CheckedNative -Exe $editor -Arguments @(
    '--nographics',
    '--verify-particles-2d-collision',
    "$run/editor"
) | Tee-Object -FilePath "$run/editor.log"

$project = "$run/editor/project"
function Capture-CollisionScene {
    param([string]$SceneRelPath, [string]$Tag, [int]$Frame)
    $label = "$Tag-f$Frame"
    Invoke-CheckedNative -Exe $player -Arguments @(
        '--project', $project,
        '--scene', $SceneRelPath,
        '--width', '320',
        '--height', '180',
        '--frames', "$Frame",
        '--headless-capture', "$run/$label.png"
    ) | Tee-Object -FilePath "$run/$label.log"
    if (-not (Test-Path -LiteralPath "$run/$label.png" -PathType Leaf)) {
        throw "Missing headless capture: $run/$label.png"
    }
}

foreach ($scene in @(
    @{ Path = 'assets/particles-2d-collision/scenes/SweepAndFilter.mscene.ron'; Tag = 'SweepAndFilter' },
    @{ Path = 'assets/particles-2d-collision/scenes/TieAndCorner.mscene.ron';   Tag = 'TieAndCorner' },
    @{ Path = 'assets/particles-2d-collision/scenes/BudgetAndRegression.mscene.ron'; Tag = 'BudgetAndRegression' }
)) {
    foreach ($frame in 0..5) {
        Capture-CollisionScene -SceneRelPath $scene.Path -Tag $scene.Tag -Frame $frame
    }
}

foreach ($frame in 0, 1, 2, 3, 4, 5, 6, 10) {
    Capture-CollisionScene -SceneRelPath 'assets/particles-2d/scenes/Main.mscene.ron' -Tag 'LegacyMain' -Frame $frame
}
```

### 5.5 当前入口与可失败验收（`task_e3d053d3`）

沿用同批「Inspector 与轨迹预览 UE」和「共享求解与编辑接线」两单。正式 Editor／Player 从同一集成提交冻结，交独立候选验收。实现沿用下列入口。

| 路径 | 接线约束 |
| --- | --- |
| `crates/me-physics/src/queries2d.rs`、`world2d/step.rs` | 复用 `QueryFilter2D` 过滤和完成步的 Rapier 注册表。新增只读扫掠及命中表面投影，底层候选的槽信息供 §3.3 使用。 |
| `crates/me-vfx/src/runtime.rs`、`simulation.rs` | `particle_fixed_update_2d` 在原 `.chain().after(PhysicsFixedUpdate)` 之后读查询世界。沿用已有 `step()` 的全发射器先回收后发射，以及 `retain_mut` 保序。碰撞开放后所有预算仍在单一共享模拟器结算。 |
| `crates/me-editor/src/particle_preview.rs` | 顺序播放和 Scrub 都从同一代际、固定种子和配置调用共享内核，沿用快照重放入口。 |
| `crates/me-player/src/presentation/particles.rs` | 原日志保持兼容，候选对账另读取共享模拟器的无舍入状态。为验收所需的命中序列开按需采集，常规运行统计无需常驻逐命中轨迹。 |

| 验收项 | 失败条件及观测点 |
| --- | --- |
| 默认关闭（T6、§5.4） | 省略字段的场景保存重开仍无 `collision` 键，旧 BIN 补默认。开启物理并放置挡墙后 T6 的 F2 仍为 `(1,-2.5)`，查询与退化计数全零。对接入前同配置候选逐步比较基础统计及粒子／Quad 浮点位模式，含序列帧随机起相索引；任何变化或同宿主基线 RGBA 最大通道差非零即失败。 |
| 扫掠、过滤和寿命（T1、T2、T3a、T4a／b） | T1 F2 穿墙或没有 `2` 查／`1` 命中即失败；T2 传感器或层外墙进入命中、致死未回收、替补粒子 F2 当步被查询均失败；T3a 零距推出多查、T4a 反弹上限追加未扫掠位移、T4b 接缝二次反射均失败。另验证第 31 位、零掩码、无查询资源、自然到期，以及分数寿命折损（例 `life_ticks=8`、`lifetime_loss=0.25` 每命中扣 2 tick）。 |
| 同距决胜（T3b、T4b） | T3b 任意反转候选／注册顺序，F2 始终为 TieWall_A；在合成候选中，`earliest + 0.5e-6` 可由更小键胜出，`earliest + 1.5e-6` 即使键最小也必须排除。含中间候选 `earliest + 0.75e-6` 时窗口仍以全体最早值为锚。另验同实体分块／子形状决胜，顺序、赢家法线或安全落点偏离真值即失败。 |
| 双层预算（T5、T5b） | F2 配额 4 时两粒反弹、两粒首段回退（`queries/hits/skipped/clamped=4/2/2/0`）；配额 3 时 `3/2/2/1`，`ord 1` 停在 `x=0.3999` 且 `vx=-30`。两场景分别用发射器上限与等额会话上限触发同一分支。用两个活动发射器验证全局配额按既定顺序耗用，并测会话上限 0 与关闭、静止、出生、自然到期的组合。查询越限、拒绝后误扣寿命、反弹后裸推、下一步未重置诊断均失败。T5 F3 四次查询刚好触顶，跳过和钳制仍为零。 |
| 双端确定性（§5.1～5.4） | 固定种子、步骤数、候选和场景，Editor Play 实际固定步及 Player 均采样 F0～F5，同端复跑两次。以步号、发射器稳定身份、粒子 ordinal 比对存活记录，命中身份及顺序、基础／碰撞计数、年龄／寿命 tick、诊断及 Quad 顺序必须完全一致。同端两轮的有限浮点位模式一致，双端世界位置、速度和报告中命中点／法线的逐分量误差 `≤1e-4`。按 §5.3 查纯色与严格黑底点。以未舍入数据计算误差；§4.3 的四位小数摘要只作人读。缺帧、重复帧、字段缺失、非有限数或越差均使验证失败退出。 |

§5.4 的命令负责生成隔离场景与捕获。验收驱动须实际执行上表的机器对账并在不符时返回非零，单有 PNG 或成功启动不能关闭用例。UE 单引用 §4.2～4.4 的诊断、预览与六要素恢复契约，沿用同一 T 系列真值。
