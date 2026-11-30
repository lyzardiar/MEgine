# 2D 距离与弹簧关节扩展规格

- **任务编号**：`task_81a30a32`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C／3B（2D 物理约束扩展闭环）
- **求解器与源码基线**：`rapier2d 0.36.1` · `crates/me-physics/src/{world2d.rs, transforms2d.rs, events2d.rs}` · `crates/me-scene/src/{format.rs, transaction.rs, scene_copy.rs, script_host.rs}` · `crates/me-script/src/host_api.rs` · [check-arch.py](../../scripts/check-arch.py)
- **前置规格**：[physics-2d.md](physics-2d.md) · [physics-2d-joints.md](physics-2d-joints.md) · [physics-2d-joints-ue.md](physics-2d-joints-ue.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md) · [script-component-lifecycle.md](script-component-lifecycle.md)

---

## 1. 范围、模块切分与组件数据模型

### 1.1 范围、非目标与架构合规边界

本规格在 [physics-2d-joints.md](physics-2d-joints.md) 定义的跨实体刚体绑定、运行时句柄槽与带符号缩放锚点契约基础上，定义 **`DistanceJoint2D`（2D 距离关节）** 与 **`SpringJoint2D`（2D 弹簧关节）** 的组件字段、四工况距离约束映射、胡克—粘滞阻尼收敛动力学、重合锚点与零刚度退化防护、刚体移除解绑、Editor `Play / Pause / Step / Stop` 恢复、QuickJS 脚本接口、参数化归档升版及 `60 Hz` 双端固定步夹具真值。关节冲量断裂阈值（`break_force`）、非线性变刚度曲线及多段绳索粒子链不在本规格范围。

为遵守 `python scripts/check-arch.py` 的单文件 `<= 600` 行软上限、无环 DAG 依赖及 `me-script`／`me-physics` 零 `serde_json` 门禁，实现代码按表 1-1 拆分模块：

| Crate | 子模块路径 | 行数预算 | 核心职责与依赖边界 |
| :--- | :--- | :---: | :--- |
| `me-physics` | `crates/me-physics/src/joints2d/{mod.rs, components.rs, math.rs, solver_map.rs, sync.rs}` | 单文件 `<= 420` 行 | 定义关节组件、`JointKind2D`、带符号缩放正逆换算、无损参数清洗、R1–R4 距离与弹簧求解器映射、步前径向对齐／微扰及纯数据线框 `effective_joint_gizmo_2d`。零 `me-scene`、零 `me-ui`、零 `serde_json` 依赖。 |
| `me-scene` | `crates/me-scene/src/format/joints_2d.rs`、`format/legacy/v{N}.rs`、`joints_2d_transaction.rs` | 单文件 `<= 360` 行 | 定义 `SerializedDistanceJoint2D` 与 `SerializedSpringJoint2D`；执行双阶段 `stable_id` 解析、悬空引用归一化、`-0.0 -> +0.0` 规范化、历史 `rkyv` 解码、原子撤销重连、Prefab 覆盖与子树复制重绑。 |
| `me-script` | `crates/me-script/src/{runtime_api.rs, host_api.rs, host_api.js, codegen.rs}` | 单文件 `<= 550` 行 | 定义值语义状态快照与 `ScriptRuntimeCommand` 变体，在 `ctx` 与全局 `ME` 暴露 12 个零 `serde_json` 读写接口并生成 `@mengine/sdk` 类型声明。 |
| `me-editor` / `me-player` | `crates/me-editor/src/physics_2d/{distance_spring_form.rs, joints_gizmo.rs}`、`headless_physics_2d/` | 单文件 `<= 420` 行 | Editor 接入创建菜单、Inspector 表单、`Scene · 2D` 专属双圆弧与锯齿弹簧线框手柄、`Play / Stop` 恢复及 `--nographics --verify-physics-2d-distance-spring`；Player 共用同一 `PhysicsPlugin` 固定步管线。 |

### 1.2 跨实体刚体绑定复用与同实体多关节全序

1. **零虚设刚体契约**：两类新关节直接复用 [physics-2d-joints.md](physics-2d-joints.md) §2.1 的 `RuntimeBodyBinding` 与 `SerializedBodyBinding`（`#[default] Unassigned`、`Entity`、`Missing`）。`PhysicsWorld2D` 严禁向 `rigid_body_set` 插入隐藏虚设刚体，确保 `PhysicsWorld2D::rigid_body_count()` 与活跃启用态 `RigidBody2D` 实体数恒等。
2. **单实体基数与全序枚举**：同一宿主实体 $A$ 上每种 2D 关节组件最多挂载 `1` 个实例，允许四类 2D 关节在同一宿主实体 $A$ 上并存（可连接不同目标刚体，或连接同一目标刚体形成“弹簧恢复 + 距离硬止挡”组合）。`JointKind2D` 定义固定全序判别值：
   ```rust
   #[repr(u8)]
   #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
   pub enum JointKind2D {
       Fixed = 0,
       Hinge = 1,
       Distance = 2,
       Spring = 3,
   }
   ```
   `sync_joints_2d` 严格按三元组 **`(HierarchyOrder(entity_a), entity_a.to_bits(), JointKind2D)`**（`Fixed < Hinge < Distance < Spring`）升序同步，保证 Editor 与 `me-player` 的句柄分配顺序与约束图着色逐位一致。

### 1.3 带符号缩放锚点换算与 `auto_configure_distance` 锁定边界

复用 `crates/me-physics/src/transforms2d.rs` 的 `TransformFrame` 规则：对实体 $K \in \{A, B\}$，提取世界位置 $p_K = (W_{K,3,0},\, W_{K,3,1})$、世界旋转角 $\theta_K = \operatorname{atan2}(W_{K,0,1},\, W_{K,0,0}) \in [-\pi, \pi]$、无符号世界缩放 $s_K = (s_{Kx},\, s_{Ky})$ 及局部镜像符号 $\sigma_{Ki} = \text{if } \text{local}_K.\text{scale}_i < 0.0 \{ -1.0 \} \text{ else } \{ +1.0 \}$，得带符号有效缩放 $\tilde{s}_K = (\sigma_{Kx} s_{Kx},\, \sigma_{Ky} s_{Ky})$：

1. **正逆锚点换算**：
   $$a_K^{\text{rapier}} = \tilde{s}_K \odot \text{local\_anchor}_K = (\tilde{s}_{Kx} x_k,\; \tilde{s}_{Ky} y_k), \qquad P_K = p_K + R(\theta_K)\, a_K^{\text{rapier}}$$
   $$a_K^{\text{rapier}} = R(-\theta_K)\,(P_{\text{target}} - p_K), \qquad \text{local\_anchor}_K = \left(\frac{a_{Kx}^{\text{rapier}}}{\tilde{s}_{Kx}},\; \frac{a_{Ky}^{\text{rapier}}}{\tilde{s}_{Ky}}\right) \quad (\min(s_{Kx}, s_{Ky}) \ge 10^{-4})$$
   两端世界锚点实时欧氏距离为 $d = \|P_A - P_B\|_2 = \sqrt{(P_{Ax} - P_{Bx})^2 + (P_{Ay} - P_{By})^2} \ge 0$。
2. **自动配置距离边界（`auto_configure_distance`，默认值 `true`）**：
   距离与弹簧关节需维持两锚点间的非零空间跨度，因此不设吸附锚点的 `auto_configure_connected_anchor`，改设 `auto_configure_distance: bool`（默认 `true`，对齐 Unity 2D 默认习惯）。记前置合法谓词 `can_auto_configure(A, B)` 为：`auto_configure_distance == true`、$B \ne A$ 存活、$A$ 与 $B$ 均满足 `valid_pose() && valid_scale()` 且 $d$ 有限。全生命周期 8 类时机行为见表 1-2：

| 时机 | `max_distance` / `rest_length` 写回与运行态锁定规则 | 事务与脏标契约 |
| :--- | :--- | :--- |
| **B1：编辑态首次绑定／改绑 $B$，或将 `auto_configure_distance` 由 `false` 切为 `true`** | 若 `can_auto_configure(A, B)` 成立：对 `DistanceJoint2D` 写回 `max_distance = d`（若 `!max_distance_only && min_distance > d`，同步钳制 `min_distance = d`）；对 `SpringJoint2D` 写回 `rest_length = d`。不修改 `local_anchor_a / b`。 | 合并入同笔 `TransactionBatch`，单次 `Ctrl+Z` 同步还原绑定与距离。 |
| **B2：编辑态移动／旋转／缩放 $A$、$B$ 或其祖先** | 拖拽移动期实时预览更新组件距离字段，松手或回车确认时写回精确 $d$。 | 变换与关联关节距离打包为 `1` 条原子事务；`Esc` 取消还原且 `0` 入栈。 |
| **B3：编辑态拖拽 `AnchorHandleA / B` 或修改 `local_anchor_a / b`** | 两端局部锚点始终独立可改；`can_auto_configure(A, B)` 成立时同帧重算写回 `max_distance` 或 `rest_length`。 | 松手或确认提交 `1` 条事务。 |
| **B4：只读加载磁盘场景（`.mscene.ron / .bin`）** | **严禁在加载阶段重算覆写磁盘已存的 `max_distance` 或 `rest_length`**，原样挂载归档值。 | `0` 入栈，`scene_dirty == false`，磁盘文件零改写。 |
| **B5：进入 `Play` 或 `me-player` 首次配对注册** | 当 `auto_configure_distance == true` 且绑定槽 `locked_distance == None` 时，按首次完成合法刚体句柄配对瞬间的初始位姿采样一次 $d_{\text{init}}$ 存入 `locked_distance`（对 `DistanceJoint2D` 取有效上界 $d_{\max} = d_{\text{init}}$、有效下界 $d_{\min} = \text{if } \text{max\_distance\_only } \{ 0.0 \} \text{ else } \{ \min(d_{\min,\text{clean}}, d_{\text{init}}) \}$；对 `SpringJoint2D` 取 $L_0 = d_{\text{init}}$）。后续固定步严格锁定 `locked_distance` 不随运动重算。 | 不触碰 `edit_snapshot` 与编辑撤销栈。 |
| **B6：运行期 `enabled: true -> false -> true` 重激活或改绑 $B_1 \to B_2$** | 移除旧句柄时清空 `locked_distance`；重启用或改绑时若 `auto_configure_distance == true`，按重激活瞬间的实时位姿重新采样锁定新距离避免瞬移猛拉；若需强制拉回固定原长，作者将 `auto_configure_distance` 设为 `false`。 | 仅作用于运行期 `World`。 |
| **B7：`Unassigned`、`Missing(id)` 或任一端缩放 `< 10^{-4}`** | 中止自动距离重算，100% 保留上一次合法的 `max_distance`／`rest_length` 值。 | 无额外脏写。 |
| **B8：Editor 执行 `Stop` 退出 `Play`** | 销毁全部运行期句柄与 `locked_distance`，从 `edit_snapshot` 精确还原进入 Play 前的组件值。 | 恢复 `pre_play_dirty` 与撤销重做栈。 |

### 1.4 组件字段定义、默认值与物理语义

两组件均挂载于宿主刚体实体 $A$，声明 `#[require(RigidBody2D, LocalTransform, WorldTransform)]` 与 `#[serde(default)]`：

```rust
pub const MAX_JOINT_DISTANCE_2D: f32 = 1.0e6;
pub const MAX_SPRING_STIFFNESS_2D: f32 = 1.0e12;
pub const MAX_SPRING_DAMPING_2D: f32 = 1.0e12;

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RigidBody2D, LocalTransform, WorldTransform)]
#[serde(default)]
pub struct DistanceJoint2D {
    pub enabled: bool,                    // default: true
    pub connected_body: RuntimeBodyBinding, // default: Unassigned
    pub collide_connected: bool,          // default: false
    pub auto_configure_distance: bool,    // default: true
    pub max_distance_only: bool,          // default: false
    pub local_anchor_a: [f32; 2],         // default: [0.0, 0.0]
    pub local_anchor_b: [f32; 2],         // default: [0.0, 0.0]
    pub min_distance: f32,                // default: 0.0
    pub max_distance: f32,                // default: 1.0
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RigidBody2D, LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SpringJoint2D {
    pub enabled: bool,                    // default: true
    pub connected_body: RuntimeBodyBinding, // default: Unassigned
    pub collide_connected: bool,          // default: false
    pub auto_configure_distance: bool,    // default: true
    pub local_anchor_a: [f32; 2],         // default: [0.0, 0.0]
    pub local_anchor_b: [f32; 2],         // default: [0.0, 0.0]
    pub rest_length: f32,                 // default: 1.0
    pub stiffness: f32,                   // default: 50.0
    pub damping: f32,                     // default: 2.0
}
```

| 组件 | 字段 | 默认值 | 合法值域 | 物理语义 |
| :--- | :--- | :---: | :--- | :--- |
| 共用 | `enabled` | `true` | `{false, true}` | `false` 时立即移除 `ImpulseJointHandle` 并唤醒存活非固定刚体 $A, B$。 |
| 共用 | `connected_body` | `Unassigned` | 同场景存活启用刚体 $B \ne A$ | 连接目标基准刚体；`Unassigned` 保持休眠零告警。 |
| 共用 | `collide_connected` | `false` | `{false, true}` | 控制 $A$ 与 $B$ 实心碰撞体是否发生接触求解与 `CollisionEvent2D`；不屏蔽 `is_sensor == true` 触发器。 |
| 共用 | `auto_configure_distance` | `true` | `{false, true}` | `true` 时按 §1.3 规则由世界锚点间距派生目标距离；显式定参夹具设为 `false`。 |
| 共用 | `local_anchor_a` / `b` | `[0.0, 0.0]` | 有限且乘 $\tilde{s}_K$ 后有限 | 宿主 $A$／目标 $B$ 未旋转、未缩放局部 XY 锚点坐标（米）。 |
| `DistanceJoint2D` | `max_distance_only` | `false` | `{false, true}` | `true` 时启用纯单边绳索模式（运行态强制有效下界 $d_{\min} = 0.0$，保留作者 `min_distance` 原值不覆写）。 |
| `DistanceJoint2D` | `min_distance` | `0.0` | `[0.0, 1.0e6]` | 允许的两世界锚点最小距离下界（米）。 |
| `DistanceJoint2D` | `max_distance` | `1.0` | `[0.0, 1.0e6]` | 允许的两世界锚点最大距离上界（米）；`!max_distance_only` 时要求 `>= min_distance`。 |
| `SpringJoint2D` | `rest_length` | `1.0` | `[0.0, 1.0e6]` | 零胡克弹性恢复力对应的弹簧自然静止原长 $L_0$（米）。 |
| `SpringJoint2D` | `stiffness` | `50.0` | `[0.0, 1.0e12]` | 胡克弹性刚度系数 $k$（$\text{N/m}$）。 |
| `SpringJoint2D` | `damping` | `2.0` | `[0.0, 1.0e12]` | 沿锚点连线径向粘滞阻尼系数 $c$（$\text{N}\cdot\text{s/m}$）。 |

### 1.5 非法参数无损清洗流水线与 `inv(0)` 刚性锁死陷阱拦截

1. **无损清洗与去重告警**：`sanitize_distance_joint_2d` 与 `sanitize_spring_joint_2d` 仅生成运行态有效参数供求解器与 Gizmo 使用，绝不覆写 ECS 组件上的作者原始字段。异常状态以 `(Entity, JointKind2D, PhysicsDiagnostic2D)` 去重记录 `1` 次 `WARN`，参数修复后清除锁存：

| 归属 | 校验字段与非法条件 | 运行态无损清洗回退／钳制规则 | 单次去重诊断码 |
| :--- | :--- | :--- | :--- |
| 共用 | `local_anchor_a / b` 任一轴非有限或乘 $\tilde{s}_K$ 后溢出 | 非法轴独立回退为 `0.0`，合法轴保留。 | `InvalidJointAnchor2D` |
| `Distance` | `max_distance` 非有限；或有限越出 `[0.0, 1.0e6]` | 非有限回退默认 `1.0`；有限越界钳制至 `[0.0, 1.0e6]`。 | `InvalidDistanceRange2D` |
| `Distance` | `max_distance_only == true` 时的 `min_distance` | 忽略该字段，直接令有效下界 $d_{\min} = 0.0$。 | 无 |
| `Distance` | `max_distance_only == false` 时 `min_distance` 非有限或越界 | 非有限回退默认 `0.0`；有限越界钳制至 `[0.0, 1.0e6]`。 | `InvalidDistanceRange2D` |
| `Distance` | 清洗后 `!max_distance_only && min_clean > max_clean` | 对齐 `HingeJoint2D.limits` 口径，取 $d_{\min} = \text{min\_clean}$、$d_{\max} = \max(\text{max\_clean}, \text{min\_clean}) = \text{min\_clean}$（锁定定长）。 | `InvalidDistanceRange2D` |
| `Spring` | `rest_length` 非有限或越出 `[0.0, 1.0e6]` | 非有限回退 `1.0`；有限越界钳制至 `[0.0, 1.0e6]`。 | `InvalidSpringParams2D` |
| `Spring` | `stiffness` 非有限或越出 `[0.0, 1.0e12]` | 非有限回退 `50.0`；有限越界钳制至 `[0.0, 1.0e12]`。 | `InvalidSpringParams2D` |
| `Spring` | `damping` 非有限或越出 `[0.0, 1.0e12]` | 非有限回退 `2.0`；有限越界钳制至 `[0.0, 1.0e12]`。 | `InvalidSpringParams2D` |

2. **`SpringJoint2D` 零参数边界与 `rapier2d 0.36.1` `utils::inv(0) == 0` 陷阱拦截**：
   在 `rapier2d 0.36.1`（`motor_model.rs:49-53`）中，`MotorModel::ForceBased` 计算柔度增益 `cfm_gain = inv(dt_s^2 * k + dt_s * c)`；当 $k = 0$ 且 $c = 0$（或 $\Delta t_s(\Delta t_s k + c) \le 10^{-19}$）时，`utils::inv` 返回 **`0.0` 而非 `+Inf`**，导致求解器误将零刚度零阻尼弹簧当作零柔度刚性速度锁死约束（$\dot{d} = 0$）！`solver_map` 按表 1-3 精确拦截：

| 清洗后有效参数边界（子步长 $\Delta t_s = \Delta t / 4$） | 物理力学真值 | 底层 `GenericJoint` 映射动作 |
| :--- | :--- | :--- |
| **`k == 0.0 && c == 0.0`**（或 $\Delta t_s(\Delta t_s k + c) \le 10^{-19}$） | 无弹性力且无阻尼力，$F \equiv 0\text{ N}$。 | 保留活跃句柄，强制调用 `set_motor_max_force(JointAxis::LinX, 0.0)` 使 `impulse_bounds = [0.0, 0.0]`，两端刚体完全自由运动，零警告。 |
| **`k == 0.0 && c > 0.0`**（且 $\Delta t_s c > 10^{-19}$） | 纯粘滞阻尼器（Dashpot），忽略 $L_0$，$F = -c\dot{d}$。 | 写入 `motor_position(LinX, L_0, 0.0, c)`、`MotorModel::ForceBased`、`motor_max_force(LinX, f32::MAX)`；不做重合锚点静态外推微扰。 |
| **`k > 0.0 && c == 0.0`**（且 $\Delta t_s^2 k > 10^{-19}$） | 无物理阻尼胡克弹簧（$\zeta = 0$），仅受后向欧拉隐式数值阻尼缓慢衰减。 | 写入 `motor_position(LinX, L_0, k, 0.0)`、`MotorModel::ForceBased`、`motor_max_force(LinX, f32::MAX)`；$d < 10^{-6}$ 且 $L_0 > 0$ 时启用 §2.4 微扰兜底。 |

---

## 2. 距离约束四工况映射、弹簧阻尼收敛动力学与退化数值防护

### 2.1 主从刚体槽位与 `DistanceJoint2D` 四工况无漏洞映射

1. **主从槽位与冲量符号**：调用 `ImpulseJointSet::insert(body1, body2, data, true)` 时，四类关节统一固定传入 **`body1 = handle_b`（连接基准刚体 $B$，`local_frame1`）** 与 **`body2 = handle_a`（宿主刚体 $A$，`local_frame2`）**。此时求解器 `lin_err = P_A - P_B`，径向单位向量 $\hat{u} = (P_A - P_B)/d$，径向相对速度投影等于 $\dot{d} = \hat{u} \cdot (v_{P_A} - v_{P_B})$（分离为正，接近为负），正冲量 $J > 0$ 为受拉内拽，负冲量 $J < 0$ 为受压外推。
2. **绕过 `limit_linear_coupled` 下界缺失的四工况映射**：
   因 `rapier2d 0.36.1` 的 `RopeJoint`（`limit_linear_coupled`，`joint_constraint_helper.rs:244-262`）含未实现标记 `// FIXME: handle min limit too.`（忽略下界 `limits[0]` 且冲量界固定为 `[0, +∞)`），系统将清洗后满足 $0 \le d_{\min} \le d_{\max} \le 10^6$ 的参数域划分为 **4 个互斥完备工况（R1–R4）**：

| 工况与判定条件 | 底层 `GenericJoint` 精确构造 | 步前更新（`prepare_distance_and_spring_joints_2d`） | 求解器自由度与三区间力学表现 |
| :--- | :--- | :--- | :--- |
| **R1：零距销接**<br/>`d_min == 0.0 && d_max == 0.0` | `locked_axes = LIN_AXES`；`limit_axes = empty`；`motor_axes = empty`；`coupled_axes = empty`；`local_frame1 = Pose::new(a_b_rapier, 0.0)`；`local_frame2 = Pose::new(a_a_rapier, 0.0)`。 | 无需步前更新。 | 正交 $X, Y$ 双轴锁死 $P_A = P_B$，保留绕 $+Z$ 轴 360° 自由旋转，全程无 `1/d` 除法，零奇点。 |
| **R2：单边最大绳长**<br/>`d_min == 0.0 && d_max > 0.0` | `RopeJointBuilder::new(d_max)`（`coupled_axes = LIN_AXES`、`limit_axes = LIN_X`、`limits = [0.0, d_max]`）。 | 无需步前更新。 | $0 \le d \le d_{\max}$ 松弛区冲量精确截断为 `0.0`；$d > d_{\max}$ 施加单向拉力止挡，360° 自由摆动。 |
| **R3：定长刚性连杆**<br/>`d_min > 0.0 && (d_max - d_min) <= 1e-6`（$L = d_{\min}$） | `coupled_axes = LIN_AXES`；`motor_axes = LIN_X`；采用 `MotorModel::AccelerationBased` 匹配硬关节默认软度（$f_n = 10^6\text{ Hz}, \zeta_j = 1.0, \omega_n = 2\pi f_n$）：`target_pos = L`、`target_vel = 0.0`、`stiffness = \omega_n^2`、`damping = 2\omega_n`、`max_force = f32::MAX`。 | 当 $d < 10^{-6}\text{ m}$ 时按 §2.4 注入 $10^{-5}\text{ m}$ 径向微扰；$d \ge 10^{-6}\text{ m}$ 时恢复精确 `a_a_rapier`。 | `erp_inv_dt` 与 `cfm_coeff` 与硬关节代数恒等，`impulse_bounds = [-MAX, +MAX]` 提供对称拉压刚性锁止，两端 360° 自由旋转。 |
| **R4：双边游隙限位器**<br/>`0.0 < d_min` 且 `(d_max - d_min) > 1e-6` | **`coupled_axes = empty`**；`limit_axes = LIN_X`；`limits[0] = [d_min, d_max]`；`local_frame2 = Pose::new(a_a_rapier, 0.0)`；`local_frame1 = Pose::new(a_b_rapier, alpha_1)`。 | 对含未休眠非固定端的关节计算 $\Delta P = P_A - P_B$：若 $d \ge 10^{-6}$ 取 $\psi = \operatorname{atan2}(\Delta P_y, \Delta P_x)$，否则取兜底角 $\psi = \theta_A$；令 $\alpha_1 = \operatorname{wrap\_pi}(\psi - \theta_B)$，当 $|\Delta\alpha_1| > 10^{-7}$ 时 `get_mut(jh, false)` 刷新 `local_frame1`。 | 调用非耦合 `limit_linear`：① $d \le d_{\min}$ 冲量界 `(-∞, 0]` 受压外推（纠偏速度上限 `3.0 m/s`）；② $d_{\min} < d < d_{\max}$ 冲量界 `[0, 0]` 严格零力自由运动；③ $d \ge d_{\max}$ 冲量界 `[0, +∞)` 受拉止挡；去偏松弛阶段 `rhs_wo_bias = 0` 零伪反弹。 |

### 2.2 `SpringJoint2D` 本构模型、有效质量与三模态阻尼比判据

1. **胡克—粘滞阻尼力与广义有效质量**：
   `SpringJoint2D` 采用 `coupled_axes = LIN_AXES` 并在 `JointAxis::LinX` 启用 `MotorModel::ForceBased`（`target_pos = L_0, target_vel = 0.0, stiffness = k, damping = c`）。设质心到世界锚点的力臂为 $r_A = P_A - c_A$、$r_B = P_B - c_B$，二维叉积 $r \times \hat{u} = r_x u_y - r_y u_x$，则径向变化率、作用在宿主 $A$ 锚点 $P_A$ 沿 $+\hat{u}$ 的标量弹簧阻尼力 $F$ 及广义有效质量 $m_{\text{eff}}$ 为：
   $$\dot{d} = \hat{u} \cdot (v_A - v_B) + (r_A \times \hat{u})\,\omega_A - (r_B \times \hat{u})\,\omega_B, \qquad F = -k\,(d - L_0) - c\,\dot{d}$$
   $$m_{\text{eff}}^{-1} = \tilde{m}_A^{-1} + \tilde{m}_B^{-1} + \tilde{I}_A^{-1}\,(r_A \times \hat{u})^2 + \tilde{I}_B^{-1}\,(r_B \times \hat{u})^2, \qquad m_{\text{eff}} = \frac{1}{m_{\text{eff}}^{-1}}$$
   其中 `Fixed`／`KinematicPosition` 刚体满足 $\tilde{m}_K^{-1} = \tilde{I}_K^{-1} = 0$，开启 `lock_rotation` 的动态刚体满足 $\tilde{I}_K^{-1} = 0$。当质量 $m_A$ 中心悬挂于固定支点 $B$ 正下方受竖直重力 $g$ 作用时，静平衡总长为 $d_{\text{eq}} = L_0 + \frac{m_A |g|}{k}$。
2. **阻尼比 $\zeta$ 与三模态收敛判据**：
   当 $k > 0$ 且 $m_{\text{eff}}^{-1} > 0$ 时，定义固有角频率 $\omega_0 = \sqrt{k / m_{\text{eff}}}$、临界阻尼系数 $c_{\text{crit}} = 2\sqrt{m_{\text{eff}} k}$ 及无量纲阻尼比 $\zeta = \frac{c}{2\sqrt{m_{\text{eff}} k}}$，位移偏差 $x(t) = d(t) - d_{\text{eq}}$ 严格划分为三种收敛模态：
   - **欠阻尼振荡收敛（$0 \le \zeta < 1 \iff 0 \le c < 2\sqrt{m_{\text{eff}} k}$）**：特征根为共轭复根 $-\zeta\omega_0 \pm i\omega_0\sqrt{1 - \zeta^2}$，存在跨平衡点 $d_{\text{eq}}$ 的往复超调振荡，$\zeta > 0$ 时振幅按指数包络衰减。
   - **临界阻尼收敛（$\zeta = 1 \iff c = 2\sqrt{m_{\text{eff}} k}$）**：二重负实根 $s_{1,2} = -\omega_0$，实现零超调、不振荡的最快单调回位边界。
   - **过阻尼无超调收敛（$\zeta > 1 \iff c > 2\sqrt{m_{\text{eff}} k}$）**：相异负实根 $-\omega_0(\zeta \mp \sqrt{\zeta^2 - 1}) < 0$，严格单调无超调趋近 $d_{\text{eq}}$，回位速率由慢根主导。

### 2.3 四子步隐式后向欧拉等价性与附加数值阻尼

在默认求解参数（$\Delta t = \frac{1}{60}\text{ s}$，$N_{\text{sub}} = 4$，$\Delta t_s = \frac{1}{240}\text{ s}$）下，代入 `MotorModel::ForceBased` 系数 $\text{erp\_inv\_dt} = \frac{k}{\Delta t_s k + c}$ 与 $\gamma = \frac{1}{\Delta t_s^2 k + \Delta t_s c}$，单子步速度—位置更新严格等价于**一阶隐式（后向）欧拉格式**：
$$m_{\text{eff}}\,\frac{\dot{d}^{+} - \dot{d}^{-}}{\Delta t_s} = -k\,(d^{+} - L_0) - c\,\dot{d}^{+}, \qquad d^{+} = d^{-} + \Delta t_s\,\dot{d}^{+}$$

- **无条件 L-稳定与模态保真**：子步逆特征方程判别式为 $\Delta_\mu = 4(\omega_0 \Delta t_s)^2(\zeta^2 - 1)$，在 $\zeta < 1 / = 1 / > 1$ 处严格保持三模态定性分界，且对任意高刚度 $k > 0$ 谱半径恒 $< 1$，绝不发生显式欧拉能量爆炸。
- **隐式数值阻尼修正**：欠阻尼区每完整固定步（4 子步）幅值传递模长为 $|\lambda_{\text{step}}| = \big(1 + 2\zeta\omega_0\Delta t_s + (\omega_0\Delta t_s)^2\big)^{-2}$，等效附加一阶数值阻尼比 $\zeta_{\text{num}} \approx \frac{\omega_0 \Delta t_s}{2} = \frac{\Delta t}{8}\sqrt{k / m_{\text{eff}}}$，离散总有效阻尼比 $\zeta_{\text{eff}} \approx \zeta + \zeta_{\text{num}}$（第 5 章真值表直接采用 4 子步精确离散解）。

### 2.4 重合世界锚点（$\|P_A - P_B\|_2 < 10^{-6}\text{ m}$）与极端退化防护

当 $d = \|P_A - P_B\|_2 < \varepsilon_{\text{coincident}} = 1.0 \times 10^{-6}\text{ m}$ 时，`motor_linear_coupled` 中 `simd_inv(0.0) == 0.0` 会使雅可比归零导致受压弹簧或定长杆永久卡死在重合点。系统统一定义重合区确定性兜底径向单位向量为**宿主刚体 $A$ 的世界 $+X$ 轴**：
$$\hat{u}_{\text{fallback}} = (\cos\theta_A,\; \sin\theta_A), \qquad \delta_{\text{perturb}} = 1.0 \times 10^{-5}\text{ m}$$

1. **有源受压弹簧（$L_0 > 0, k > 0$）与距离关节 R3（$L > 0$）**：在步前阶段保持 ECS 作者 `local_anchor_a` 不变，仅将底层 `GenericJoint.local_anchor2` 临时置为 $\tilde{a}_A^{\text{rapier}} = a_A^{\text{rapier}} + (\delta_{\text{perturb}}, 0)^T - R(-\theta_A)(P_A - P_B)$，使求解器读取到 $\tilde{P}_A - P_B = \delta_{\text{perturb}}\hat{u}_{\text{fallback}}$ 并沿 $+\hat{u}_{\text{fallback}}$ 稳定推开；一旦后续步 $d \ge 10^{-6}\text{ m}$，同拍将 `local_anchor2` 恢复为精确 $a_A^{\text{rapier}}$。
2. **距离关节 R4（$0 < d_{\min} < d_{\max}$）**：步前直接取兜底角 $\psi = \theta_A$ 更新 `local_frame1`，`limit_linear` 沿 $+\hat{u}_{\text{fallback}}$ 立即外推至 $d_{\min}$。
3. **零原长／零刚度弹簧（$L_0 = 0$ 或 $k = 0$）及距离关节 R1／R2（$d_{\min} = 0$）**：严禁注入外推微扰，确保平衡态或松弛态在 $d = 0$ 处零抖动。
4. **双非动态刚体与无碰撞体零质量刚体**：正常保留活跃句柄以维持 `joint_count()` 一致；此时 $m_{\text{eff}}^{-1} = 0$，求解器 `simd_inv(0.0 + cfm_gain)` 有限且速度增量为零，绝不产生 `NaN`。

---

## 3. 固定步管线、刚体移除解绑、Play／Stop 恢复与脚本契约

### 3.1 `Stage::FixedUpdate` 八步确定性管线与零步同步

`Stage::FixedUpdate` 中 `script_fixed_update_system` 先于物理步运行，随后 `PhysicsWorld2D` 在每个固定子步（默认 `fixed_dt = 1.0 / 60.0 s`）按以下 8 步顺序执行：

1. **`cleanup_removed_or_inactive_2d`**：先移除失效关节句柄并唤醒存活非固定刚体，再清理失活／已销毁刚体与碰撞体、补发 `Exit` 事件并回收已销毁实体的诊断条目；
2. **`sync_bodies_and_colliders_2d`**：按 `(HierarchyOrder, bits)` 升序同步活跃 `RigidBody2D`、`Collider2D` 与 `TilemapCollider2D`；
3. **`sync_joints_2d`**：按 `(HierarchyOrder(entity_a), entity_a.to_bits(), JointKind2D)` 升序即时插入、原地热更新或移除四类 2D 关节（严禁经 `Commands` 延迟一帧）；
4. **`push_transforms_to_physics_2d`**：推进 `KinematicPosition` 目标位姿与外部显式变换瞬移；
5. **`prepare_distance_and_spring_joints_2d`**：从 `rigid_body_set` 读取步骤 4 更新后的最新位姿，对含未休眠非固定端的活跃 R3／R4 距离关节与弹簧关节执行径向角 $\alpha_1$ 对齐与重合微扰切换；
6. **`step_rapier_2d`**：重分类变更传感器后执行单次 `physics_pipeline.step(...)`；
7. **`collect_events_2d`**：按确定性全序输出碰撞与传感器事件；
8. **`writeback_dynamic_transforms_2d`**：按树深度由浅入深写回非休眠非固定刚体 `LocalTransform`（保持局部 `Z` 与 `scale` 不变）。

调用零步同步入口 `synchronize_physics(world, None)` 时依次执行步骤 `1 -> 2 -> 3 -> 4(None) -> 5` 与 `refresh_queries()`，确保场景加载与 `Enter Play` 第 `0` 帧（`F0`）即可读取准确的 `joint_count()`、句柄与实时锚点距离。

### 3.2 运行时句柄、原地热更新与 `PhysicsWorld2D` 查询接口

1. **原地热更新与双端唤醒**：当 `(body_b, body_a)` 未变且仅锚点、`collide_connected`、距离范围（含 R1–R4 工况切换）或弹簧参数变化超出 `1e-6` 时，`sync_joints_2d` 调用 `impulse_joint_set.get_mut(jh, true)` 原地更新 `joint.data`（**不销毁重建 `ImpulseJointHandle`**），并对两端存活非固定刚体显式调用 `wake_up(true)`。当目标改绑 $B_1 \to B_2$ 时先移除旧句柄并唤醒旧配对，再同子步创建新句柄；当运行期切换 `RigidBody2D.kind` 重建刚体句柄时，同子步无缝重连关节句柄并保留 `locked_distance`。
2. **`PhysicsWorld2D` 公开只读查询方法**（与 `fixed_joint_handle`、`hinge_joint_handle`、`joint_count` 并列）：
   - `pub fn distance_joint_handle(&self, entity: Entity) -> Option<ImpulseJointHandle>`
   - `pub fn spring_joint_handle(&self, entity: Entity) -> Option<ImpulseJointHandle>`
   - `pub fn joint_anchor_distance_2d(&self, entity: Entity, kind: JointKind2D) -> Option<f32>`：返回活跃关节实时 $\|P_A - P_B\|_2$；
   - `pub fn joint_radial_speed_2d(&self, entity: Entity, kind: JointKind2D) -> Option<f32>`：利用 `RigidBody::velocity_at_point` 计算 $\hat{u} \cdot (v_{P_A} - v_{P_B})$（当 $d \le 10^{-6}$ 时固定返回 `Some(0.0)`）；
   - `pub fn spring_joint_force_2d(&self, entity: Entity) -> Option<f32>`：返回上一固定步末子步求解的径向弹簧力 $-\text{motors}[0].\text{impulse} / \Delta t_s$（`F0` 返回 `Some(0.0)`）。

### 3.3 刚体失效／移除清理矩阵与 `collide_connected` 协同

`DistanceJoint2D` 与 `SpringJoint2D` 完整继承 [physics-2d-joints.md](physics-2d-joints.md) §3.3 的八分支即时清理契约：
- **关节禁用（`enabled = false`）或改为空绑定（`Unassigned`）**：当步移除句柄并清理双向映射，强制调用存活非固定端 $A, B$ 的 `wake_up(true)`，零错误告警。
- **自连接（`Entity(A)`）**：拒绝注册（或移除旧句柄），唤醒 $A$，记 `1` 次去重 `JointSelfConnection`。
- **目标刚体实体 $B$ 被销毁（`despawn(B)` 或加载即为 `Missing(stable_id)`）**：当步清理 `ImpulseJointSet` 与双向映射表（**零悬垂句柄**，`distance_joint_handle(A) == None`、`spring_joint_handle(A) == None`），将组件 `connected_body` 更新为 **`RuntimeBodyBinding::Missing(stable_id)`**，记 `1` 次去重 `JointConnectedBodyMissing`，并**强制调用宿主刚体 $A$ 的 `wake_up(true)`** 使其同子步受重力下落。
- **目标实体 $B$ 存活但失活／缺刚体／刚体禁用**：当步移除句柄并唤醒 $A$，**保留 `Entity { entity: B, stable_id }` 不覆盖为 `Missing`**（缺刚体记 `JointConnectedBodyNoRigidBody`），待 $B$ 恢复后同子步自动重连。
- **宿主实体 $A$ 销毁／失活／移除关节组件或任一端退化缩放（$< 10^{-4}$）**：先移除关联关节句柄再移除刚体 $A$，强制唤醒存活对端非固定刚体（退化缩放记 `DegenerateJointScale`）。
- **`collide_connected` 多关节仲裁与 `CollisionExit2D` 补发**：无序刚体对 $\{A, B\}$ 仅当其间全部活跃关节均满足 `collide_connected == true` 时才允许实心接触；一旦任一活跃关节在运行期将 `collide_connected` 由 `true` 切为 `false`（或新激活一个 `collide_connected == false` 的关节连接已交叠刚体对），`sync_joints_2d` 当步调用 `overlaps.remove_solid_entity_pair` 清除实心交叠边并补发 **`1` 条确定性 `CollisionExit2D`**；`is_sensor == true` 触发器事件始终不受屏蔽。

### 3.4 Editor `Play / Pause / Step / Stop` 恢复契约

1. **`Enter Play`**：提交输入框草稿并取消未完成的 Scene 手柄拖拽（不入栈、不改脏标），捕获完整 `edit_snapshot`（含四类 2D 关节、`stable_id`、撤销栈与 `pre_play_dirty`），重置 `PhysicsWorld2D` 与 `Time = 0.0`，并在 `begin_play_session` 前执行 `F0` 零步同步。
2. **`Pause` 与 `Step`**：`Pause` 态冻结 `ImpulseJointSet` 句柄、累积冲量、`locked_distance` 与刚体速度；每次 `Step` 精确推进 `1` 个 `1.0 / 60.0 s` 固定步。
3. **`Exit Play (Stop)`**：先逆序执行脚本 `onDisable -> onDestroy` 并销毁运行期 `QuickJsVm`，再调用 `reset_physics_2d` 清空全部运行期句柄、碰撞对与诊断集；从 `edit_snapshot` 100% 复活运行期被 `despawn` 的目标刚体 $B$、恢复降级为 `Missing(stable_id)` 的关节绑定及脚本改写的全部关节参数，执行零步同步刷新 Scene Gizmo，调用 `rebind_scene_entities` 重绑撤销栈并还原 `scene_dirty = pre_play_dirty`。

### 3.5 QuickJS 零 `serde_json` 受控读写接口契约

在回调 `ctx` 与全局 `ME` 上同步暴露以下 12 个方法（`ctx` 读取省略 `target` 时默认取 `ctx.entity`，写入支持 `(target, val)` 与 `(val)` 简写）：

| JS 接口签名 | 读写语义、返回值与预校验异常契约 |
| :--- | :--- |
| `ctx.getDistanceJoint2D(target?)` | 即时只读查询；未挂载返回 `null`，已挂载返回冻结对象 `{ enabled, connectedEntity, collideConnected, autoConfigureDistance, maxDistanceOnly, localAnchorA: [x, y], localAnchorB: [x, y], minDistance, maxDistance, currentDistance, currentRadialSpeed, isActive }`（未激活时两项实时遥测为 `null`）。 |
| `ctx.setDistanceJointEnabled(target, enabled)` | 缓冲写布尔值（非布尔抛 `TypeError`）。 |
| `ctx.setDistanceJointConnectedBody(target, bodyOrNull)` | 缓冲写目标实体或 `null`；传入 `target` 自身立即抛 `RangeError("self-connected joint")`。 |
| `ctx.setDistanceJointCollideConnected(target, collide)` | 缓冲写布尔值（非布尔抛 `TypeError`）。 |
| `ctx.setDistanceJointAnchors(target, { localAnchorA, localAnchorB, autoConfigureDistance? })` | 缓冲写二维有限坐标数组；含 `NaN / ±Inf` 立即抛 `RangeError("non-finite joint anchor")`。 |
| `ctx.setDistanceJointRange(target, { minDistance, maxDistance, maxDistanceOnly? })` | 缓冲写距离范围；要求 `minDistance`、`maxDistance` 均为有限非负数，且当 `!maxDistanceOnly` 时满足 `minDistance <= maxDistance`（上限 `1.0e6`），否则立即抛 `RangeError("invalid distance joint range")`；提交时置 `auto_configure_distance = false`。 |
| `ctx.getSpringJoint2D(target?)` | 即时只读查询；未挂载返回 `null`，已挂载返回冻结对象 `{ enabled, connectedEntity, collideConnected, autoConfigureDistance, localAnchorA: [x, y], localAnchorB: [x, y], restLength, stiffness, damping, currentDistance, currentRadialSpeed, currentForce, isActive }`。 |
| `ctx.setSpringJointEnabled(target, enabled)` | 缓冲写布尔值（非布尔抛 `TypeError`）。 |
| `ctx.setSpringJointConnectedBody(target, bodyOrNull)` | 缓冲写目标实体或 `null`；自连接立即抛 `RangeError("self-connected joint")`。 |
| `ctx.setSpringJointCollideConnected(target, collide)` | 缓冲写布尔值（非布尔抛 `TypeError`）。 |
| `ctx.setSpringJointAnchors(target, { localAnchorA, localAnchorB, autoConfigureDistance? })` | 缓冲写二维有限坐标数组；非有限坐标立即抛 `RangeError("non-finite joint anchor")`。 |
| `ctx.setSpringJointParams(target, { restLength, stiffness, damping })` | 缓冲写弹簧参数；要求三项均为有限非负数（`restLength <= 1.0e6`、`stiffness / damping <= 1.0e12`），违反任一条件立即抛 `RangeError("invalid spring joint params")`；提交时置 `auto_configure_distance = false`。 |

**原子回滚防脏写铁律**：任一写入预校验抛出 `TypeError / RangeError` 时，宿主当即锁存 `invocation.invalid = Some(...)`。即使脚本内部使用 `try / catch` 吞掉异常，回调返回时宿主仍丢弃当次整条 `Invocation.ops` 暂存队列并将该脚本槽隔离为 `Faulted(RuntimeException)`，确保 `World` 零半途脏写。

---

## 4. 场景持久化、旧档兼容与编辑器交互契约

### 4.1 `EntityRecord` 增量归档结构与零新增行保证

`crates/me-scene/src/format.rs` 在 `EntityRecord` 末尾追加两个可选字段：

```rust
#[serde(default, skip_serializing_if = "Option::is_none")]
pub distance_joint_2d: Option<SerializedDistanceJoint2D>,
#[serde(default, skip_serializing_if = "Option::is_none")]
pub spring_joint_2d: Option<SerializedSpringJoint2D>,
```

- **未挂载实体零新增行**：所有 `distance_joint_2d == None && spring_joint_2d == None` 的实体在 `.mscene.ron` 中保持 **0 新增行**。
- **浮点数位级确定性**：保存前统一将关节锚点、距离、原长、刚度与阻尼中的 `-0.0` 规范化为 `+0.0`。

### 4.2 参数化升版协议（`N -> N + 1`）与历史旧档零回归

1. **按合入基线单调升版**：设合入主干前一刻 `SCENE_SCHEMA_VERSION` 为 `N`（当前仓库基线 `N = 18`、`MSCENE18`；若与前置固定／铰链关节分步合入则承接前置版本 `N`）。若独立合入则将 `SCENE_SCHEMA_VERSION` 递增为 `N + 1`、二进制写出魔数更新为 `b"MSCENE{N+1:02}"`，并在 `crates/me-scene/src/format/legacy/v{N}.rs` 冻结 `SceneV{N}`／`EntityV{N}` 二进制 `rkyv` 解码器；若四类 2D 关节同批原子合入则仅递增一次 `N -> N + 1`。
2. **双阶段解析与悬空归一化**：`upgrade_scene`／`upgrade_prefab` 兼容读取 `schema_version = 2..=SCENE_SCHEMA_VERSION` 的全部历史 RON 与 `MSCENE03..=MSCENE{N:02}` 二进制归档（新字段缺省补 `None`）；若归档内关节 `connected_body` 为 `Entity(id)` 但 `id` 不在存活实体集内，统一归一化为 `Missing(id)`（严禁擦除为 `Unassigned`）。`spawn_prepared_records` 在第 2 阶段解析跨实体刚体引用，100% 支持前向引用。
3. **只读打开零写盘铁律**：在 `me-editor` 只读打开任意历史场景或执行无编辑 `Play -> Stop` 时，`scene_dirty == false`、撤销栈为空、磁盘 `.mscene.ron / .bin / .prefab.ron / .meta` 字节 SHA-256 保持 100% 不变。

### 4.3 创建菜单、Inspector 表单与 Scene 2D 纯几何线框契约

1. **创建入口**：`Component > Physics 2D` 与 `+ Add Component > Physics 2D` 新增 `Distance Joint 2D`（`P2Add_DistanceJoint2D`）与 `Spring Joint 2D`（`P2Add_SpringJoint2D`）；选中无刚体实体挂载时，在**同一笔 `TransactionBatch`** 内自动补挂默认 `RigidBody2D::Dynamic`，单次 `Ctrl+Z` 同步撤除。
2. **Inspector 折叠面板与 `200 px` 窄栏适配**：
   - `P2FoldDistanceJoint` 与 `P2FoldSpringJoint` 提供 `Enabled`、`Connected Body` 拾取／定位／清除（自动排除自身 $A$）、`Collide Connected`、双轴局部锚点、`Auto Configure Distance`（关闭时提供 `[Snap Distance]`／`[Snap Rest Length]` 单事务采样钮）及专属数值框；`!max_distance_only && min > max` 时展示琥珀告警与 `[Swap Min/Max]` 一键修复钮；Play 态切为只读并展示实时距离／受力遥测。
   - 当 Inspector 宽度 `< 220 px`（含 `200 px` 极窄栏）时，双轴锚点自动拆分为上下两行独立输入框，操作按钮切为全宽单列，零横向裁切。
3. **Scene 2D 纯几何线框与视口隔离红线**：
   - 轴向单位基向量统一取 $\hat{u} = \Delta P / d$（$d \ge 10^{-5}$）或兜底 $\hat{u}_{\text{fallback}} = (\cos\theta_A, \sin\theta_A)$（$d < 10^{-5}$），法向 $\hat{n} = (-u_y, u_x)$。
   - **`DistanceJoint2D` 线框**：绘制骨架线、行程标尺段 $S_{\min} \to S_{\max}$（`#57E389CC`）、以 $P_B$ 为圆心的外扩止挡圆弧 $r_{\max}$（`#38BDF8E6`）与内缩止挡圆弧 $r_{\min}$（`#F5A524E6`，仅 `!max_distance_only && r_min >= 1e-4 && |r_max - r_min| > 1e-4`）、越界告警虚线，以及 Edit 态专属拖拽手柄 `P2Handle_DistAnchorA/B/Max/Min`。
   - **`SpringJoint2D` 线框**：当 $d \ge 10^{-4}$ 时绘制 8 匝（20 顶点，首尾各 $10\%$ 引线、屏幕恒定半幅 `7.0 px`）锯齿折线波纹 `scene_view::spring_coil`（平衡亮青 `#38BDF8E6`、拉伸暖橙 `#FB923CE6`、压缩翠绿 `#57E389E6`、零刚度／禁用灰虚线 `#7F879680`）及原长刻度线 $R_0 = P_B + L_0\hat{u}$；$d < 10^{-4}$ 时退化为围绕 $P_A$ 的 `10 px` 半径静止圆环防 `NaN`；Edit 态暴露 `P2Handle_SpringAnchorA/B/Rest`。
   - **零泄漏铁律**：全部关节线框与手柄仅挂载于 Editor `Scene · 2D` 覆盖层（强制 `corner_radius: 0.0`），**严禁混入 `Game` 视口、`Scene · 3D` 或独立 `me-player`**。

### 4.4 单事务 `Undo / Redo`、Prefab 覆盖与子树复制重绑

- **单事务合并与删除重连**：Scene 手柄拖拽或滑条连续拖动在 `PointerMove` 期仅实时预览，松手合并提交 `1` 条 `TransactionBatch`（`Esc`／失焦还原快照且 `0` 入栈）。删除目标刚体 $B$ 时将引用关节置为 `Missing(stable_id)`，`Ctrl+Z` 复活 $B$ 时自动重连为有效 `Entity` 并刷新 `TransactionLog` 句柄。
- **Prefab 覆盖与子树复制粘贴**：注册组件级键 `"distance_joint_2d"`、`"spring_joint_2d"` 及各自 `9` 个叶子字段键（共 `18` 项）；子树内部闭合引用在多实例生成、`RevertPrefab*` 与 `PasteSubtree` 时自动重映射至新实例内部配对刚体 $B'$（平移闭合实例根保持 `0` 伪覆盖）；跨世界粘贴外部引用安全降级为 `Missing(stable_id)`。

---

## 5. 双端固定步验收夹具、`60 Hz` 真值表与后台验证规程

### 5.1 原创确定性夹具（`assets/physics-2d-distance-spring/`）

实现提交提供 `assets/physics-2d-distance-spring/scenes/{Main.mscene.ron, DegenerateAndRemoval.mscene.ron}` 及配对 `.meta` 侧车（纯色内置 `Sprite` 矩形，零外部位图依赖）。两场景共用 `gravity = (0.0, -10.0)`、`fixed_dt = 1.0 / 60.0 s`（4 子步 $\Delta t_s = 1 / 240\text{ s}$），正交相机位于 `(0.0, 1.0, 10.0)`、`orthographic_size = 8.0`（在 `1280×720` 与 `1024×768` 下完整包络全部工位零裁切）；所有动态测试重锤统一采用 `scale = (1, 1, 1)`、`Cuboid(0.5, 0.5)`、`density = 1.0`，使刚体质量精确等于 **`1.0000000_f32 kg`**，且关节显式设 `auto_configure_distance: false`：

| 场景与工位 | 实体与 `stable_id` | 初始世界坐标与刚体参数（重锤均为 `m = 1.0 kg`） | 关节配置 | 核心验收点 |
| :--- | :--- | :--- | :--- | :--- |
| **`Main` · D1**<br/>定长连杆摆 | `D1_Pivot` (`#10`)<br/>`D1_Rod_Bob` (`#11`) | `#10`：`(-7.5, 3.5)` `Fixed`；<br/>`#11`：`(-5.5, 3.5)` `Dynamic`，`damping=(0, 0.05)`，`lock_rotation=false`。 | `DistanceJoint2D`（R3）：连 `#10`，`min = max = 2.0`，双端锚点 `(0, 0)`。 | 大角度圆周摆动及底部 `30 N` 离心拉力下 `F0..F120` 杆长 $2.00 \pm 0.02\text{ m}$ 守恒。 |
| **`Main` · D2A**<br/>双边距离区间 | `D2A_Anchor` (`#20`)<br/>`D2A_Bilateral_Bob` (`#21`) | `#20`：`(-3.6, 4.0)` `Fixed`；<br/>`#21`：`(-3.6, 3.3)`（$d_0 = 0.70 < 1.0$），`vy0 = +2.0`，`lock_rotation=true`。 | `DistanceJoint2D`（R4）：连 `#20`，`max_distance_only = false`，`[1.0, 2.5]`。 | 串行验证 `< 1.0 m` 外推、`F6` 达 `1.0 m`、`(1.0, 2.5) m` `-10 m/s²` 自由落体及 `2.5 m` 上界零反弹拉住。 |
| **`Main` · D2B**<br/>单边最大绳长 | `D2B_Anchor` (`#22`)<br/>`D2B_Rope_Bob` (`#23`) | `#22`：`(-1.8, 4.0)` `Fixed`；<br/>`#23`：`(-1.8, 3.3)`，`vy0 = +2.0`（与 `#21` 同初值），`lock_rotation=true`。 | `DistanceJoint2D`（R2）：连 `#22`，`max_distance_only = true`，`min = 1.0, max = 2.5`。 | 对照验证忽略下界允许上冲至 `d = 0.5177 m < 1.0 m`，回落至 `2.5 m` 精确拉住。 |
| **`Main` · S1**<br/>欠阻尼振荡 | `S1_Anchor` (`#30`)<br/>`S1_Underdamped_Bob` (`#31`) | `#30`：`(0.6, 4.0)` `Fixed`；<br/>`#31`：`(0.6, 2.0)`（$d_0 = 2.0$ 静止释放），`linear_damping = 0`，`lock_rotation=true`。 | `SpringJoint2D`：连 `#30`，`rest_length = 2.0, stiffness = 40.0, damping = 1.0`（$\zeta \approx 0.0791$）。 | 验证平衡点 $d_{\text{eq}} = 2.25\text{ m}$、跨平衡点上下往复超调与半周期振幅严格衰减。 |
| **`Main` · S2**<br/>过阻尼收敛 | `S2_Anchor` (`#40`)<br/>`S2_Overdamped_Bob` (`#41`) | `#40`：`(3.0, 4.0)` `Fixed`；<br/>`#41`：`(3.0, 2.0)`（与 `#31` 同初值），`linear_damping = 0`，`lock_rotation=true`。 | `SpringJoint2D`：连 `#40`，`rest_length = 2.0, stiffness = 40.0, damping = 16.0`（$\zeta \approx 1.2649$）。 | 验证全程单调无超调（$\max d < 2.25\text{ m}$）并在 `F60..F120` 平滑收敛于 $2.25 \pm 0.02\text{ m}$。 |
| **`Main` · R1**<br/>移除支点脱离 | `R1_Removable_Anchor` (`#50`)<br/>`R1_Drop_Bob` (`#51`)<br/>`R1_Catch_Sensor` (`#52`)<br/>`R1_Safety_Floor` (`#53`) | `#50`：`(6.0, 4.5)` `Fixed`；`#51`：`(6.0, 2.5)` `can_sleep=true`；<br/>`#52`：`(6.0, 0.5)` `Cuboid(0.9, 0.35)` `is_sensor=true`；<br/>`#53`：`(6.0, -3.0)` `Cuboid(1.2, 0.25)` `Fixed`。 | `#51` 挂 `DistanceJoint2D`（R3）：连 `#50`，`min = max = 2.0`。 | 无干预保持 `y = 2.50 m`；Editor 在 `F30` 步末 `despawn(#50)` 后唤醒下落，穿过传感器 `#52` 并停于承接台 `#53`（`y = -2.25 m`）。 |
| **`Degenerate`**<br/>四工位退化与预移除 | `E1A` (`#60/#61/#62`, `X=-4.0`)<br/>`E1B` (`#70/#71`, `X=0.0`)<br/>`E1C` (`#80/#81`, `X=+3.5`)<br/>`R1_Missing` (`#51/#52/#53`, `X=+6.0`) | `E1A/E1B/E1C` 两端初始世界坐标均完全重合（$d_0 = 0.0\text{ m}$）；`R1_Missing` 不含 `#50`，`#51` 位于 `(6.0, 2.5)`。 | • `E1A`：弹簧 `L0=2, k=0, c=0`<br/>• `E1B`：弹簧 `L0=2, k=40, c=16`<br/>• `E1C`：同实体并存 R1 `(0,0)` + 纯阻尼器 `(L0=0, k=0, c=5)`<br/>• `R1_Missing`：`Missing(50)` | 零脚本并发验证：`E1A` 不锁死自由落体、`E1B` 微扰沿 $+X$ 脱离奇点、`E1C` 零距双关节零抖动、`R1_Missing` 单次告警自由下落命中传感器。 |

### 5.2 七采样点 `60 Hz` 数值真值表与三级容差带

对于 `S1` 与 `S2`（$m = 1.0\text{ kg}, L_0 = 2.0\text{ m}, k = 40.0\text{ N/m}, |g| = 10.0\text{ m/s}^2$），静平衡总长精确为 $d_{\text{eq}} = 2.0 + \frac{10.0}{40.0} = 2.25000\text{ m}$（平衡纵坐标 $y_{\text{eq}} = 1.75000\text{ m}$），临界阻尼 $c_{\text{crit}} = 2\sqrt{40} \approx 12.64911\text{ N}\cdot\text{s/m}$。表 5-1 与表 5-2 给出 4 子步离散求解精确基准真值（$\Delta d_{\text{eq}} = d - 2.25\text{ m}$）：

**表 5-1：`Main.mscene.ron` 七采样点 `60 Hz` 精确数值真值表（初始 `joint_count() == 6`）**

| 帧与时间 | D1 定长摆 `d(F)` 与 `(x, y)` | D2A 双边 `[1.0, 2.5]` `d, y, vy` | D2B 单边绳索 `max=2.5` `d, y, vy` | S1 欠阻尼 (`c=1.0`) `d` (`Δd_eq`), `rd` | S2 过阻尼 (`c=16.0`) `d` (`Δd_eq`), `rd` | R1 无干预 `y` ／ `despawn@F30` `y, vy` |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`F0`** (`0.00 s`) | `2.00000 m`<br/>`(-5.5000, 3.5000)` | `0.70000 m`<br/>`3.3000, +2.0000` | `0.70000 m`<br/>`3.3000, +2.0000` | `2.00000 m` (`-0.25000`)<br/>`rd = 0.0000` | `2.00000 m` (`-0.25000`)<br/>`rd = 0.0000` | 无干预：`2.5000`<br/>剧本：`2.5000, 0.0000` |
| **`F15`** (`0.25 s`) | `2.00003 m`<br/>`(-5.5251, 3.1839)` | `1.25937 m`<br/>`2.7406, -2.4583` | **`0.51771 m`** (`<1.0`)<br/>`3.4823, -0.5000` | `2.23324 m` (`-0.01676`)<br/>`rd = +1.3714` | `2.10108 m` (`-0.14892`)<br/>`rd = +0.4283` | 无干预：`2.5000`<br/>剧本：`2.5000, 0.0000` |
| **`F30`** (`0.50 s`) | `2.00010 m`<br/>`(-5.8745, 2.3346)` | `2.19167 m`<br/>`1.8083, -4.9583` | `0.96042 m`<br/>`3.0396, -3.0000` | **`2.43694 m`** (**`+0.18694` 峰**)<br/>`rd = -0.0042` | `2.17963 m` (`-0.07037`)<br/>`rd = +0.2168` | 无干预：`2.5000`<br/>剧本：`2.5000`（步末销毁 `#50`） |
| **`F45`** (`0.75 s`) | `2.00017 m`<br/>`(-7.0194, 1.5584)` | **`2.50000 m`**（上界止挡）<br/>`1.5000, 0.0000` | `2.02813 m`<br/>`1.9719, -5.5000` | `2.26196 m` (`+0.01196`)<br/>`rd = -1.0251` | `2.21737 m` (`-0.03263`)<br/>`rd = +0.1011` | 无干预：`2.5000`<br/>剧本：**`2.1823, -2.5000`** |
| **`F60`** (`1.00 s`) | `2.00015 m`<br/>`(-8.5169, 1.7777)` | **`2.50000 m`**<br/>`1.5000, 0.0000` | **`2.50000 m`**（绳长拉住）<br/>`1.5000, 0.0000` | **`2.11022 m`** (**`-0.13978` 谷**)<br/>`rd = +0.0062` | **`2.23489 m`** (`-0.01511`)<br/>`rd = +0.0468` | 无干预：`2.5000`<br/>剧本：**`1.2396, -5.0000`**（`F59` 已触发传感器） |
| **`F90`** (`1.50 s`) | `2.00001 m`<br/>`(-9.4963, 3.3779)` | **`2.50000 m`**<br/>`1.5000, 0.0000` | **`2.50000 m`**<br/>`1.5000, 0.0000` | **`2.35452 m`** (**`+0.10452` 次峰**)<br/>`rd = -0.0070` | **`2.24676 m`** (`-0.00324`)<br/>`rd = +0.0100` | 无干预：`2.5000`<br/>剧本：`-2.3278, 0.0000`（触台稳定中） |
| **`F120`** (`2.00 s`) | `2.00005 m`<br/>`(-9.4140, 2.9196)` | **`2.50000 m`**<br/>`1.5000, 0.0000` | **`2.50000 m`**<br/>`1.5000, 0.0000` | **`2.17185 m`** (**`-0.07815` 次谷**)<br/>`rd = +0.0070` | **`2.24931 m`** (`-0.00069`)<br/>`rd = +0.0022` | 无干预：`2.5000`<br/>剧本：**`-2.2500, 0.0000`**（台面静止） |

**表 5-2：`DegenerateAndRemoval.mscene.ron` 真值表（初始 `joint_count() == 4`）**

| 帧与时间 | E1A 重合＋`k=0, c=0` `(x, y)` | E1B 重合＋`k=40, c=16` `(x, y)` 与 `d` | E1C 零距销接＋阻尼器 `d` | R1_Missing (`Missing(50)`) `y` 与传感器 |
| :--- | :--- | :--- | :--- | :--- |
| **`F0`** (`0.00 s`) | `(-4.0000, 4.0000)` | `(0.0000, 4.0000)`，`d = 0.00000 m` | `0.00000 m` | `2.5000 m`（记 `1` 条 `JointConnectedBodyMissing`） |
| **`F15`** (`0.25 s`) | `(-4.0000, 3.6823)` | `(0.7078, 3.5222)`，`d = 0.85396 m` | `0.00000 m` | `2.1823 m`（未交叠） |
| **`F30`** (`0.50 s`) | `(-4.0000, 2.7396)` | `(0.9836, 2.7897)`，`d = 1.55958 m` | `0.00000 m` | `1.2396 m`（**第 `29` 步 `y=1.3219` 已首次触发 `TriggerEnter2D`**，累计 `1` 次） |
| **`F60`** (`1.00 s`) | `(-4.0000, -1.0208)` | `(0.0137, 1.8454)`，`d = 2.15465 m` | `0.00000 m` | `-2.3278 m`（已穿出传感器触发 `TriggerExit2D` 并触台） |
| **`F120`** (`2.00 s`) | `(-4.0000, -2.2500)` | `(-1.0863, 2.0508)`，`d = 2.23147 m` | `0.00000 m` | `-2.2500 m`（承接台面静止，全程零 `NaN`） |

**三级量化断言容差带**：
- **T1（双端对齐级）**：同一构建下 Editor Play 与 `me-player` 在 `F0..F120` 的位置与锚点距离差 `<= 1.0e-5 m`，句柄计数与传感器触发帧号完全相等（容差 `0`）。
- **T2（求解器紧容差级）**：采样帧实测距离与表 5-1／5-2 差值 `<= 0.005 m`；`D2A` 在 `F >= 6` 恒满足 $d \ge 0.999\text{ m}$；松弛区自由落体平均加速度与 `-10.0 m/s²` 差值 `<= 0.01 m/s²`。
- **T3（物理规格包络级）**：① `D1` 全程 $d \in [1.98, 2.02]\text{ m}$；② `S1` 满足 $d(30) > 2.40 > 2.25 > 2.15 > d(60)$ 且半周期偏差 $|d(0)-2.25| > |d(30)-2.25| > |d(60)-2.25| > |d(90)-2.25| > |d(120)-2.25|$ 严格单调衰减；③ `S2` 全程单调递增无超调（$\max d \le 2.2505\text{ m}$）且 `F60..F120` 保持在 $2.25 \pm 0.02\text{ m}$。

### 5.3 双端无窗口验证规程与零残留清理契约

1. **Editor 自动验收入口 `--nographics --verify-physics-2d-distance-spring <out_dir>`**：在隔离临时副本中依次断言以下 10 项并返回退出码 `0`：
   - `(1)` 菜单挂载自动补齐 `RigidBody2D` 及单次 `Undo` 同步移除；
   - `(2)` 镜像父级缩放 `(-2.0, 1.5, 1.0)` 下 Scene 手柄与物理锚点对齐（`<= 1e-5`）、手柄拖拽单事务撤销及 `Game` 视口零 Gizmo 泄漏；
   - `(3)` `.mscene.ron`／`.mscene.bin` 保存重开往返、`.meta` SHA-256 不变及未挂载实体零新增行；
   - `(4)` `Main.mscene.ron` 六工位 `F0..F120` 真值与 `F30` `despawn(#50)` 动态解绑唤醒、第 `59` 步触发 `TriggerEnter2D`（至 `F60` 累计 `1` 次）；
   - `(5)` `DegenerateAndRemoval.mscene.ron` 四工位 `F0..F120` 零锁死、微扰脱离、零 `NaN` 与第 `29` 步触发 `TriggerEnter2D`；
   - `(6)` `collide_connected: true -> false` 热切换同子步补发 `1` 条 `CollisionExit2D`；
   - `(7)` QuickJS 12 个接口正常原地热更新句柄不变，以及 `min > max`／负刚度触发 `RangeError` 时即使 `try / catch` 仍整批原子回滚暂存写入；
   - `(8)` `Play -> Pause -> Step -> Stop` 100% 复活已销毁刚体 `#50`、恢复 `Entity(50)` 绑定、还原 `scene_dirty == false` 与撤销栈；
   - `(9)` 只读打开历史 `v2..v{N}` 归档与 `assets/physics-2d-mvp/` 零脏标、零写盘；
   - `(10)` `1280×720` 与 `1024×768` 双分辨率离屏抓图成功生成且与 `me-player --headless-capture` 对齐（同时回归 `--verify-physics-2d-joints` 通过）。
2. **临时产物与缓存强制自清理**：批次验证脚本统一将中间日志与离屏抓图输出至 `tmp/docs-artifacts/testing-batches/physics-2d-distance-spring/` 下的临时工作子目录，提取 SHA-256 文本回执后在 `finally` 块中立即删除临时工程副本与大体积 PNG，严禁向 `docs/` 写入任何截图或运行时 JSON，严禁复制 `target/` 二进制或 `.pdb` 符号。
