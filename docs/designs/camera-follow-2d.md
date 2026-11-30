# 正交相机 2D 跟随、死区与边界规格（`CameraFollow2D`）

- **任务编号**：`task_ab1f7e87`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2A/2B（2D 相机跟随、死区阻尼、世界边界钳制与像素完美协同闭环）
- **前置规格**：[sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [physics-2d.md](physics-2d.md) · [canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [script-component-lifecycle.md](script-component-lifecycle.md)
- **源码与门禁基线**：`crates/me-app/src/lib.rs` · `crates/me-ecs/src/transform.rs` · `crates/me-render/src/{extract.rs, frame_camera.rs, pixel_perfect.rs, sprite_pass.rs}` · `crates/me-scene/src/{format.rs, transaction.rs, removed_entity.rs, scene_copy.rs}` · `crates/me-script/src/{host_api.rs, host_api.js, codegen.rs}` · `crates/me-editor/src/{compositor.rs, scene_ops.rs}` · `crates/me-player/src/main.rs` · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 范围、Crate 职责切分与 `CameraFollow2D` 组件契约

### 1.1 范围与架构门禁边界

本规格基于已交付的正交相机（`Camera3D` + `CameraProjection::Orthographic`）与像素完美相机（`PixelPerfectCamera2D`），定义 **`CameraFollow2D`** 组件的数据模型、投影准入、固定步进与同帧瞬移调度、死区与指数阻尼双精度闭式管线、边界小于视野时的确定性居中、像素相机单向取整与边界防露底、目标移除／停用／恢复状态机、历史相机零回归兼容、`Play / Pause / Step / Stop` 撤销隔离及原创逐帧坐标真值夹具。

以下内容不在本规格范围：
- 多目标加权构图组（`TargetGroup` 自动缩放正交尺寸）与多虚拟相机优先级混合脑（`CinemachineBrain` 相机间曲线过渡）；
- 任意凸／凹多边形世界边界碰撞器求解（首版聚焦轴对齐世界矩形边界 `[bounds_min, bounds_max]`）；
- 3D 透视相机轨道跟随（`CameraProjection::Perspective` 挂载本组件时自动跳过并单次告警）。

鉴于当前 `crates/me-scene/src/format.rs`（`705` 行）与 `transaction.rs`（`793` 行）已超 `scripts/check-arch.py` 的 `600` 行软上限，且 `me-script` 不依赖 `me-render`（避免引入 `wgpu`），各模块严格按无环 DAG（`me-base -> me-ecs -> {me-render, me-script} -> me-scene -> {me-editor, me-player}`）拆分：

| Crate 与模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-base/src/camera_follow_2d.rs` | `<= 180` 行 | 零 ECS、零 `serde_json` 纯算法底座：定义 `FollowTransitionMode`、`SanitizedFollowParams2D`、`solve_ortho_half_extents_2d`、`step_camera_follow_2d`、`snap_camera_follow_2d` 及小边界居中函数 `clamp_camera_bounds_axis_f64`。 |
| `crates/me-render/src/{camera_follow.rs, extract.rs, pixel_perfect.rs}` | 新增子模块 `<= 300` 行 | 定义 `SceneEntityBinding`、`RuntimeEntityBinding`、泛型组件 `CameraFollow2DData<B>`（导出 `CameraFollow2D` 与 `SerializedCameraFollow2D`）、运行态跟踪组件 `CameraFollowRuntimeState2D` 与视口资源 `CameraFollowViewport2D`；在 `ExtractedCamera` 附带可选激活边界供 `pixel_perfect.rs::reference_grid` 执行像素安全内缩钳制。 |
| `crates/me-scene/src/{camera_follow_2d.rs, format/camera_follow.rs, camera_follow_transaction.rs}` | 单文件 `<= 360` 行（同步瘦身 `format.rs <= 600` 行） | `EntityRecord.camera_follow_2d` 序列化、两遍 `stable_id` 解析、删除目标降级 `Missing(stable_id)`、`Undo` 重连、子树复制；提供 `CameraFollow2DPlugin` 注册固定步与同帧瞬移系统。 |
| `crates/me-script/src/{host_api.rs, host_api.js, codegen.rs}` | 单文件 `<= 480` 行 | 仅依赖 `me-base::FollowTransitionMode`，零 `serde_json` 暴露 4 个 `ctx / ME` 受控读写与瞬移方法，经 `StagedOp` 队列原子提交，异常全回滚。 |
| `crates/me-editor/src/{inspector_camera_follow_2d.rs, camera_follow_gizmos.rs, headless_camera_follow_2d.rs}` · `crates/me-player` | 单文件 `<= 450` 行 | Editor 提供检视器、仅限 `Scene` 视口（`view_id == 0`）的死区／边界线框、`Play / Stop` 恢复及 `--verify-camera-follow-2d`；双端每帧同步 `CameraFollowViewport2D`。 |

### 1.2 双态目标绑定与切换模式定义

```rust
// crates/me-base/src/camera_follow_2d.rs
#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
pub enum FollowTransitionMode {
    #[default]
    Smooth,
    Snap,
}

// crates/me-render/src/camera_follow.rs
#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
pub enum SceneEntityBinding {
    #[default]
    Unassigned,
    Entity(u64),
    Missing(u64),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RuntimeEntityBinding {
    #[default]
    Unassigned,
    Entity { entity: Entity, stable_id: u64 },
    Missing(u64),
}

pub type CameraFollow2D = CameraFollow2DData<RuntimeEntityBinding>;
pub type SerializedCameraFollow2D = CameraFollow2DData<SceneEntityBinding>;
```

### 1.3 `CameraFollow2DData<B>` 字段、默认值与运行态清洗契约

`CameraFollow2DData<B>` 挂载于含 `Camera3D` 的相机实体（单实体限挂 `1` 个），声明 `#[require(LocalTransform, WorldTransform)]` 与 `#[serde(default)]`。运行期求解前将作者字段只读清洗为 `SanitizedFollowParams2D`，**严禁在仿真期间覆写作者组件内存值**：

| 字段名 | 类型 | 默认值 | 运行态清洗规则与语义契约 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | `false` 时暂停跟随与瞬移写回，保留相机当前 `LocalTransform`。 |
| `target` | `B` | `Unassigned` | 同场景跟随目标引用。若目标等于相机自身或位于相机子孙层级，跳过写回并按实体去重输出 `1` 次 `InvalidCameraFollowTargetHierarchy` 告警。 |
| `offset` | `[f32; 2]` | `[0.0, 0.0]` | 叠加于目标世界 XY 的偏移 `[ox, oy]`；任一分量 `!is_finite()` 时清洗值回退为 `0.0`。 |
| `dead_zone` | `[f32; 2]` | `[0.0, 0.0]` | 以连续相机中心为原点的世界死区全宽与全高 `[dz_w, dz_h]`（半尺寸 $h_{\text{dz}} = 0.5 \cdot \text{dead\_zone}$）；`!is_finite() \|\| < 0.0` 时钳制为 `0.0`。 |
| `damping` | `[f32; 2]` | `[0.15, 0.15]` | XY 轴**指数平滑时间常数** $[\tau_x, \tau_y]$（单位：秒，等价衰减率 $\lambda = 1 / \tau$）。若 `!is_finite() \|\| <= 1e-5`，钳制为 `0.0` 并按瞬时紧锁（$\alpha = 1.0$）计算。 |
| `snap_on_start` | `bool` | `true` | `true` 时在 `begin_play` 首帧（或组件首次满足有效激活条件）免死区、免阻尼吸附至 `target_xy + offset` 并执行连续边界钳制；`false` 时保留相机初始坐标自首个固定步平滑收敛。 |
| `on_target_changed` | `FollowTransitionMode` | `Smooth` | 运行期有效目标由实体 $A$ 切换为另一有效实体 $B \ne A$（或初启完成后从 `Unassigned` 绑定有效实体）时的过渡策略。 |
| `teleport_distance` | `f32` | `0.0` | 单目标自动瞬移世界距离阈值；`!is_finite() \|\| <= 0.0` 清洗为 `0.0`（关闭自动检测）。当 `> 0.0` 且同一目标单步位移欧氏模长 $\ge \text{teleport\_distance}$ 时当步直接 `Snap`。 |
| `bounds_enabled` | `bool` | `false` | 世界空间轴对齐矩形边界钳制开关；`false` 时跳过边界钳制。 |
| `bounds_min` | `[f32; 2]` | `[-10.0, -10.0]` | 世界边界最小角；非有限分量回退 `-10.0`（单次 `InvalidCameraFollowBounds` 告警），随后逐轴取 `B_min[i] = min(min_i, max_i)`。 |
| `bounds_max` | `[f32; 2]` | `[10.0, 10.0]` | 世界边界最大角；非有限分量回退 `10.0`（单次告警同上），随后逐轴取 `B_max[i] = max(min_i, max_i)`，消除反向区间。 |

---

## 2. 投影准入、有效视野半宽高与四步闭式数学管线

### 2.1 正交准入与透视相机跳过告警

1. **前置门控**：仅当实体含 `Camera3D`、`SceneHierarchy::is_active(camera) == true` 且 `follow.enabled == true` 时进入求解。
2. **仅限正交投影**：`CameraFollow2D` **仅对 `CameraProjection::Orthographic` 生效**。若 `camera_3d.projection == CameraProjection::Perspective`，立即跳过求解与 `LocalTransform` 写回，并在 `CameraFollowRuntimeState2D` 门闩控制下输出**精确 `1` 次** `NonOrthographicCameraFollow` 告警（切回 `Orthographic`、禁用组件或 `Stop` 重置时清除门闩）。

### 2.2 有效视野半宽高 $(W_{\text{half}}, H_{\text{half}})$ 双分支计算

当 `bounds_enabled == true` 时，由 `CameraFollowViewport2D` 提供当前输出目标物理像素尺寸 `[W_target, H_target]`、`max_texture_side` 与场景无 3D 绘制标志，按双精度（`f64`）求取相机连续视野半宽高：

1. **分支 A —— 生效的 `PixelPerfectCamera2D`**（满足 `pixel_perfect.rs:53-75` 全部生效条件：`Some(pp)`、正交、`SolidColor` 清屏、无 3D 绘制、相机基向量对齐世界 $+X/+Y/-Z$ 误差 $\le 10^{-5}$、$R_w, R_h \in [1, \min(4096, \text{max\_texture\_side})]$、像素密度 $A = \text{assets\_pixels\_per\_unit} \in [1, 4096]$）：
   $$W_{\text{half}} = \frac{\text{f64::from}(R_w)}{2.0 \times \text{f64::from}(A)}, \qquad H_{\text{half}} = \frac{\text{f64::from}(R_h)}{2.0 \times \text{f64::from}(A)}$$
   **视口缩放无关不变式**：$(W_{\text{half}}, H_{\text{half}})$ 仅由参考分辨率 $[R_w, R_h]$ 与 $A$ 唯一决定，**完全不受窗口整数缩放倍率 `scale` 或黑边留白（Letterbox / Pillarbox）影响**。
2. **分支 B —— 标准正交相机**（未挂载或未满足像素相机生效条件）：
   - 垂直半高：$H_{\text{half}} = \text{f64::from}(\text{orthographic\_size})$（非有限或 $\le 0.0$ 时回退默认 `5.0`）；
   - 水平半宽：当 $W_{\text{target}} > 0 \land H_{\text{target}} > 0$ 时，$W_{\text{half}} = H_{\text{half}} \times \frac{\text{f64::from}(W_{\text{target}})}{\text{f64::from}(H_{\text{target}})}$；当窗口最小化导致 $W_{\text{target}} == 0 \lor H_{\text{target}} == 0$ 时，暂停启用边界的本步位置写回，防止除零或错误钳制。

### 2.3 双精度 `f64` 四步闭式数学流水线与小边界确定性居中

X 轴与 Y 轴独立同构求解。对任一轴 $a \in \{x, y\}$，记当前连续相机世界中心为 $c_a$、目标世界坐标为 $T_a$、偏移为 $o_a$、死区半尺寸为 $h_{\text{dz}, a} = 0.5 D_a$、时间常数为 $\tau_a$、固定步长为 $\Delta t > 0$、视野半尺寸为 $H_a \in \{W_{\text{half}}, H_{\text{half}}\}$、规范化边界为 $B_{\min, a} \le B_{\max, a}$，全程以 `f64` 计算：

1. **第 1 步（期望锚点）**：$p^*_a = T_a + o_a$。
2. **第 2 步（闭区间死区溢出）**：
   $$\Delta_{\text{req}, a} = \begin{cases} p^*_a - (c_a + h_{\text{dz}, a}), & \text{若 } p^*_a > c_a + h_{\text{dz}, a} \\ p^*_a - (c_a - h_{\text{dz}, a}), & \text{若 } p^*_a < c_a - h_{\text{dz}, a} \\ 0.0, & \text{若 } |p^*_a - c_a| \le h_{\text{dz}, a} \end{cases}$$
3. **第 3 步（无帧率漂移指数阻尼）**：
   $$\alpha_a = \begin{cases} 1.0, & \text{若 } \tau_a \le 10^{-5} \\ 1.0 - e^{-\Delta t / \tau_a}, & \text{若 } \tau_a > 10^{-5} \end{cases}, \qquad \tilde{c}_a = c_a + \alpha_a \cdot \Delta_{\text{req}, a}$$
   （触发 **Snap** 瞬移吸附时，等价令 $h_{\text{dz}, a} = 0.0, \alpha_a = 1.0 \implies \tilde{c}_a = p^*_a$。）
4. **第 4 步（矩形边界钳制与小边界确定性居中）**：
   - 若 `bounds_enabled == false`：$c'_a = \tilde{c}_a$。
   - 若 `bounds_enabled == true`：先比较该轴边界跨度 $B_{\max, a} - B_{\min, a}$ 与完整视野跨度 $2.0 H_a$（**严禁直接调用未判界的 `f64::clamp`，否则小边界下 `lo > hi` 会触发 `panic!`**）：
     $$c'_a = \begin{cases} \min\!\left(\max\!\left(\tilde{c}_a,\; B_{\min, a} + H_a\right),\; B_{\max, a} - H_a\right), & \text{若 } B_{\max, a} - B_{\min, a} \ge 2.0 \, H_a \\ 0.5 \times \left(B_{\min, a} + B_{\max, a}\right), & \text{若 } B_{\max, a} - B_{\min, a} < 2.0 \, H_a \end{cases}$$
   - **双轴独立与防越界积分饱和**：两轴独立判界（允许水平大边界正常卷轴、垂直小边界恒定锁定房间中点 $0.5(B_{\min, y} + B_{\max, y})$）；每步必须将**钳制后的 $c' = (c'_x, c'_y)$** 存入 `continuous_center_xy`，目标从边界外折返跨入死区时零粘连立即响应。

---

## 3. 固定步进时序、同帧瞬移同步与父子层级保 `Z` 逆变换

### 3.1 九阶段调度挂载点与会话门控

对齐 `crates/me-app/src/lib.rs:17-27, 240-261`，`CameraFollow2DPlugin` 按以下精确顺序注册系统：

```mermaid
flowchart LR
    F["Stage::First<br/>sim_tick_active = true"] --> I["Stage::Input"]
    I --> FU["Stage::FixedUpdate (0..fixed_steps 次)<br/>1. script_fixed_update_system<br/>2. PhysicsFixedUpdate (.. -> writeback_dynamic_transforms_2d)<br/>3. camera_follow_2d_fixed_update_system"]
    FU --> SU["Stage::ScriptUpdate<br/>onUpdate / 改绑 / snapCameraFollow"]
    SU --> PA["Stage::Physics & Animation"]
    PA --> PU["Stage::PostUpdate<br/>1. camera_follow_2d_post_update_snap_system<br/>2. propagate_transforms_system"]
    PU --> RE["Stage::RenderExtract"]
    RE --> LA["Stage::Last<br/>sim_tick_active = false"]
```

1. **固定步紧随物理写回（零 1 拍滞后）**：`camera_follow_2d_fixed_update_system` 显式配置 `.after(me_app::PhysicsFixedUpdate)`，以恒定步长 $\Delta t = \max(\text{Time::fixed\_step\_seconds}(), 10^{-4})$（默认 $1/60\,\text{s}$）按 `(HierarchyOrder, Entity::to_bits())` 升序推进跟随相机。
2. **`begin_play` 首帧零延迟就位**：在 `enter_play_mode` 或 `me-player` 启动完成 `me_script::begin_play_session` 后、首帧渲染前执行 `begin_play_camera_follow_2d(world)`：置 `session_playing = true`，对 `snap_on_start == true` 且目标 `Active` 的正交相机立即吸附并调用 `propagate_transforms_system`（若此时目标 `Inactive / Missing`，置 `snap_requested = true` 挂起至首次激活当步）。
3. **`Stage::PostUpdate` 同帧零延迟瞬移（严禁推进常规阻尼）**：`camera_follow_2d_post_update_snap_system` 声明 `.before(me_ecs::propagate_transforms_system)`，仅在 `session_playing && sim_tick_active` 且命中以下四类零延迟瞬移条件之一时立即执行 `Snap` 并写回 `LocalTransform`（杜绝 `onUpdate` 瞬移或切镜产生 1 帧画面撕裂）：
   - 显式请求 `snap_requested == true`；
   - 运行期新激活相机首次就绪（`!initial_start_done`）且 `snap_on_start == true`；
   - `ScriptUpdate` 将目标切换至另一有效实体：若 `on_target_changed == Snap` 则当帧立即 `Snap`；若 `on_target_changed == Smooth` 则仅更新 `last_target` 并将 `prev_target_world_xy` 重置为新目标当前坐标，**当帧保持相机连续位姿零跳变**，待下个固定步起平滑推进；
   - `ScriptUpdate` 直接移动同一有效目标且 $\|T_{\text{curr}} - T_{\text{prev}}\|_2 \ge \text{teleport\_distance} > 0$。
4. **Edit 态与 Pause 态绝对静默**：`App::tick_edit_only()` 不经过 `Stage::First`（`sim_tick_active == false`），Editor Edit 态与 Play Paused 暂停态均执行 **`0` 次**跟随计算与写回。

### 3.2 实时世界坐标求取与保 `Z` 局部逆变换写回

1. **禁止读取陈旧 `WorldTransform`**：在 `FixedUpdate` 与 `PostUpdate`（传播前）中，沿 `ParentEntity` 链向上回溯（深度上限 `128`，遇环或缺失 `LocalTransform` 即停）实时累乘 `LocalTransform::to_affine` 求取目标世界坐标 $T_{\text{curr}}$ 与相机父矩阵 $M_{\text{parent}}$。若外部脚本或动画直接修改了相机 `LocalTransform` 或父矩阵，先将 `continuous_center_xy` 同步至相机当前实时世界 XY 再执行本步求解。
2. **保局部 `Z`、旋转与缩放的逆变换写回**：设相机固定局部深度 $l_{z0} = \text{cam\_local.translation}[2]$，父实时世界矩阵列为 $\mathbf{u}, \mathbf{v}, \mathbf{w}, \mathbf{t}_P$：
   - 无父节点：$l'_x = c'_x,\ l'_y = c'_y$；
   - 有父节点：令 $r_x = c'_x - (t_{Px} + l_{z0} w_x),\ r_y = c'_y - (t_{Py} + l_{z0} w_y),\ \det_{xy} = u_x v_y - u_y v_x$。当 $|\det_{xy}| \ge 10^{-8}$ 时解得 $l'_x = (v_y r_x - v_x r_y) / \det_{xy},\ l'_y = (-u_y r_x + u_x r_y) / \det_{xy}$；当 $|\det_{xy}| < 10^{-8}$ 或非有限时跳过写回并单次输出 `DegenerateCameraParentTransform` 告警。
   - 仅当新旧 `f32` 分量差 $> 10^{-7}$ 时写入 `translation[0..=1]`，**`translation[2]`、`rotation` 与 `scale` 逐 bit 保持原值**。

---

## 4. 像素相机取整顺序、边界防露底与目标四态恢复契约

### 4.1 五阶段单向管线与防亚像素阻尼停滞证明

`CameraFollow2D` 与 `PixelPerfectCamera2D` 协同运行时严格遵循**单向不可逆五阶段顺序**：

1. **阶段 1～4（模拟层连续求解与唯一 ECS 写回）**：在 `f64` 连续空间依次执行锚点计算、死区溢出、指数阻尼积分与连续边界钳制，将连续 `(cx, cy)` 写回相机 `LocalTransform`（**严禁在 ECS 层对相机变换做 `1 / A` 纹素取整**）。
2. **阶段 5（渲染提取层单向网格对齐）**：仅在 `crates/me-render/src/pixel_perfect.rs::reference_grid` 生成 GPU 视图投影矩阵、`FrameCamera` 与 `PixelGrid2D` 时对提取出的 `ExtractedCamera` 执行单向纹素取整，**严禁反向写回 ECS 或 `continuous_center_xy`**。
3. **防停滞定理验证**：若错误地将每步 `1 / A` 舍入坐标写回阻尼状态，凡单步推进量 $|\Delta c| = \alpha |d^* - c_n| < \frac{0.5}{A}$（即剩余距离落入停滞半径 $r_{\text{stall}} = \frac{1}{2 \alpha A}$），`round` 算子每步将其吸回原网格点导致永久卡死（例如 $A = 32, \Delta t = 1/60\,\text{s}, \tau = 0.10\,\text{s} \implies \alpha \approx 0.153518$，相机将在距目标 **$0.10178\,\text{m}$ / $3.26$ 纹素**处卡死）。单向分离后 `continuous_center_xy` 单调指数收敛至精确极限，渲染网格平滑跨越最后半纹素直达终点。

### 4.2 像素安全内缩钳制（0 纹素越界露底）与三模式 Canvas 同源性

当边界坐标非 `1 / A` 整数倍、参考尺寸为奇数或处于 `-0.5` 半纹素平局点时，无约束 `round(c_x * A - 0.5 R_w)` 可能向边界外越界至多 `0.5` 纹素（在屏幕边缘放大为 `scale` 像素宽的越界虚空）。为此，当生效主相机含启用态 `CameraFollow2D` 且 `bounds_enabled == true` 时，`ExtractedCamera` 携带规范化边界 `[b_min, b_max]`，`reference_grid` 在 `f64` 下执行像素安全内缩钳制：

- **水平纹素左缘 `left`**（视口覆盖 $[\text{left}, \text{left} + R_w]$）：
  $$L_{\min} = \lceil b_{\min, x} \cdot A \rceil, \qquad L_{\max} = \lfloor b_{\max, x} \cdot A \rfloor - R_w$$
  $$\text{left} = \begin{cases} \operatorname{clamp}\!\big(\operatorname{round}(c_x \cdot A - 0.5 R_w),\; L_{\min},\; L_{\max}\big), & \text{若 } L_{\min} \le L_{\max} \\ \operatorname{round}\!\big(0.5 (b_{\min, x} + b_{\max, x}) \cdot A - 0.5 R_w\big), & \text{若 } L_{\min} > L_{\max} \end{cases}$$
- **垂直纹素上缘 `top`**（视口覆盖 $[\text{top} - R_h, \text{top}]$）：
  $$T_{\min} = \lceil b_{\min, y} \cdot A \rceil + R_h, \qquad T_{\max} = \lfloor b_{\max, y} \cdot A \rfloor$$
  $$\text{top} = \begin{cases} \operatorname{clamp}\!\big(\operatorname{round}(c_y \cdot A + 0.5 R_h),\; T_{\min},\; T_{\max}\big), & \text{若 } T_{\min} \le T_{\max} \\ \operatorname{round}\!\big(0.5 (b_{\min, y} + b_{\max, y}) \cdot A + 0.5 R_h\big), & \text{若 } T_{\min} > T_{\max} \end{cases}$$

由于 `reference_projection`、`ExtractedScene::frame_camera`、`pixel_perfect_world_frame` 与 `editor_overlay` 全部复用同一 `reference_grid`，世界精灵／Tilemap／2D 阴影、`ScreenSpaceCamera` 与 `WorldSpace` Canvas 投影拾取及 Scene 相机框天然逐像素同源。

### 4.3 目标四态生命周期与丢失／恢复完整状态表

运行态根据 `follow.target` 与 `SceneHierarchy` 将目标归为四态：**`Unassigned`**（未绑定）、**`Active(Entity)`**（存活、层级全激活且世界平移有限）、**`Inactive(Entity)`**（存活但自身或祖先 `SceneActive(false)`）、**`Missing(stable_id)`**（持有 `stable_id` 但实体已销毁或未解析；若存活目标当步出现 `NaN / Inf` 坐标则拒绝采样并原地冻结，零 `NaN` 传播）：

| 状态转换 | 相机连续位姿与边界行为 | 引用标识、`last_active_target_xy` 与恢复过渡规则 | 诊断日志门闩 |
| --- | --- | --- | --- |
| `Active(A) -> Inactive(A)` | **原地立即冻结**于末帧合法连续坐标 $c_{\text{last}}$（未释放的死区余量停止泄放；调窗时仍守 `bounds`）。 | 保留 `Entity`、`stable_id(A)` 及失活前末次目标坐标 `last_active_target_xy = Some(T_last)`。 | **静默（`0` 条告警）**，适配对象池显隐切换。 |
| `Active/Inactive(A) -> Missing(id_A)` | **原地立即冻结**于 $c_{\text{last}}$（严禁跳回 `(0, 0)`；调窗时仍守 `bounds`）。 | **保留 `Missing(id_A)`**（严禁清空为 `Unassigned`）与 `last_active_target_xy`，供 `Undo` 或同 `id_A` 重生自动重连。 | 按 `(camera, id_A)` 首次进入时输出 **`1` 次** `CameraFollowTargetMissing` 警告，持续缺失期间零重复日志。 |
| `Inactive(A) -> Active(A)` 或 `Missing(id_A) -> Active(A)`（同 `stable_id` 恢复） | 若 `snap_requested`、或 `on_target_changed == Snap`、或（`teleport_distance > 0` 且恢复位移 $d_{\text{rec}} \ge \text{teleport\_distance}$），当步执行 **`Snap`**；否则保持 $c_{\text{last}}$ 零跳变、**零速度尖峰**按 **`Smooth`** 恢复阻尼跟随。 | 恢复位移取 $d_{\text{rec}} = \|T_{\text{rec}} - T_{\text{last}}\|_2$（无历史 $T_{\text{last}}$ 时取 $\|(T_{\text{rec}} + \text{offset}) - c_{\text{last}}\|_2$）；恢复后更新 `prev_target_world_xy = Some(T_rec)` 并清零 `snap_requested`。 | **立即清除缺失门闩**（未来若再次销毁可正常再报 `1` 次）。 |
| `Active/Inactive/Missing -> Active(B)`（跨实体改绑 `id_B != id_A`） | `on_target_changed == Snap \|\| snap_requested` 时立即 **`Snap`**；`Smooth` 时同帧保持 $c_{\text{last}}$ 不变，下个固定步起平滑移向 `B`。 | 更新为 `stable_id(B)`，重置 `prev_target_world_xy = Some(T_B)`，**严禁将跨实体坐标差误判为 `teleport_distance`**。 | 清除缺失门闩，不告警。 |
| `任意态 -> Unassigned` | 停驻于当前连续坐标（守界）。 | 清空标识与 `snap_requested = false`。 | 清除缺失门闩，不告警。 |

---

## 5. 场景归档兼容、编辑器隔离、单事务撤销、Play／Stop 与脚本 API

### 5.1 归档升版、两遍解析、删除重连与旧相机零回归

1. **`EntityRecord` 增量字段与版本演进**：在 `crates/me-scene/src/format.rs` 新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub camera_follow_2d: Option<SerializedCameraFollow2D>`；合入时按当时主线最新 `N = SCENE_SCHEMA_VERSION`（当前基线 `13` / `MSCENE13`）冻结 `legacy/v{N}.rs` 并升至 `N + 1`（`b"MSCENE<N+1>"`）。
2. **两遍解析与 `RemovedEntity` 撤销重连**：`spawn_prepared_records` 第 1 遍生成全部实体建立 `id_map`，第 2 遍回填 `CameraFollow2D`（`Missing(id)` 严格保持 `Missing(id)`，禁止误绑同号无关实体）。删除目标实体 `E` 时，`RemovedEntity::remove` 将所有引用 `E` 的跟随相机原地降级为 `Missing(stable_id)` 并记录 `referencing_camera_follows`；执行 `Undo` 恢复 `E` 时自动重连为 `Entity { entity: restored, stable_id }` 并清除缺失门闩。子树内闭环复制自动重绑新克隆目标，跨子树复制相机保留外部存活目标引用。
3. **旧相机 `100%` 零回归**：全部历史 RON 与 `v2..MSCENE{N}` 二进制归档反序列化为 `camera_follow_2d: None`；未挂本组件的正交／像素／3D 透视相机被 `With<CameraFollow2D>` 物理跳过（`0` 读写、`ExtractedCamera` 激活边界为 `None`），变换与离屏 RGBA8 像素与合入前逐字节一致。

### 5.2 编辑器检视器、Scene 线框隔离、单事务撤销与 `Play / Stop` 铁律

1. **Inspector 与 Gizmo 绝对视口隔离**：`+ Add Component > Rendering > Camera Follow 2D` 仅允许已含 `Camera3D` 的实体挂载（透视相机顶部显示黄色非阻塞提示与一键切正交按钮）。青色死区框、锚点连线与琥珀色世界边界框（含小边界中点锁定基准线）**仅在 `Scene` 作者视口（`view_id == 0`）绘制**；`Game` 视口（`view_id == 2`，含 `capture_game`）与 `me-player` 严格零线框污染。
2. **单事务撤销与 `Play / Pause / Step / Stop`**：`SceneOp` 扩展 `AddCameraFollow2D / UpdateCameraFollow2D / RemoveCameraFollow2D`（`dry_run` 拒绝无 `Camera3D`、重复挂载、自绑定／子孙循环绑定及非有限数，失败零残留；滑条拖拽松手合并为 `1` 条事务）。Edit 态改参绝不移动作者相机；`Enter Play` 备份 `edit_snapshot` 与 `pre_play_dirty` 并隔离临时事务栈；`Pause` 零漂移冻结；`Step` 精确推进 `1` 个 `fixed_dt`；`Stop` 逐位还原作者相机 `LocalTransform`（含 `X/Y/Z`、旋转、缩放）、`CameraFollow2D` 字段、`edit_transactions`（经 `rebind_scene_entities` 重绑）与 `scene_dirty`。

### 5.3 QuickJS 零 JSON 受控宿主接口（`ctx.*` 与 `ME.*`）

在 `crates/me-script/src/` 提供 4 个方法（`ctx` 可省首参默认取 `ctx.entity`；全部经 `StagedOp` 队列缓冲，参数非有限或类型非法抛 `TypeError / RangeError` 并回滚当次回调全部暂存操作）：
1. **`setCameraFollowTarget([cam,] targetOrNull, mode?)`**：`targetOrNull` 为实体句柄或 `null`（置 `Unassigned`）；可选 `mode` 支持 `"smooth" | "snap"`（`onUpdate` 传入 `"snap"` 时当帧 `PostUpdate` 立即完成切镜）。
2. **`snapCameraFollow([cam])`**：置 `snap_requested = true`（`onFixedUpdate` 当步生效，`onUpdate` 当帧 `PostUpdate` 生效；`Unassigned` 时无操作）。
3. **`setCameraFollowOffset([cam,] [ox, oy])`**：有限二元数组更新 `offset`（单独改 `offset` 绝不误触发 `teleport_distance`）。
4. **`setCameraFollowBounds([cam,] boundsOrNull)`**：传 `null` 置 `bounds_enabled = false`；传 `{ min: [x0, y0], max: [x1, y1] }` 或 `[x0, y0, x1, y1]` 时规范化 `min <= max` 并置 `bounds_enabled = true`。

---

## 6. 原创确定性运动夹具与 `CF-01..CF-06` 逐帧坐标真值表

### 6.1 夹具资产清单与双分辨率映射基准（`assets/camera-follow-2d/`）

所有资产均附带固定 GUID 的 `.meta` 侧车并通过 `npm run check:asset-meta`：
- `project.ron`（`Canvas2D` 清单，默认场景 `scenes/Case01_DeadZoneDamping.mscene.ron`）
- `Textures/FollowMarkers.png`（`+.meta`，`64×32` 原创青色角色准星与琥珀标尺，`PPU = 32, Nearest`）
- `Scripts/{LinearMover.js, BoundsSweeper.js, TeleportAndSwitchController.js, LifecycleController.js}`（各含 `.meta`，采用闭式步计数公式赋坐标以消除累加漂移）
- `scenes/{Case01_DeadZoneDamping, Case02_BoundsClampAndCenter, Case03_SwitchSmooth, Case03_SwitchSnap, Case04_TargetLifecycle, Case05_LegacyOrtho, Case05_LegacyPerspective, Case06_EditorLifecycle}.mscene.ron`（各含 `.meta`）

**公共基准参数**：用例 1～4 与 6 的主相机统一采用 `Camera3D(Orthographic, orthographic_size = 2.8125, SolidColor)` + `PixelPerfectCamera2D { reference_resolution: [320, 180], assets_pixels_per_unit: 32 }`，固定步 $\Delta t = 1/60\,\text{s}$：
- 连续视野半宽高恒为 $W_{\text{half}} = 5.00000\,\text{m}$（全宽 $10.0\,\text{m}$）、$H_{\text{half}} = 2.81250\,\text{m}$（全高 $5.625\,\text{m}$）；
- 当 $\tau = 0.10\,\text{s}$ 时，单步平滑系数 $\alpha = 1 - e^{-1/6} = 0.1535182751093859\dots$；
- **`1280×720`（`4×` 满幅，`offset = [0, 0]`）**与 **`1024×768`（`3×` 视口 `[960, 540]` + 黑边 `offset = [32, 114]`）**下，相机连续坐标 `(cx, cy)` 与 `PixelGrid2D (left, top)` **`100%` 恒等**（断言 `LocalTransform` 绝对误差 `<= 1e-5`、`PixelGrid2D` 整数纹素误差 `== 0`、Editor Game 与 Player 同帧 RGBA8 `max_diff == 0`）。

### 6.2 `CF-01`：死区滞后 + 指数阻尼 + 单向像素取整 + 尾段无卡死收敛

初态 `(0, 0)`，`dead_zone = [2.0, 1.0]`（$h_{\text{dz}, x} = 1.0$），`damping = [0.10, 0.10]`，`bounds_enabled = false`。`F1..F60` 目标按 $T_x(k) = 0.10 k$ 匀速右移，`F61..F150` 停于 $T_x = 6.0$（全程 $c_y = 0, \text{top} = 90$）：

| 帧号 | 目标 `tx` | 溢出 $\Delta_{\text{req}, x}$ | 连续 `cx`（精确 `f64`） | 纹素左缘 $u_x = 32 c_x - 160$ | `PixelGrid2D (left, top)` | 关键验证点 |
| --- | --- | --- | --- | --- | --- | --- |
| `F0..F10` | `0.00 -> 1.00` | `0.00000` | **`0.00000`** (`0.00000000`) | `-160.0000` | **`(-160, 90)`** | 死区内及刚抵右缘 `1.0` 时相机严格静止 |
| `F11` | `1.10000` | `0.10000` | **`0.01535`** (`0.01535183`) | `-159.5087` | **`(-160, 90)`** | 首步出死区，$-159.5087$ 舍入仍为 `-160` |
| `F12` | `1.20000` | `0.18465` | **`0.04370`** (`0.04369870`) | `-158.6016` | **`(-159, 90)`** | 首次跨过半纹素，网格推进至 `-159` |
| `F15` | `1.50000` | `0.36830` | **`0.18824`** (`0.18824410`) | `-153.9762` | **`(-154, 90)`** | 阻尼加速追赶 |
| `F30` | `3.00000` | `0.62815` | **`1.46828`** (`1.46828197`) | `-113.0150` | **`(-113, 90)`** | 逼近稳态跟随滞后 |
| `F60` | `6.00000` | `0.65123` | **`4.44874`** (`4.44874429`) | `-17.6402` | **`(-18, 90)`** | 匀速段末帧 |
| `F70` | `6.00000` | `0.12300` | **`4.89588`** (`4.89588125`) | `-3.3318` | **`(-3, 90)`** | 进入错误实现的亚像素停滞敏感区（残差 `0.10412 m`） |
| `F75` | `6.00000` | `0.05346` | **`4.95475`** (`4.95475018`) | `-1.4480` | **`(-1, 90)`** | 穿透停滞屏障 $r_{\text{stall}} \approx 0.10178\,\text{m}$ |
| `F81 -> F82` | `6.00000` | `0.01967 -> 0.01665` | **`4.98335 -> 4.98591`** | `-0.5327 -> -0.4509` | **`(-1, 90) -> (0, 90)`** | `F82` 跨过 `-0.5` 平局点，`left` 收敛至终点 `0` |
| `F150` | `6.00000` | `0.00000` | **`5.00000`** (`4.99999983`) | `-0.0000` | **`(0, 90)`** | `f32` 位级精确等于 `5.0_f32`，零亚像素卡死 |

### 6.3 `CF-02`：大边界钳制、小边界居中锁定与零积分饱和折返

同 `CF-01` 死区阻尼，开启 `bounds_enabled = true, bounds_min = [-8.0, -1.0], bounds_max = [12.0, 3.0]`（水平跨度 $20.0 \ge 10.0 \implies c_x \in [-3.0, +7.0], L \in [-256, 64]$；**垂直跨度 $4.0 < 5.625$ 小于视野高 $\implies c_y \equiv 1.00000, \text{top} \equiv 122$**）。`F1..F20` 扫至 `(16.0, 8.0)`，`F21..F50` 折返至 `(-14.0, -7.6)`：

| 帧号 | 目标 `(tx, ty)` | 未钳制 $\tilde{c}_x$ | 钳制后 `(cx, cy)` | `PixelGrid2D (left, top)` | 关键验证点 |
| --- | --- | --- | --- | --- | --- |
| `F0` | `(0.00, -5.00)` | `+0.00000` | **`(0.00000, 1.00000)`** | **`(-160, 122)`** | 首帧 $c_y$ 即确定性居中锁定 `1.00000` |
| `F10` | `(8.00, +1.50)` | `+3.61777` | **`(3.61777, 1.00000)`** | **`(-44, 122)`** | 横向平滑推进，纵向恒锁 `1.00000` |
| `F15..F20` | `(12.0, 4.75) -> (16.0, 8.0)` | `+7.03604 -> +8.22815` | **`(7.00000, 1.00000)`** | **`(64, 122)`** | 精确钳制于右界 `7.00000`、`left = 64` 零越界 |
| `F30 -> F31` | `(6.0, 2.80) -> (5.0, 2.28)` | `+7.00000 -> +6.84648` | **`(7.00000 -> 6.84648, 1.00000)`** | **`(64 -> 59, 122)`** | 跨入 `< 6.0` 当步零延迟脱离右界（零积分饱和） |
| `F46..F50` | `(-10.0, -5.52) -> (-14.0, -7.60)` | `-3.86924 -> -4.53518` | **`(-3.00000, 1.00000)`** | **`(-256, 122)`** | 精确钳制于左界 `-3.00000`、`left = -256` |

*（Editor 同步执行子断言 `CF-02b`：对非整纹素边界 `bounds_min = [0.01, -1.0], bounds_max = [20.02, 3.0]` 验证左端 `cx = 5.01` 时 `left == ceil(0.32) == 1`、右端 `cx = 15.02` 时 `left == floor(640.64) - 320 == 320`，确认 `0` 纹素越界露底。）*

### 6.4 `CF-03`：单步超阈值瞬移与运行期切镜（`Smooth` vs `Snap`）

`teleport_distance = 8.0`，`bounds = [-8.0, -4.0]..[12.0, 4.0]`（$c_x \in [-3.0, +7.0], c_y \equiv 0, \text{top} \equiv 90$）。初绑 `Target_A(2.0, 0.0)`；`F5` `onFixedUpdate` 将 `Target_A` 瞬移至 `(15.0, 0.0)`（位移 `13.0 >= 8.0`）；`F10` `onUpdate` 改绑 `Target_B(-6.0, 0.0)`：

| 帧号 | 当前目标 | `Smooth` 分支 `cx (left)` | `Snap` 分支 `cx (left)` | 双分支对比结论 |
| --- | --- | --- | --- | --- |
| `F0..F4` | `Target_A(+2.0, 0)` | `+2.00000 (-96)` | `+2.00000 (-96)` | 首帧同步静止 |
| `F5..F9` | `Target_A(+15.0, 0)` | **`+7.00000 (64)`** | **`+7.00000 (64)`** | `13.0 >= 8.0` 当步直接吸附并钳制于右界 `7.00000` |
| `F10` | 切至 `Target_B(-6.0, 0)` | **`+7.00000 (64)`** | **`-3.00000 (-256)`** | `Smooth` 切镜当帧零跳变（不误触 `teleport_distance`）；`Snap` 同帧 `PostUpdate` 立即吸附至左界 `-3.00000` |
| `F11` | `Target_B(-6.0, 0)` | **`+5.15778 (5)`** | **`-3.00000 (-256)`** | `Smooth` 第 1 个固定步平滑推进 |
| `F15` | `Target_B(-6.0, 0)` | **`+0.21518 (-153)`** | **`-3.00000 (-256)`** | `Smooth` 第 5 步平滑掠过原点 |
| `F21..F30` | `Target_B(-6.0, 0)` | **`-3.00000 (-256)`** | **`-3.00000 (-256)`** | `Smooth` 抵达左界与 `Snap` 完全汇合 |

### 6.5 `CF-04..CF-06`：目标移除／恢复、旧相机零回归与 `Play / Step / Stop` 断言

1. **`CF-04`（目标停用／销毁冻结与恢复重连）**：同 `CF-01` 参数 + `teleport_distance = 8.0`。`F1..F20` 目标移至 `tx = 2.00000`（`cx = 0.55276, left = -142`）；`F20` 末置 `SceneActive(false)`（分支 4A，`0` 告警）或 `Despawn`（分支 4B，降级 `Missing(2)` 且仅报 **`1` 次** `CameraFollowTargetMissing`）：**`F21..F30` 连续 10 帧位级冻结于 `cx = 0.55276, left = -142`**（死区余量不泄放、不跳回原点）；`F31` 重新激活或 `Undo` 恢复目标并移至 `tx = 2.10000`（$d_{\text{rec}} = 0.10 < 8.0$）：自动重连 `Entity(2)`、清除门闩，**`F31` 平滑推进至 `cx = 0.63677 (left = -140)`，`F40` 精确等于 `1.46828 (left = -113)`，`F60` 精确等于 `3.44931 (left = -50)`**（恒等于 `CF-01` 平移 10 帧）。
2. **`CF-05`（旧相机零回归）**：`Case05_LegacyOrtho`（`[-1.25, +0.75, 10.0]`，`Grid = (-200, 114)`）、既有 `sprite-atlas-pixel-perfect` 场景及 `Case05_LegacyPerspective`（3D 透视相机 + 误挂 `CameraFollow2D` 单次 `NonOrthographicCameraFollow` 告警跳过）在 `F0..F60` 全程位姿逐 bit 不变、离屏 RGBA8 逐字节零差异。
3. **`CF-06`（Editor `Play -> Pause -> Step -> Stop` 闭环）**：作者相机初态 `(-2.0, +1.5, 10.0)`（`Grid = (-224, 138)`）-> Edit 单事务改 `damping = [0.10, 0.10]`（相机不移动，`undo_len = 1`）-> `Enter Play` 首帧吸附 `(0, 0, 10)` -> `Pause` 5 帧零漂移 -> `Step` × 10 保持 `(0, 0, 10)` -> `Step` #11 得 `(0.01535, 0, 10)`、`Step` #15 得 `(0.18824, 0, 10)`（期间临时改 `offset`）-> **`Stop` 100% 还原 `(-2.0, +1.5, 10.0)`、`offset = [0, 0]`、`damping = [0.10, 0.10]`、`pre_play_dirty` 与撤销栈 `1 / 0`** -> `Undo / Redo` 精确往返 `[0.15, 0.15] <-> [0.10, 0.10]`。

### 6.6 双端后台复现标准命令

临时验证输出统一写入 `tmp/docs-artifacts/testing-batches/camera-follow-2d/`（严禁写入 `docs/`）：

```powershell
$ErrorActionPreference = 'Stop'
$proof = 'tmp/docs-artifacts/testing-batches/camera-follow-2d'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
npm run check:asset-meta
cargo test --locked -p me-base -p me-render -p me-scene -p me-script -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

.\target\release\me-editor.exe --nographics --verify-camera-follow-2d "$proof/editor" | Tee-Object "$proof/editor.log"
.\target\release\me-player.exe --project assets/camera-follow-2d --scene scenes/Case01_DeadZoneDamping.mscene.ron --width 1280 --height 720 --frames 30 --headless-capture "$proof/p1280_case01_f30.png"
.\target\release\me-player.exe --project assets/camera-follow-2d --scene scenes/Case01_DeadZoneDamping.mscene.ron --width 1024 --height 768 --frames 30 --headless-capture "$proof/p1024_case01_f30.png"
```
