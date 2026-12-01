# 3D 固定与铰链关节技术规格

本文档承接 [physics-3d-events-and-layers.md](physics-3d-events-and-layers.md) 3D 物理事件与层过滤规格、[physics-2d-joints.md](physics-2d-joints.md) 2D 关节架构及 [script-component-lifecycle.md](script-component-lifecycle.md) 脚本生命周期契约，基于 `rapier3d 0.36.1` 定义 **`FixedJoint3D`（3D 固定关节）** 与 **`HingeJoint3D`（3D 铰链关节）** 的组件模型、双局部锚点与三维带符号缩放换算、无奇异正交关节帧与右手系角度限位／马达、固定步零延迟句柄管理与关联刚体失效清理、场景归档迁移、`Undo` 自动重连、`Play / Stop` 恢复、QuickJS 脚本与编辑器交互，以及四工位双端无窗口验收夹具。弹簧关节、通用六自由度关节与断裂力阈值不在首版范围。

---

## 1. 模块边界、组件数据模型与非法输入无损自愈

### 1.1 Crate 职责切分与 `scripts/check-arch.py` 门禁规划

全链路复用工作区已锁定的 `rapier3d 0.36.1`、`me-base`、`serde` 与 `rkyv`（零新增第三方依赖；`me-physics`、`me-scene` 脚本桥与 `me-script` 零 `serde_json` 依赖；`me-physics` 零 `me-scene` 依赖；全部源码单文件严格 `<= 600` 行）：

| Crate | 新增／重构子模块（单文件 `<= 600` 行） | 核心职责与依赖边界 |
| --- | --- | --- |
| `me-physics` | 新增 `src/joint_binding.rs`（`<= 100` 行）、`src/joints3d.rs`（`<= 450` 行）、`src/joints3d_math.rs`（`<= 450` 行）、`src/joints3d_sync.rs`（`<= 500` 行）；扩展 `src/world3d.rs`、`src/lib.rs` | `joint_binding.rs` 定义 2D／3D 共享的 `SerializedBodyBinding` 与 `RuntimeBodyBinding`；`joints3d.rs` 定义关节组件、归档镜像、无损自愈、去重诊断与 `ReflectedType`；`joints3d_math.rs` 实现带符号三维缩放锚点正逆换算、改进 Frisvad 正交帧及 Gizmo 几何计算；`joints3d_sync.rs` 管理 `ImpulseJointSet` 同步、11 分支失效回收、刚体唤醒与只读查询。 |
| `me-scene` | 新增 `src/format/joints_3d.rs`（`<= 220` 行）、`src/format/upgrade.rs`（由 `format.rs` 拆出压降至 `<= 550` 行）、`src/format/legacy/v{N}.rs`、`src/physics_3d_transaction.rs`（`<= 260` 行）、`src/core_ops_transaction.rs`（由 `transaction.rs` 拆出压降至 `<= 560` 行） | `EntityRecord` 新增可选 `fixed_joint_3d`、`hinge_joint_3d`（按需 `world.get` 捕获，不扩充已满的 `SceneRecordData` 元组）；双阶段解析 `stable_id`；支持组件增删改、手柄连续拖拽单事务提交及删除目标刚体后的 `Undo / Redo` 自动重连。 |
| `me-script` | 新增 `src/joints_3d_host.rs`（`<= 260` 行），扩展 `src/codegen.rs` | 基于 `rquickjs` 原生值暴露 `ctx.*`／`ME.*` 只读查询与 `StagedScriptOps` 缓冲修改接口，非法入参抛 `RangeError` 并单槽原子回滚。 |
| `me-editor` / `me-player` | 新增 `src/play_mode.rs`（由 `scene_ops.rs` 拆出压降至 `<= 565` 行）、`src/inspector_joints_3d.rs`、`src/gizmo_joints_3d.rs`、无窗口验证模块 | 提供创建菜单、Inspector 折叠表单、仅限 `Scene` 3D 视口的锚点／轴／扇区线框手柄、`Play / Pause / Step / Stop` 恢复，以及 `--nographics --verify-physics-3d-joints <out_dir>` 与 `me-player --frames <N>` 双端验证。 |

与 [physics-3d-events-and-layers.md](physics-3d-events-and-layers.md) 及 [physics-2d-joints.md](physics-2d-joints.md) 的前后序合入兼容规则：
1. **共享绑定枚举**：谁先合入谁创建 `me_physics::joint_binding::{SerializedBodyBinding, RuntimeBodyBinding}`，后合入方直接复用同一定义。
2. **刚体同步句柄与 `enabled`**：若本任务早于 `physics-3d-events-and-layers` 合入，直接在 `PhysicsWorld3D` 建立 `entity_to_body`／`body_to_entity` 同步表（消除 `Commands` 一拍延迟），并通过辅助函数兼容 `RigidBody3D` 增补 `enabled` 字段前后的启用判定与 `Overlaps3D` `CollisionExit3D` 结算钩子。

### 1.2 跨实体刚体绑定契约（`SerializedBodyBinding` 与 `RuntimeBodyBinding`）

为保持 `PhysicsWorld3D.rigid_body_set.len()` 与场景内启用态 `RigidBody3D` 实体数严格相等，**严禁在 `rigid_body_set` 中注入隐藏虚设刚体或世界锚点刚体**：

```rust
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SerializedBodyBinding {
    #[default]
    Unassigned,
    Entity(u64),  // 指向同场景另一实体的 EntityRecord.stable_id
    Missing(u64), // 原目标实体已删除，保留原 stable_id 供诊断与 Undo 恢复重连
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum RuntimeBodyBinding {
    #[default]
    Unassigned,
    Entity { entity: Entity, stable_id: u64 },
    Missing(u64),
}
```

1. **`Unassigned` 休眠语义**：未绑定目标时关节保持休眠，不创建 `ImpulseJointHandle`，不报错误诊断；悬挂于世界固定点时须显式绑定 `BodyKind::Fixed` 支点实体。
2. **销毁降级 vs 组件暂缺隔离**：目标实体 $B$ 被 `despawn` 时，`connected_body` 立即转为 `Missing(stable_id)`（保留原 ID 供 `Undo` 自动重连）；若目标实体 $B$ 仍然存活，仅移除／禁用 `RigidBody3D` 或设为 `SceneActive(false)`，`connected_body` **保持 `Entity { entity: B, stable_id }` 不变**，待 $B$ 恢复刚体或激活后自动恢复约束。

### 1.3 `FixedJoint3D` 与 `HingeJoint3D` 组件签名及自愈回退表

同一实体最多挂载 `1` 个 `FixedJoint3D` 与 `1` 个 `HingeJoint3D`（在 `PhysicsWorld3D` 内以复合键 `(Entity, JointKind3D)` 独立管理，`JointKind3D::Fixed < JointKind3D::Hinge`；一对多机械结构将多个从动实体 $A_i$ 的 `connected_body` 共同指向基座实体 $B$）：

```rust
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct JointAngleLimits3D {
    pub min_angle_deg: f32, // 默认 -45.0
    pub max_angle_deg: f32, // 默认  45.0
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct JointMotor3D {
    pub target_speed_deg: f32, // 默认    0.0（度/秒）
    pub max_torque: f32,       // 默认 1000.0（N·m，对应 MotorModel::ForceBased）
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(RigidBody3D, LocalTransform, WorldTransform)]
pub struct FixedJoint3D {
    pub enabled: bool,
    pub connected_body: RuntimeBodyBinding,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 3],
    pub local_anchor_b: [f32; 3],
    pub reference_rotation: [f32; 4], // XYZW 单位四元数，默认 [0.0, 0.0, 0.0, 1.0]
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(RigidBody3D, LocalTransform, WorldTransform)]
pub struct HingeJoint3D {
    pub enabled: bool,
    pub connected_body: RuntimeBodyBinding,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 3],
    pub local_anchor_b: [f32; 3],
    pub local_axis_a: [f32; 3],       // 默认 [1.0, 0.0, 0.0]
    pub local_axis_b: [f32; 3],       // 默认 [1.0, 0.0, 0.0]
    pub reference_angle_deg: f32,     // 绕铰链轴的 0° 基准偏置角（度），默认 0.0
    pub use_limits: bool,
    pub limits: JointAngleLimits3D,
    pub use_motor: bool,
    pub motor: JointMotor3D,
}
```

`sync_joints_3d` 采用**无损运行态有效值自愈**（仅净化传入求解器与 Gizmo 的有效参数，不反向覆写 ECS 组件作者字段，避免污染 `Changed<T>` 与 `scene_dirty`）：

| 适用组件 | 字段名 | 默认值 | 合法域与物理语义 | 非法条件与无损自愈回退值 | 单次去重诊断码 |
| --- | --- | --- | --- | --- | --- |
| 共用 | `enabled` | `true` | `false` 时立即移除 `ImpulseJointHandle` 并唤醒存活非固定刚体 $A, B$。 | — | 无 |
| 共用 | `connected_body` | `Unassigned` | 同场景存活且含启用态 `RigidBody3D` 的实体 $B \ne A$。 | ① $B == A$ 自连接<br/>② $B$ 已销毁或 `Missing(id)`<br/>③ $B$ 存活但缺 `RigidBody3D` -> 暂停句柄并唤醒存活刚体 | ① `JointSelfConnection3D`<br/>② `JointConnectedBodyMissing3D`<br/>③ `JointConnectedBodyNoRigidBody3D` |
| 共用 | `collide_connected` | `false` | 控制 $A, B$ 实心碰撞体是否发生接触冲量与 `CollisionEvent3D`（传感器始终独立触发）。 | — | 无 |
| 共用 | `auto_configure_connected_anchor` | `true` | `true` 时自动反算 $B$ 侧锚点／轴／参考姿态以实现零跳变装配；`false` 时按作者显式值求解。 | — | 无 |
| 共用 | `local_anchor_a` / `local_anchor_b` | `[0.0; 3]` | 各自未旋转、未缩放局部 XYZ 锚点（米），送入 Rapier 前乘带符号世界缩放 $\tilde{s}_K$。 | 任一分量 `NaN`/`±Inf` 或乘缩放后非有限 -> **逐轴独立回退 `0.0`** | `InvalidJointAnchor3D` |
| `Fixed` | `reference_rotation` | `[0, 0, 0, 1]` | 锁定目标相对旋转四元数 $[x,y,z,w]$（$\|q\|_2 \ge 10^{-6}$ 时用最大分量预缩放静默归一化）。 | 非有限或模长 `< 1e-6` -> 回退 `[0.0, 0.0, 0.0, 1.0]` | `InvalidJointRotation3D` |
| `Hinge` | `local_axis_a` / `local_axis_b` | `[1, 0, 0]` | 各自局部空间铰链旋转轴方向（$\|v\|_2 \ge 10^{-6}$ 时用最大分量预缩放静默归一化）。 | 非有限或有效模长 `< 1e-6` -> 回退 `[1.0, 0.0, 0.0]` | `InvalidJointAxis3D` |
| `Hinge` | `reference_angle_deg` | `0.0` | 度量铰链相对角 $\Delta\theta$ 的零度基准偏置角（度），有限值规范化至 `(-180.0, 180.0]`。 | `NaN` 或 `±Inf` -> 回退 `0.0` | `InvalidJointRotation3D` |
| `Hinge` | `use_limits` / `limits` | `false` / `[-45, 45]` | 右手螺旋相对角上下界，要求 $-180^\circ \le \min \le \max \le 180^\circ$。 | ① `min`/`max` 非有限回退 `-45.0`/`45.0`；② 夹取至 `[-180, 180]`；③ 若 `min > max` 取 `eff_max = eff_max.max(eff_min)` | `InvalidJointLimits3D` |
| `Hinge` | `use_motor` / `motor` | `false` / `{0, 1000}` | `target_speed_deg` 有限度/秒；`max_torque` 有限且 $\ge 0.0$（`0.0` 零力矩空转）。 | 速度非有限回退 `0.0`；力矩非有限或 `< 0.0` 安全回退 `0.0`（防负值或异常暴冲） | `InvalidJointMotor3D` |

诊断集合按 `(Entity, JointKind3D, JointDiagnosticKind3D)` 精确去重（含宿主缺刚体 `JointHostNoRigidBody3D` 与退化缩放 `DegenerateJointScale3D`）：首次进入故障输出 `1` 条 `tracing::warn!`，恢复合法后自动清除锁存，组件移除、实体销毁或 `Stop` 时全量回收。两组件均注册 `ReflectedType`（`is_pod: false`，用 `std::mem::offset_of!` 取址，明确排除非 POD 枚举 `connected_body` 以保证内存安全）。

---

## 2. 三维锚点缩放换算、正交关节帧、右手系限位与固定步清理

### 2.1 三维带符号缩放分解（`TransformFrame3D`）与双局部锚点正逆换算

1. **带符号三维世界缩放与正交旋转提取**：
   在每个固定子步沿 `ParentEntity` 链实时累乘局部仿射矩阵得世界矩阵 $W_K$（前三列 $c_{Kx}, c_{Ky}, c_{Kz}$，平移列 $p_K$），提取无符号轴缩放 $s_K = (\|c_{Kx}\|_2, \|c_{Ky}\|_2, \|c_{Kz}\|_2)$。当且仅当三轴有限且 $\min(s_{Kx}, s_{Ky}, s_{Kz}) \ge 10^{-4}$（`MIN_JOINT_SCALE_3D`）时 `valid_scale(K) == true`。由局部缩放符号 $\sigma_{Ki}^{\text{raw}} = \text{select}(+1.0, -1.0, \text{local}_K.\text{scale}[i] < 0.0)$ 计算去缩放列 $u_{Ki} = c_{Ki} / (\sigma_{Ki}^{\text{raw}} s_{Ki})$；若混合积 $u_{Kx}\cdot(u_{Ky}\times u_{Kz}) < 0$ 则翻转 $\sigma_{Kx}$ 与 $u_{Kx}$ 使基底严格属于 $SO(3)$，经 Gram-Schmidt 正交化得到单位旋转四元数 $q_K$ 与有效带符号缩放 $\tilde{s}_K = (\sigma_{Kx} s_{Kx}, \sigma_{Ky} s_{Ky}, \sigma_{Kz} s_{Kz})$，满足 $W_K\cdot(v, 1)^T \equiv p_K + q_K\cdot(\tilde{s}_K \odot v)$。
2. **双局部锚点正逆闭式换算**：
   - **正向换算**：$a_K^{\text{rapier}} = \tilde{s}_K \odot \text{local\_anchor}_K$，世界锚点 $P_{K,\text{world}} = p_K + q_K \cdot a_K^{\text{rapier}}$。
   - **逆向自动配置**（当 `auto_configure_connected_anchor == true` 且双端 `valid_scale && valid_pose` 时，令 $P_{B,\text{world}} = P_{A,\text{world}}$）：
     $$a_B^{\text{rapier}} = q_B^{-1} \cdot \big(p_A + q_A \cdot (\tilde{s}_A \odot \text{local\_anchor}_A) - p_B\big), \qquad \text{local\_anchor}_B = a_B^{\text{rapier}} \oslash \tilde{s}_B$$
     对 `FixedJoint3D`，同步推导半球规范化参考四元数 $q_{\text{ref}} = \operatorname{canonical\_quat}(\operatorname{normalize}(q_{B,0}^{-1} q_{A,0}))$（$w \ge 0$）。在编辑态移动 $A/B$ 或修改 $A$ 侧参数即时更新派生值；进入 `Play`／`me-player` 后，仅在首次完成有效配对注册（或由 `enabled = false` 重新启用）当拍计算并锁定于运行态 `JointBinding3D` 槽中。若任一端缩放 `< 1e-4`，立即中止逆变换写回、移除关节句柄并记 `DegenerateJointScale3D`。

### 2.2 改进 Frisvad 无奇异正交关节帧与无扭转对齐

`rapier3d 0.36.1` 的 `RevoluteJoint`（锁定掩码 `JointAxesMask::LOCKED_REVOLUTE_AXES`）固定以**关节帧局部 $+X$ 轴（`JointAxis::AngX`）**作为自由旋转轴。给定局部轴 `local_axis_k`，先经带符号缩放得刚体局部单位轴 $\hat{u}_K = \operatorname{normalize}(\tilde{s}_K \odot \text{local\_axis}_K) = (u_x, u_y, u_z)^T$，再采用 **Pixar 改进 Frisvad 无奇异正交基算法**（分母 $|s_z + u_z| = 1 + |u_z| \in [1, 2]$ 全球面零除零奇点，显式用 `u_z < 0.0` 保证 `-0.0` 与 `+0.0` 跨平台逐位一致）构造第 0 列为 $\hat{u}_K$ 的右手正交矩阵与四元数 $q_F(\hat{u}_K)$：

$$s_z = \begin{cases} -1.0, & u_z < 0.0 \\ +1.0, & u_z \ge 0.0 \end{cases}, \quad a = -\frac{1.0}{s_z + u_z}, \quad b = u_x u_y a, \quad t_1 = \begin{pmatrix} 1 + s_z u_x^2 a \\ s_z b \\ -s_z u_x \end{pmatrix}, \quad t_2 = \begin{pmatrix} b \\ s_z + u_y^2 a \\ -u_y \end{pmatrix}$$
$$q_F(\hat{u}_K) = \operatorname{normalize}\!\big(\operatorname{Quat::from\_mat3}([\hat{u}_K,\; t_1,\; t_2])\big)$$

两端关节帧无扭转对齐规则（设 $\theta_{\text{ref}} = \operatorname{deg\_to\_rad}(\text{reference\_angle\_deg})$）：
- **宿主刚体 $A$（`local_frame2`）**：$q_{F_A} = q_F(\hat{u}_A)$，$\text{local\_frame2} = \operatorname{Pose::from\_parts}(a_A^{\text{rapier}}, q_{F_A})$；
- **连接基准刚体 $B$（`local_frame1`）**：
  - 当 `auto_configure_connected_anchor == true` 时，由初始姿态投射无扭转基准帧 $q_{F_B,0} = \operatorname{normalize}(q_{B,0}^{-1} q_{A,0} q_{F_A})$，反算 $\hat{u}_B = q_{B,0}^{-1}(q_{A,0} \hat{u}_A)$、$\text{local\_axis}_B = \operatorname{normalize}(\hat{u}_B \oslash \tilde{s}_B)$，并由 $q_F(\hat{u}_B)^{-1} q_{F_B,0} = R_x(\psi_0)$ 同步确定零偏扭转，令 $q_{F_B} = q_{F_B,0} \cdot R_x(\theta_{\text{ref}})$；
  - 当 `auto_configure_connected_anchor == false` 时，直接按显式对端轴构造 $q_{F_B} = q_F(\hat{u}_B) \cdot R_x(\theta_{\text{ref}})$。

### 2.3 主从槽位约定、右手螺旋限位与 `rapier3d 0.36.1` 精确映射

调用 `ImpulseJointSet::insert(body1, body2, joint, true)` 时，统一固定 **`body1 = handle_b`（基准刚体 $B$，`local_frame1`）**、**`body2 = handle_a`（宿主刚体 $A$，`local_frame2`）**：
1. **右手螺旋角同号性**：设世界铰链轴为 $u_{\text{world}} = (q_B q_{F_B}) \cdot \hat{i}$，$Q_1 = q_B q_{F_B}$，$Q_2 = q_A q_{F_A}$。当宿主刚体 $A$ 相对基准刚体 $B$ 绕 $+u_{\text{world}}$ 按**右手螺旋定则**转过 $\Delta\theta \in (-\pi, \pi]$ 时，$Q_1^{-1} Q_2 = R_x(\Delta\theta)$，`compute_hinge_angle_rad_3d` 与 Rapier 内部 `AngularLimitParams` 度量角严格等于 $+\Delta\theta$：越过上限 $\Delta\theta > \theta_{\max}$ 时施加沿 $-u_{\text{world}}$ 的止挡恢复冲量矩，越过下限 $\Delta\theta < \theta_{\min}$ 时施加沿 $+u_{\text{world}}$ 的止挡恢复冲量矩。
2. **`rapier3d 0.36.1` 真实构造接口**：
   - **固定关节**：`FixedJointBuilder::new().local_frame1(Pose::from_parts(a_b, q_ref)).local_frame2(Pose::from_parts(a_a, Rotation::IDENTITY)).contacts_enabled(collide_connected).build().into()`；
   - **铰链关节**：使用 `GenericJointBuilder::new(JointAxesMask::LOCKED_REVOLUTE_AXES).local_frame1(frame_b).local_frame2(frame_a).contacts_enabled(collide_connected)`；开启限位时调用 `.limits(JointAxis::AngX, [min_rad, max_rad])`；开启马达时调用 `.motor_model(JointAxis::AngX, MotorModel::ForceBased).motor_velocity(JointAxis::AngX, target_rad_s, DEFAULT_VELOCITY_MOTOR_FACTOR).motor_max_force(JointAxis::AngX, max_torque)`（其中刚性速度伺服增益 `DEFAULT_VELOCITY_MOTOR_FACTOR = 1.0e6_f32`，保证 `max_torque` 物理量纲严格为 $\text{N}\cdot\text{m}$ 且不随步长漂移）。

### 2.4 `Stage::FixedUpdate` 七步零延迟管线与 11 分支句柄清理真值表

每个固定子步（`fixed_dt = 1.0 / 60.0`）以独占 `&mut World` 零 `Commands` 延迟按序执行：

```mermaid
flowchart LR
    S1["1. cleanup_removed_or_inactive_3d<br/>先移除失效关节并唤醒存活端, 再移除失活刚体/碰撞体"] --> S2["2. sync_bodies_and_colliders_3d<br/>同步刚体/碰撞体; BodyKind 重建时 set_bodies 原地重连"]
    S2 --> S3["3. push_transforms_to_physics_3d<br/>同步外部瞬移位姿与 KinematicPosition 下一目标"]
    S3 --> S4["4. sync_joints_3d<br/>按 (HierarchyOrder(A), A.to_bits(), JointKind3D) 升序同步关节"]
    S4 --> S5["5. step_rapier_3d<br/>求解动力学与关节约束"]
    S5 --> S6["6. collect_events_3d<br/>按确定性全序输出碰撞与触发事件"]
    S6 --> S7["7. writeback_dynamic_transforms_3d<br/>由浅入深写回非休眠 Dynamic 局部变换"]
```

`PhysicsWorld3D` 内部维护 `entity_to_joints: BTreeMap<(Entity, JointKind3D), JointBinding3D>` 与 `joint_to_owner: HashMap<ImpulseJointHandle, (Entity, JointKind3D)>`，公开无副作用查询方法 `joint_count()`、`fixed_joint_handle(entity)`、`hinge_joint_handle(entity)`、`hinge_angle_deg(entity)` 与 `hinge_angular_speed_deg(entity)`。当两端刚体句柄未变仅参数修改时，调用 `impulse_joint_set.get_mut(jh, true)` 原地更新 `joint.data` 并唤醒两端非固定刚体。

任一激活条件破坏或刚体重建时，在同一固定子步内按以下全分支规则处置（“强制唤醒”指对存活且 `!body.is_fixed()` 刚体显式调用 `body.wake_up(true)`）：

| 场景分支 | `ImpulseJointSet` 与映射表动作 | 刚体唤醒契约 | `connected_body` 与诊断 | 恢复行为 |
| --- | --- | --- | --- | --- |
| 1. `joint.enabled = false` | `remove(jh, true)` 并清理双向映射 | 强制唤醒存活非固定 $A, B$ | 保留原绑定；零告警 | 重置 `true` 同子步恢复 |
| 2. `connected_body = Unassigned` | 移除旧句柄（若有），不创建新句柄 | 唤醒旧配对非固定 $A, B$ | 保持 `Unassigned`；零告警 | 绑定合法 $B$ 后立即注册 |
| 3. 自连接 `Entity(A)` | 拒绝创建或移除旧句柄并清理映射 | 唤醒 $A$（及旧 $B$） | 记 `JointSelfConnection3D` | 改绑 $B \ne A$ 后清除并注册 |
| 4. $A$ 或 $B$ `SceneActive(false)` | 移除关节句柄并清理双向映射 | 强制唤醒对端激活非固定刚体 | **保留** `Entity { entity: B, stable_id }` | 重激活后随刚体自动恢复 |
| 5. 目标 $B$ 被 `despawn` 或 `Missing(id)` | 立即移除句柄并清空双向映射（零悬垂句柄） | **强制唤醒**宿主 $A$（当步开始受重力下落） | 原地更新为 **`Missing(stable_id)`**；记 `JointConnectedBodyMissing3D` | 编辑态 `Undo` 自动重连；Play `Stop` 快照还原 |
| 6. 宿主 $A$ 被 `despawn` 或移除关节组件 | 先移除 $A$ 关节句柄与映射，再清理刚体与诊断 | **强制唤醒**存活非固定目标 $B$（及存活 $A$） | 无残留 | `Undo` 或重挂后恢复 |
| 7. $A$ 或 $B$ 缺 `RigidBody3D` 或 `rb.enabled = false` | 立即移除句柄与映射（严禁插入虚设刚体） | 强制唤醒持有启用刚体的存活端 | **保留** `Entity` 引用；缺刚体记 `JointConnectedBodyNoRigidBody3D`／`JointHostNoRigidBody3D` | 补挂或重启用刚体后自动恢复 |
| 8. $A$ 或 $B$ 切换 `BodyKind` 重建刚体 | 用 `impulse_joint_set.set_bodies` 原地无损迁移句柄并更新缓存 | 强制唤醒重建后与对端全部非固定刚体 | 保持 `Entity` 绑定；零告警 | 同子步零脱钩连续受约束 |
| 9. 运行期热改绑 $B_1 \to B_2$ | 先移除旧句柄，再插入 $(B_2, A)$ 新句柄 | **同时唤醒** $B_1, B_2, A$ 中非固定刚体 | 更新为 `Entity(B_2)`；零告警 | 同子步对 $(B_2, A)$ 生效 |
| 10. $A$ 或 $B$ 缩放 `< 1e-4` 或位姿非有限 | 移除句柄与映射，中止自动锚点逆变换写回 | 唤醒位姿合法端非固定刚体 | 保留作者锚点；记 `DegenerateJointScale3D` | 缩放恢复 `>= 1e-4` 后重建 |
| 11. 双端均为 `Fixed`／`KinematicPosition` | 正常注册句柄保持 `joint_count()` 拓扑一致 | 唤醒其中 `KinematicPosition` 刚体 | 保持 `Entity` 绑定；零告警 | 任一端切 `Dynamic` 即时受约束 |

**`collide_connected` 热切换事件结算**：当处于实心交叠的一对刚体在运行期将 `collide_connected` 由 `true` 改为 `false`（或新建禁碰关节连接该交叠对）时，`sync_joints_3d` 同子步通知 `Overlaps3D` 移除该活跃实心碰撞对并按确定性顺序补发 `1` 条 `CollisionExit3D`；`is_sensor == true` 的触发器事件始终不受屏蔽。

---

## 3. 场景归档迁移、撤销自动重连、`Play/Stop` 恢复与脚本编辑器契约

### 3.1 归档结构、双阶段 `stable_id` 解析与历史版本兼容

`EntityRecord` 新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub fixed_joint_3d: Option<SerializedFixedJoint3D>` 与 `pub hinge_joint_3d: Option<SerializedHingeJoint3D>`：
1. **捕获与归一化**：保存捕获时存活目标写 `Entity(live_id)`，已销毁目标或原 `Missing(id)` 严格保留 `Missing(id)`（严禁静默擦除为 `Unassigned`）；`upgrade_scene` 与 `scene_for_save` 校验 `!live_ids.contains(&id)` 时统一将悬空 `Entity(id)` 规范化为 `Missing(id)`。
2. **双阶段实例化（`spawn_prepared_records`）**：第 1 遍创建全部 `Entity` 并填充 `id_map: HashMap<u64, Entity>`；第 2 遍解析 `SerializedBodyBinding` 挂载 `FixedJoint3D`／`HingeJoint3D`，天然支持宿主排在目标刚体之前的前向引用及子树粘贴重映射。
3. **`SCENE_SCHEMA_VERSION` 升版兼容**：设合入前主干版本为 `N`（当前基线 `16`），递增为 `N + 1`（魔数 `b"MSCENE{N+1:02}"`），新增 `format/legacy/v{N}.rs` 冻结解码器。历史 `v2..=v{N}` RON／二进制归档及 5 套只读 JSON 3D 标杆场景（`orca-bistro`、`orca-suntemple`、`pbr-showcase`、`pine-forest`、`abyssal-garden`）加载后关节字段均为 `None`、`scene_dirty == false`，严禁改写源场景或 `.meta` 侧车。

### 3.2 `TransactionLog` 原子撤销与目标删除 `Ctrl+Z` 自动重连

1. **单事务与自连接拦截**：通过 `SceneOp::EditJoint3D` 与 `InverseOp::RestoreJoint3D` 封装增删改（宿主缺 `RigidBody3D` 时同事务自动补齐，`Undo` 一并还原；自连接在 `dry_run`／`apply` 直接返回 `TxError::InvalidJointSelfConnection`）。Inspector 滑条与 Scene 3D 手柄连续拖拽仅在释放鼠标时提交 **`1` 条事务**，拖拽中按 `Esc` 或切入 `Play` 立即还原初值且不标脏。
2. **删除目标刚体 $B$ 与 `Undo / Redo` 重连闭环**：
   - 绑定目标 $B$ 时确保其拥有非零 `SceneRecordId(stable_id_b)`；
   - `RemovedEntity::remove(world, b)` 当帧将全场景所有指向 `b` 的 3D 关节改写为 `RuntimeBodyBinding::Missing(stable_id_b)`，立即回收对应 `ImpulseJointHandle` 并唤醒存活宿主刚体 $A$；
   - `RemovedEntity::restore(self, world)` 重生 `new_b`（插回原 `SceneRecordId(stable_id_b)`）后，调用 `reconnect_missing_joints_3d` 全场景扫描所有 `Missing(stable_id_b)` 的 3D 关节自动重升为 `Entity { entity: new_b, stable_id: stable_id_b }`，并通过 `rebind_scene_entities` 同步刷新世界存活句柄与撤销／重做栈句柄，保证多次 `Ctrl+Z`／`Ctrl+Y` 往返完全对称。

### 3.3 Editor `Play / Pause / Step / Stop` 确定性恢复与脚本／视口契约

1. **`Play -> Pause -> Step -> Stop` 四阶段闭环**：
   - **`Enter Play`**：先结算输入框并取消未完成手柄拖拽，捕获 `EditWorldBackup` 快照、编辑撤销栈与 `pre_play_dirty`，重置 `PhysicsWorld3D` 后立即执行一次第 `0` 帧变换传播、刚体同步与 `sync_joints_3d`，使脚本 `onAwake / onEnable` 首帧即可读到真实 `isActive` 状态。
   - **`Pause / Step`**：`Pause` 仅跑 `tick_edit_only()`，物理句柄、速度与累加器逐位冻结；`Step` 按精确 `1.0 / 60.0 s` 推进单次 `script_fixed_update -> 3D 物理七步管线`，脚本修改当步生效。
   - **`Stop`**：逆序销毁脚本 VM，调用 `reset_physics_worlds` 彻底清空 `rigid_body_set`、`collider_set`、`impulse_joint_set`、映射表与诊断集（运行期句柄零残留），从快照完整复活运行期被销毁的支点实体 $B$、还原全部刚体位姿、关节绑定、`edit_transactions` 与 `pre_play_dirty`。
2. **零 `serde_json` QuickJS 接口与视口隔离**：
   - 在 `ctx.*`／`ME.*` 暴露即时只读 `getFixedJoint3D(target?)`、`getHingeJoint3D(target?)`（含实时 `currentAngleDeg`、`currentSpeedDeg`、`isActive`）及 `StagedScriptOps` 缓冲写接口 `setFixedJoint3DEnabled`、`setFixedJoint3DConnectedBody`、`setFixedJoint3DCollideConnected`、`setHingeJoint3DEnabled`、`setHingeJoint3DConnectedBody`、`setHingeJoint3DCollideConnected`、`setHingeJoint3DLimits`、`setHingeJoint3DMotor`；自连接或非法限位／负力矩当场抛 `RangeError` 并原子回滚该脚本槽当次未提交队列。
   - **Gizmo 严格隔离红线**：3D 关节双锚点、偏移虚线、正交基、铰链轴箭头与限位扇弧**仅提交至 Editor `Scene` 3D 视口 Gizmo 通道**，严禁注入 `Game` 视口或 `me-player`。

---

## 4. 原创四工位夹具、逐帧物理真值表与双端无窗口验收

### 4.1 夹具资产清单与四工位三维场景布局（`assets/physics-3d-joints/`）

全部夹具只使用引擎内置 3D 图元（`Cube = 0`、`Sphere = 1`）。支点、地板和载体保留 PBR 材质，五个色度目标采用纯色 Unlit，以稳定正常 Game／Player 渲染中的通道差。全部场景配齐 `schema_version = 2` `.meta` 侧车并通过 `npm run check:asset-meta`：

| 仓库相对路径 | 固定 `AssetGuid` 16 字节元组 | 导入器与职责 |
| --- | --- | --- |
| `assets/physics-3d-joints/scenes/Main.mscene.ron`（及 `.meta`） | `((61, 16, 161, 0, 109, 211, 72, 9, 138, 1, 0, 0, 0, 0, 0, 1))` | `Scene`：四工位确定性主验收场景（固定悬挂、缩放恒速马达、重力限位、动态禁用与支点销毁下落）。 |
| `assets/physics-3d-joints/scenes/BrokenRef.mscene.ron`（及 `.meta`） | `((61, 16, 161, 0, 109, 211, 72, 9, 138, 1, 0, 0, 0, 0, 0, 2))` | `Scene`：无脚本静态失效对照场景（工位 D1 预设 `enabled = false`，工位 D2 移除实体 `42` 并保留 `Missing(42)`）。 |

全局基准：`gravity = [0.0, -9.81, 0.0]`，`fixed_dt = 1.0 / 60.0`；主相机 `Main_Camera (1)` 位于 `[0.0, 4.2, 16.5]` 朝向 `[0.0, 1.8, 0.0]`（`rotation = [-0.072158, 0.0, 0.0, 0.997393]`，`fov_y_deg = 50.0, near = 0.1, far = 100.0`）；主光源 `Sun_Light (2)` `intensity = 3.2, cast_shadows = false`。四个空间隔离工位（横向间距 $\ge 4.3\text{ m}$）配置如下：

| 工位与实体（`stable_id`） | 变换 `(pos / rot / scale)` 与图元色标 | 刚体与碰撞体 | 关节配置（均设 `auto_configure_connected_anchor = false`） |
| --- | --- | --- | --- |
| **工位 A：固定关系**<br/>`Carrier_Body (10)`<br/>`Fixed_Payload (11)` | `10`: `[-8.5, 3.2, 0]`, `scale [1, 0.4, 1]`, 青色 `Cube`；<br/>`11`: `[-8.1, 1.9, 0]`, 绕 `+Y` 偏航 `+45°` `[0, 0.38268343, 0, 0.92387953]`, `scale [0.7; 3]`, 橙色 `Cube` `[1.0, 0.28, 0.006, 1]` | `10`: `KinematicPosition`, `lin_vel = [0.8, 0, 0]`, `ang_vel = [0, 1.0471976, 0]` (`+60°/s`)；<br/>`11`: `Dynamic`, `gravity_scale = 1.0` | `11` 挂 `FixedJoint3D -> Entity(10)`：`local_anchor_a = [0, 1.0, 0]`（缩放后 `[0, 0.7, 0]`），`local_anchor_b = [0.4, -1.5, 0]`（缩放后 `[0.4, -0.6, 0]`），`reference_rotation = [0, 0.38268343, 0, 0.92387953]`。 |
| **工位 B：缩放与轴向马达**<br/>`StationB_ScaledMount (20)`<br/>`Motor_Pivot (21)`<br/>`Motor_Rotor (22)` | `20`: 父节点 `[-3.5, 2.0, 0]`, **`scale [2.0, 1.5, 1.0]`**；<br/>`21`: 子节点局部 `[0, 0.6, 0]`（世界 `[-3.5, 2.9, 0]`），银灰 `Sphere`；<br/>`22`: `[-3.0, 3.5, 0]`, **`scale [0.25, 1.2, 0.25]`**, 翠绿 `Cube` `[0.006, 1.0, 0.03, 1]` | `21`: `Fixed`, `Ball(0.15)`；<br/>`22`: `Dynamic`, `gravity_scale = 0.0`, `damping = 0.0`, `can_sleep = false`, `Cuboid(0.5; 3)` | `22` 挂 `HingeJoint3D -> Entity(21)`：`local_anchor_a = [0, -0.5, 0]`（缩放后 `[0, -0.6, 0]`），`local_anchor_b = [0.25, 0, 0]`（继承父缩放后 `[0.5, 0, 0]`，重合于 `[-3.0, 2.9, 0]`），`local_axis_a = [1, 0, 0]`, `local_axis_b = [1, 0, 0]`, `use_motor = true`, `motor = { target_speed_deg: 180.0, max_torque: 200.0 }`。 |
| **工位 C：重力下摆限位**<br/>`Limit_Pivot (30)`<br/>`Limited_Arm (31)` | `30`: `[1.5, 3.0, 0]`, `scale [0.35; 3]`, 银灰 `Sphere`；<br/>`31`: `[2.3, 3.0, 0]`, `scale [1.6, 0.25, 0.25]`, 琥珀金 `Cube` `[1.0, 0.72, 0.006, 1]` | `30`: `Fixed`, `Ball(0.5)`；<br/>`31`: `Dynamic`, `gravity_scale = 1.0`, `lin_damp = 0.5`, `ang_damp = 3.5` | `31` 挂 `HingeJoint3D -> Entity(30)`：`local_anchor_a = [-0.5, 0, 0]`（缩放后 `[-0.8, 0, 0]`），`local_anchor_b = [0, 0, 0]`，`local_axis_a = [0, 0, 1]`, `local_axis_b = [0, 0, 1]`, `use_limits = true`, `limits = { min_angle_deg: -30.0, max_angle_deg: 45.0 }`。 |
| **工位 D：禁用与目标移除**<br/>`Disable_Anchor (40)`<br/>`Drop_Crate (41)`<br/>`Removable_Anchor (42)`<br/>`Orphaned_Crate (43)`<br/>`Drop_Sensor (44)`<br/>`Catch_Floor_D (45)` | `40`: `[5.8, 3.2, 0]`；`41`: `[5.8, 2.0, 0]`, `scale [0.8; 3]`, 品红 `Cube` `[0.88, 0.006, 0.78, 1]`；<br/>`42`: `[8.2, 3.2, 0]`；`43`: `[8.2, 2.0, 0]`, `scale [0.8; 3]`, 珊瑚红 `Cube` `[1.0, 0.006, 0.006, 1]`；<br/>`44`: `[7.0, 0.9, 0]` 传感器；`45`: `[7.0, -0.5, 0]`, `scale [4.6, 1.0, 2.4]` 地板（顶面 `Y = 0`） | `40, 42`: `Fixed`；<br/>`41, 43`: `Dynamic`, `restitution = 0.0`, `can_sleep = true`；<br/>`44`: 独立 `is_sensor = true`, `Cuboid(2.2, 0.2, 1.0)`；<br/>`45`: `Fixed`, `restitution = 0.0` | `41` 挂 `FixedJoint3D -> Entity(40)`（`local_anchor_a = [0, 1.5, 0]`, `local_anchor_b = [0; 3]`；`BrokenRef` 中 `enabled = false`）；<br/>`43` 挂 `HingeJoint3D -> Entity(42)`（`local_anchor_a = [0, 1.5, 0]`, `local_anchor_b = [0; 3]`, `local_axis_a/b = [0, 0, 1]`；`BrokenRef` 中删除 `42` 保留 `Missing(42)`）。 |

### 4.2 固定步逐帧定量物理真值与双分辨率像素断言表

#### 表 4-1：Editor 与 `me-player --frames N` 共用固定步物理真值表（`fixed_dt = 1/60 s`）

| 场景与步号 | 工位 A `Fixed_Payload (11)` 中心与姿态误差 | 工位 B `Motor_Rotor (22)` 绕 `+X` 累计角与中心 | 工位 C `Limited_Arm (31)` 绕 `+Z` 角与中心 | 工位 D1 / D2 高度 `y` | `joint_count()` 与双端对账 |
| --- | --- | --- | --- | --- | --- |
| `Main · F0` | `(-8.100, 1.900, 0.000)`, `yaw = 45.0°`, 误差 `0` | `θ_X = 0.0°`, `(-3.000, 3.500, 0.000)`, 离面 `0°` | `Δθ_Z = 0.0°`, `(2.300, 3.000)` | `2.000` / `2.000` | `5`；双端差 `0` |
| `Main · F30` | `(-7.754 ± 0.030, 1.900 ± 0.020, -0.200 ± 0.025)`, `yaw = 75.0° ± 1.0°`, 锚点差 `<= 0.010 m` | `θ_X ∈ [80°, 92°]`, `ω_X = 180° ± 2°/s`, `x = -3.000 ± 0.005, y ∈ [2.88, 2.99], z ∈ [0.58, 0.61]` | `Δθ_Z ∈ [-32.0°, -20.0°]`, `y ∈ [2.57, 2.75]`, 锚点差 `<= 0.005 m` | `2.000 ± 0.020` | `5`；双端差 `<= 1e-5 m` |
| `Main · F60` | `(-7.500 ± 0.030, 1.900 ± 0.020, -0.346 ± 0.025)`, `yaw = 105.0° ± 1.0°`, 锚点差 `<= 0.010 m` | `θ_X ∈ [170°, 182°]`, `θ(60)-θ(30) = 90° ± 1°`, `(-3.000 ± 0.005, 2.305 ± 0.020, 0.035 ± 0.045)` | **下限位停靠 `Δθ_Z ∈ [-32.0°, -29.0°]`**, `(2.193 ± 0.040, 2.600 ± 0.040)`, `|ω_Z| <= 2°/s` | `2.000 ± 0.020` | `5`；双端差 `<= 1e-5 m` |
| `Main · F120` | `(-7.100 ± 0.030, 1.900 ± 0.020, -0.346 ± 0.025)`, `yaw = 165.0° ± 1.0°`, 四元数漂移 `<= 0.5°` | `θ_X ∈ [350°, 362°]`, `θ(120)-θ(60) = 180° ± 1°`, `(-3.000 ± 0.005, 3.495 ± 0.020, -0.035 ± 0.045)` | **稳态保持 `Δθ_Z ∈ [-32.0°, -29.0°]`**, `(2.193 ± 0.040, 2.600 ± 0.040)`, `|ω_Z| <= 0.5°/s` | `2.000 ± 0.020` | `5`；双端差 `<= 1e-5 m` |
| `BrokenRef · F60` | 同 `Main · F60` | 同 `Main · F60` | 同 `Main · F60` | **落稳地板 `0.400 ± 0.020`**（`Missing(42)` 仅 `1` 条去重告警） | **`3`**；双端退出码 `0` |

Editor `--verify-physics-3d-joints` 同时执行运行期动态失效剧本：在 `Main` `F30` 将 `41` 与 `43` 刚体显式置入休眠后，禁用 `41` 的 `FixedJoint3D` 并 `despawn(Removable_Anchor 42)`；断言 `F31` 同子步 `joint_count() == 3`、句柄归 `None`、`43` 转为 `Missing(42)` 且两箱体被强制唤醒加速下落（`v_y < -0.15 m/s`），`F60` 各触发 `1` 次 `TriggerEnter3D`，`F90` 穿过传感器停稳于 `y = 0.400 ± 0.020`；另在子用例中对工位 C 施加 `+120°/s` 马达验证 `F60` 稳定停靠上限位 `Δθ_Z ∈ [44.0°, 47.0°]`。

#### 表 4-2：双分辨率（`1280×720` 与 `1024×768`）离屏 `5×5` 邻域色度断言表

邻域内 `>= 15 / 25` 像素命中色度谓词记为命中，背景空置要求 `0 / 25` 命中（`IsOrange`: `R>=155 && R>=G+35 && G>=B+35`；`IsGreen`: `G>=145 && G>=R+55 && G>=B+45`；`IsGold`: `R>=155 && G>=125 && B<=95`；`IsMagenta`: `R>=145 && B>=125 && G<=95`；`IsRed`: `R>=155 && G<=95 && B<=95`）。同一 GPU 下 Editor Game 视口与 Player 抓图 `max_channel_diff <= 2`。

| 采样锚点 | 世界坐标 `(x, y, z)` | `1280×720` `(px, py)` | `1024×768` `(px, py)` | `Main·F0` | `Main·F30` | `Main·F60` | `Main·F120` | `BrokenRef·F60` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `P_A_Start` / `F30` | `(-8.32,1.90,0)` / `(-7.65,2.07,-0.20)` | `(254,355)` / `(289,346)` | `(101,379)` / `(138,370)` | `IsOrange` / 背景 | 背景 / `IsOrange` | 背景 / `IsOrange` | 背景 / 背景 | 背景 / `IsOrange` |
| `P_A_F60` / `F120` | `(-7.70,1.90,-0.35)` / `(-7.00,1.90,-0.35)` | `(290,353)` / `(322,353)` | `(139,377)` / `(173,377)` | 背景 / 背景 | `IsOrange` / 背景 | `IsOrange` / 背景 | 背景 / `IsOrange` | `IsOrange` / 背景 |
| `P_B_Top` | `(-3.00, 3.80, 0.00)` | `(499, 267)` | `(361, 285)` | `IsGreen` | 背景 | 背景 | `IsGreen` | 背景 |
| `P_B_FrontZ` / `Bottom` | `(-3.06,2.90,0.90)` / `(-3.00,2.00,0)` | `(489,313)` / `(501,351)` | `(351,333)` / `(364,374)` | 背景 / 背景 | `IsGreen` / 背景 | 背景 / `IsGreen` | 背景 / 背景 | 背景 / `IsGreen` |
| `P_C_Horiz` / `Stop30` | `(2.75,3.00,0)` / `(2.58,2.38,0)` | `(769,304)` / `(760,333)` | `(649,325)` / `(640,356)` | `IsGold` / 背景 | 背景 / 过渡免检 | 背景 / `IsGold` | 背景 / `IsGold` | 背景 / `IsGold` |
| `P_C_Unlim90` | `(1.50, 1.75, 0.00)` | `(709, 362)` | `(586, 386)` | 背景 | **背景（禁穿透）** | **背景（禁穿透）** | **背景（禁穿透）** | **背景（禁穿透）** |
| `P_D1_Air` / `Floor` | `(5.80,2.00,0)` / `(5.80,0.40,0)` | `(909,351)` / `(905,423)` | `(799,374)` / `(795,452)` | `IsMagenta` / 背景 | `IsMagenta` / 背景 | `IsMagenta` / 背景 | `IsMagenta` / 背景 | 背景 / **`IsMagenta`** |
| `P_D2_Air` / `Floor` | `(8.20,2.00,0)` / `(8.20,0.40,0)` | `(1020,351)` / `(1015,423)` | `(918,374)` / `(912,452)` | `IsRed` / 背景 | `IsRed` / 背景 | `IsRed` / 背景 | `IsRed` / 背景 | 背景 / **`IsRed`** |

A 工位按实际投影区分占用与背景。F0、F120 端点取各自外侧可见区域，中段两点均落在 F30／F60 的重叠区域，其中 F30 点偏上。固定体的逐帧位移和偏航仍独立按表 4-1 验证。B 的前向采样沿 X 左移 0.06 m，避开底端姿态在原邻域右侧的轮廓，同时仍在 F30 转子的前段内。原 5×5 邻域、色度谓词及命中门槛适用于全部采样。

### 4.3 自动验收项（`J3D-01`～`J3D-08`）、旧物理回归与复现脚本

1. **Editor `--verify-physics-3d-joints` 八项必检**：`J3D-01` 创建补刚体与手柄连续拖拽单事务 `Undo/Redo`；`J3D-02` 删除支点 `42` 转 `Missing(42)` 与 `Undo` 自动重连；`J3D-03` 负缩放／非均匀父缩放 Gizmo 与求解帧误差 `<= 1e-5`；`J3D-04` `.mscene.ron`／`.mscene.bin` 往返且 `.meta` 零改动；`J3D-05` 四工位 `F0..F120` 与 `F30` 动态失效及 `+45°` 上限位剧本；`J3D-06` `collide_connected` 热切换补发 `CollisionExit3D`；`J3D-07` `Play` 销毁支点跑至 `F90` 后 `Stop` 完整复活 `42`、还原变换与 `scene_dirty == false`；`J3D-08` 双分辨率像素色度自检。
2. **旧物理与历史场景零回归**：涵盖 `rapier_3d_box_falls_onto_floor_and_raycast_hits`、`assets/physics-3d-events-layers/`、5 套只读 3D PBR 场景、全部历史 `v2..=v{N}` 归档夹具及 `assets/physics-2d-mvp/`／`assets/physics-2d-joints/`。
3. **双端后台无窗口复现 PowerShell 脚本**（临时产物仅写入 `tmp/docs-artifacts/testing-batches/physics-3d-joints/`）：

```powershell
$ErrorActionPreference = 'Stop'
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/physics-3d-joints' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

function Invoke-CheckedNative {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with code $LASTEXITCODE" }
}

Invoke-CheckedNative -Exe 'python' -Arguments @('scripts/check-arch.py')
Invoke-CheckedNative -Exe 'npm.cmd' -Arguments @('run', 'check:asset-meta')
Invoke-CheckedNative -Exe 'cargo' -Arguments @('test','--locked','-p','me-physics','-p','me-scene','-p','me-script','-p','me-editor','-p','me-player')
Invoke-CheckedNative -Exe 'cargo' -Arguments @('build','--locked','--release','-p','me-editor','-p','me-player')

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-physics-3d-joints',"$proof/editor") |
    Tee-Object -FilePath "$proof/editor-verify-joints3d.log"

$project = "$proof/editor/project"
$cases = @(
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      Frames = 0;   W = 1280; H = 720; Tag = 'main-f0-720p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      Frames = 30;  W = 1280; H = 720; Tag = 'main-f30-720p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      Frames = 60;  W = 1280; H = 720; Tag = 'main-f60-720p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      Frames = 120; W = 1280; H = 720; Tag = 'main-f120-720p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      Frames = 0;   W = 1024; H = 768; Tag = 'main-f0-768p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      Frames = 30;  W = 1024; H = 768; Tag = 'main-f30-768p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      Frames = 60;  W = 1024; H = 768; Tag = 'main-f60-768p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      Frames = 120; W = 1024; H = 768; Tag = 'main-f120-768p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/BrokenRef.mscene.ron'; Frames = 60;  W = 1280; H = 720; Tag = 'broken-f60-720p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/BrokenRef.mscene.ron'; Frames = 60;  W = 1024; H = 768; Tag = 'broken-f60-768p' }
)
foreach ($c in $cases) {
    Invoke-CheckedNative -Exe $player -Arguments @(
        '--project', $project, '--scene', $c.Scene, '--frames', "$($c.Frames)",
        '--width', "$($c.W)", '--height', "$($c.H)", '--headless-capture', "$proof/$($c.Tag).png"
    ) | Tee-Object -FilePath "$proof/$($c.Tag).log"
}
```
