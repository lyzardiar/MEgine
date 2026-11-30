# 3D 碰撞事件、层过滤与句柄清理规格

- **任务编号**：`task_de158de7`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 3B（3D 物理事件、双向层矩阵、句柄回收与持久化闭环）
- **实现基线**：`rewrite/v2`（含 `rapier3d 0.36`、`crates/me-physics/src/world3d.rs` 及已验收的 2D 物理事件／归档架构）
- **关联规格**：[physics-2d.md](physics-2d.md) · [script-component-lifecycle.md](script-component-lifecycle.md) · [testing-batches.md](../testing-batches.md)

---

## 1. 现状缺口核对与模块切分

### 1.1 `world3d.rs` 现有接线缺口盘点

核查 `crates/me-physics/src/world3d.rs`、`crates/me-scene/src/format.rs` 与 `crates/me-editor/src/tool_state.rs`，当前 3D 物理存在以下 6 项阻断生产使用的断链：

1. **延迟 `Commands` 句柄导致多子步重复注册**：`sync_spawned_bodies_3d`（`world3d.rs:214-261`）依赖延迟 `Commands` 插入 `PhysicsHandle3D`；当单渲染帧执行 `>= 2` 个固定子步时，第 2 子步前 `Commands` 尚未刷入，同一实体被重复插入多份 Rapier 刚体与碰撞体，且第 `0` 帧无法立即执行射线查询。
2. **无销毁、失活与组件删换清理**：移除 `RigidBody3D`／`Collider3D`、切换形状／`BodyKind`、设置 `SceneActive(false)` 或 `world.despawn(entity)` 后，`rigid_body_set`、`collider_set` 与 `collider_to_entity` 从未回收句柄，产生阻挡射线与碰撞的幽灵碰撞体及悬垂 `Entity` 映射。
3. **不支持独立静态碰撞体与层级三维变换**：`sync_spawned_bodies_3d` 仅查询 `With<RigidBody3D>`，纯静态墙壁或独立 `is_sensor` 触发盒完全未注册；且直接读取 `LocalTransform` 忽略父节点变换与三维缩放。
4. **事件流完全丢弃**：`PhysicsWorld3D::step`（`world3d.rs:182-183`）向 `physics_pipeline.step` 传入空处理器 `&()`，且未开启碰撞体 `ActiveEvents::COLLISION_EVENTS` 与运动学碰撞类型标志，无法产出任何碰撞或触发事件。
5. **缺失 32 层过滤与查询过滤器**：`Collider3D` 无 `collision_mask` 字段，`raycast` 硬编码 `QueryFilter::default()`，无法区分图层、排除自身或按需过滤传感器。
6. **缺少场景归档持久化**：`me-scene/src/format.rs` 未序列化 `RigidBody3D`、`Collider3D` 与 3D 重力，编辑器依赖 `PlayModeRuntimeBackup`（`tool_state.rs:272-295`）做局部内存备份，保存 `.mscene.ron` 会丢失全部 3D 物理配置。

### 1.2 模块职责切分与 `scripts/check-arch.py` 合规边界

| Crate | 模块职责与单文件 `<= 600` 行切分 |
| --- | --- |
| `me-physics` | 将 `world3d.rs` 拆分为单文件 `<= 600` 行的 `components3d.rs`、`transforms3d.rs`、`colliders3d.rs`、`events3d.rs`、`queries3d.rs`、`world3d.rs`：复用 `SceneLayer` 与 `PhysicsEventKind`，维护 `PhysicsWorld3D` 内部双向句柄表与 `Overlaps3D` 引用计数表，暴露 `PhysicsEvents3D` 与空间查询接口。零 `me-scene` 依赖、零 `serde_json`。 |
| `me-scene` | 在 `format.rs` 持久化场景级 `physics_3d: PhysicsSettings3D` 与实体级 `rigid_body_3d`、`collider_3d`；在 `transaction.rs` 与 `removed_entity.rs` 接入增删改撤销与删除恢复重绑，收敛移除 `PlayModeRuntimeBackup` 临时双轨备份。 |
| `me-script` | 在 `ctx` 与全局 `ME` 受控宿主接口新增 3D 射线查询、层掩码读写及可选组件钩子 `onCollisionEnter3D / Exit3D`、`onTriggerEnter3D / Exit3D`（遵循 `StagedScriptOps` 异常回滚契约）。 |
| `me-editor` / `me-player` | 升级 3D 物理 Inspector（补齐 `enabled`、`offset`、`density`、32 层 `collision_mask` 与 `CapsuleX/Z`）、`Project Settings > Physics 3D` 重力编辑、Play／Stop 快照恢复，提供 `--nographics --verify-physics-3d <输出目录>` 与 `me-player --frames <N>` 双端验证入口。 |

---

## 2. 组件字段、三维变换缩放与旧场景默认规则

### 2.1 `RigidBody3D`、`Collider3D` 与 `PhysicsSettings3D` 字段契约

两个实体组件均声明 `#[require(LocalTransform, WorldTransform)]`、`#[serde(default)]` 并派生 `Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize`（同步更新 `RigidBody3D` 的 `ReflectedType` 字段偏移描述）：

1. **刚体组件 `RigidBody3D`**：

| 字段 | 类型 | 缺省值 | 生效规则与非法值处理 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false` 时从 `rigid_body_set` 移除刚体；若同实体仍有启用态 `Collider3D`，同子步自动降级重挂为独立静态碰撞体。 |
| `kind` | `BodyKind` | `Dynamic` | 共用 `BodyKind::{Fixed, Dynamic, KinematicPosition}`。切换 `kind` 时原地重建刚体并无损迁移子碰撞体句柄。 |
| `gravity_scale` | `f32` | `1.0` | 仅作用于 `Dynamic`；非有限值回退为 `1.0` 并记一次去重诊断 `InvalidGravityScale3D`。 |
| `linear_damping` | `f32` | `0.0` | 线性阻尼，非有限回退 `0.0`，负数钳制为 `0.0`。 |
| `angular_damping` | `f32` | `0.05` | 角阻尼，非有限回退 `0.05`，负数钳制为 `0.0`。 |
| `linear_velocity` | `[f32; 3]` | `[0.0, 0.0, 0.0]` | 世界空间初始线速度（`Dynamic`）或恒定推进速度（`KinematicPosition`），非有限分量回退 `0.0`。 |
| `angular_velocity` | `[f32; 3]` | `[0.0, 0.0, 0.0]` | 绕世界 X/Y/Z 轴角速度（弧度／秒），非有限分量回退 `0.0`。 |
| `lock_rotation` | `[bool; 3]` | `[false, false, false]` | 依次锁定绕 X、Y、Z 轴的接触旋转力矩（映射 Rapier `LockedAxes::ROTATION_LOCKED_X/Y/Z`）。 |
| `ccd_enabled` | `bool` | `false` | 为 `true` 时对 `Dynamic` 开启连续碰撞检测。 |
| `can_sleep` | `bool` | `true` | 为 `false` 时禁用休眠；参数、掩码、重力或变换变更时强制调用 `wake_up(true)`。 |

2. **碰撞体组件 `Collider3D` 与 `ColliderShape3D`**：
   - `ColliderShape3D` 扩展为：`Cuboid { half_extents: Vec3 }`（默认 `Vec3::splat(0.5)`）、`Ball { radius: f32 }`（默认 `0.5`）、`CapsuleY { half_height: f32, radius: f32 }`（默认 `0.5, 0.35`）、`CapsuleX { half_height: f32, radius: f32 }`、`CapsuleZ { half_height: f32, radius: f32 }`。所有半径与半宽高要求有限且 `>= 1e-4`（胶囊 `half_height >= 0.0`），非法参数跳过注册并记一次 `InvalidColliderShape3D` 诊断。
   - **挂载模式**：同实体存在活跃 `RigidBody3D` 时调用 `insert_with_parent` 作为附属碰撞体；同实体无 `RigidBody3D` 或 `rb.enabled == false` 时直接调用 `collider_set.insert` 注册为**独立静态碰撞体**（支持静态地板、墙壁与纯触发区）。

| 字段 | 类型 | 缺省值 | 生效规则与非法值处理 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false` 时立即从 `collider_set` 移除碰撞体并结算活跃 `Exit` 事件。 |
| `shape` | `ColliderShape3D` | `Cuboid { half_extents: (0.5, 0.5, 0.5) }` | 按实体有效世界缩放 $(s_x, s_y, s_z)$ 换算：盒体按轴相乘，球体乘 $\max(s_x, s_y, s_z)$，胶囊半高乘轴向缩放、半径乘截面两轴缩放最大值。任一世界缩放轴 `< 1e-4` 或非有限时暂停注册并记 `DegenerateColliderScale3D`。 |
| `offset` | `[f32; 3]` | `[0.0, 0.0, 0.0]` | 实体局部原点偏移，乘以带符号世界缩放 $(\sigma_x s_x, \sigma_y s_y, \sigma_z s_z)$ 后作为刚体局部偏移或独立碰撞体世界旋转偏移。 |
| `friction` | `f32` | `0.6` | 动静摩擦系数，非有限回退 `0.6`，负数钳制 `0.0`（保留 `world3d.rs` 既有默认值 `0.6`）。 |
| `restitution` | `f32` | `0.1` | 弹性恢复系数，非有限回退 `0.1`，钳制 `[0.0, 1.0]`。 |
| `density` | `f32` | `1.0` | 体积密度，要求有限且 `>= 1e-4`，非法回退 `1.0`。 |
| `is_sensor` | `bool` | `false` | 为 `true` 时设为传感器（不产生接触冲量，仅产出 `TriggerEvent3D`）。 |
| `collision_mask` | `u32` | `u32::MAX` | 32 位目标层交互掩码，与实体 `SceneLayer(0..=31)` 共同组成双向过滤组。 |

3. **场景级配置 `PhysicsSettings3D`**：
   - `gravity: [f32; 3]`，缺省 `[0.0, -9.81, 0.0]`（非有限分量逐轴回退默认值并记一次警告）。

### 2.2 旧场景默认与归档迁移兼容

1. **历史场景与 5 套只读 JSON 3D 示例兼容**：
   - `orca-bistro`、`orca-suntemple`、`pbr-showcase`、`pine-forest`、`abyssal-garden` 五套 JSON `.mscene` 以及 `v2..=当前前序版本` 的全部 RON／`MSCENE*` 二进制归档加载后，`physics_3d` 取默认 `[0.0, -9.81, 0.0]`，`rigid_body_3d` 与 `collider_3d` 均为 `None`。当 `PhysicsWorld3D` 无活跃对象时，`step_physics_3d` 保持 $O(1)$ 空返回，确保 PBR 渲染帧率与像素零退化。
2. **代码级默认向后兼容**：
   - 未显式挂载 `SceneLayer` 的实体默认归属第 `0` 层（`group = 1 << 0`），`Collider3D::default().collision_mask == u32::MAX`，既有 `RigidBody3D::default()` + `Collider3D::default()` 组合与无参 `PhysicsWorld3D::raycast(origin, dir, max_toi)` 签名保持 100% 源码与行为兼容。
3. **归档升版规则**：
   - 在 `EntityRecord` 新增可选字段 `rigid_body_3d`、`collider_3d`，在 `SceneAsset` 新增 `physics_3d`；按主干实际合入顺序递增 `SCENE_SCHEMA_VERSION` 与 `MSCENE*` 魔数，并保留全部历史冻结 `rkyv` 解码器。

---

## 3. 固定步管线、碰撞／触发事件契约与 ECS 消费接口

### 3.1 `Stage::First` 与 `Stage::FixedUpdate` 六步确定性时序

废除延迟 `Commands` 挂载的组件式句柄驱动，统一在 `PhysicsWorld3D` 内部直接维护双向映射表 `entity_to_body: HashMap<Entity, BodyBinding3D>`、`body_to_entity: HashMap<RigidBodyHandle, Entity>`、`entity_to_collider: HashMap<Entity, ColliderBinding3D>` 与 `collider_to_entity: HashMap<ColliderHandle, ColliderOwner3D>`（仍提供只读方法 `phys3d.body_handle(entity)` 与 `phys3d.collider_handle(entity)`）：

- **`Stage::First`**：执行 `clear_physics_events_3d`，清空上一渲染帧的 `PhysicsEvents3D`（多固定子步帧内各子步事件按序累加，不互相覆盖；零固定子步帧事件列表为空）。
- **`Stage::FixedUpdate`**（在 `step_physics_2d_system` 之前按 `.chain()` 顺序执行）：
  1. **`cleanup_removed_or_inactive_3d`**：检测已 `despawn` 实体、移除的物理组件、`!SceneHierarchy::is_active(e)`、`enabled == false` 或三维退化缩放对象，立即销毁对应 Rapier 句柄并向存活配对实体补发 `Exit` 事件。
  2. **`sync_bodies_and_colliders_3d`**：按场景层级确定性顺序原地插入或热更新刚体与碰撞体；对交叠中发生 `is_sensor` 翻转或 `SceneLayer / collision_mask` 失配的对象即时结算重分类／`Exit` 事件；同步刷新 `broad_phase` 包围盒保证第 `0` 帧即可执行射线与空间查询。
  3. **`push_transforms_to_physics_3d`**：实时解析父子层级世界位姿；推进 `KinematicPosition` 目标位姿（外部变换优先，否则按 `linear_velocity` 与 `angular_velocity` 积分），并对被外部直接移动的 `Dynamic / Fixed` 刚体或独立碰撞体执行显式位姿同步与唤醒。
  4. **`step_rapier_3d`**：每个 3D `Collider` 构建时统一开启 `ActiveEvents::COLLISION_EVENTS` 与 `ActiveCollisionTypes::default() | ActiveCollisionTypes::KINEMATIC_FIXED | ActiveCollisionTypes::KINEMATIC_KINEMATIC`，传入线程安全的 `EventCollector3D` 执行单步求解。
  5. **`collect_events_3d`**：解析本子步 `CollisionEvent::Started / Stopped`，更新 `Overlaps3D` 引用计数表，按确定性全序追加至 `PhysicsEvents3D`。
  6. **`writeback_dynamic_transforms_3d`**：将非休眠 `Dynamic` 刚体位姿经父节点逆世界矩阵写回 `LocalTransform`（保留 `local.scale` 不变；位姿变化 `<= 1e-7` 时跳过可变借用，避免无谓污染变换脏标）。

### 3.2 ECS 事件消费接口、规范化顺序与去重规则

在 `me-physics` 公开 ECS 资源 `PhysicsEvents3D`（供任意 `Stage::Update / PostUpdate` 系统及脚本桥只读遍历）：

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionEvent3D {
    pub kind: PhysicsEventKind, // Enter | Exit
    pub entity_a: Entity,
    pub entity_b: Entity,
    pub point: Vec3,            // Enter 时为首个有效世界接触点，Exit 时为 Vec3::ZERO
    pub normal_a_to_b: Vec3,    // Enter 时为由 entity_a 指向 entity_b 的单位法线，Exit 时为 Vec3::ZERO
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerEvent3D {
    pub kind: PhysicsEventKind, // Enter | Exit
    pub sensor: Entity,
    pub other: Entity,
}

#[derive(Resource, Default, Debug)]
pub struct PhysicsEvents3D {
    pub collisions: Vec<CollisionEvent3D>,
    pub triggers: Vec<TriggerEvent3D>,
}
```

1. **主客体与实体对规范化**：
   - 定义实体确定性全序键 `order_key(e) = (HierarchyOrder(e), e.to_bits())`（同实体内部忽略自交）。
   - **实心碰撞（`!a.is_sensor && !b.is_sensor`）**：固定令 `order_key(entity_a) < order_key(entity_b)`；若 Rapier 原始接触法线由 `b` 指向 `a`，自动取反以严格保证 `normal_a_to_b` 由 `entity_a` 指向 `entity_b`。
   - **传感器触发（`a.is_sensor || b.is_sensor`）**：若恰有一方为传感器，固定令 `sensor` 为该传感器实体、`other` 为另一实体；若双方均为传感器，令 `order_key(sensor) < order_key(other)`。
2. **子步内确定性输出排序**：
   - 每个固定子步产出的碰撞事件按 `(kind: Enter < Exit, order_key(entity_a), order_key(entity_b))` 升序排列；触发事件按 `(kind: Enter < Exit, order_key(sensor), order_key(other))` 升序排列，彻底消除 `HashMap` 随机遍历差异。
3. **引用计数去重与形状热替换防抖**：
   - `Overlaps3D` 按规范化 `EntityPair` 维护活跃重叠计数：计数 `0 -> 1` 仅发 `1` 次 `Enter`；`1 -> 2 -> 1` 不发伪事件；`1 -> 0` 发 `1` 次 `Exit`。
   - 当碰撞体仅因尺寸缩放微调在 `sync_bodies_and_colliders_3d` 内被同实体新句柄原地替换（`replacing = true`）且该子步求解后仍保持接触时，抑制旧句柄销毁产生的瞬态 `Exit/Enter` 抖动。
   - 当交叠期间运行态修改 `is_sensor`（如 `false -> true`）时，同子步先发出 `1` 条 `CollisionExit3D(entity_a, entity_b)`，并通过 `narrow_phase.intersection_pair` 核实仍在交叠后立即发出 `1` 条 `TriggerEnter3D(sensor, other)`（反向 `true -> false` 对称处理）。

---

## 4. 双向 32 层过滤、三维射线查询与句柄清理契约

### 4.1 双向 32 层过滤规则与热改结算

1. **归属位与双向与门（`InteractionTestMode::And`）**：
   - 实体归属层位：`group(E) = 1u32 << entity_layer.min(31)`（缺 `SceneLayer` 组件时取第 `0` 层，即 `group = 1`）。
   - 写入 Rapier `Collider` 的交互组固定采用 **`InteractionGroups::new(Group::from_bits_retain(group), Group::from_bits_retain(collision_mask), InteractionTestMode::And)`**。
   - 实体 $A$ 与实体 $B$ 发生窄相检测（含实心接触冲量、碰撞事件与传感器触发事件）的充要条件为**双向互认**：
     $$\big(\text{group}(A)\ \&\ \text{mask}(B) \ne 0\big) \;\land\; \big(\text{group}(B)\ \&\ \text{mask}(A) \ne 0\big)$$
2. **运行期热改图层或掩码的即时结算契约**：
   - 当任意活跃碰撞体修改了 `SceneLayer` 或 `Collider3D.collision_mask` 时，原地调用 `collider.set_collision_groups(...)` 并强制唤醒该刚体及其当前活跃接触邻居（`wake_up(true)`，确保原本静止叠放的刚体在失去支撑层后立即开始下落，绝不悬空休眠）。
   - 同时扫描 `Overlaps3D` 中与该碰撞体关联的活跃对：凡双向互认表达式变为 `false` 的活跃对，**不依赖 Rapier 后续是否补发 `Stopped`，在当前子步 `sync_bodies_and_colliders_3d` 阶段立即从 `Overlaps3D` 摘除并补发 `1` 条 `CollisionExit3D` 或 `TriggerExit3D`**。

### 4.2 过滤与三维空间查询真值表

保留无参兼容方法 `raycast(origin, dir, max_toi)`（等价于 `solid = true` 且 `QueryFilter3D::default()`），并新增带 `QueryFilter3D { layer_mask: u32 (u32::MAX), include_sensors: bool (false), include_solids: bool (true), exclude_entity: Option<Entity> (None) }` 的完整查询族：`raycast_filtered`、`raycast_all` 与 `intersect_point`（返回结构 `PhysicsRayHit3D { pub entity: Entity, pub toi: f32, pub point: Vec3, pub normal: Vec3, pub is_sensor: bool }`；若保留旧 `Option<Entity>` 字段或升级为非空 `Entity`，须保证所有注册碰撞体均必有对应存活 `Entity`）：

| 场景编号 | 对象 A 配置 | 对象 B ／ 查询配置 | 实心物理阻挡 | 产出事件 | 射线查询命中行为 |
| --- | --- | --- | --- | --- | --- |
| **F-01 双向匹配实心** | `Layer 1`, `mask = 1<<2`, `sensor=false` | `Layer 2`, `mask = 1<<1`, `sensor=false` | **是** | `CollisionEvent3D` | `layer_mask` 含对应层且 `include_solids=true` 时命中。 |
| **F-02 单向掩码失配** | `Layer 1`, `mask = 1<<2`, `sensor=false` | `Layer 2`, **`mask = 0`**（未勾 Layer 1） | **否（直接穿透）** | **无事件（`0` 条）** | 射线单向按 `(group(target) & query.layer_mask) != 0` 独立判定，不受目标自身 `collision_mask` 影响。 |
| **F-03 实心进入传感器** | `Layer 0`, `mask = MAX`, `sensor=false` | `Layer 3`, `mask = MAX`, **`sensor=true`** | **否（无冲量）** | `TriggerEvent3D { sensor: B, other: A }` | 默认 `QueryFilter3D::default()`（`include_sensors=false`）**跳过 B**；设 `include_sensors=true` 时命中 B（`hit.is_sensor == true`）。 |
| **F-04 双传感器交叠** | `Layer 0` (`order=1`), `sensor=true` | `Layer 0` (`order=5`), `sensor=true` | **否** | `TriggerEvent3D { sensor: A, other: B }` | 仅 `include_sensors=true` 时按各自 `toi` 命中。 |
| **F-05 起点在内部** | `Cuboid` 覆盖原点 `(0,0,0)` | `origin = (0,0,0), dir = +X` | — | — | `solid=true` 立即返回 `toi=0.0, point=origin, normal=-X`；`solid=false` 穿过内部命中 `+X` 出射面。 |
| **F-06 等距同 `toi` 决胜** | 实体 `E1 (order=2)` 与 `E2 (order=7)` 前表面共面 | 垂直射向共面 | — | — | `|toi_1 - toi_2| <= 1e-6` 时严格按 `order_key` 较小者返回 **`E1`**。 |

### 4.3 组件删换、失活、销毁与 `Stop` 复原全矩阵

| 变更动作 | 句柄与物理世界动作 | 事件结算与刚体唤醒 | 恢复／复原契约 |
| --- | --- | --- | --- |
| **仅移除 `Collider3D`（或 `col.enabled = false`）** | `collider_set.remove` 移除碰撞体，清理 `entity_to_collider` 与 `collider_to_entity`；刚体句柄保留。 | 若正处于交叠且对端实体仍存活，立即补发 `CollisionExit3D`／`TriggerExit3D`；唤醒接触邻居。 | 重新挂载或设 `col.enabled = true` 时按当前变换重新挂入该刚体。 |
| **仅移除 `RigidBody3D`（或 `rb.enabled = false`），但实体仍含启用态 `Collider3D`** | 移除刚体句柄，**同子步将该实体的 `Collider3D` 无缝重挂为无父刚体的独立静态碰撞体**。 | 保持重叠连续性（不误丢静态表面支撑），唤醒周围动态刚体。 | 重新添加或启用 `RigidBody3D` 时迁回附属碰撞体。 |
| **实体 `SceneActive(false)`（含父级失活）或 `world.despawn(E)`** | 先移除关联碰撞体并清理映射，再调用 `rigid_body_set.remove(..., true)` 移除刚体（级联清理未来 3D 关节），`despawn` 时清除该实体的去重诊断记录。 | 对所有与 `E` 处于活跃交叠且**自身仍存活**的对端实体立即补发 `Exit` 事件（事件中仍携带已销毁的 `E` 供业务清理状态表）；若双方同帧一起销毁则不发冗余事件。 | `SceneActive(true)` 重建注册；编辑态删除后 `Undo` 完整恢复刚体与碰撞体。 |
| **Editor 执行 `Stop`（或 `reset_physics_3d`）** | 整体重置清空 `PhysicsWorld3D`（保留场景 `gravity`）与 `PhysicsEvents3D`，不向编辑态派发退出事件。 | 无运行态残留事件。 | 从 `edit_snapshot` 还原全部实体初始位姿、运行期被删实体、原层掩码与组件参数，恢复撤销栈且 `scene_dirty` 不变。 |

---

## 5. 原创固定步夹具与双端后台可复现验收

### 5.1 原创验收夹具（`assets/physics-3d-events-layers/`）

实现提交提供 `assets/physics-3d-events-layers/scenes/Main.mscene.ron` 及配对 `.meta` 侧车（透视相机位于 `(0.0, 6.0, 14.0)` 看向 `(0.0, 1.5, 0.0)`，全局 `gravity = [0.0, -9.81, 0.0]`，`fixed_dt = 1.0 / 60.0`）。场景沿 X 轴布置 **4 条互不干扰的测试轨道**（Z 均为 `0.0`，X 间隔 `4.0` 米）：

| 轨道与核心实体 | 初始三维坐标、图层与物理参数 | 验收覆盖点 |
| --- | --- | --- |
| **轨道 A：实心碰撞与传感器进出（`X = -6.0`）**<br/>`Drop_Ball`（`Layer 0`）<br/>`Mid_Sensor`（`Layer 0`）<br/>`Solid_Floor`（`Layer 0`） | `Drop_Ball`：`(-6.0, 4.0, 0.0)`，`Dynamic`，`Ball(0.4)`，`restitution = 0.0`。<br/>`Mid_Sensor`：`(-6.0, 2.0, 0.0)`，**无 `RigidBody3D` 的独立静态传感器** `Cuboid(0.8, 0.4, 0.8)`，`is_sensor = true`。<br/>`Solid_Floor`：`(-6.0, -0.5, 0.0)`，`Fixed`，`Cuboid(1.2, 0.5, 1.2)`（顶面 `Y = 0.0`）。 | 验证独立静态传感器、自由落体依次触发 `TriggerEnter3D` $\to$ 穿过传感器触发 `TriggerExit3D` $\to$ 落到实心地板触发 `1` 次 `CollisionEnter3D` 并稳定停留在 `Y ≈ 0.40`（不重复刷屏 `Enter`）。 |
| **轨道 B：单向 vs 双向层过滤（`X = -2.0`）**<br/>`Crate_OneWay`（`Layer 1`）<br/>`Platform_Reject`（`Layer 2`）<br/>`Catch_Floor_B`（`Layer 3`） | `Crate_OneWay`：`(-2.0, 3.0, 0.0)`，`Dynamic`，`Cuboid(0.4, 0.4, 0.4)`，**`collision_mask = (1<<2) \| (1<<3)`**。<br/>`Platform_Reject`：`(-2.0, 1.5, 0.0)`，`Fixed`，`Cuboid(1.0, 0.2, 1.0)`，**`collision_mask = 0`**（单向不接受 `Layer 1`！）。<br/>`Catch_Floor_B`：`(-2.0, -0.5, 0.0)`，`Fixed`，`Cuboid(1.2, 0.5, 1.2)`，**`collision_mask = 1<<1`**（与 `Layer 1` 双向互认）。 | 验证 `InteractionTestMode::And`：箱子单向勾选 `Layer 2` 但平台 `mask=0`，箱子零减速直接穿透 `Platform_Reject`（`0` 事件），最终被双向匹配的 `Catch_Floor_B` 接住并产出 `1` 次 `CollisionEnter3D`。 |
| **轨道 C：运行期掩码热改穿台（`X = +2.0`）**<br/>`HotMask_Box`（`Layer 4`）<br/>`Gate_Platform`（`Layer 5`） | `HotMask_Box`：`(2.0, 1.2, 0.0)`，`Dynamic`，`can_sleep = true`，`Cuboid(0.4, 0.4, 0.4)`，初态 `collision_mask = 1<<5`。<br/>`Gate_Platform`：`(2.0, 0.0, 0.0)`，`Fixed`，`Cuboid(1.0, 0.2, 1.0)`（顶面 `Y = 0.2`），初态 `collision_mask = 1<<4`。 | 箱子先落稳在 `Gate_Platform` 上（触发 `CollisionEnter3D` 并进入静止／休眠）；第 `45` 步热改 `Gate_Platform.collision_mask = 0`，验证**同子步立即补发 `CollisionExit3D` 且强制唤醒 `HotMask_Box` 穿过平台下落**！ |
| **轨道 D：实体删除句柄清理与射线穿透（`X = +6.0`）**<br/>`Blocker_Wall`（`Layer 6`）<br/>`Zone_Sensor_D`（`Layer 6`）<br/>`Back_Target`（`Layer 6`） | `Blocker_Wall`：`(6.0, 1.0, 2.0)`，`Dynamic`（`gravity_scale = 0.0`），`Cuboid(0.6, 0.6, 0.4)`，与同位置 `Zone_Sensor_D`（`is_sensor = true`）初始交叠。<br/>`Back_Target`：`(6.0, 1.0, -2.0)`，`Fixed`，`Cuboid(0.8, 0.8, 0.4)`。<br/>测试射线从 `(6.0, 1.0, 5.0)` 沿 `-Z`（`[0, 0, -1]`）发射，`max_toi = 10.0`。 | 初态默认射线跳过传感器命中前排 `Blocker_Wall`（`toi ≈ 2.6`）；运行期删除（或移除 `Collider3D`）`Blocker_Wall` 后，验证**无幽灵碰撞体残留**：同子步 `Zone_Sensor_D` 收到 `TriggerExit3D`，且同一条射线立即穿透命中后排 `Back_Target`（`toi ≈ 6.6`）！ |

### 5.2 逐步固定帧事件、位置与射线真值表

| 阶段／固定步 | 轨道 A（`Drop_Ball`）真值 | 轨道 B（`Crate_OneWay`）真值 | 轨道 C（`HotMask_Box`）真值 | 轨道 D（清理与射线）真值 |
| --- | --- | --- | --- | --- |
| **`F0`（零步进初态）** | `y = 4.00`；垂直向下射线默认跳过 `Mid_Sensor` 直接命中 `Solid_Floor`（`toi = 4.0`）；开 `include_sensors=true` 则命中 `Mid_Sensor`（`toi = 1.6`）。 | `y = 3.00` | `y = 1.20` | `-Z` 射线命中 `Blocker_Wall`（`toi = 2.60 ± 0.01`）；`rigid_body_set.len() == 7`。 |
| **`F1..=45` 累计（纯仿真段，Editor 与 `me-player --frames 45` 双端一致）** | 依次记录 **1 次** `TriggerEnter3D(Mid_Sensor, Drop_Ball)`（约 `F19`）$\to$ **1 次** `TriggerExit3D(Mid_Sensor, Drop_Ball)`（约 `F28`）$\to$ **1 次** `CollisionEnter3D(Drop_Ball, Solid_Floor)`（约 `F52` 前后；在 `F60` 时 `y = 0.40 ± 0.02`，法线 `[0, ±1, 0]`）。 | 穿过 `Y = 1.5` 处的 `Platform_Reject`（与 `Platform_Reject` 产生 **`0` 条事件**），约 `F45` 命中 `Catch_Floor_B` 产出 **1 次** `CollisionEnter3D`，`F60` 稳定在 `y = 0.40 ± 0.02`。 | 约 `F16` 落上 `Gate_Platform` 产出 **1 次** `CollisionEnter3D`，至 `F45` 稳定停在 `y = 0.60 ± 0.02`。 | `F1` 产出 **1 次** `TriggerEnter3D(Zone_Sensor_D, Blocker_Wall)`，至 `F45` 无伪 `Exit`。 |
| **动态变更点（`F45` 末，Editor `--verify-physics-3d` 执行）** | 无外部修改。 | 无外部修改。 | 将 `Gate_Platform.collision_mask` 改为 `0`。 | 执行 `world.despawn(Blocker_Wall)`。 |
| **`F46`（变更后首子步）** | 继续下落／触地。 | 已停稳在 `Catch_Floor_B`。 | **当步立即产出 1 次 `CollisionExit3D`**，`HotMask_Box` 被唤醒开始加速下穿 `Y < 0.60`。 | **当步立即产出 1 次 `TriggerExit3D(Zone_Sensor_D, Blocker_Wall)`**，`rigid_body_set.len() == 6`，`-Z` 射线立即命中 **`Back_Target`（`toi = 6.60 ± 0.01`）**！ |
| **`F90`（`1.5 s` 终态）** | 静止在 `y = 0.40 ± 0.02`，总计 `TriggerEnter=1, TriggerExit=1, CollisionEnter=1, CollisionExit=0`。 | 静止在 `y = 0.40 ± 0.02`，总计 `CollisionEnter=1`。 | 已穿过平台自由下落至 `y < -2.0`。 | 无悬垂句柄告警，射线稳定命中 `Back_Target`。 |

### 5.3 Editor 无窗口验收（`--nographics --verify-physics-3d`）与 Player 复现命令

验证器依次执行以下 6 组检查（全部通过返回退出码 `0`）：

1. **多子步零重复句柄检查**：传入单次 `app.tick(3.0 / 60.0)`（单渲染帧连续跑 3 个固定子步），断言 `PhysicsWorld3D` 的刚体数与碰撞体数与实体一对一精确相等，且全部 3 个子步内的瞬态进出事件完整保留在同帧 `PhysicsEvents3D` 中。
2. **场景保存重开与撤销重做**：修改 `RigidBody3D`、`Collider3D.collision_mask` 与 `PhysicsSettings3D.gravity`，验证 `Undo / Redo` 往返；保存 `.mscene.ron` 与 `.mscene.bin` 后重开，核对 `.meta` 字节未变且全部 3D 物理字段无损恢复。
3. **四轨道完整事件、掩码热改与删除清理断言**：完整执行 5.2 节 `F0 -> F45 -> F46 -> F90` 剧本，以及移除 `RigidBody3D` 保留独立静态 `Collider3D`、切换 `is_sensor` 动态重分类两项子用例。
4. **`Play -> Stop` 完整复原**：在 `Blocker_Wall` 已销毁、`Gate_Platform` 掩码已被改写、各球箱均已下落的 `F90` 状态执行 `Stop`，断言 `Blocker_Wall` 复活、掩码恢复初值、全部位置还原、`scene_dirty == false` 且撤销栈完好。
5. **双端一致性比对**：对 `Main.mscene.ron` 在 `F0`、`F30`、`F60` 分别比对 Editor Game 与独立 `me-player --frames N` 的刚体位姿（误差 `<= 1e-5`）、事件日志与 `1280 × 720` 离屏截图。
6. **旧 3D 场景回归**：加载 `assets/pbr-showcase/`（或 `orca-bistro`）及历史冻结 `MSCENE03..=MSCENE08` 归档，断言零物理错误、正常渲染出图且退出码为 `0`。

```powershell
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/physics-3d-events-layers' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed ($LASTEXITCODE)" }

cargo test --locked -p me-physics -p me-scene -p me-script -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "unit tests failed ($LASTEXITCODE)" }

cargo build --locked --release -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "release build failed ($LASTEXITCODE)" }

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

& $editor --nographics --verify-physics-3d "$proof/editor" 2>&1 | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-physics-3d failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
$scene = 'assets/physics-3d-events-layers/scenes/Main.mscene.ron'
foreach ($f in 0, 30, 60) {
    & $player --project $project --scene $scene --frames $f --width 1280 --height 720 `
        --headless-capture "$proof/player-f$f.png" 2>&1 | Tee-Object -FilePath "$proof/player-f$f.log"
    if ($LASTEXITCODE -ne 0) { throw "me-player F$f failed ($LASTEXITCODE)" }
}
```
