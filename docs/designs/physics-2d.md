# 2D 物理与场景持久化规格

区域定向施力扩展见 [2D 区域定向力](physics-2d-area-force.md)，沿用本篇传感器、层过滤与固定步契约。

- **任务编号**：`task_e2a27a44`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C（2D 物理闭环与持久化底座）
- **实现基线**：`rewrite/v2` 提交 `b9707a4`（含 `rapier2d 0.36.1`、`SceneAsset` v3、Canvas 2D MVP 与独立 `me-player`）
- **关联规格**：[canvas-2d-mvp.md](canvas-2d-mvp.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [testing-batches.md](../testing-batches.md)
- **显示插值扩展**：[RigidBody2D 固定步显示插值](rigidbody-2d-interpolation.md) 定义运行画面采样、跟随相机与共享验收夹具。

---

## 1. 范围与模块切分

本规格以 `crates/me-physics/src/world2d.rs` 现有 `rapier2d 0.36.1` 集成为基线，定义完整的 2D 刚体与碰撞体数据模型、固定步进调度、双向变换同步、碰撞与传感器（Trigger）事件、2D 射线与点查询、实体移除清理、场景持久化与历史归档兼容、Play／Pause／Step／Stop 恢复，以及面向后续 `Tilemap` 的碰撞体预留契约。关节（`Joint2D`）、软体及流体不在本规格范围。

| Crate | 模块职责与 `scripts/check-arch.py` 合规边界 |
| --- | --- |
| `me-physics` | 将 2D 物理拆分为单文件 `<= 600` 行的子模块（`components2d.rs`、`world2d.rs`、`events2d.rs`、`queries2d.rs`、`tilemap_contract.rs`）。定义可序列化的 `RigidBody2D`、`Collider2D`、`ColliderShape2D`、`PhysicsSettings2D`，维护 `PhysicsWorld2D` 双向句柄映射、`PhysicsEvents2D` 事件缓冲与空间查询接口。保持仅依赖 `me-base`、`me-ecs`、`me-app`、`rapier2d`、`rapier3d`。 |
| `me-scene` | 在 `Cargo.toml` 新增对 `me-physics` 的单向依赖（依赖链 `me-base -> me-ecs -> me-app -> me-physics -> me-scene`，无环，零 `serde_json`）。在 `format.rs` 持久化场景级 `physics_2d` 与实体级 `rigid_body_2d`、`collider_2d`（及预留 `tilemap_collider_2d`）；在 `transaction.rs` / `canvas_transaction.rs` 支持物理组件的增删改撤销、实体删除重生成恢复与快照重绑。 |
| `me-editor` | 新增 `Component > Physics 2D` 与 `GameObject > 2D Object` 物理创建项、独立 `inspector_physics_2d.rs` 检视面板、`Project Settings > Physics` 2D 重力配置、Scene 2D 视口碰撞体线框 Gizmo、Play／Stop 确定性重置，以及后台无窗口验收入口 `--nographics --verify-physics-2d <输出目录>`。 |
| `me-player` | 在 `build_app` 注册 `PhysicsPlugin`，加载场景 `physics_2d` 配置；在 `args.rs` 增加 `--frames <u32>`（默认 `1`，保持既有命令兼容；`0` 捕获零步进初态；`N >= 1` 按固定步长执行 `N` 帧仿真后抓图）。 |

---

## 2. 数据字段与校验规则

### 2.1 刚体组件（`RigidBody2D`）

为 `me_physics::BodyKind`（`Fixed`、`Dynamic`、`KinematicPosition`）补齐 `Serialize`、`Deserialize`、`Archive`、`RkyvSerialize`、`RkyvDeserialize` 派生，3D 与 2D 共用同一枚举。`RigidBody2D` 声明 `#[require(LocalTransform, WorldTransform)]` 与 `#[serde(default)]`。

| 字段 | 类型 | 缺省值 | 生效规则与非法值处理 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false` 时从 `PhysicsWorld2D` 移除对应刚体及附属碰撞体，等同于组件级停用。 |
| `kind` | `BodyKind` | `Dynamic` | `Fixed` 不受力与碰撞推动；`Dynamic` 受重力、阻尼和实心接触冲量驱动；`KinematicPosition` 按固定步进目标位姿推导等效速度，可推动 `Dynamic` 刚体但自身不被推开。 |
| `gravity_scale` | `f32` | `1.0` | 仅对 `Dynamic` 生效。允许负数（反重力）和 `0.0`；非有限值在同步时回退为 `1.0` 并记录一次诊断。 |
| `linear_damping` | `f32` | `0.0` | 线性阻尼系数。要求有限且 `>= 0.0`；负数钳制为 `0.0`，非有限值回退为 `0.0`。 |
| `angular_damping` | `f32` | `0.05` | 角阻尼系数。要求有限且 `>= 0.0`；负数钳制为 `0.0`，非有限值回退为 `0.05`。 |
| `linear_velocity` | `[f32; 2]` | `[0.0, 0.0]` | 单位为世界单位／秒。对 `Dynamic` 作为刚体首次注册入物理世界时的初始线速度；对 `KinematicPosition`，当该步无外部 `LocalTransform` 覆写且该值非零时，以 `pos + v * fixed_dt` 推进运动学目标平移。非有限分量回退为 `0.0`。 |
| `angular_velocity` | `f32` | `0.0` | 绕 `+Z` 轴角速度，单位为弧度／秒（逆时针为正）。对 `Dynamic` 为初始角速度；对 `KinematicPosition`（未锁旋转时）按 `angle + w * fixed_dt` 推进目标角度。非有限值回退为 `0.0`。 |
| `lock_rotation` | `bool` | `false` | 为 `true` 时设置 Rapier `LockedAxes::ROTATION_LOCKED`，禁止接触力矩改变 Z 轴角度。 |
| `ccd_enabled` | `bool` | `false` | 为 `true` 时对 `Dynamic` 刚体开启连续碰撞检测（`RigidBodyBuilder::ccd_enabled(true)`），防止高速物体穿透薄碰撞体。 |
| `can_sleep` | `bool` | `true` | 为 `false` 时禁用自动休眠（`Sleeping::disabled()`）。开启休眠的刚体在属性、速度、重力或变换被修改时必须调用 `wake_up(true)`。 |

### 2.2 碰撞体组件（`Collider2D`）与独立静态碰撞体规则

`Collider2D` 声明 `#[require(LocalTransform, WorldTransform)]` 与 `#[serde(default)]`。

1. **挂载模式**：
   - **附属碰撞体（同实体含启用态 `RigidBody2D`）**：通过 `collider_set.insert_with_parent(collider, rb_handle, &mut rigid_body_set)` 挂入该刚体，`offset` 作为相对于刚体的局部偏移。
   - **独立静态碰撞体（同实体不含 `RigidBody2D`，或 `RigidBody2D` 未启用）**：允许单独挂载 `Collider2D`（对齐 Unity 2D 静态地面与静态触发区用法）。直接调用 `collider_set.insert(collider)` 注册为无父刚体的世界空间静态碰撞体，位姿由实体 `WorldTransform` 叠加局部 `offset` 驱动。

2. **`ColliderShape2D` 枚举定义**：
   - `Cuboid { half_extents: [f32; 2] }`：轴对齐矩形半宽高，缺省 `[0.5, 0.5]`（即 `1.0 × 1.0` 世界单位）。每轴须有限且 `>= 1e-4`。
   - `Ball { radius: f32 }`：圆形半径，缺省 `0.5`。须有限且 `>= 1e-4`。
   - `CapsuleY { half_height: f32, radius: f32 }`：纵向胶囊体（圆柱半高 `half_height`，两端半圆半径 `radius`，总高 `2 * (half_height + radius)`），缺省 `half_height = 0.5, radius = 0.5`。要求 `half_height >= 0.0` 且 `radius >= 1e-4`。
   - `CapsuleX { half_height: f32, radius: f32 }`：横向胶囊体，约束同 `CapsuleY`。
   - Inspector 阻止输入小于下界或非有限尺寸；从手写文件加载到非法形状参数时，跳过创建 Rapier 碰撞体并按实体记录一次 `InvalidColliderShape2D` 警告。

3. **`Collider2D` 字段规范**：

| 字段 | 类型 | 缺省值 | 生效规则与非法值处理 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false` 时从 `collider_set` 移除该碰撞体，不参与碰撞、传感器或射线查询。 |
| `shape` | `ColliderShape2D` | `Cuboid { half_extents: [0.5, 0.5] }` | 基础局部几何形状，最终尺寸乘实体世界缩放（见 3.3 节）。 |
| `offset` | `[f32; 2]` | `[0.0, 0.0]` | 碰撞体中心相对实体局部原点的偏移（世界单位）。非有限分量回退为 `0.0`。 |
| `friction` | `f32` | `0.5` | 动静摩擦系数。要求有限且 `>= 0.0`，负数钳制为 `0.0`。 |
| `restitution` | `f32` | `0.1` | 弹性恢复系数。要求有限且钳制在 `[0.0, 1.0]`。 |
| `density` | `f32` | `1.0` | 面积密度，决定 `Dynamic` 父刚体的自动质量与转动惯量。要求有限且 `>= 1e-4`，越界回退为 `1.0`。 |
| `is_sensor` | `bool` | `false` | 为 `true` 时设为传感器（`ColliderBuilder::sensor(true)`）：不产生任何物理推力或反弹，仅产出 `TriggerEvent2D`；射线查询默认忽略传感器（可通过 `QueryFilter2D` 显式开启）。 |
| `collision_mask` | `u32` | `u32::MAX` | 32 位交互层掩码，对应 `SceneLayer(0..=31)`。碰撞体自身归属组固定为 `1u32 << entity_layer.min(31)`，过滤组为 `collision_mask`（写入 Rapier `InteractionGroups`）。双方仅当 `(group_a & mask_b) != 0 && (group_b & mask_a) != 0` 时发生窄相检测。 |

### 2.3 场景级物理配置（`PhysicsSettings2D`）

在 `SceneAsset` 根结构增加 `#[serde(default)] pub physics_2d: PhysicsSettings2D`：

- `gravity: [f32; 2]`：缺省 `[0.0, -9.81]`。非有限分量回退为对应默认值并告警。
- 场景加载、撤销修改及退出 Play 恢复时，将 `scene.physics_2d.gravity` 同步写入 `PhysicsWorld2D.gravity`（若重力发生变化，唤醒所有非固定刚体）。

---

## 3. 固定步进、变换同步与实体生命周期

### 3.1 固定步进（Fixed Timestep）与时钟重置规则

1. **步长与防卡死上限**：沿用 `me_app::Time`（`crates/me-app/src/lib.rs:41-91`），默认 `fixed_dt = 1.0 / 60.0` 秒，`max_fixed_substeps = 8`。单帧输入 `delta_seconds` 非有限或小于 `0` 时按 `0` 处理，大于 `0.25` 秒钳制为 `0.25` 秒；单帧超出 `max_fixed_substeps` 时清零残余 `fixed_accumulator`。
2. **确定性时钟归零**：在下列四个时机必须重置 `Time` 的 `fixed_accumulator = 0.0`、`fixed_steps_this_frame = 0`、`elapsed_seconds = 0.0` 与 `frame_count = 0`：
   - `EditorState::enter_play_mode`；
   - `EditorState::exit_play_mode`；
   - 场景加载（`restore_scene_snapshot`）；
   - `me-player` 启动初始化。
3. **运行模式边界**：
   - **Edit 模式**与 **Play Paused 态**：只调用 `app.tick_edit_only()`（仅运行 `PostUpdate` 与 `RenderExtract`），`PhysicsWorld2D::step` 执行 `0` 次。
   - **Step 单步按钮（`step_play_frame`）**：以精确 `step_dt = time.fixed_dt` 调用一次 `app.tick(step_dt)`，保证每次点击严格执行 **`1` 次** `Stage::FixedUpdate`。

### 3.2 帧内阶段与 `Stage::FixedUpdate` 六步管线

为防止单帧执行多个固定子步（`fixed_steps >= 2`）时后一子步覆盖前一子步的事件，`PhysicsPlugin` 按以下阶段注册系统：

- **`Stage::First`**：运行 `clear_physics_events_2d`，清空上一渲染帧的 `PhysicsEvents2D` 队列。
- **`Stage::FixedUpdate`**（按 `.chain()` 严格顺序执行）：
  1. **`cleanup_removed_or_inactive_2d`**：检测已销毁实体、被移除的 `RigidBody2D` / `Collider2D` 组件、`SceneHierarchy::is_active(entity) == false`、`enabled == false` 或缩放退化的对象，执行句柄回收与活跃重叠对的 `Exit` 事件补发（见 3.4 与 4.3 节）。
  2. **`sync_bodies_and_colliders_2d`**：对满足激活条件的对象直接写入 `PhysicsWorld2D` 内部的双向映射表（`entity_to_body`、`body_to_entity`、`entity_to_colliders`、`collider_to_entity`），禁止通过延迟一拍的 `Commands` 插入句柄导致首步漏算；对 `Changed<RigidBody2D>` 或 `Changed<Collider2D>` 原地更新 Rapier 参数（若 `BodyKind` 或形状有效尺寸改变则重建对应刚体／碰撞体并保持实体映射），并刷新 `broad_phase` 查询包围盒。
  3. **`push_transforms_to_physics_2d`**：
     - 对 `KinematicPosition` 刚体：若本步检测到外部修改了变换（与物理上次记录的位姿差值超过 `1e-7`），按新世界位姿调用 `body.set_next_kinematic_position(target_pose)`；否则若 `linear_velocity != [0.0, 0.0]` 或（未锁旋转且 `angular_velocity != 0.0`），计算 `next_pos = cur_pos + linear_velocity * fixed_dt`、`next_angle = cur_angle + angular_velocity * fixed_dt`，调用 `set_next_kinematic_position` 并同步写回实体 `LocalTransform`（保留局部 `Z` 与 `scale`）。
     - 对已注册的 `Dynamic` / `Fixed` 刚体及独立静态碰撞体：若运行期外部代码或脚本直接修改了实体变换，调用 `set_position(..., true)` 显式瞬移并唤醒关联接触岛。
  4. **`step_rapier_2d`**：将 `integration_parameters.dt` 设为 `time.fixed_dt`，带自定义 `EventHandler` 收集器执行一次 `physics_pipeline.step(...)`。
  5. **`collect_events_2d`**：解析本子步窄相事件，更新引用计数表并按确定性顺序追加至 `PhysicsEvents2D`。
  6. **`writeback_dynamic_transforms_2d`**：遍历非休眠 `Dynamic` 刚体，将仿真结果写回 `LocalTransform`。
- **`Stage::PostUpdate`**：现有 `propagate_transforms_system` 将更新后的 `LocalTransform` 传播至 `WorldTransform`，供同帧 `RenderExtract`、Gizmo 与 Canvas 投影消费。

### 3.3 2D 位姿、缩放与父子层级换算公式

1. **从 `WorldTransform` 提取 2D 位姿与有效缩放**：
   设实体列主序世界矩阵 `W = WorldTransform::to_mat4()`，第一列 XY 分量为 $(W_{0,0}, W_{0,1})$，第二列 XY 分量为 $(W_{1,0}, W_{1,1})$，第四列平移为 $(W_{3,0}, W_{3,1}, W_{3,2})$：
   $$p_{\text{world}} = (W_{3,0},\; W_{3,1}), \quad \theta_{\text{world}} = \text{atan2}(W_{0,1},\; W_{0,0})$$
   $$s_x = \sqrt{W_{0,0}^2 + W_{0,1}^2}, \quad s_y = \sqrt{W_{1,0}^2 + W_{1,1}^2}$$
   - **退化缩放保护**：若非有限或 $s_x < 10^{-4}$ 或 $s_y < 10^{-4}$，不向 Rapier 注册碰撞体，记一次 `DegenerateColliderScale` 诊断；恢复正常缩放后自动重建。

2. **碰撞体形状与偏移缩放映射**：
   设局部缩放符号为 $\sigma_x = \text{sign}(\text{local.scale}_x)$、$\sigma_y = \text{sign}(\text{local.scale}_y)$（`0.0` 取 `+1.0`），局部偏移 `offset = [ox, oy]`：
   - 碰撞体局部偏移变换为 $(\sigma_x \cdot s_x \cdot ox,\; \sigma_y \cdot s_y \cdot oy)$（独立静态碰撞体再绕 $\theta_{\text{world}}$ 旋转后加到 $p_{\text{world}}$）。
   - `Cuboid { half_extents: [hx, hy] }` $\to$ 有效半宽高 $(hx \cdot s_x,\; hy \cdot s_y)$。
   - `Ball { radius: r }` $\to$ 有效半径 $r \cdot \max(s_x,\; s_y)$。
   - `CapsuleY { half_height: hh, radius: r }` $\to$ 有效半高 $hh \cdot s_y$，有效半径 $r \cdot s_x$。
   - `CapsuleX { half_height: hh, radius: r }` $\to$ 有效半高 $hh \cdot s_x$，有效半径 $r \cdot s_y$。

3. **`Dynamic` 刚体写回规则**：
   - 无父节点时：`local.translation[0] = p.x`，`local.translation[1] = p.y`，**`local.translation[2]` 保持原值不变**（绝不篡改用于 2D 精灵深度决胜的 `Z` 值），`local.rotation = Quat::from_rotation_z(angle).to_array()`，`local.scale` 保持原值不变。
   - 有父节点时：用父实体 `WorldTransform` 的逆矩阵将世界点 `(p.x, p.y, cur_world_z)` 映回父局部 XY，保留原局部 `local.translation[2]` 与 `local.scale`，局部 Z 旋转角取 `angle - parent_theta_world`。
   - **防冗余脏写**：仅当 $|p - p_{\text{prev}}| > 10^{-7}$ 或 $|\Delta \theta| > 10^{-7}$ 时才调用 `Mut<LocalTransform>` 写入，保证休眠刚体不每帧污染变换脏标记。

### 3.4 实体销毁、停用与重激活规则

- 当实体被 `world.despawn(e)`、移除 `RigidBody2D` / `Collider2D`、`SceneHierarchy::is_active(e)` 变为 `false`（含祖先失活）或 `enabled` 置为 `false` 时：
  1. 若存在绑定的 `RigidBodyHandle`，调用 `rigid_body_set.remove(rb_h, &mut island_manager, &mut collider_set, &mut impulse_joint_set, &mut multibody_joint_set, true)` 连同其子碰撞体一并销毁；若为独立碰撞体，调用 `collider_set.remove(col_h, &mut island_manager, &mut rigid_body_set, true)`。
  2. 同步清理所有双向句柄映射表，绝不残留幽灵碰撞体。
  3. 当实体后续重新设为 `SceneActive(true)` 或 `enabled = true` 时，按当前最新 `WorldTransform` 与组件参数重新注册进 `PhysicsWorld2D`。

---

## 4. 碰撞与触发（Sensor）事件契约

### 4.1 Rapier 事件与碰撞类型激活配置

Rapier 默认不发送碰撞事件且默认忽略 `Kinematic` 与 `Fixed` 之间的窄相检测。构建每一个 2D `Collider`（含普通碰撞体、传感器与 Tilemap 块）时必须统一写入：

1. `ActiveEvents::COLLISION_EVENTS`；
2. `ActiveCollisionTypes::default() | ActiveCollisionTypes::KINEMATIC_FIXED | ActiveCollisionTypes::KINEMATIC_KINEMATIC`（确保 `KinematicPosition` 角色或平台进入 `Fixed` 传感器或与另一运动学碰撞体交叠时正常触发 `TriggerEnter2D / TriggerExit2D`）。
3. 传感器额外启用 `FIXED_FIXED`，使独立碰撞器和固定刚体也能触发进入与退出。运行时切换 `Is Trigger` 会重新检查已有重叠，保留碰撞器句柄。双方的层掩码仍须互相允许。显式禁用刚体的碰撞器仍可查询，但不参与新增的静态对静态触发。移除刚体组件后按独立碰撞器处理。

### 4.2 事件分类、规范化与数据结构

设发生交叠状态变化的两个碰撞体句柄分别归属实体 $E_1$ 与 $E_2$（同属同一实体的不同子碰撞体忽略内部自交）：

1. **触发事件（`TriggerEvent2D`）—— 当 `c1.is_sensor || c2.is_sensor` 时**：
   - 物理求解器不施加任何接触冲量。
   - **主客体固定规则**：若恰有一方 `is_sensor == true`，令 `sensor` 固定为该传感器实体、`other` 固定为另一实体；若双方均为 `is_sensor == true`，按 `(HierarchyOrder, Entity::to_bits())` 较小者为 `sensor`、较大者为 `other`。
   - 字段：`kind: PhysicsEventKind`（`Enter` \| `Exit`）、`sensor: Entity`、`other: Entity`。

2. **碰撞事件（`CollisionEvent2D`）—— 当 `!c1.is_sensor && !c2.is_sensor` 时**：
   - 按 `(HierarchyOrder(e), e.to_bits())` 升序规范化为 `(entity_a, entity_b)`。
   - 字段：`kind: PhysicsEventKind`（`Enter` \| `Exit`）、`entity_a: Entity`、`entity_b: Entity`、`point: Vec2`（`Enter` 时取首个有效世界接触点，`Exit` 时为 `Vec2::ZERO`）、`normal_a_to_b: Vec2`（`Enter` 时取由 `entity_a` 指向 `entity_b` 的单位接触法线，`Exit` 时为 `Vec2::ZERO`）。

### 4.3 引用计数去重与销毁／停用 `Exit` 补发契约

`PhysicsWorld2D` 维护底层碰撞体对集合 `active_collider_pairs: HashSet<(ColliderHandle, ColliderHandle)>` 与实体级引用计数表 `active_collisions: HashMap<(Entity, Entity), u32>`、`active_triggers: HashMap<(Entity, Entity), u32>`：

1. **复合形状去重**：同一对实体（例如玩家与含多个分块的 `Tilemap`）之间子碰撞体交叠数从 `0 -> 1` 时仅发出 **1 条 `Enter`**；从 `1 -> 2 -> 1`（跨相邻瓦片分块滑动）时**不发出**任何伪 `Exit/Enter`；仅当计数从 `1 -> 0` 时发出 **1 条 `Exit`**。
2. **异常终止补发保证**：当处于活跃交叠中的任一实体或碰撞体因 `despawn`、`SceneActive(false)`、`enabled = false` 或移除组件而退出物理世界时，`cleanup_removed_or_inactive_2d` 立即遍历并移除其关联的所有活跃对；只要配对的**另一方实体在 `World` 中仍然存活**，立即向 `PhysicsEvents2D` 补发对应的 `CollisionExit2D` 或 `TriggerExit2D`（已销毁方的 `Entity` ID 仍保留在事件字段中供监听方清理计数表）。
3. **运行期切换 `is_sensor`**：若碰撞体在交叠期间将 `is_sensor` 由 `false` 改为 `true`，先对原 `active_collisions` 结算 `CollisionExit2D`，再在下一窄相步或同帧转换至 `active_triggers`。
4. **确定性排序**：每子步收集的 `CollisionEvent2D` 与 `TriggerEvent2D` 按 `(kind_order: Enter < Exit, HierarchyOrder(first), first.to_bits(), HierarchyOrder(second), second.to_bits())` 排序后再推入 `PhysicsEvents2D`，严禁依赖 `HashMap` 随机遍历顺序。

---

## 5. 射线查询与空间检测规则

在 `PhysicsWorld2D` 上提供不借用可变状态的只读查询接口，供游戏逻辑、脚本、Scene 拾取与 `me-agent` 共用：

### 5.1 过滤器（`QueryFilter2D`）

| 字段 | 类型 | 缺省值 | 过滤规则 |
| --- | --- | --- | --- |
| `layer_mask` | `u32` | `u32::MAX` | 仅测试 `(1u32 << entity_layer.min(31)) & layer_mask != 0` 的碰撞体。 |
| `include_sensors` | `bool` | **`false`** | 默认跳过 `is_sensor == true` 的触发器；显式设为 `true` 时包含传感器。 |
| `include_solids` | `bool` | `true` | 为 `false` 时跳过非传感器实心碰撞体（可组合实现“仅查触发区”）。 |
| `exclude_entity` | `Option<Entity>` | `None` | 排除指定实体挂载的全部碰撞体（如角色自身发射地面检测射线）。 |

### 5.2 查询方法与边界行为

1. **`raycast(&self, origin: Vec2, dir: Vec2, max_toi: f32, solid: bool, filter: QueryFilter2D) -> Option<PhysicsRayHit2D>`**：
   - 返回结构：`PhysicsRayHit2D { pub entity: Entity, pub toi: f32, pub point: Vec2, pub normal: Vec2, pub is_sensor: bool }`。
   - **非法输入防护**：若 `origin`、`dir`、`max_toi` 含非有限值，或 `max_toi < 0.0`，或 `dir.length_squared() < 1e-12`，直接返回 `None`。将 `dir` 归一化为单位向量 $\hat{d}$，`toi` 单位即精确等于世界距离（米／世界单位），满足 `0.0 <= toi <= max_toi` 且 `point = origin + dir_norm * toi`。
   - **起点在形状内部（`solid` 参数）**：
     - 当 `solid == true` 时：若 `origin` 位于候选碰撞体内部，立即命中该形状，返回 `toi = 0.0`、`point = origin`、`normal = -dir_norm`。
     - 当 `solid == false` 时：视为空心壳体，射线穿过内部命中出射边界（`toi > 0.0`）。
   - **等距决胜规则**：若多个候选碰撞体在同一最小 `toi`（差值 `<= 1e-6`）处命中，取 `(HierarchyOrder(entity), entity.to_bits())` 最小者，保证跨平台与重载前后结果唯一。
2. **`raycast_all(&self, origin: Vec2, dir: Vec2, max_toi: f32, solid: bool, filter: QueryFilter2D) -> Vec<PhysicsRayHit2D>`**：
   - 返回射线段 `[0, max_toi]` 内命中的所有匹配碰撞体（若同一复合实体多个子块被击中，按每个命中的最早 `toi` 保留实体唯一记录或按块列出；MVP 规定同一 `Entity` 仅保留最小 `toi` 的首条命中），结果严格按 `(toi.total_cmp(), HierarchyOrder, Entity::to_bits())` 升序排列。
3. **`intersect_point(&self, point: Vec2, filter: QueryFilter2D) -> Vec<Entity>`**：
   - 返回包含世界点 `point` 的全部不重复实体，按 `(HierarchyOrder, Entity::to_bits())` 升序排列（若 `point` 非有限则返回空 `Vec`）。
4. **零步进即时可查保证**：在 `sync_bodies_and_colliders_2d`（含 `enter_play_mode` 初始化及 `me-player` 启动初始化）完成插入或位姿更新后，必须同步刷新查询管线所需的 `broad_phase` 包围盒，确保在尚未执行任何 `step()` 的第 `0` 帧即可正确调用 `raycast` 与 `intersect_point`。
5. **胶囊扫掠**：`PhysicsWorld2D::capsule_cast` 与脚本 `capsuleCast2D` 的参数、命中规则及验收见[第 3 轮胶囊扫掠规格](physics-2d-capsule-cast-round3.md)。

---

## 6. 场景持久化、版本兼容与 Play／Stop 恢复

### 6.1 场景 RON 结构与新增字段

在 `SceneAsset` 与 `EntityRecord`（`crates/me-scene/src/format.rs`）增加以下带 `#[serde(default)]` 的字段（实体缺组件时用 `skip_serializing_if = "Option::is_none"` 保持旧场景文本精简）：

```ron
(
    schema_version: 6,
    name: "Physics 2D MVP",
    physics_2d: (
        gravity: (0.0, -9.81),
    ),
    entities: [
        (
            stable_id: 4,
            name: "Dynamic_Crate",
            tag: "",
            active: true,
            layer: 0,
            is_static: false,
            parent_id: None,
            sibling_index: 3,
            translation: (-3.0, 3.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            rigid_body_2d: Some((
                enabled: true,
                kind: Dynamic,
                gravity_scale: 1.0,
                linear_damping: 0.0,
                angular_damping: 0.05,
                linear_velocity: (0.0, 0.0),
                angular_velocity: 0.0,
                lock_rotation: true,
                ccd_enabled: true,
                can_sleep: true,
            )),
            collider_2d: Some((
                enabled: true,
                shape: Cuboid(half_extents: (0.5, 0.5)),
                offset: (0.0, 0.0),
                friction: 0.5,
                restitution: 0.0,
                density: 1.0,
                is_sensor: false,
                collision_mask: 4294967295,
            )),
            tilemap_collider_2d: None,
        ),
    ],
)
```

### 6.2 版本演进与旧场景兼容规则

1. **Schema 版本与二进制魔数链**：
   - 按路线图合入顺序（当前主干 `v3 / MSCENE03` → Phase 2A `v4 / MSCENE04` → Phase 2B `v5 / MSCENE05` → 本规格 Phase 2C），写出时使用 `SCENE_SCHEMA_VERSION = 6` 与二进制魔数 `MSCENE06`（若本模块先于 2A／2B 合入主干，则取当前主干版本号 `+ 1` 递增，合入后统一对齐）。
   - `load_scene_ron` 接受 `2..=SCENE_SCHEMA_VERSION`：对 `v2` 补同级序 `sibling_index`，对 `v2..v5` 缺省补 `physics_2d = default`、`rigid_body_2d = None`、`collider_2d = None`、`tilemap_collider_2d = None`。
   - `load_scene_bin` 按魔数分发至各自冻结的 `rkyv` 归档结构（无魔数 `v2`、`MSCENE03`、`MSCENE04`、`MSCENE05`、`MSCENE06`）解码后再升级为内存 `SceneAsset`；遇到未知魔数或校验失败返回 `SceneFormatError::Binary` / `UnsupportedVersion`。
2. **旧 3D 与 Canvas 场景零退化**：
   - 既有 5 套只读 JSON `.mscene` 3D 场景与 `assets/canvas-2d-mvp/scenes/Main.mscene.ron` 打开、渲染与运行行为完全不变；场景无 2D 物理组件时 `PhysicsWorld2D` 保持空集，`step_physics_2d_system` 在 `rigid_body_set.is_empty() && collider_set.is_empty()` 时零开销早退。
   - 现有 `PhysicsWorld3D`、`RigidBody3D`、`Collider3D` 行为与测试保持不变。
   - 打开旧场景或进入 Play 仅在内存升级，不改写磁盘文件；用户显式执行 `Save Scene` 时原地保留场景 `.meta` 侧车字节与 GUID。

### 6.3 事务撤销（`TransactionLog`）与 Play／Stop 恢复契约

1. **原子撤销／重做**：
   - 在 `CanvasComponentEdit` 增加 `RigidBody2D(Option<RigidBody2D>)` 与 `Collider2D(Option<Collider2D>)`；在 `SceneOp` 增加 `SetPhysicsSettings2D(PhysicsSettings2D)`。
   - 升级实体删除逆操作（`InverseOp::RespawnRemoved` 或统一使用 `EntityRecord` 快照还原被删子树），确保删除含 2D 物理组件的实体后按 `Ctrl+Z` 能完整恢复 `RigidBody2D`、`Collider2D`、`SceneActive`、`SceneLayer` 与 `SiblingIndex`。
2. **Play／Pause／Step／Stop 完整闭环**：
   - 因 `RigidBody2D`、`Collider2D` 与 `PhysicsSettings2D` 已直接纳入 `SceneAsset`（`capture_scene_snapshot` / `restore_scene_snapshot`），2D 物理不再通过 `PlayModeRuntimeBackup` 旁路备份。
   - **`Enter Play`**：先捕获编辑态 `SceneAsset` 快照，再重置 `Time` 累加器、重建干净的 `PhysicsWorld2D`（应用 `scene.physics_2d`）、清空 `PhysicsEvents2D`，并立即执行一次 `sync_bodies_and_colliders_2d` 使第 `0` 帧射线查询就绪。
   - **`Stop`**：销毁运行期动态生成的全部临时实体，重置 `PhysicsWorld2D` 为空并清空 `PhysicsEvents2D` 与 `Time` 累加器，从 `edit_snapshot` 还原编辑态实体、位姿、速度初值、激活标志、撤销栈句柄绑定、场景脏标记 `scene_dirty` 及 Inspector 选中实体。

---

## 7. Tilemap 碰撞体（`TilemapCollider2D`）预留接入契约

为保证后续 `Tilemap` 任务无需改动 `PhysicsWorld2D` 内核即可零缝隙接入，预留以下三层契约：

1. **场景序列化预留字段**：
   在 `EntityRecord` 预留 `#[serde(default, skip_serializing_if = "Option::is_none")] pub tilemap_collider_2d: Option<SerializedTilemapCollider2D>`，仅保存作者配置（**禁止将生成的几何顶点写入 `.mscene.ron`**）：
   - `enabled: bool`（默认 `true`）
   - `geometry_mode: TileColliderGeometryMode`（`MergedRects` 默认 \| `OutlinePolylines`）
   - `offset: [f32; 2]`（默认 `[0.0, 0.0]`）
   - `friction: f32`（默认 `0.5`）、`restitution: f32`（默认 `0.0`）
   - `is_sensor: bool`（默认 `false`）、`collision_mask: u32`（默认 `u32::MAX`）

2. **无渲染耦合的分块几何提供接口（`me-physics::tilemap_contract`）**：
   - 定义纯几何组件 `ComputedTileColliderChunks2D`（运行期派生组件，不落盘），内部按瓦片分块坐标 `chunk_coord: [i32; 2]`（如 `16 × 16` 格一块）提供 `TileChunkCollisionShape2D`：
     - `Rectangles(Vec<([f32; 2], [f32; 2])>)`：分块内经贪心矩形合并后的 `(local_center, half_extents)` 列表，映射为单个 Rapier `SharedShape::compound`；
     - `Polylines(Vec<Vec<[f32; 2]>>)`：剔除相邻实心格共享内边后的闭合外轮廓顶点环，映射为 `SharedShape::polyline`（消除角色沿瓦片接缝滑行时的内顶点卡边幽灵碰撞）。
   - 每个非空分块附带单调递增的 `revision: u64`。画笔或运行期擦改某格瓦片时，上游只需标记对应 `chunk_coord` 的 `revision` 更新，`sync_bodies_and_colliders_2d` 仅原地替换该脏分块的单个 `ColliderHandle`，其余分块句柄保持不动（$O(1)$ 增量更新）。

3. **统一实体身份与事件连续性保证**：
   - 同一 `Tilemap` 实体派生的全部分块 `ColliderHandle` 均在 `PhysicsWorld2D::collider_to_entity` 中映射至同一个 `tilemap_entity`，并挂入 `entity_to_colliders[tilemap_entity]`。
   - 由此自动获得三项保证：
     1. `raycast` 命中任一瓦片分块均返回 `hit.entity == tilemap_entity`；
     2. 依赖 4.3 节按 `(Entity, Entity)` 的交叠引用计数，刚体跨越相邻瓦片分块边界时引用计数保持 `>= 1`，绝不误发 `CollisionExit2D / TriggerExit2D`；
     3. 停用或销毁 `Tilemap` 实体时，一次清理全部所属分块句柄并补发必要的 `Exit` 事件。

---

## 8. Editor 工作流与后台可复现验收

### 8.1 编辑器入口与可视化线框

1. **菜单与检视器**：
   - `Component > Physics 2D ▸ Rigidbody 2D / Box Collider 2D / Circle Collider 2D / Capsule Collider 2D`（Inspector `+ Add Component` 同步提供；添加细分 Collider 菜单项时自动写入对应 `ColliderShape2D` 默认变体）。
   - `GameObject > 2D Object ▸ Physics Dynamic Sprite / Physics Static Platform / Physics Trigger Zone`。
   - `Edit > Project Settings > Physics` 新增 **Physics 2D (Rapier)** 分组：编辑 `Gravity X / Y`（含 `Reset Earth (0, -9.81)` 与 `Zero-G (0, 0)` 快捷按钮）并实时显示 `PhysicsWorld2D` 活跃刚体数与碰撞体数。
   - `File > Open Sample Scene > Physics 2D MVP` 一键打开固定验收样例并切入 Scene `2D` 视图。
2. **Scene 2D 碰撞体线框 Gizmo**：
   - 选中含启用态 `Collider2D` 的实体（或开启视口 Gizmos 开关）时，按第 3.3 节有效世界位姿、镜像偏移与缩放绘制 2D 线框：实心碰撞体使用亮绿色（`#57E389`），传感器（`is_sensor == true`）使用青蓝色（`#38BDF8`）。

### 8.2 固定验收夹具（`assets/physics-2d-mvp/`）

实现提交提供 `assets/physics-2d-mvp/scenes/Main.mscene.ron` 及配对 `.meta`（无外部贴图依赖，全部使用 `SpriteRenderer` 默认 `1×1` 白纹理槽乘算纯色，便于像素级无损取样）。场景重力为 `(0.0, -9.81)`，固定步长 `1/60 s`。在 `1280 × 720` 分辨率、正交半高 `5.0` 下，每世界单位精确对应 `72.0 px`，世界原点 `(0, 0)` 对应图像中心 `(640, 360)`，换算式为 $X_{\text{px}} = 640 + 72 x,\; Y_{\text{px}} = 360 - 72 y$。

| `stable_id` | 名称 | 初始 `LocalTransform`（位置 / 缩放） | 视觉颜色（sRGB） | 2D 物理配置 | 验收角色与预期运动学 |
| --- | --- | --- | --- | --- | --- |
| `1` | `MainCamera2D` | `pos=(0.0, 0.0, 10.0)`<br/>`scale=(1, 1, 1)` | 清屏 `#0D121A`<br/>`[0.05, 0.07, 0.10, 1.0]` | 无 | 正交 `orthographic_size=5.0`，`SolidColor` 清屏。 |
| `2` | `Static_Floor` | `pos=(0.0, -3.5, 0.0)`<br/>`scale=(14.0, 1.0, 1.0)` | 岩灰 `[0.28, 0.32, 0.40, 1.0]` | `RigidBody2D(Fixed)` + `Collider2D(Cuboid(0.5, 0.5), friction=0.5, restitution=0.0)` | **静态刚体 + 缩放同步**：有效范围 `X ∈ [-7, +7]`，`Y ∈ [-4, -3]`，顶面精确在 `Y = -3.0`。 |
| `3` | `Sensor_DropGate` | `pos=(-3.0, 0.5, -0.2)`<br/>`scale=(2.0, 1.5, 1.0)` | 半透青 `[0.0, 0.75, 1.0, 0.30]` | **无 `RigidBody2D`**，仅挂载独立 `Collider2D(Cuboid(0.5, 0.5), is_sensor=true)` | **独立静态传感器**：覆盖 `X ∈ [-4, -2]`，`Y ∈ [-0.25, +1.25]`。不阻挡木箱下落，先后产生 1 次 `TriggerEnter2D` 与 1 次 `TriggerExit2D`。 |
| `4` | `Dynamic_Crate` | `pos=(-3.0, 3.0, 0.0)`<br/>`scale=(1.0, 1.0, 1.0)` | 琥珀橙 `#FFA600`<br/>`[1.0, 0.65, 0.0, 1.0]` | `RigidBody2D(Dynamic, gravity_scale=1.0, lock_rotation=true, ccd_enabled=true)` + `Collider2D(Cuboid(0.5, 0.5), friction=0.5, restitution=0.0)` | **动态刚体自由落体**：第 `0` 帧位于 `(-3.0, +3.0)`（像素 `(424, 144)`）；第 `36` 帧（`0.60s`）正处于 `Sensor_DropGate` 内（`y ≈ +1.23`）；第 `90` 帧（`1.50s`）已穿过传感器并静止于地板顶面 `(-3.0, -2.50)`（像素 `(424, 540)`）。 |
| `5` | `Kinematic_Slider` | `pos=(0.5, -2.25, 0.0)`<br/>`scale=(1.0, 1.5, 1.0)` | 翠绿 `#1AD973`<br/>`[0.10, 0.85, 0.45, 1.0]` | `RigidBody2D(KinematicPosition, linear_velocity=[2.0, 0.0], lock_rotation=true)` + `Collider2D(Cuboid(0.5, 0.5), friction=0.2, restitution=0.0)` | **运动学刚体**：顶高 `Y = -1.5`，以 `+2.0 m/s` 沿 `+X` 匀速推进；第 `9` 帧撞击并持续推动右侧滑块，第 `57` 帧起顶部切入 `Sensor_Goal`，第 `90` 帧中心到达 `(+3.5, -2.25)`（像素 `(892, 522)`）。 |
| `6` | `Dynamic_SliderBox` | `pos=(1.8, -2.5, 0.0)`<br/>`scale=(1.0, 1.0, 1.0)` | 品红 `#F2408C`<br/>`[0.95, 0.25, 0.55, 1.0]` | `RigidBody2D(Dynamic, gravity_scale=1.0, lock_rotation=true)` + `Collider2D(Cuboid(0.5, 0.5), friction=0.0, restitution=0.0)` | **受运动学推动的动态刚体**：顶高 `Y = -2.0`（从 `Sensor_Goal` 下方无接触穿过），被 `Kinematic_Slider` 从 `X = +1.8` 推至第 `90` 帧 `X >= +4.5`（像素 `(964, 540)` 附近）。 |
| `7` | `Sensor_Goal` | `pos=(3.5, -1.25, -0.2)`<br/>`scale=(1.2, 1.0, 1.0)` | 半透金 `[1.0, 0.85, 0.15, 0.30]` | `RigidBody2D(Fixed)` + `Collider2D(Cuboid(0.5, 0.5), is_sensor=true)` | **运动学对静态传感器**：覆盖 `X ∈ [+2.9, +4.1]`、`Y ∈ [-1.75, -0.75]`。`Dynamic_SliderBox`（顶 `-2.0`）不触碰它，仅 `Kinematic_Slider`（顶 `-1.5`）触发 `TriggerEnter2D(Sensor_Goal, Kinematic_Slider)`。 |

### 8.3 Editor 后台无窗口验收步骤（`--nographics --verify-physics-2d`）

验证程序将 `assets/physics-2d-mvp/` 复制到 `<输出目录>/project/`，依次执行并断言以下 7 组闭环检查（任一断言失败即返回非零退出码）：

1. **编辑、撤销与保存重开（不丢 `.meta`）**：
   - 打开 `Main.mscene.ron`，修改 `Dynamic_Crate` 的 `gravity_scale` 为 `2.0` 并修改场景 `physics_2d.gravity` 为 `(0.0, -5.0)`，执行 `Ctrl+Z` / `Ctrl+Y` 核对字段往返一致，恢复原值后执行 `SaveSceneBtn`。
   - 断言场景 `.meta` 字节未变；重新加载保存后的 `.mscene.ron` 并导出 `.mscene.bin` 再读回，断言全部 7 个实体的 `RigidBody2D`、`Collider2D` 与 `physics_2d` 逐字段相等；同时验证 `v2`、`v3` 冻结旧场景无损升级。
2. **第 `0` 帧射线与空间查询验证**：
   - 执行 `enter_play_mode`（`0` 次 `step`），立即在 `X = -3.0, Y = 4.5` 沿 `-Y` 发射 `max_toi = 10.0` 射线：
     - 默认 `QueryFilter2D::default()`（`include_sensors = false`）：`raycast` 命中 `Dynamic_Crate`（`toi ≈ 1.0`）；`raycast_all` 依次返回 `[Dynamic_Crate (toi ≈ 1.0), Static_Floor (toi ≈ 7.5)]`，**不包含** `Sensor_DropGate`；
     - 设 `exclude_entity = Some(Dynamic_Crate)` 且 `include_sensors = true`：`raycast` 精确命中 `Sensor_DropGate`（`toi ≈ 3.25`，`is_sensor == true`）；
     - 起点置于 `Dynamic_Crate` 内部 `(-3.0, 3.0)`：`solid = true` 返回 `toi == 0.0, normal == (0.0, 1.0)`；`solid = false` 返回下边界出射点 `toi ≈ 0.5`。
     - 将 `Dynamic_Crate` 改到 Layer `2` 并用 `layer_mask = !(1 << 2)` 查询：断言跳过 `Dynamic_Crate` 直接命中 `Static_Floor`。
3. **固定步进仿真与四类物体交互验证**：
   - 点击 `StepButton` 36 次（推进精确 `36 / 60 = 0.60 s`）：断言累积收到 `TriggerEnter2D(sensor=Sensor_DropGate, other=Dynamic_Crate)` 共 `1` 次、`TriggerExit2D` 为 `0` 次，且收到 `CollisionEnter2D(Kinematic_Slider, Dynamic_SliderBox)`。
   - 切换 `Pause` 并连续调用 10 次编辑态刷新 `tick_edit_only()`：断言所有刚体坐标变化量为 `0.0`。
   - 继续推进至总计 `90` 步（`1.50 s`）：
     - `Dynamic_Crate` 累积收到 `TriggerExit2D(Sensor_DropGate, Dynamic_Crate)` `1` 次与 `CollisionEnter2D(Static_Floor, Dynamic_Crate)`，最终静止在 `x ∈ [-3.02, -2.98], y ∈ [-2.55, -2.45]`，且 `translation[2] == 0.0` 未被篡改；
     - `Kinematic_Slider` 中心位于 `x ∈ [3.48, 3.52], y ∈ [-2.27, -2.23]`，且精确触发 `TriggerEnter2D(sensor=Sensor_Goal, other=Kinematic_Slider)` `1` 次（证明 `KINEMATIC_FIXED` 传感器通路生效）；
     - `Dynamic_SliderBox` 被推至 `x >= 4.45`，且从未触发 `Sensor_Goal`。
4. **外部 `Changed<LocalTransform>` 驱动 `KinematicPosition` 验证**：
   - 动态生成一个 `linear_velocity = [0, 0]` 的 `KinematicPosition` 滑块，在循环中每帧直接写入其 `LocalTransform.translation[0] += 0.05`，断言其推开前方的 `Dynamic` 球体并触发碰撞事件。
5. **重叠期内实体移除与停用补发 `Exit` 验证**：
   - 在 `Kinematic_Slider` 正处于 `Sensor_Goal` 内部时，先将 `Kinematic_Slider` 设为 `SceneActive(false)`，推进 `1` 步：断言立即收到 `TriggerExit2D(sensor=Sensor_Goal, other=Kinematic_Slider)`，且在 `X = 3.5` 发射射线不再命中 `Kinematic_Slider`；
   - 重新设为 `SceneActive(true)` 推进 `1` 步：断言重新收到 `TriggerEnter2D`；随后直接 `world.despawn(kinematic_entity)` 推进 `1` 步：断言再次收到配对 `TriggerExit2D`，且 `PhysicsWorld2D` 中该实体的刚体与碰撞体句柄数为 `0`。
6. **Tilemap 预留契约单元测试**：
   - 挂载一个含 2 个相邻分块 `chunk (0,0)` 与 `chunk (1,0)` 的 `ComputedTileColliderChunks2D` 平台实体，令 `Dynamic` 小球从左分块滚入右分块：断言全程仅产生 `1` 次 `CollisionEnter2D`、`0` 次假 `CollisionExit2D`，射线命中两分块均返回该平台 `Entity`，更新单块 `revision` 仅替换单块句柄。
7. **Play → Stop 无损恢复验证**：
   - 执行 `exit_play_mode`（Stop）：断言 `Dynamic_Crate` 回到 `(-3.0, 3.0, 0.0)`、已被 `despawn` 的 `Kinematic_Slider` 完整重生在 `(0.5, -2.25, 0.0)`、`PhysicsWorld2D` 运行态句柄与 `PhysicsEvents2D` 清零、`scene_dirty == false` 且 Inspector 选中项恢复。

### 8.4 Player 后台无窗口复现命令

所有验证产物统一写入 `tmp/docs-artifacts/testing-batches/physics-2d/`，禁止写入 `docs/`：

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/physics-2d'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

cargo test --locked -p me-physics -p me-scene -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

& $editor --nographics --verify-physics-2d "$proof/editor" | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-physics-2d failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
$scene = 'assets/physics-2d-mvp/scenes/Main.mscene.ron'

& $player --project $project --scene $scene --width 1280 --height 720 --frames 0  --headless-capture "$proof/player-f000.png" | Tee-Object -FilePath "$proof/player-f000.log"
if ($LASTEXITCODE -ne 0) { throw "player f000 failed" }

& $player --project $project --scene $scene --width 1280 --height 720 --frames 36 --headless-capture "$proof/player-f036.png" | Tee-Object -FilePath "$proof/player-f036.log"
if ($LASTEXITCODE -ne 0) { throw "player f036 failed" }

& $player --project $project --scene $scene --width 1280 --height 720 --frames 90 --headless-capture "$proof/player-f090.png" | Tee-Object -FilePath "$proof/player-f090.log"
if ($LASTEXITCODE -ne 0) { throw "player f090 failed" }
```

- **Player 图像像素级通过判据（`1280 × 720`）**：
  1. `player-f000.png`（`0` 步初态）：`(424, 144)` 为木箱琥珀橙色（`R > 200, G > 120, B < 30`），`(424, 540)` 为深色背景（`R,G,B < 40`），`(676, 522)` 为运动学滑块翠绿色（`G > 180, R < 60`）。
  2. `player-f036.png`（`36` 步穿传感器中途）：`(424, 271)` 附近呈现木箱穿过半透明青色传感器的叠加琥珀色，`Static_Floor` 像素 `(640, 612)` 全程稳固不变。
  3. `player-f090.png`（`90` 步稳态）：原出生点 `(424, 144)` 已恢复为深色背景，地板上方 `(424, 540)` 变为木箱琥珀橙色；运动学滑块已移至 `(892, 522)`（翠绿色），动态滑块已被推至右侧 `(964, 540)` 附近（品红色 `R > 200, B > 100, G < 100`）。
