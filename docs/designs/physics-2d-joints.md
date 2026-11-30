# 2D 物理关节规格

- **任务编号**：`task_89cecdc8`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C／3B（2D 物理约束闭环）
- **实现基线**：`rewrite/v2`（已合入 `rapier2d 0.36.1` 固定步进、碰撞与触发事件、空间查询及 `MSCENE06+` 归档基线）
- **前置规格**：[physics-2d.md](physics-2d.md) · [physics-2d-ue.md](physics-2d-ue.md) · [script-component-lifecycle.md](script-component-lifecycle.md) · [testing-batches.md](../testing-batches.md)

---

## 1. 范围与模块切分

本规格在 [physics-2d.md](physics-2d.md) 已落地的 `RigidBody2D`、`Collider2D`、`Stage::FixedUpdate` 确定性步进、`PhysicsEvents2D` 引用计数事件流及场景持久化基线上，定义 **`FixedJoint2D`（2D 固定关节）** 与 **`HingeJoint2D`（2D 铰链关节）** 的组件字段、局部／世界坐标缩放换算、右手系角度限制与马达、关联刚体失效清理、运行时句柄与编辑器 Scene 手柄契约、QuickJS 脚本接口、归档版本迁移、Play／Stop 恢复及双端固定步验收夹具。弹簧关节（`SpringJoint2D`）、距离关节（`DistanceJoint2D`）与关节冲量断裂阈值不在首版范围。

| Crate | 模块职责与 `scripts/check-arch.py` 合规边界 |
| --- | --- |
| `me-physics` | 新增单文件 `<= 600` 行的子模块 `joints2d.rs`（组件、跨实体刚体引用、句柄槽）与 `joints2d_math.rs`（纯数学锚点缩放、参考角、角度限制与 Scene 手柄几何求解）；在 `world2d.rs` 接入 `ImpulseJointSet` 同步、级联清理与只读查询接口。保持单向依赖 `me-base`、`me-ecs`、`me-app`、`rapier2d`，零 `me-scene` 依赖、零 `serde_json`。 |
| `me-scene` | 在 `format.rs` 的 `EntityRecord` 新增可选字段 `fixed_joint_2d` 与 `hinge_joint_2d`，完成 `SerializedBodyBinding` 与 `RuntimeBodyBinding` 的 `stable_id` 双向解析；在 `transaction.rs`、`canvas_transaction.rs` 与 `removed_entity.rs` 支持关节增删改撤销、手柄拖拽单事务提交及关联刚体删除撤销重连。 |
| `me-script` | 按 [script-component-lifecycle.md](script-component-lifecycle.md) 受控宿主契约在 `ctx` 与全局 `ME` 暴露 2D 关节只读状态查询与 `StagedScriptOps` 缓冲修改接口，异常抛错或超时自动原子回滚。 |
| `me-editor` | 接入 `Component > Physics 2D` 创建菜单、`physics_2d` Inspector 编辑表单、Scene 2D 锚点与角度扇区交互手柄（仅渲染于 Scene 视口，严禁混入 Game 视口）、Play／Pause／Step／Stop 恢复，以及无窗口自动验收入口 `--nographics --verify-physics-2d-joints <输出目录>`。 |
| `me-player` | 复用 `PhysicsPlugin` 与 `--frames <u32>` 固定步仿真入口，与 Editor 共用同一套 `PhysicsWorld2D` 关节同步和求解管线。 |

---

## 2. 组件模型、坐标空间与角度限制数学契约

### 2.1 跨实体刚体绑定（`RuntimeBodyBinding` 与 `SerializedBodyBinding`）

为满足 `me-physics -> me-scene` 单向无环依赖并保持 `PhysicsWorld2D::rigid_body_count()` 与活跃 `RigidBody2D` 实体数严格一致（不在 `rigid_body_set` 注入隐藏虚设刚体），在 `me-physics::joints2d` 定义同场景刚体引用：

1. **磁盘归档结构 `SerializedBodyBinding`**（派生 `Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize`）：
   - `#[default] Unassigned`：尚未指定连接目标；
   - `Entity(u64)`：指向同场景 `EntityRecord.stable_id`；
   - `Missing(u64)`：目标实体已被删除，保留原 `stable_id` 供诊断与 `Undo` 恢复重绑。
2. **运行时结构 `RuntimeBodyBinding`**：
   - `#[default] Unassigned`；
   - `Entity { entity: Entity, stable_id: u64 }`；
   - `Missing(u64)`。

### 2.2 固定关节（`FixedJoint2D`）

`FixedJoint2D` 挂载于宿主刚体实体 $A$，声明 `#[require(RigidBody2D, LocalTransform, WorldTransform)]` 与 `#[serde(default)]`，将刚体 $A$ 与目标刚体 $B$ 在共同锚点处锁死全部 2 个平移自由度与 1 个绕 $Z$ 轴旋转自由度（映射 Rapier `FixedJointBuilder`）。同一实体最多挂载 1 个 `FixedJoint2D`。

| 字段 | 类型 | 缺省值 | 生效规则与非法值处理 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false` 时从 `ImpulseJointSet` 移除关节句柄并唤醒两端非固定刚体。 |
| `connected_body` | `RuntimeBodyBinding` | `Unassigned` | 须指向同场景另一存活且含启用态 `RigidBody2D` 的实体 $B \ne A$；`Unassigned` 时保持休眠不入物理世界。 |
| `collide_connected` | `bool` | `false` | 控制 $A$ 与 $B$ 所属实心碰撞体之间是否发生窄相碰撞（映射 `ImpulseJoint::set_contacts_enabled`）。 |
| `auto_configure_connected_anchor` | `bool` | `true` | 为 `true` 时，在绑定目标、编辑态移动 $A/B$ 或修改 `local_anchor_a` 时自动重算并写回 `local_anchor_b` 与 `reference_angle_deg`，使世界锚点零跳变重合。 |
| `local_anchor_a` | `[f32; 2]` | `[0.0, 0.0]` | 锚点在宿主实体 $A$ **未旋转、未缩放局部 XY 空间**的坐标。非有限分量在同步时回退为 `0.0` 并记一次 `InvalidJointAnchor2D` 诊断。 |
| `local_anchor_b` | `[f32; 2]` | `[0.0, 0.0]` | 锚点在目标实体 $B$ **未旋转、未缩放局部 XY 空间**的坐标。`auto_configure_connected_anchor == false` 时直接使用作者值；非有限分量回退为 `0.0`。 |
| `reference_angle_deg` | `f32` | `0.0` | 锁定的目标相对旋转角（单位：度，右手系逆时针为正），满足稳态 $\theta_B - \theta_A = \theta_{\text{ref}}$。非有限值回退为 `0.0` 并告警。 |

### 2.3 铰链关节（`HingeJoint2D`）

`HingeJoint2D` 挂载于宿主刚体实体 $A$，声明 `#[require(RigidBody2D, LocalTransform, WorldTransform)]` 与 `#[serde(default)]`，锁死两刚体锚点的 2 个相对平移自由度，允许绕共同锚点的 $+Z$ 轴相对旋转（映射 Rapier `RevoluteJointBuilder`），支持可选角度上下限与角速度马达。同一实体最多挂载 1 个 `HingeJoint2D`。

| 字段 | 类型 | 缺省值 | 生效规则与非法值处理 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false` 时移除对应 `ImpulseJointHandle` 并唤醒两端非固定刚体。 |
| `connected_body` | `RuntimeBodyBinding` | `Unassigned` | 规则同 `FixedJoint2D`。 |
| `collide_connected` | `bool` | `false` | 规则同 `FixedJoint2D`。 |
| `auto_configure_connected_anchor` | `bool` | `true` | 为 `true` 时自动由 $P_{A,\text{world}}$ 反算 `local_anchor_b`（铰链不覆盖用户显式设置的 `reference_angle_deg`，仅在首次绑定目标实体时若 `reference_angle_deg == 0.0` 保持 `0.0` 或按作者值生效）。 |
| `local_anchor_a` | `[f32; 2]` | `[0.0, 0.0]` | 宿主 $A$ 未缩放局部空间锚点。非有限分量回退为 `0.0`。 |
| `local_anchor_b` | `[f32; 2]` | `[0.0, 0.0]` | 目标 $B$ 未缩放局部空间锚点。非有限分量回退为 `0.0`。 |
| `reference_angle_deg` | `f32` | `0.0` | 度量相对转角 $\Delta\theta$ 的零度基准角（单位：度）。非有限值回退为 `0.0`。 |
| `use_limits` | `bool` | `false` | 为 `true` 时启用 `limits` 角度限制约束。 |
| `limits` | `JointAngleLimits2D` | `{ min_angle_deg: -45.0, max_angle_deg: 45.0 }` | 相对角上下界（单位：度）。非有限值分别回退 `-45.0`／`45.0` 并记一次 `InvalidJointLimits2D` 诊断；若 `min_angle_deg > max_angle_deg`，运行态取 `effective_max_deg = max_angle_deg.max(min_angle_deg)`（相等时锁定在单一角度）。 |
| `use_motor` | `bool` | `false` | 为 `true` 时启用角速度马达（默认关闭，零求解开销）。 |
| `motor` | `JointMotor2D` | `{ target_speed_deg: 0.0, max_torque: 1000.0 }` | `target_speed_deg` 为目标相对角速度（度／秒，逆时针为正，非有限回退 `0.0`）；`max_torque` 为最大驱动力矩上限（$\text{N}\cdot\text{m}$，要求有限且 $\ge 0.0$，负数钳制为 `0.0`，`0.0` 表示马达不输出力矩）。 |

### 2.4 坐标空间、带符号缩放与锚点双向换算公式

复用 `crates/me-physics/src/transforms2d.rs` 的 `TransformFrame` 提取约定：对任意实体 $K \in \{A, B\}$，由其世界变换矩阵提取世界位置 $p_K = (x_K, y_K)$、世界旋转角 $\theta_K = \operatorname{atan2}(W_{0,1}, W_{0,0})$、无符号轴向缩放 $s_K = (s_{Kx}, s_{Ky})$ 及局部镜像符号 $\sigma_K = (\operatorname{sign}(\text{local.scale}_x), \operatorname{sign}(\text{local.scale}_y))$（`>= 0.0` 取 `+1.0`，`< 0.0` 取 `-1.0`），有效带符号缩放为 $\tilde{s}_K = (\sigma_{Kx} s_{Kx},\; \sigma_{Ky} s_{Ky})$：

1. **未缩放局部锚点 $\to$ Rapier 刚体局部锚点与世界锚点**：
   因 Rapier `RigidBody` 位姿仅含刚体平移与旋转 $(p_K, \theta_K)$（不含缩放），作者填写的 `local_anchor_k` 必须先乘带符号有效缩放再送入 Rapier：
   $$a_K^{\text{rapier}} = \tilde{s}_K \odot \text{local\_anchor}_K = (\tilde{s}_{Kx} \cdot x_k,\; \tilde{s}_{Ky} \cdot y_k)$$
   $$P_{K,\text{world}} = p_K + R(\theta_K)\, a_K^{\text{rapier}}, \qquad R(\theta) = \begin{pmatrix} \cos\theta & -\sin\theta \\ \sin\theta & \cos\theta \end{pmatrix}$$
2. **世界锚点 $\to$ 未缩放局部锚点逆变换（用于 `auto_configure_connected_anchor` 与 Scene 手柄拖拽）**：
   当 $s_{Bx} \ge 10^{-4}$ 且 $s_{By} \ge 10^{-4}$（即 `frame_b.valid_scale() == true`）时，给定目标世界锚点 $P_{\text{target}}$（自动配置时取 $P_{\text{target}} = P_{A,\text{world}}$）：
   $$a_B^{\text{rapier}} = R(-\theta_B)\,(P_{\text{target}} - p_B), \qquad \text{local\_anchor}_B = \left(\frac{a_{Bx}^{\text{rapier}}}{\tilde{s}_{Bx}},\; \frac{a_{By}^{\text{rapier}}}{\tilde{s}_{By}}\right)$$
   - 对 `FixedJoint2D`，当 `auto_configure_connected_anchor == true` 时同步推导参考角：
     $$\text{reference\_angle\_deg} = \operatorname{rad\_to\_deg}\!\left(\operatorname{wrap\_pi}(\theta_B - \theta_A)\right) \in (-180^\circ, 180^\circ]$$
   - **自动配置锁定边界**：在编辑态（非 Play）下，移动 $A$／$B$ 或编辑 `local_anchor_a` 会即时更新自动派生值；进入 `Play` 或 `me-player` 启动时，若 `auto_configure_connected_anchor == true`，仅在该关节**首次完成有效刚体配对注册**时按初始位姿计算一次并锁定于运行态绑定槽中。运行期禁用关节导致刚体下坠后再重新设 `enabled = true` 时，若 `auto_configure_connected_anchor == true` 则按重启用瞬间的当前位姿重新对齐锚点避免猛烈拉回瞬移；若需强制拉回原位姿，作者可将 `auto_configure_connected_anchor` 设为 `false` 保留固定偏移。

### 2.5 右手系角度定义与 Rapier 关节帧映射

引擎 2D 物理统一采用右手系 XY 平面，绕 $+Z$ 轴**逆时针旋转为正角**（与 `RigidBody2D.angular_velocity` 完全一致）：

1. **关节相对转角定义**：
   设 $\theta_{\text{ref}} = \operatorname{deg\_to\_rad}(\text{reference\_angle\_deg})$，定义刚体 $B$ 相对于宿主刚体 $A$ 基准轴的相对转角为：
   $$\Delta\theta = \operatorname{wrap\_pi}(\theta_B - \theta_A - \theta_{\text{ref}})$$
   （特别地，若 $A$ 为水平右伸的动态摆臂 `Limited_Arm`、$B$ 为静态支点 `Hinge_Pivot` 且 $\theta_B = 0, \theta_{\text{ref}} = 0$，则摆臂绕支点顺时针下摆使 $\theta_A < 0$？注意主从手性！为符合直觉“挂载关节的动态摆臂 $A$ 绕静态支点 $B$ 顺时针下摆时关节角为负”，必须精确统一主从角符号！）
2. **主从角符号与 Rapier `local_frame1 / local_frame2` 严格约定**：
   - 在 Rapier `ImpulseJointSet::insert(body1, body2, data, true)` 中，固定传 **`body1 = handle_b`（被连接基准刚体 $B$）**、**`body2 = handle_a`（挂载关节组件的宿主刚体 $A$）**（或等价转换符号），使得**相对角定义为宿主刚体 $A$ 相对于连接基准刚体 $B$ 的转角**：
     $$\Delta\theta_{A/B} = \theta_A - \theta_B - \theta_{\text{ref}}$$
   - 验证物理直觉：当支点 $B$ 固定（$\theta_B = 0$）、基准角 $\theta_{\text{ref}} = 0$ 时，挂载 `HingeJoint2D` 的水平摆臂 $A$ 在重力作用下**顺时针下摆**，其世界角 $\theta_A$ 从 $0^\circ$ 减小至 $-60^\circ$，此时 $\Delta\theta_{A/B} = \theta_A = -60^\circ$，恰好命中下限 `min_angle_deg = -60.0`！逆时针上摆时 $\Delta\theta_{A/B} > 0$，命中上限 `max_angle_deg`！
   - 对应 Rapier `GenericJoint` 参数构造（令 `body1 = handle_b`, `body2 = handle_a`）：
     - `FixedJoint2D`：
       - `local_frame1 = Pose::new(a_b_rapier, theta_ref)`（在刚体 $B$ 局部系平移至 $a_B^{\text{rapier}}$ 并旋转 $\theta_{\text{ref}}$）；
       - `local_frame2 = Pose::new(a_a_rapier, 0.0)`（在刚体 $A$ 局部系平移至 $a_A^{\text{rapier}}$）；
       - 约束稳定态满足 $P_{A,\text{world}} = P_{B,\text{world}}$ 且 $\theta_A - \theta_B = \theta_{\text{ref}}$。
     - `HingeJoint2D`：
       - 构建 `RevoluteJoint`，设 `local_frame1 = Pose::new(a_b_rapier, theta_ref)`、`local_frame2 = Pose::new(a_a_rapier, 0.0)`；
       - Rapier 内部铰链角严格等于 $(\theta_A + 0) - (\theta_B + \theta_{\text{ref}}) = \theta_A - \theta_B - \theta_{\text{ref}} = \Delta\theta_{A/B}$；
       - 当 `use_limits == true` 时，直接调用 `.limits([min_rad, max_rad])`（其中 `min_rad = effective_min_deg.to_radians()`，`max_rad = effective_max_deg.to_radians()`）；
       - 当 `use_motor == true` 时，调用 `.motor_velocity(target_speed_deg.to_radians(), 1.0).motor_max_force(max_torque)`（使用 `MotorModel::ForceBased` 使 `max_torque` 物理量纲严格为力矩 $\text{N}\cdot\text{m}$，不随步长缩放漂移）。

---

## 3. 固定步管线、运行时句柄与关联刚体失效清理

### 3.1 `Stage::FixedUpdate` 七步确定性管线

在 [physics-2d.md](physics-2d.md) 第 3.2 节定义的六步管线中，将关节清理与同步精确插入刚体就绪之后、变换推进与求解之前，每个固定子步（`fixed_dt = 1.0 / 60.0`）严格按序执行：

1. **`cleanup_removed_or_inactive_2d`**：先清理失效关节句柄并唤醒关联存活刚体，再移除失活／已销毁的碰撞体与刚体并补发 `CollisionExit2D / TriggerExit2D`；
2. **`sync_bodies_and_colliders_2d`**：同步所有活跃 `RigidBody2D`、`Collider2D` 与 `TilemapCollider2D` 至 `PhysicsWorld2D`；
3. **`sync_joints_2d`（新增）**：按 **`(HierarchyOrder(entity_a), entity_a.to_bits(), JointKind2D)`**（其中 `JointKind2D::Fixed < JointKind2D::Hinge`）严格升序遍历全部关节实体，即时插入、原地热更新或移除 `ImpulseJointSet` 中的关节，严禁通过 `Commands` 延迟一拍导致首步悬空下坠；
4. **`push_transforms_to_physics_2d`**：推进 `KinematicPosition` 目标位姿与外部显式变换瞬移；
5. **`step_rapier_2d`**：执行单次 `physics_pipeline.step(...)`；
6. **`collect_events_2d`**：收集并按确定性顺序输出碰撞与传感器事件；
7. **`writeback_dynamic_transforms_2d`**：将非休眠 `Dynamic` 刚体位姿写回 `LocalTransform`（保持局部 `Z` 与 `scale` 不变）。

### 3.2 运行时关节句柄（Runtime Joint Handles）与公开查询接口

`PhysicsWorld2D` 内部维护双向确定性映射 `entity_to_joints: BTreeMap<(Entity, JointKind2D), JointBinding>` 与 `joint_to_owner: HashMap<ImpulseJointHandle, (Entity, JointKind2D)>`，并对外提供无副作用只读查询接口：

| 方法签名 | 返回语义 |
| --- | --- |
| `pub fn joint_count(&self) -> usize` | 返回当前 `impulse_joint_set.len()` 活跃物理关节总数。 |
| `pub fn fixed_joint_handle(&self, entity: Entity) -> Option<ImpulseJointHandle>` | 查询宿主实体当前已注册生效的固定关节底层句柄。 |
| `pub fn hinge_joint_handle(&self, entity: Entity) -> Option<ImpulseJointHandle>` | 查询宿主实体当前已注册生效的铰链关节底层句柄。 |
| `pub fn hinge_angle_deg(&self, entity: Entity) -> Option<f32>` | 当宿主铰链处于活跃连接态时，由两端刚体当前位姿返回实时 $\Delta\theta_{A/B}$（度）；未激活返回 `None`。 |
| `pub fn hinge_angular_speed_deg(&self, entity: Entity) -> Option<f32>` | 返回活跃铰链的实时相对角速度 $(\omega_A - \omega_B)$（度／秒）；未激活返回 `None`。 |

- **原地更新与重建边界**：当两端 `(handle_b, handle_a)` 未变，仅 `local_anchor_a/b`、`reference_angle_deg`、`use_limits / limits`、`use_motor / motor` 或 `collide_connected` 发生变化（超出浮点容差 `1e-6`）时，直接修改 `impulse_joint_set[handle].data` 及 `contacts_enabled` 并调用两端非固定刚体 `wake_up(true)`，不销毁重建句柄；当 `connected_body` 指向的刚体句柄改变时，先移除旧句柄并唤醒旧配对刚体，再插入新句柄。

### 3.3 关联刚体失效、禁用与移除清理矩阵

任一关节处于物理激活态必须同时满足：① 宿主 $A$ 与目标 $B$ 均存活且 `SceneHierarchy::is_active` 为 `true`；② $A \ne B$；③ 关节自身 `enabled == true`；④ $A$ 与 $B$ 均已在 `PhysicsWorld2D` 拥有活跃 `RigidBodyHandle`（即各自挂载 `RigidBody2D` 且 `rb.enabled == true`）；⑤ $A$ 与 $B$ 的 `TransformFrame` 位姿有限且 `valid_scale() == true`（$s_x, s_y \ge 10^{-4}$）。任一条件破坏时按以下契约同子步即时清理：

| 失效场景 | `ImpulseJointSet` 与映射表动作 | 存活刚体唤醒契约 | 绑定字段状态与去重诊断 | 后续恢复行为 |
| --- | --- | --- | --- | --- |
| **1. 关节组件 `enabled = false`** | 立即调用 `impulse_joint_set.remove(jh, true)`，移除双向映射条目。 | **强制调用存活非固定刚体 $A, B$ 的 `wake_up(true)`**（杜绝已休眠重物禁用关节后悬空）。 | 保留原 `connected_body`；无错误诊断。 | 重新置 `enabled = true` 时自动恢复注册。 |
| **2. `connected_body == Unassigned`** | 不创建关节句柄（若由有效绑定改为空，先移除旧句柄）。 | 若存在旧配对，唤醒旧 $A, B$。 | 保持 `Unassigned`；无警告（Inspector 显示待绑定提示）。 | 绑定有效刚体后立即注册。 |
| **3. 自连接 `connected_body == Entity(A)`** | 拒绝创建句柄（若热修改导致则移除旧句柄）。 | 唤醒 $A$。 | 记 1 次去重 `WARN`：`JointSelfConnection`。 | 改绑至另一合法刚体后清除故障并注册。 |
| **4. 目标实体 $B$ 被 `despawn`（或加载即为 `Missing(id)`）** | 立即移除关节句柄（若 Rapier 在移除刚体 $B$ 时已级联销毁该关节，同步清理 `entity_to_joints` 与 `joint_to_owner`，**严禁残留悬垂句柄**）。 | **强制调用宿主刚体 $A$ 的 `wake_up(true)`**，使悬挂物同子步开始受重力下落。 | 运行态 `connected_body` 更新为 `Missing(stable_id)`；记 1 次去重 `WARN`：`JointConnectedBodyMissing`。 | 编辑态执行 `Undo` 恢复实体 $B$ 时按 `stable_id` 自动重连；Play 态执行 `Stop` 后从快照完整恢复。 |
| **5. 目标实体 $B$ 存活，但移除 `RigidBody2D`、`rb_b.enabled = false` 或 `!is_active(B)`** | 立即移除关节句柄并清理映射表。 | **强制调用宿主刚体 $A$ 的 `wake_up(true)`**。 | **保留** `Entity { entity: B, stable_id }` 引用不覆盖为 `Missing`；若缺 `RigidBody2D` 记 1 次 `JointConnectedBodyNoRigidBody`。 | 当 $B$ 重新激活或重新挂载／启用 `RigidBody2D` 时，无需重绑即自动恢复关节约束。 |
| **6. 宿主实体 $A$ 被 `despawn`、移除关节组件、`!is_active(A)` 或 `rb_a.enabled = false`** | 先显式移除 $A$ 拥有的全部关节句柄并清理映射，再执行刚体 $A$ 的移除。 | **强制调用对端存活刚体 $B$ 的 `wake_up(true)`**。 | 宿主销毁时同步清理其 `diagnostics` 集合条目。 | $A$ 重激活或撤销删除后自动按原属性恢复。 |
| **7. 两端刚体均为非动态（如 `Fixed + Fixed` 或 `Fixed + KinematicPosition`）** | 正常注册句柄以保持 `joint_count()` 与拓扑查询一致（Rapier 内部对双静态约束零速度修正，不发散）。 | 无动态刚体需唤醒。 | 无诊断。 | 任一端切为 `Dynamic` 时即时受约束生效。 |
| **8. $A$ 或 $B$ 世界缩放退化（$< 10^{-4}$ 或非有限）** | 立即移除关节句柄并清理映射。 | 唤醒有效端非固定刚体。 | 记 1 次去重 `WARN`：`DegenerateJointScale`。 | 缩放恢复合法值后同子步自动重建。 |

### 3.4 `collide_connected` 与碰撞／传感器事件协同

1. **实心碰撞过滤**：当活跃关节的 `collide_connected == false`（默认值）时，设 `impulse_joint.set_contacts_enabled(false)`，$A$ 与 $B$ 之间的实心碰撞体不产生接触推力，也不产生 `CollisionEvent2D`。
2. **运行期关闭碰撞的 `Exit` 补发契约**：若两连接刚体在 `collide_connected == true` 期间已处于实心交叠（记录于 `Overlaps` 表中），运行期将 `collide_connected` 改为 `false`（或新建了一个 `collide_connected == false` 的关节连接两个正在交叠的刚体）时，`sync_joints_2d` 通知 `Overlaps` 立即结算这对实体间的活跃实心碰撞对，补发 1 条确定性 `CollisionExit2D`，杜绝悬挂碰撞状态。
3. **传感器独立性**：挂载 `is_sensor == true` 的触发器碰撞体仅做几何交叠检测、不参与接触冲量约束，其 `TriggerEnter2D / TriggerExit2D` 不受关节 `collide_connected` 屏蔽（例如工位 C 下方的传感器或角色身上的触发区始终可靠工作）。

---

## 4. 编辑器 Scene 交互手柄与 QuickJS 脚本契约

### 4.1 编辑器入口、Scene 2D 手柄契约与单事务撤销

1. **创建与检视入口**：
   - 菜单 `Component > Physics 2D > Fixed Joint 2D` 与 `Component > Physics 2D > Hinge Joint 2D`：对当前选中实体添加对应关节（若实体尚无 `RigidBody2D`，在同一条 `TransactionLog` 事务内自动补齐默认 `RigidBody2D`）。
   - Inspector 在 `physics_2d` 面板展示关节折叠组，支持拾取同场景刚体实体（自动过滤自身实体 $A$）、开关 `auto_configure_connected_anchor`、编辑局部锚点、参考角、角度限制与马达参数，并在绑定失效时展示对应的非阻塞诊断提示条。
2. **Scene 2D 可视化与控制手柄纯数据契约（`effective_joint_gizmo_2d`）**：
   在 `me-physics::joints2d_math` 暴露纯几何计算函数 `effective_joint_gizmo_2d`，供 Scene 2D 线框层（`crates/me-editor/src/physics_2d/wireframe.rs` 扩展模块）与运行态共享同一数学定义：
   - **`AnchorHandleA`**：圆心位于 $P_{A,\text{world}}$ 的方形／十字控制手柄；拖拽时将鼠标世界坐标经 2.4 节逆公式实时写回 `local_anchor_a`（若 `auto_configure_connected_anchor == true` 且 $B$ 有效，同步重算 `local_anchor_b` 保持两手柄重合）。
   - **`AnchorHandleB`**：圆心位于 $P_{B,\text{world}}$ 的菱形控制手柄；当 `auto_configure_connected_anchor == false` 时允许独立拖拽并写回 `local_anchor_b`；当两世界锚点距离 $\|P_{A,\text{world}} - P_{B,\text{world}}\|_2 > 10^{-3}$ 时，在两者间绘制告警虚线直观指示装配偏离或外力拉伸。
   - **铰链扇区与角度手柄（仅 `HingeJoint2D` 且 `use_limits == true`）**：以 $P_{B,\text{world}}$（未绑定有效 $B$ 时回退 $P_{A,\text{world}}$）为圆心、固定屏幕像素半径（如 `36 px` 折算世界长度）绘制从 $\theta_B + \theta_{\text{ref}} + \theta_{\min}$ 到 $\theta_B + \theta_{\text{ref}} + \theta_{\max}$ 的半透明扇区弧，并在两条边界射线末端提供 `MinAngleHandle` 与 `MaxAngleHandle` 拖拽圆点，以及指示当前实时刚体方向 $\theta_A$ 的指针线。
   - **视口隔离红线**：所有关节连线、扇区与控制手柄**仅绘制于 Scene 2D 视口 UI 覆盖层**，`Game` 视口与独立 `me-player` 渲染帧绝不包含任何 Gizmo 图元。
3. **单事务原子撤销（Undo／Redo）**：
   - 在 Scene 拖拽任一锚点或角度手柄时，`Press` 记录拖拽前组件快照，`Move` 实时更新组件预览，`Release` 将整个拖拽过程合并提交为 **`1` 条原子 `CanvasComponentEdit`／`SceneOp` 事务**（`Esc` 取消拖拽则立即还原快照且不入栈、不标脏）。
   - 在 Hierarchy 删除被 `connected_body` 引用的刚体实体 $B$ 后按 `Ctrl+Z` 撤销删除时，通过 `rebind_scene_entities` 按 `stable_id` 自动将关节的 `Missing(stable_id)` 恢复为有效 `Entity { entity: B_restored, stable_id }`。

### 4.2 QuickJS 脚本受控读写接口契约

严格遵循 [script-component-lifecycle.md](script-component-lifecycle.md) 第 3.2–3.3 节的“即时只读查询 + `StagedScriptOps` 缓冲校验原子提交”模型，在 `ctx` 与全局 `ME` 暴露以下接口（`target` 省略时默认取 `ctx.entity`）：

| JS 接口签名 | 行为、返回值与异常隔离契约 |
| --- | --- |
| `ctx.getFixedJoint2D(target?)` | 返回只读对象 `{ enabled, connectedEntity, collideConnected, autoConfigure, localAnchorA: [x,y], localAnchorB: [x,y], referenceAngleDeg, isActive }`；未挂载返回 `null`。 |
| `ctx.setFixedJointEnabled(target, enabled)` | 缓冲修改 `FixedJoint2D.enabled = Boolean(enabled)`；目标不存在或未挂载固定关节时静默忽略。 |
| `ctx.setFixedJointConnectedBody(target, bodyEntityOrNull)` | `null` 置为 `Unassigned`；传入合法 `{ lo, hi }` 实体句柄且不等于 `target` 时绑定为 `Entity`，传入自连接实体抛出 `RangeError("self-connected joint")` 回滚当次回调暂存队列。 |
| `ctx.getHingeJoint2D(target?)` | 返回只读对象 `{ enabled, connectedEntity, collideConnected, autoConfigure, localAnchorA, localAnchorB, referenceAngleDeg, useLimits, minAngleDeg, maxAngleDeg, useMotor, motorSpeedDeg, maxTorque, currentAngleDeg, currentSpeedDeg, isActive }`；未挂载返回 `null`。 |
| `ctx.setHingeJointEnabled(target, enabled)` | 缓冲修改 `HingeJoint2D.enabled = Boolean(enabled)`。 |
| `ctx.setHingeJointLimits(target, { enabled, minDeg, maxDeg })` | 校验 `minDeg`、`maxDeg` 必须为有限数且 `minDeg <= maxDeg`，否则抛出 `RangeError("invalid hinge limits")` 触发当次回调原子回滚，并将该脚本槽标为 `Faulted(RuntimeException)`。 |
| `ctx.setHingeJointMotor(target, { enabled, speedDeg, maxTorque })` | 校验 `speedDeg` 有限且 `maxTorque` 有限非负，非法抛 `RangeError` 并原子回滚。 |

---

## 5. 场景归档迁移、旧物理场景兼容与 Play／Stop 恢复

### 5.1 场景 RON 与二进制归档结构

在 `crates/me-scene/src/format.rs` 的 `EntityRecord` 增加两个带 `#[serde(default, skip_serializing_if = "Option::is_none")]` 的可选字段：

```ron
(
    stable_id: 12,
    name: "Limited_Arm",
    active: true,
    layer: 0,
    parent_id: None,
    sibling_index: 4,
    translation: (-1.5, 3.0, 0.0),
    rotation: (0.0, 0.0, 0.0, 1.0),
    scale: (1.0, 1.0, 1.0),
    rigid_body_2d: Some((
        enabled: true,
        kind: Dynamic,
        gravity_scale: 1.0,
        linear_damping: 0.5,
        angular_damping: 2.5,
        linear_velocity: (0.0, 0.0),
        angular_velocity: 0.0,
        lock_rotation: false,
        ccd_enabled: false,
        can_sleep: true,
    )),
    collider_2d: Some((
        enabled: true,
        shape: Cuboid(half_extents: (1.0, 0.15)),
        offset: (0.0, 0.0),
        friction: 0.5,
        restitution: 0.0,
        density: 1.0,
        is_sensor: false,
        collision_mask: 4294967295,
    )),
    fixed_joint_2d: None,
    hinge_joint_2d: Some((
        enabled: true,
        connected_body: Entity(11),
        collide_connected: false,
        auto_configure_connected_anchor: false,
        local_anchor_a: (-1.5, 0.0),
        local_anchor_b: (0.0, 0.0),
        reference_angle_deg: 0.0,
        use_limits: true,
        limits: (min_angle_deg: -60.0, max_angle_deg: 0.0),
        use_motor: false,
        motor: (target_speed_deg: 0.0, max_torque: 1000.0),
    )),
)
```

### 5.2 版本演进与旧物理场景零回归契约

1. **向前升级与历史冻结解码**：
   - `load_scene_ron` 兼容读取 `schema_version = 2..=SCENE_SCHEMA_VERSION` 的全部历史 RON 场景，缺省自动补 `fixed_joint_2d: None`、`hinge_joint_2d: None`。
   - 二进制 `.mscene.bin` 按实际合入主干顺序在当前 `SCENE_BIN_MAGIC`（基线 `MSCENE08`）基础上递增 `SCENE_SCHEMA_VERSION` 与魔数，并在 `crates/me-scene/src/format/legacy/` 保留前一版本的独立冻结 `rkyv` 解码器（完整兼容 `MSCENE03..=当前前序版本`，特别是冻结的 2D 物理归档 `MSCENE06`）。
2. **旧物理场景零开销与逐帧一致性**：
   - 当场景内无任何关节组件时，`sync_joints_2d` 为 $O(1)$ 空遍历，`impulse_joint_set` 保持为空；既有 `assets/physics-2d-mvp/` 及历史 2D 物理测试场景的刚体位姿、碰撞法线、传感器事件计数与射线命中结果保持逐比特一致。

### 5.3 Editor `Play / Pause / Step / Stop` 确定性恢复

1. **`Enter Play`**：先通过 `capture_scene_snapshot` 捕获完整 `edit_snapshot`（含所有实体的 `fixed_joint_2d`、`hinge_joint_2d`、`stable_id`、`scene_dirty` 及撤销栈状态），重置 `Time` 累加器为 `0.0`，调用 `reset_physics_2d` 后立即运行一次初始同步，使第 `0` 帧 `joint_count()` 即反映活跃关节数。
2. **`Pause` 与 `Step`**：`Pause` 态仅执行 `tick_edit_only()`，`ImpulseJointSet` 与刚体状态完全冻结；每次点击 `Step` 精确以 `fixed_dt = 1.0 / 60.0` 执行 `1` 次七步物理子步。
3. **`Exit Play (Stop)`**：调用 `reset_physics_2d` 清空运行期 `impulse_joint_set`、`rigid_body_set`、`collider_set`、活跃碰撞对与诊断集；从 `edit_snapshot` 完整还原全部实体初始位姿、运行期被禁用的关节、运行期被 `despawn` 移除的关联刚体及其 `Entity(stable_id)` 引用，通过 `rebind_scene_entities` 重绑 `TransactionLog` 句柄，确保 `scene_dirty` 与进入 Play 前完全一致。

---

## 6. 原创固定步夹具与双端后台可复现验收

### 6.1 原创验收夹具（`assets/physics-2d-joints/`）

实现提交提供 `assets/physics-2d-joints/scenes/Main.mscene.ron`、`BrokenRef.mscene.ron` 及配对 `.meta` 侧车文件。正交 2D 相机位于 `(0.0, 1.0, 10.0)` 朝 `-Z`（`orthographic_size = 5.5`，清屏色 `#10141C`），全局 `gravity = [0.0, -9.81]`，`fixed_dt = 1.0 / 60.0`。`Main.mscene.ron` 在水平方向设置 **4 个互不干扰的隔离工位**（间距 `6.0` 世界单位）：

| 工位与核心实体 | 初始位姿与刚体／碰撞体／关节参数 | 验收覆盖点 |
| --- | --- | --- |
| **工位 A：固定关系保持（`X = -9.0`）**<br/>`Carrier_Body`（`stable_id = 10`）<br/>`Fixed_Payload`（`stable_id = 11`） | `Carrier_Body`：`(-9.0, 2.5)`，`KinematicPosition`，`linear_velocity = [1.5, 0.0]`，`Cuboid(0.5, 0.25)`（青色精灵）。<br/>`Fixed_Payload`：`(-9.0, 1.0)`，`Dynamic`，`gravity_scale = 1.0`，`Cuboid(0.4, 0.4)`（橙色精灵），挂载 `FixedJoint2D` 连接 `Entity(10)`，`local_anchor_a = [0.0, 0.75]`，`local_anchor_b = [0.0, -0.75]`，`reference_angle_deg = 0.0`。 | 验证 `FixedJoint2D` 锁死相对平移与转角：负载克服重力随运动学载具同步向右匀速平移，不下坠、不摆动。 |
| **工位 B：铰链摆动与角度限制（`X = -3.0`）**<br/>`Hinge_Pivot`（`stable_id = 20`）<br/>`Limited_Arm`（`stable_id = 21`） | `Hinge_Pivot`：`(-3.0, 3.0)`，`Fixed`，`Ball(0.2)`。<br/>`Limited_Arm`：`(-1.5, 3.0)`，`Dynamic`，`gravity_scale = 1.0`，`linear_damping = 0.5`，`angular_damping = 2.5`，`Cuboid(1.0, 0.15)`（纯绿精灵），挂载 `HingeJoint2D` 连接 `Entity(20)`，`local_anchor_a = [-1.5, 0.0]`，`local_anchor_b = [0.0, 0.0]`，`reference_angle_deg = 0.0`，`use_limits = true`，`limits = (-60.0, 0.0)`。 | 验证右手系铰链角计算与下限止挡：摆臂从 `0°` 顺时针下摆，被 `-60°` 精确托住，绝不穿透至竖直 `-90°`。 |
| **工位 C：关节禁用释放与传感器（`X = +3.0`）**<br/>`Disable_Anchor`（`stable_id = 30`）<br/>`Drop_Crate`（`stable_id = 31`）<br/>`Catch_Sensor`（`stable_id = 32`） | `Disable_Anchor`：`(3.0, 3.0)`，`Fixed`。<br/>`Drop_Crate`：`(3.0, 1.5)`，`Dynamic`，`can_sleep = true`，`Cuboid(0.4, 0.4)`（品红精灵），挂载 `FixedJoint2D` 连接 `Entity(30)`（`Main.mscene.ron` 中 `enabled = true` 供运行期第 30 步切换禁用；`BrokenRef.mscene.ron` 中设为 `enabled = false` 供无脚本双端纯步进对照）。<br/>`Catch_Sensor`：`(3.0, -0.5)`，独立静态传感器 `is_sensor = true`，`Cuboid(1.0, 0.4)`。 | 验证组件禁用即时移除句柄、强制唤醒休眠刚体自由下落，并与下方 `Catch_Sensor` 正常产生 `TriggerEnter2D`。 |
| **工位 D：关联刚体移除解绑（`X = +9.0`）**<br/>`Removable_Anchor`（`stable_id = 40`）<br/>`Orphaned_Crate`（`stable_id = 41`） | `Removable_Anchor`：`(9.0, 3.0)`，`Fixed`。<br/>`Orphaned_Crate`：`(9.0, 1.5)`，`Dynamic`，`can_sleep = true`，`Cuboid(0.4, 0.4)`（纯黄精灵），挂载 `HingeJoint2D` 连接 `Entity(40)`，`local_anchor_a = [0.0, 1.5]`，`local_anchor_b = [0.0, 0.0]`（`BrokenRef.mscene.ron` 中 `connected_body = Missing(40)` 且不含实体 40）。 | 验证运行期 `despawn` 目标刚体（或移除 `RigidBody2D`／加载 `Missing` 引用）时无悬垂句柄崩溃、自动转 `Missing(40)`、唤醒存活刚体自由下落。 |

### 6.2 分阶段固定步量化真值预期表

1. **双端无干预固定步真值（`Main.mscene.ron` 与 `BrokenRef.mscene.ron`，Editor 与 `me-player --frames N` 共用断言）**：

| 场景与步数 | 工位 A `Fixed_Payload` 世界中心 `(x, y)` 与转角 | 工位 B `Limited_Arm` 铰链角 $\Delta\theta$ 与中心 `(x, y)` | 工位 C `Drop_Crate` 中心 `y` | 工位 D `Orphaned_Crate` 中心 `y` | `joint_count()` 与双端一致性容差 |
| --- | --- | --- | --- | --- | --- |
| `Main` · `F0`（`0.0 s`） | `(-9.00, 1.00)`，`0.0°` | `0.0°`，`(-1.50, 3.00)` | `1.50` | `1.50` | `joint_count == 4`；双端坐标差 `0.0`。 |
| `Main` · `F30`（`0.5 s`） | `(-8.25 ± 0.02, 1.00 ± 0.02)`，`|θ| <= 0.5°` | 下摆途中 `Δθ ∈ [-62.0°, -35.0°]` | `1.50 ± 0.02` | `1.50 ± 0.02` | `joint_count == 4`；双端世界坐标差 `<= 1e-5`。 |
| `Main` · `F90`（`1.5 s`） | `(-6.75 ± 0.02, 1.00 ± 0.02)`，`|θ| <= 0.5°` | **止挡稳态 `Δθ ∈ [-62.0°, -58.0°]`**，`(-2.25 ± 0.05, 1.70 ± 0.05)`（显著高于无限制 `-90°` 的 `y = 1.50, x = -3.00`） | `1.50 ± 0.02` | `1.50 ± 0.02` | `joint_count == 4`；`1280×720` 与 `1024×768` 双端离屏 PNG 像素一致。 |
| `BrokenRef` · `F60`（`1.0 s`） | `(-7.50 ± 0.02, 1.00 ± 0.02)` | `Δθ ∈ [-62.0°, -58.0°]` | **自由下落 `y ∈ [-3.50, -3.25]`**（已穿过传感器） | **解绑下落 `y ∈ [-3.50, -3.25]`**（`Missing(40)` 记 1 次诊断） | `joint_count == 2`（仅工位 A、B 激活）；双端正常退出 `0` 且像素一致。 |

2. **运行期动态失效剧本真值（Editor `--verify-physics-2d-joints` 在 `Main.mscene.ron` Play 会话内执行）**：
   - **第 `1..=30` 步**：推进 30 个固定步，断言 `joint_count() == 4`，工位 C `Drop_Crate.y` 与工位 D `Orphaned_Crate.y` 均保持在 `1.50 ± 0.02`，`Catch_Sensor` 累计触发次数为 `0`。
   - **第 `30` 步末注入两项运行期变更**：① 将 `Drop_Crate` 的 `FixedJoint2D.enabled` 设为 `false`；② 调用 `world.despawn(Removable_Anchor)` 销毁工位 D 支点刚体。
   - **第 `31` 步断言**：`joint_count() == 2`，`fixed_joint_handle(Drop_Crate) == None`，`hinge_joint_handle(Orphaned_Crate) == None`，`Orphaned_Crate` 的 `connected_body == Missing(40)`，记录 `1` 条去重 `JointConnectedBodyMissing` 诊断。
   - **继续推进至第 `65` 步（脱离后 `35` 步，`t_fall ≈ 0.583 s`）**：断言 `Drop_Crate.y < 0.0` 且 `Orphaned_Crate.y < 0.0`，两重物均已被强制唤醒并自由下落，且 `PhysicsEvents2D` 已精确捕获 **`1` 次 `TriggerEnter2D(sensor = Catch_Sensor, other = Drop_Crate)`**。

### 6.3 Editor 无窗口自动验收步骤（`--nographics --verify-physics-2d-joints`）

验证器将夹具复制到 `<输出目录>/project/`，按序执行并断言以下 7 项检查（全部通过返回退出码 `0`）：

1. **创建、手柄拖拽与单事务原子撤销**：通过编辑器动作给测试刚体添加 `HingeJoint2D`，模拟 Scene `AnchorHandleA` 与 `MinAngleHandle` 拖拽及 Inspector 修改 `limits`；断言 `Undo` 一次完整还原拖拽前锚点与角度，删除连接目标刚体后 `Undo` 自动恢复 `Entity(stable_id)` 绑定。
2. **父级缩放与镜像锚点校验**：对挂载于 `scale = [-2.0, 1.5, 1.0]` 父节点下的刚体运行 `effective_joint_gizmo_2d` 与首步物理同步，断言 Scene 手柄世界锚点与 Rapier 刚体约束世界锚点误差 `<= 1e-5`。
3. **归档保存与重开往返**：保存修改后的 `.mscene.ron` 与 `.mscene.bin` 并重新加载，核对场景 `.meta` 字节未变，所有关节字段与 `SerializedBodyBinding` 无损往返。
4. **四工位运行期仿真与动态解绑**：运行 6.2 节 `Main.mscene.ron` 的 `F0 -> F30（禁用 + 移除支点）-> F65 -> F90` 完整剧本，逐项断言位姿、角度限制、句柄计数与传感器事件。
5. **`collide_connected` 实时切换与 `CollisionExit2D` 补发**：对一对交叠连接的刚体将 `collide_connected` 由 `true` 切为 `false`，断言同子步收到 `1` 条 `CollisionExit2D` 且无残留活跃碰撞对。
6. **`Play -> Stop` 快照恢复与零脏标污染**：在工位 D 支点已被销毁、工位 A/B/C 均已发生大位移的状态下执行 `Stop`，断言 `Removable_Anchor` 复活、4 个工位全部回到初始坐标、`joint_count()` 清理重绑正常、`scene_dirty == false` 且编辑态撤销栈完好。
7. **历史 2D 物理场景与冻结归档回归**：加载 `crates/me-scene/tests/fixtures/legacy-v6.ron`（及 `legacy-v6.bin`、`legacy-v7.bin`）与既有 `assets/physics-2d-mvp/` 场景，断言 `fixed_joint_2d` 与 `hinge_joint_2d` 均为 `None` 且既有物理验收全数通过。

### 6.4 双端后台无窗口复现命令

所有临时验证日志与离屏截图统一输出至 `tmp/docs-artifacts/testing-batches/physics-2d-joints/`：

```powershell
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/physics-2d-joints' ([guid]::NewGuid().ToString('N'))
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

& $editor --nographics --verify-physics-2d-joints "$proof/editor" 2>&1 | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-physics-2d-joints failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
foreach ($case in @(
    @{ Scene = 'assets/physics-2d-joints/scenes/Main.mscene.ron'; Frames = 0;  W = 1280; H = 720; Tag = 'main-f0-720p' },
    @{ Scene = 'assets/physics-2d-joints/scenes/Main.mscene.ron'; Frames = 90; W = 1280; H = 720; Tag = 'main-f90-720p' },
    @{ Scene = 'assets/physics-2d-joints/scenes/Main.mscene.ron'; Frames = 90; W = 1024; H = 768; Tag = 'main-f90-768p' },
    @{ Scene = 'assets/physics-2d-joints/scenes/BrokenRef.mscene.ron'; Frames = 60; W = 1280; H = 720; Tag = 'broken-f60-720p' }
)) {
    & $player --project $project --scene $case.Scene --frames $case.Frames --width $case.W --height $case.H `
        --headless-capture "$proof/$($case.Tag).png" 2>&1 | Tee-Object -FilePath "$proof/$($case.Tag).log"
    if ($LASTEXITCODE -ne 0) { throw "me-player $($case.Tag) failed ($LASTEXITCODE)" }
}
```
