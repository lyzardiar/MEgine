# 2D 单向平台与按实体暂时下穿设计规格（`OneWayPlatform2D`）

- **文档状态**：Draft（可交付研发实现）
- **目标模块**：`crates/me-physics`、`crates/me-scene`、`crates/me-script`、`crates/me-editor`、`crates/me-player`
- **前置基线**：`rapier2d 0.36.1` 固定步管线（`PhysicsWorld2D`）、`Collider2D`、`TilemapCollider2D`、`CollisionEvent2D` / `TriggerEvent2D`、QuickJS 事务桥接（`ScriptHostAdapter`）与场景归档 `SCENE_SCHEMA_VERSION = 11`（`MSCENE11`）
- **非目标范围**：
  - 不涉及 3D 物理世界（`PhysicsWorld3D`）单向碰撞；
  - 不改变传感器（`is_sensor == true`）的双侧 `TriggerEvent2D` 重叠语义；
  - 不在本文引入样条曲面（Edge/Bezier）碰撞体或角色控制器专属移动器组件。

---

## 1. 现状核对、模块边界与有效碰撞体范围

### 1.1 现有实现基线核对

基于当前仓库源码与 `rapier2d 0.36.1` 内核行为核对，现有 2D 物理链路具备以下事实：

1. **碰撞体构建与钩子状态**：`crates/me-physics/src/colliders2d.rs` 当前对所有 2D 碰撞体统一设置 `ActiveEvents::COLLISION_EVENTS`，未开启 `ActiveHooks`；`crates/me-physics/src/world2d.rs` 在 `physics_pipeline.step(...)` 中传入空钩子 `&()`。
2. **`rapier2d 0.36.1` 窄相回收快路径与睡眠短路**：
   - 在 `rapier2d-0.36.1/src/geometry/narrow_phase/pair_update.rs` 中，当碰撞对任一侧设置了非空 `ActiveHooks` 时，窄相自动旁路接触回收（`!hooks_involved` 为假），每步调用 `PhysicsHooks::modify_solver_contacts(&self, context: &mut ContactModificationContext)`；而未设置 `ActiveHooks` 的普通双向碰撞对继续命中 `OUTCOME_RECYCLED` 快路径。
   - 若接触对双侧刚体均处于睡眠或静态（`!body_awake(co1) && !body_awake(co2)`）且碰撞体无变更标记，`process_pair` 直接返回 `OUTCOME_SKIPPED`，不会执行 `modify_solver_contacts`。
3. **碰撞事件生成机制**：`rapier2d 0.36.1` 依据 `pair.has_any_active_contact()`（即是否存在至少一个 `manifold.data.solver_contacts` 非空的流形）的布尔跃迁投递 `CollisionEvent::Started` 与 `CollisionEvent::Stopped`；`crates/me-physics/src/events2d.rs` 中的 `EventCollector` 与引用计数表 `Overlaps` 据此汇总实体级 `CollisionEvent2D { kind: Enter | Exit }`。因此，在 `modify_solver_contacts` 中清空被过滤方向的 `solver_contacts`，可直接保证被放行穿越侧**零求解冲量、零 `CollisionEnter2D` 误报**。
4. **源码行数门禁约束**：`crates/me-physics/src/world2d.rs` 当前为 493 行，`crates/me-scene/src/format.rs` 当前为 659 行，均接近或超过 `scripts/check-arch.py` 的 600 行软上限。单向平台与归档扩展必须拆分为独立子模块，禁止继续堆高既有大文件。

### 1.2 模块拆分与无环依赖契约

保持既有 crate 依赖方向 `me-base -> me-ecs -> me-physics -> me-scene -> me-editor / me-player` 与 `me-script` 事务宿主隔离不变：

| Crate | 新增／修改文件 | 行数预算 | 核心职责 |
| :--- | :--- | :--- | :--- |
| `me-physics` | 新增 `src/one_way2d.rs` | `<= 420` 行 | 定义 `OneWayPlatform2D`、`PassThroughTarget2D`、`PassThroughTable2D`、`ResolvedOneWayCollider` 与 `OneWayHooks<'a>`（实现 `rapier2d::pipeline::PhysicsHooks`） |
| `me-physics` | 修改 `src/colliders2d.rs`、`src/world2d.rs`、`src/lib.rs` | 各文件 `<= 550` 行 | 为有效单向实心碰撞体注入 `ActiveHooks::MODIFY_SOLVER_CONTACTS`，在固定步前后同步世界法向、唤醒脏接触对并推进下穿计时 |
| `me-scene` | 新增 `src/format/records.rs` 与 `src/format/legacy/v11.rs`；修改 `src/format.rs`、`src/format/binary.rs`、`src/transaction.rs` | `format.rs` 降至 `<= 580` 行 | 序列化 `EntityRecord.one_way_platform_2d`，提供 `MSCENE02..MSCENE11` 与旧版 `.mscene.ron` 无损升级及单事务撤销／重做 |
| `me-script` | 修改 `src/host_api.rs`（或拆分 `src/host_physics2d.rs`） | 单文件 `<= 550` 行 | 暴露 QuickJS 暂存指令 `StagedOp::AllowOneWayPassThrough2D` / `ClearOneWayPassThrough2D`，异常时自动回滚 |
| `me-editor` / `me-player` | Inspector 面板、2D 视口单向法向弧形 Gizmo、双端桥接执行器 | 新增独立子模块 `<= 350` 行 | 可视化编辑 `OneWayPlatform2D`、传感器冲突提示、`Play / Stop` 快照恢复与无头夹具验收 |

### 1.3 有效碰撞体范围与交互真值矩阵

`OneWayPlatform2D` 是实体级声明式组件，按以下规则绑定同实体上的 2D 碰撞体：

| 实体碰撞体配置 | `OneWayPlatform2D` 状态 | Rapier `ActiveHooks` | 物理求解与事件行为 |
| :--- | :--- | :--- | :--- |
| `Collider2D`（`enabled: true, is_sensor: false`，含 `Cuboid` / `Circle` / `CapsuleY`） | `Some(ow)` 且 `ow.enabled == true` | `ActiveHooks::MODIFY_SOLVER_CONTACTS` | **单向实心碰撞生效**：按第 2 章流形状态机过滤接触并驱动 `CollisionEvent2D` |
| `TilemapCollider2D`（`enabled: true, is_sensor: false`，含 `Grid` / `Merged` 分块） | `Some(ow)` 且 `ow.enabled == true` | 所有分块句柄均设为 `MODIFY_SOLVER_CONTACTS` | **整张瓦片图层共享单向契约**：跨相邻分块滑行由 `Overlaps` 引用计数保持连续支撑，不产生伪 `Exit/Enter` |
| 任一碰撞体 `is_sensor == true`（无论 `Collider2D` 或 `TilemapCollider2D`） | `Some(_)` | `ActiveHooks::empty()` | **单向过滤不生效**：保留双侧传感器重叠检测与 `TriggerEvent2D`，每个实体去重记录 1 条诊断 `OneWayOnSensorIgnored { entity }` |
| 碰撞体 `enabled == false`、实体非激活（`!SceneHierarchy::is_active`）或实体无任何 2D 碰撞体 | `Some(_)` | 不生成 Rapier 碰撞体 | **组件静默保留**：ECS 与场景归档保留配置值，运行期不注册物理句柄，不报错 |
| 实心碰撞体未挂载 `OneWayPlatform2D`，或 `ow.enabled == false` | `None` 或 `enabled == false` | `ActiveHooks::empty()` | **标准双向实心碰撞**：完全命中 Rapier 接触回收快路径，与历史场景行为逐位一致 |
| 碰撞双方实体**同时**携带有效 `OneWayPlatform2D`（平台 $A$ 与平台 $B$ 互撞） | 双方 `enabled == true` | `MODIFY_SOLVER_CONTACTS` | **对称合取判定**：仅当接触对同时满足 $A$ 的允许条件**且**满足 $B$ 的允许条件（且任一方均未对另一方激活暂时下穿）时保留求解接触，否则清空 `solver_contacts` |

> [!IMPORTANT]
> **空间几何查询契约（`raycast` / `raycast_all` / `intersect_point`）**：`queries2d.rs` 执行纯几何场景查询，默认**不因 `OneWayPlatform2D` 丢弃射线或点查询命中**（从平台下方朝上发射检测射线仍返回命中点与下表面法向 `normal`，脚本可通过 `hit.normal` 与支撑方向点积区分上下表面，保证既有视线检测与探地射线零回归）。

---

## 2. 数据模型、局部法向变换与接触过滤数学契约

### 2.1 `OneWayPlatform2D` 组件定义与参数消毒规则

```rust
#[derive(
    Component, Clone, Copy, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct OneWayPlatform2D {
    /// 是否启用单向过滤；为 false 时退化为普通双向实心碰撞体。
    pub enabled: bool,
    /// 实体局部空间下的外法向（支撑面朝向），默认 [0.0, 1.0]（局部 +Y）。
    pub local_up: [f32; 2],
    /// 允许产生物理支撑的法向扇区全角（单位：度），默认 120.0°（半角 60.0°）。
    pub surface_arc_deg: f32,
    /// 允许建立初始支撑的最大预步等效穿透深度（世界单位：米），默认 0.08。
    pub max_penetration: f32,
}

impl Default for OneWayPlatform2D {
    fn default() -> Self {
        Self {
            enabled: true,
            local_up: [0.0, 1.0],
            surface_arc_deg: 120.0,
            max_penetration: 0.08,
        }
    }
}
```

| 字段 | 默认值 | 合法有限值域 | 越界／非有限值（`NaN` / `±Inf`）消毒规则（`sanitized()`） |
| :--- | :--- | :--- | :--- |
| `enabled` | `true` | `bool` | 原样保留 |
| `local_up` | `[0.0, 1.0]` | 分量有限且模长 $\|\mathbf{u}\| \ge 10^{-5}$ | 若任一分量非有限或 $\|\mathbf{u}\| < 10^{-5}$，回退为 `[0.0, 1.0]` 并按实体去重发射 1 次警告诊断 `InvalidOneWayNormal2D { entity }`；否则归一化为单位向量 |
| `surface_arc_deg` | `120.0` | `[1.0, 180.0]` | 若非有限则回退 `120.0`；否则 `clamp(1.0, 180.0)`。半角余弦阈值 $\cos\theta_{\max} = \cos(\frac{\pi}{360}\cdot\text{surface\_arc\_deg})$（默认 $\theta_{\max}=60^\circ, \cos\theta_{\max}=0.5$） |
| `max_penetration` | `0.08` | `[0.0, 4.0]` | 若非有限则回退 `0.08`；否则 `clamp(0.0, 4.0)` |

### 2.2 世界支撑外法向推导（含旋转与父子镜像缩放）

设平台实体 $P$ 由 `transforms2d::TransformFrame` 解析得到世界旋转角 $\theta_w$（Z 轴弧度）与带符号二维世界缩放 $\mathbf{s}_w = (s_x, s_y)$，局部消毒单位向量为 $\hat{\mathbf{u}} = (u_x, u_y)$。注意法向量在非均匀缩放与镜像翻转下变换遵循逆转置（余向量）法则，二维下带符号变换规则定义为：

1. **镜像与非均匀缩放修正**：
   - 定义带符号轴向因子：
     $$g_x = \frac{\operatorname{sign\_nz}(s_x)}{\max(|s_x|, 10^{-4})}, \qquad g_y = \frac{\operatorname{sign\_nz}(s_y)}{\max(|s_y|, 10^{-4})}$$
     其中 $\operatorname{sign\_nz}(v) = -1.0\ (v < 0)$，否则 $+1.0$。
   - 局部修正向量 $\mathbf{u}' = (g_x u_x,\; g_y u_y)$。当父节点挂载水平镜像 `scale = [-1.0, 1.0]` 时，$u_x$ 自动反向而垂直朝上的 `local_up = [0.0, 1.0]` 保持 $+Y$ 不变；当挂载垂直镜像 `scale = [1.0, -1.0]` 或旋转 $180^\circ$ 时，世界支撑法向自动翻转为 $(0, -1)$（单向顶棚：阻挡下方上升体，放行上方下落体）。
2. **世界旋转与归一化**：
   $$\hat{\mathbf{n}}_p = \operatorname{normalize}\!\begin{bmatrix} \cos\theta_w & -\sin\theta_w \\ \sin\theta_w & \cos\theta_w \end{bmatrix} \mathbf{u}'$$
   若极端退化导致模长 $< 10^{-6}$，回退为 $(\,-\sin\theta_w,\; \cos\theta_w\,)$。`ResolvedOneWayCollider` 在 `synchronize` 与 `push_transforms`（含 `Kinematic` 旋转平台与 `Dynamic` 摆动平台）阶段缓存最新 $\hat{\mathbf{n}}_p$。

### 2.3 流形状态机、穿越阈值与边缘擦过过滤算法

在 `rapier2d 0.36.1` 的 `OneWayHooks::modify_solver_contacts` 中，`context.rigid_mut()` 提供当前流形的：
- `*context.normal`：由 `collider1` 指向 `collider2` 的世界单位接触法向；
- `context.solver_contacts`：尚未转换到质心局部系的世界空间候选接触点列表（`anchor1`、`anchor2` 为世界坐标，`dist` 为扣除 `contact_skin` 后的有符号分离距离，穿透时 `dist < 0`）；
- `*context.user_data`：跨物理步持久化的 `u32` 流形状态槽。由于碰撞对可能两侧均为单向平台，将 `user_data` 按位拆分为低 2 位（`collider1` 作为平台时的状态）与次低 2 位（`collider2` 作为平台时的状态），每个槽位取值：
  - `0 = ONE_WAY_UNKNOWN`（新接触或刚脱离后重建）
  - `1 = ONE_WAY_ALLOWED`（已锁定为有效单向支撑）
  - `2 = ONE_WAY_FORBIDDEN`（已判定为背向进入／超深穿透／暂时下穿放行）

```mermaid
stateDiagram-v2
    [*] --> UNKNOWN: 流形首次建立 / 分离重建
    UNKNOWN --> FORBIDDEN: 暂时下穿生效
    UNKNOWN --> ALLOWED: dot >= cos(theta_max) 且 v_rel_n <= +0.02 且 delta_eff <= max_penetration
    UNKNOWN --> FORBIDDEN: dot < cos(theta_max) 且进入背面穿透(-dist > 0.005)
    UNKNOWN --> UNKNOWN: 侧面擦过(dot < cos(theta_max) 且未深入背面) -> 仅清空本步接触点
    ALLOWED --> FORBIDDEN: 暂时下穿生效 / dot < cos(theta_max)
    ALLOWED --> ALLOWED: dot >= cos(theta_max) 且无暂时下穿(重压微超 max_penetration 仍保持支撑)
    FORBIDDEN --> ALLOWED: 无暂时下穿 且 dot >= cos(theta_max) 且 v_rel_n <= +0.02 且 max(delta_eff) <= 0.005
    FORBIDDEN --> FORBIDDEN: 仍在重叠上升 / 未浮出顶面 / 暂时下穿未解除
```

对平台侧 $P$ 与对端碰撞体 $O$（世界外法向 $\mathbf{n}_{P\to O} = +\mathbf{n}_{\text{manifold}}$ 若 $P=\text{collider1}$，否则 $-\mathbf{n}_{\text{manifold}}$），单步判定精确按以下 4 步顺序执行：

1. **按实体暂时下穿优先短路**：
   若 `PassThroughTable2D::is_exempt(platform_entity, other_entity)` 为真，将该侧流形槽设为 `ONE_WAY_FORBIDDEN`，执行 `solver_contacts.clear()` 并立即返回。
2. **支撑扇区法向对齐检验（消除垂直侧边擦过卡顿）**：
   计算对齐度 $d = \mathbf{n}_{P\to O} \cdot \hat{\mathbf{n}}_p$。若 $d < \cos\theta_{\max}$：
   - 对默认水平平台 $\hat{\mathbf{n}}_p = (0, 1), \cos 60^\circ = 0.5$：角色贴着平台左右垂直侧壁（$\mathbf{n}_{P\to O} = (\pm 1, 0) \implies d = 0.0 < 0.5$）起跳擦过，或顶撞下表面（$\mathbf{n}_{P\to O} = (0, -1) \implies d = -1.0 < 0.5$）时均不满足扇区条件；
   - **侧边擦过不污染后续落顶**：仅当 $d < -0.05$（确属背面进入）或存在候选点深度 $-c.\text{dist} > \text{max\_penetration}$ 时将状态槽写为 `ONE_WAY_FORBIDDEN`；若属纯侧面浅擦过（$|d| \le 0.05$ 且 $-c.\text{dist} \le \text{max\_penetration}$），状态槽保持 `ONE_WAY_UNKNOWN`，使角色跃过平台边角弧顶后落回顶面时无需等待流形销毁即可立即着陆；
   - 清空 `solver_contacts.clear()` 并返回。
3. **预步等效穿透与相对法向速度检验（消除离散高速坠落漏判与半身弹射）**：
   对每个候选接触点 $c$，取刚体在世界锚点处的线速度 $\mathbf{v}_P(c.\text{anchor}_P)$ 与 $\mathbf{v}_O(c.\text{anchor}_O)$，定义：
   - 相对支撑法向速度：$v_{\text{rel}, n}(c) = \big(\mathbf{v}_O(c.\text{anchor}_O) - \mathbf{v}_P(c.\text{anchor}_P)\big) \cdot \hat{\mathbf{n}}_p$；
   - 预步等效穿透深度（扣除本固定步 $\Delta t$ 内朝向支撑面的正向趋近位移）：
     $$\delta_{\text{eff}}(c) = (-c.\text{dist}) - \max\!\big(0,\; -v_{\text{rel}, n}(c)\big) \cdot \Delta t$$
   - 常量阈值：趋近速度容差 $v_{\text{eps}} = +0.02\text{ m/s}$，浮出解锁容差 $\varepsilon_{\text{unlatch}} = 0.005\text{ m}$。
4. **三态转移与接触点提交**：
   - 若原状态为 `ONE_WAY_ALLOWED`：因已通过步骤 1 与步骤 2（$d \ge \cos\theta_{\max}$），**保持 `ONE_WAY_ALLOWED` 并保留全部 `solver_contacts`**（防止角色在平台上叠放重物或受向下冲击导致稳态穿透略超 `max_penetration` 时意外掉穿平台）；
   - 若原状态为 `ONE_WAY_UNKNOWN`：当所有候选点满足 $v_{\text{rel}, n}(c) \le v_{\text{eps}}$ 且 $\delta_{\text{eff}}(c) \le \text{max\_penetration}$ 时，迁入 `ONE_WAY_ALLOWED` 并保留 `solver_contacts`；否则迁入 `ONE_WAY_FORBIDDEN` 并 `solver_contacts.clear()`；
   - 若原状态为 `ONE_WAY_FORBIDDEN`：仅当所有候选点满足 $v_{\text{rel}, n}(c) \le v_{\text{eps}}$ **且** $\delta_{\text{eff}}(c) \le \varepsilon_{\text{unlatch}}$（即对端底面已在预测距离内真正浮出平台顶面并开始回落）时，解锁迁入 `ONE_WAY_ALLOWED` 并保留 `solver_contacts`；否则继续保持 `ONE_WAY_FORBIDDEN` 并 `solver_contacts.clear()`（保证起跳高度不足、在平台厚度内部提前回落的角色平顺落回下方，绝不向上吸附闪现）。

### 2.4 单向接触与 `CollisionEvent2D` 真值表

结合 `events2d.rs` 的实体对有序规约（按 `(SceneHierarchyOrder, Entity)` 排序，约定 `normal` 由 `entity_a` 指向 `entity_b`），单向接触与碰撞事件精确满足下表：

| 序号 | 运动／操作场景 | `solver_contacts` | 物理求解冲量 | 当步 `CollisionEvent2D` | 说明 |
| :---: | :--- | :---: | :---: | :---: | :--- |
| 1 | 从支撑扇区外侧首次落向平台顶面（$\delta_{\text{eff}} \le \text{max\_penetration}$） | 保留（非空） | 正常法向支撑＋切向摩擦 | 恰好 **1 条 `Enter`** | 接触点世界坐标位于顶面 |
| 2 | 在平台顶面持续静止、行走或随刚体睡眠 | 保留（非空） | 持续支撑 | **0 条** | `Overlaps` 引用计数维持 `1`，无重复 `Enter` |
| 3 | 从平台顶面起跳离开或走出平台边缘脱离重叠 | 变为空 | 无 | 恰好 **1 条 `Exit`** | `has_any_active_contact` 由 `true -> false` |
| 4 | 从平台正下方起跳穿过底面、内部直至跃出顶面 | 全程清空 | **0**（线速度仅受重力影响） | **全程 0 条**（`Enter=0, Exit=0`） | 即使中心越过半高导致 MTV 翻转，仍被 `FORBIDDEN` 拦截 |
| 5 | 穿过顶面到达最高点（底面浮出顶面）后回落触顶 | 回落触顶步保留 | 正常支撑着陆 | 回落触顶步恰好 **1 条 `Enter`** | 无论越过顶面 `2.0 m` 还是 `1 mm`（预测距离内）均可靠解锁 |
| 6 | 起跳速度不足，最高点仍陷在平台厚度内部便回落脱离底面 | 全程清空 | **0**（不向上弹射） | **全程 0 条** | $\delta_{\text{eff}} > 0.005\text{ m}$，拒绝半身吸附 |
| 7 | 贴平台左右垂直边缘起跳擦过侧壁（默认 `120°` 扇区） | 清空 | **0**（无水平推挤、无挂壁减速） | **0 条** | $d = 0 < \cos 60^\circ = 0.5$ |
| 8 | 角色在平台静止（含已睡眠）时触发暂时下穿 | 触发后首个固定子步清空 | **0**（立即受重力下落） | 触发后首个固定子步恰好 **1 条 `Exit`** | 同步强制 `wake_up(true)` 破除睡眠短路 |
| 9 | 角色跨 `TilemapCollider2D` 相邻单向分块水平滑行 | 新分块保留接触后旧分块脱离 | 连续平滑支撑 | **0 条** | `Overlaps` 实体对计数 `1 -> 2 -> 1`，无接缝事件抖动 |
| 10 | 运行期将平台 `OneWayPlatform2D.enabled` 由 `true` 改为 `false` | 恢复双向接触 | 立即恢复双向阻挡 | 若此前正处于无接触过滤穿透中则补发 **1 条 `Enter`** | 修改时自动唤醒接触图中相邻动态刚体 |

---

## 3. 物理固定步时序与按实体暂时下穿（Drop-Through）契约

### 3.1 帧内阶段与固定子步精确时序

```mermaid
sequenceDiagram
    participant First as Stage::First
    participant Script as Stage::Update (QuickJS / Gameplay)
    participant Sync as PhysicsFixedUpdate::synchronize
    participant Step as Rapier Pipeline (substeps 1..N)
    participant Post as Post-Substep & EventCollector

    First->>First: clear_physics_events_2d() 清空上一帧事件
    Script->>Script: 调用 allowOneWayPassThrough(actor, platform?, durationSec)
    Note over Script: 写入 ScriptHostAdapter 暂存队列；若脚本抛错则整次调用回滚丢弃
    Script->>Sync: 脚本成功返回，提交暂存指令至 PhysicsWorld2D::pass_through
    Sync->>Sync: 1. cleanup 清理已销毁/失活实体的句柄与失效下穿记录
    Sync->>Sync: 2. 更新碰撞体 ActiveHooks 与 ResolvedOneWayCollider 世界法向
    Sync->>Sync: 3. 对新增下穿请求与变更平台执行 wake_up(true) 唤醒相邻动态体
    loop 每个固定子步 dt = fixed_dt (最多 max_substeps)
        Step->>Step: NarrowPhase 调用 OneWayHooks::modify_solver_contacts
        Step->>Post: 收集 Started/Stopped 转换并求解约束积分
        Post->>Post: PassThroughTable2D 扣减 dt，结合几何重叠保持(overlap-hold)回收过期项
        Post->>Post: EventCollector 将 Started/Stopped 转为 CollisionEvent2D(Enter/Exit)
    end
    Post->>Post: writeback 写回 Dynamic 刚体 LocalTransform / WorldTransform
```

### 3.2 按实体暂时下穿的数据结构与生命周期规则

`PassThroughTable2D` **纯属运行期瞬态状态**，保存在 `PhysicsWorld2D` 资源内部，严禁写入 `.mscene.ron` / `.mscene.bin` 资产文件：

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PassThroughTarget2D {
    /// 仅豁免指定单向平台实体对 actor 的单向支撑。
    Platform(Entity),
    /// 豁免当前及有效期内所有单向平台实体对 actor 的单向支撑（角色按下“下跳”快捷语义）。
    AnyOneWayPlatform,
}

#[derive(Clone, Copy, Debug)]
pub struct PassThroughEntry2D {
    pub actor: Entity,
    pub target: PassThroughTarget2D,
    /// 剩余计时秒数（>= 0.0）；归零后仍受几何重叠保持（overlap-hold）保护直至完全脱离。
    pub remaining_sec: f32,
}
```

#### 核心状态演进规则

1. **计时与零时长单脉冲语义（`duration_sec >= 0.0`）**：
   - `duration_sec == 0.0` 是显式合法输入，表示“单步脉冲下穿：若当前正站在单向平台上则立即脱开并保持豁免直至身体完全穿过该平台；若当前未与平台重叠则在 1 个固定子步后立即过期”。
   - 典型手柄／键盘容错窗口可传 `duration_sec = 0.15..0.25`（提前按“下＋跳”缓冲）。为防止异常超大值常驻，有限正数上限钳制为 `MAX_PASS_THROUGH_DURATION_SEC = 10.0`。
   - 同一 `(actor, target)` 重复调用时，按 `entry.remaining_sec = entry.remaining_sec.max(clamped_duration)` 幂等刷新计时，不重复插入条目。
2. **几何重叠保持（Overlap-Hold）——杜绝慢速下穿中途卡死与保证重复进入**：
   - 每个固定子步求解完成后，先更新 `entry.remaining_sec = (entry.remaining_sec - fixed_dt).max(0.0)`。
   - 当 `entry.remaining_sec == 0.0` 时，检查 `actor` 的所有实心碰撞体与目标单向平台（`Platform(P)` 或所有当前激活单向平台）在 `narrow_phase` 接触图中是否存在任意几何接触点满足 `tracked_point.dist <= OVERLAP_HOLD_EPS`（`0.005 m`，注意 `modify_solver_contacts` 清空的是 `manifold.data.solver_contacts`，而窄相几何流形的 `manifold.points` 仍精确记录真实几何穿透 `dist`！）：
     - **仍重叠（`dist <= 0.005 m`）**：保留该豁免条目继续生效，防止厚平台或低重力下落中途重新触发支撑；
     - **已几何分离（无任何点 `dist <= 0.005 m`）**：立即移除该条目！角色随后再次从上方落下或重新跳上平台时（**重复进入**），单向支撑与 `CollisionEnter2D` 立即 100% 恢复。
   - **针对 `AnyOneWayPlatform` 通配条目的精准收敛**：当通配条目在首个子步生效或计时归零时，仅对当时实际处于几何重叠（`dist <= 0.005 m`）的具体平台集合降级绑定为 `Platform(P_i)` 继续执行重叠保持，避免角色在下穿厚平台 $P_1$ 的同时横移跳向旁边更高的新平台 $P_2$ 时误穿 $P_2$。
3. **休眠刚体强制唤醒契约（接触中下穿必达保障）**：
   - 当 `allow_one_way_pass_through` 注册成功（或 `clear_one_way_pass_through` 提前取消）时，立即将该 `actor` 加入 `dirty_wake_entities` 队列；
   - 在紧随其后的 `PhysicsWorld2D::synchronize` 中，若 `actor`（及具体 `Platform(P)` 若带动态／运动学刚体）存在 Rapier `RigidBodyHandle`，必须调用 `rb.wake_up(true)`，强制置位 `awake_body_mask`；
   - 由此确保即使角色已在平台上静止超过 Rapier 默认 `2.0 s` 进入深度睡眠（`rb.is_sleeping() == true`），下穿指令发出的**第 1 个固定子步**也必定进入 `process_pair -> modify_solver_contacts`，当步输出 `1` 条 `CollisionExit2D` 并获得向下重力加速度 $\Delta v_y = g_y \cdot \Delta t$。

### 3.3 无效引用校验与宿主／脚本 API 签名

#### Rust 原生接口（`PhysicsWorld2D`）

```rust
impl PhysicsWorld2D {
    /// 请求让 `actor` 暂时下穿指定单向平台（`Some(platform)`）或所有单向平台（`None`）。
    /// 当引用无效、实体失活、碰撞体缺失/为传感器或 `duration_sec` 非法时安全无副作用并返回 `false`。
    pub fn allow_one_way_pass_through(
        &mut self,
        world: &World,
        actor: Entity,
        platform: Option<Entity>,
        duration_sec: f32,
    ) -> bool;

    /// 立即撤销 `actor` 的全部未决下穿豁免并唤醒其刚体；返回是否实际移除了至少一条记录。
    pub fn clear_one_way_pass_through(&mut self, actor: Entity) -> bool;

    /// 查询 `(platform, actor)` 当前子步是否处于暂时下穿豁免状态（供钩子与测试断言读取）。
    pub fn is_one_way_pass_through_active(&self, platform: Entity, actor: Entity) -> bool;
}
```

#### 无效引用（Invalid Reference）全矩阵防御规则

以下任一情形调用 `allow_one_way_pass_through` 均**不得 panic、不得污染 `PassThroughTable2D`、不得唤醒无关刚体**，统一返回 `false`：

1. `duration_sec.is_nan() || duration_sec.is_infinite() || duration_sec < 0.0`；
2. `actor == Entity::PLACEHOLDER`、`world.get_entity(actor).is_err()`（已 `despawn` 或过期代数句柄）或 `!SceneHierarchy::is_active(world, actor)`；
3. `actor` 未挂载启用的非传感器实心碰撞体（无 `Collider2D` / `TilemapCollider2D`，或 `enabled == false`，或 `is_sensor == true`）；
4. 当传入 `Some(platform)` 时：
   - `platform == actor`（自引用）；
   - `platform == Entity::PLACEHOLDER`、`world.get_entity(platform).is_err()` 或 `!SceneHierarchy::is_active(world, platform)`；
   - `platform` 未挂载 `OneWayPlatform2D { enabled: true, .. }`，或 `platform` 无启用的非传感器实心碰撞体。
5. **运行期中途销毁清理**：若豁免生效期间 `actor` 或 `platform` 被 `despawn`、设为 `SceneActive(false)`、移除碰撞体或改为 `is_sensor = true`，`PhysicsWorld2D::cleanup` 在当帧 `synchronize` 步首自动清除所有关联 `PassThroughEntry2D`，绝不残留悬空 `Entity`。

#### QuickJS 脚本 API（`me-script` 事务暂存契约）

在全局脚本宿主命名空间暴露（遵循既有 `ScriptEntityRef` 实体 ID 传参规范与 `StagedOp` 事务提交模型）：

- `me.physics2d.allowOneWayPassThrough(actorEntityId, platformEntityIdOrNull, durationSec = 0.2): boolean`
  - 脚本回调执行期先做参数类型与非负有限浮点数校验；通过后推入 `StagedOp::AllowOneWayPassThrough2D { actor_id, platform_id, duration_sec }`；
  - 若同一脚本回调后续抛出未捕获 JS 异常，`HostBridge` 按既有原子回滚语义整批丢弃该回调产生的全部 `StagedOp`，物理世界零状态变更。
- `me.physics2d.clearOneWayPassThrough(actorEntityId): void`
  - 推入 `StagedOp::ClearOneWayPassThrough2D { actor_id }`，在固定步同步前清除该实体的下穿豁免。

---

## 4. 场景归档、历史兼容、编辑器交互与 `Play / Stop` 恢复

### 4.1 `.mscene.ron` 与 `.mscene.bin` 归档扩展及历史版本兼容

1. **`EntityRecord` 新增可选字段**：
   ```rust
   #[serde(default, skip_serializing_if = "Option::is_none")]
   pub one_way_platform_2d: Option<OneWayPlatform2D>,
   ```
   - 序列化写出时：未挂载 `OneWayPlatform2D` 的实体在 `.mscene.ron` 中完全省略该字段，保持现有场景文本精简与最小 diff；挂载时经 `OneWayPlatform2D::sanitized()` 写出确定性有限值。
   - 反序列化载入时：统一执行 `OneWayPlatform2D::sanitized()` 兜底手工编辑的越界 RON 参数。
2. **二进制魔数与单调版本演进**：
   - 将当前 `SCENE_SCHEMA_VERSION` 单调递增 `N -> N + 1`（基于当前仓库 `11 -> 12`，`SCENE_BIN_MAGIC` 升级为 `b"MSCENE12"`）；
   - 在 `crates/me-scene/src/format/legacy/v11.rs` 中冻结 `v11` 的 `rkyv` 归档结构并映射 `one_way_platform_2d: None`，在 `binary.rs::load_scene_bin` 串接 `MSCENE11 -> upgrade_scene`，完整保留 `MSCENE02..MSCENE11` 二进制场景与 `schema_version: 1..=11` `.mscene.ron` 历史资产的零改动直读能力；
   - 将 `format.rs` 中与网格／光照相关的 `SerializedMeshRenderer`、`SerializedDirLight`、`SerializedPointLight` 抽离至子模块 `src/format/records.rs`，确保 `crates/me-scene/src/format.rs` 总行数降至 `<= 580` 行，符合架构门禁。
3. **Prefab 实例化与实体复制（Duplicate）**：
   - `instantiate_prefab` 与编辑器复制实体时，完整拷贝 `OneWayPlatform2D` 声明式配置；
   - **绝不拷贝** `PassThroughTable2D` 中的运行期暂时下穿记录。

### 4.2 编辑器 Inspector、2D Gizmo 与单事务 `Undo / Redo`

1. **Inspector 组件面板**：
   - 支持在任意含 `LocalTransform` 的实体上通过 `Add Component -> Physics 2D -> One-Way Platform 2D` 添加或移除 `OneWayPlatform2D`；
   - 控件绑定：`Enabled`（复选框）、`Local Up`（二维方向向量输入＋快捷预设按钮 `Up [0,1]` / `Down [0,-1]` / `Left [-1,0]` / `Right [1,0]`）、`Surface Arc (°)`（滑条 `1.0..=180.0`，默认 `120.0`）、`Max Penetration`（拖拽数值框 `0.0..=4.0`，步进 `0.01`，默认 `0.08`）；
   - **配置冲突即时提示**：若同实体碰撞体当前为 `is_sensor == true`，Inspector 顶部显示非阻塞黄色提示条：*“当前碰撞体为 Trigger Sensor，单向平台物理阻挡不会生效”*；若同实体尚未挂载 `Collider2D` 或 `TilemapCollider2D`，提示需配合实心 2D 碰撞体使用。
2. **Scene 2D 视口单向 Gizmo**：
   - 选中携带 `OneWayPlatform2D` 的激活实体时，以碰撞体世界中心为起点绘制青绿色单位支撑外法向箭头 $\hat{\mathbf{n}}_p$，并以半透明扇弧绘制 $\pm \tfrac{1}{2}\text{surface\_arc\_deg}$ 允许着陆锥角；`enabled == false` 时改为虚线灰显，使策划一眼识别旋转平台、镜像节点或倒置顶棚的实际单向朝向。
3. **撤销／重做事务（`SceneTransaction`）**：
   - 添加／移除 `OneWayPlatform2D`、拖拽滑条连续修改 `surface_arc_deg` 或 `local_up` 均归并提交为**单笔** `EntitySnapshotDiff` 事务；执行 `Undo` / `Redo` 后，`PhysicsWorld2D::synchronize` 自动刷新 `ActiveHooks` 并唤醒相邻接触刚体。

### 4.3 `Play / Pause / Step / Stop` 双端生命周期契约

| 会话动作 | `OneWayPlatform2D` 组件 | `PassThroughTable2D` 与流形 `user_data` | 行为保证 |
| :--- | :--- | :--- | :--- |
| **进入 `Play`** | 沿用编辑态快照生成运行世界 | 全新空表初始化（`len == 0`） | 首个固定步按初始姿态正常解算 |
| **`Pause`** | 冻结当前运行态值 | 冻结 `remaining_sec` 倒计时（不随渲染帧流逝） | 暂停期间不丢失已触发的下穿窗口 |
| **`Step`（单步推进）** | 执行恰好 1 个固定物理步 | 推进 1 次 `fixed_dt` 与重叠保持判定 | 便于逐帧核查 `Exit` 事件与穿透深度 |
| **`Stop`（退出运行）** | 由 `restore_scene_snapshot` 精确还原编辑态属性 | `reset_physics_2d` 彻底清空 `PassThroughTable2D`、接触流形与 `PhysicsEvents2D` | 连续多次 `Play -> 下穿 -> Stop -> Play` **零状态串染** |

---

## 5. 原创碰撞夹具、8 类必测边界真值表与双端验证方案

### 5.1 原创碰撞夹具目录与资产配对规范

所有验收夹具均为项目内原创纯文本资产（无外部版权二进制网格或贴图），置于 `assets/physics-2d-one-way/` 并附带配对 `.meta`（提交前通过 `npm run check:asset-meta` 校验）：

```text
assets/physics-2d-one-way/
├── one_way_gym.mscene.ron          # 含 S1~S6 单向平台测试台与 Tilemap 双分块单向层
├── one_way_gym.mscene.ron.meta
├── legacy_two_way_ref.mscene.ron   # S8 旧版双向碰撞对照场景（无 one_way_platform_2d 字段）
├── legacy_two_way_ref.mscene.ron.meta
└── scripts/
    ├── one_way_gym_probe.js        # 驱动 S5 下穿、S6 重入与 S7 无效引用探针并记录固定步断言
    └── one_way_gym_probe.js.meta
```

#### 标准物理基准参数（`one_way_gym.mscene.ron`）

- 全局物理配置：`gravity = [0.0, -9.81]`，`fixed_dt = 1.0 / 60.0`（`0.0166667 s`），`max_substeps = 4`。
- 标准测试角色实体（`Actor_*`）：`RigidBody2D::Dynamic`（`gravity_scale = 1.0, linear_damping = 0.0, lock_rotation = true`），`Collider2D::Cuboid { half_extents: [0.25, 0.40] }`，`friction = 0.8, restitution = 0.0`。
- 标准水平单向平台（`Deck_Flat`）：中心 `(0.0, 2.00)`，`RigidBody2D::Fixed`，`Collider2D::Cuboid { half_extents: [2.00, 0.20] }`（顶面 $y_{\text{top}} = 2.20$，底面 $y_{\text{bot}} = 1.80$，左右侧壁 $x = \pm 2.00$），`OneWayPlatform2D { enabled: true, local_up: [0.0, 1.0], surface_arc_deg: 120.0, max_penetration: 0.08 }`。

### 5.2 八类必测边界逐场景数值与事件真值表

| 场景编号与边界类别 | 初始状态与输入激励 | 关键固定步时序（`dt = 1/60 s`）与坐标判据 | `CollisionEvent2D` 真值断言 |
| :--- | :--- | :--- | :--- |
| **S1：从上方进入着陆**<br>（Top-Down Entry） | `Actor_S1` 置于 `(0.0, 2.95)`（底面 `2.55 > 2.20`），初速 `[0.0, 0.0]` 自由下落 | 第 **15~16** 步首次触达顶面（预步穿透 `< 0.03 m <= 0.08 m`）；第 **60** 步稳态中心 $y \in [2.595, 2.605]$，线速度 $|v_y| < 10^{-3}\text{ m/s}$ | 累计 `Enter == 1`（法向指向角色 `+Y`），`Exit == 0` |
| **S2：从下方进入穿越并弧顶回落**<br>（Bottom-Up & Apex Landing） | `Actor_S2` 置于 `(0.0, 1.10)`（顶面 `1.50 < 1.80`），初速 `[0.0, +8.40]` 向上起跳 | 第 **3** 步触底面、第 **13** 步完全穿出顶面（中心 $y \approx 2.672, v_y \approx +6.274\text{ m/s}$，与纯抛体公式偏差 $< 10^{-4}$）；第 **51** 步达最高点 $y \approx 4.627$；第 **89~90** 步回落触顶（$v_y \approx -6.315\text{ m/s}$，扣除单步趋近位移后 $\delta_{\text{eff}} < 0$ 解锁）；第 **130** 步稳态停在 $y \in [2.595, 2.605]$ | 第 1~88 步（上升穿越全过程）`Enter == 0, Exit == 0`；第 89~130 步回落着陆累计 `Enter == 1, Exit == 0` |
| **S3：旋转平台与镜像顶棚**<br>（Rotated `+30°` & Inverted `180°`） | ① `Deck_Slope30` 中心 `(8.0, 2.0)`，绕 Z 轴旋转 `+30°`（$\hat{\mathbf{n}}_p = (-0.5, 0.8660)$，`friction = 0.8 > tan 30°`）；分别从斜面上方下落与斜面正下方垂直上跳；<br>② `Deck_Inverted` 挂载 `scale = [1.0, -1.0]`（$\hat{\mathbf{n}}_p = (0.0, -1.0)$） | ① 斜面上方下落体停稳于斜面上表面，下方上跳体无减速穿过斜面；<br>② 镜像顶棚对上方自由落体完全放行穿过，对下方上跳体产生向下阻挡反弹 | ① 斜面上落体 `Enter == 1`（事件法向与 `(-0.5, 0.8660)` 夹角 `< 1°`），斜面下穿体 `Enter == 0`；<br>② 镜像顶棚上方落体 `Enter == 0`，下方撞击体 `Enter == 1` |
| **S4：垂直侧边擦过**<br>（Grazing Side Edge） | `Actor_S4` 置于 `(2.24, 1.10)`（左边缘 `x = 1.99`，嵌入 `Deck_Flat` 右侧壁 `x = 2.00` 内 `1 cm`），初速 `[0.0, +7.50]` 沿边缘垂直上跳 | 流形外法向为 `(+1.0, 0.0)`，$d = 0.0 < \cos 60^\circ = 0.5$，全程清空侧壁接触；全程水平坐标保持 $|x - 2.24| < 10^{-5}$（零横向弹开），上升速度与自由抛体一致 | 全程 `Enter == 0, Exit == 0` |
| **S5：接触与休眠中暂时下穿**<br>（Resting & Sleeping Drop-Through） | `Actor_S5` 在 `Deck_Flat` 上静置 **150** 步（`2.50 s`），确认 `is_sleeping == true`；第 **151** 步调用 `allowOneWayPassThrough(Actor_S5, Deck_Flat, 0.0)`（零时长单脉冲下穿） | 第 **151** 步刚体立即唤醒（`is_sleeping == false`），速度变为 $v_y \approx -0.1635\text{ m/s}$；尽管 `duration_sec == 0.0`，几何重叠保持（Overlap-Hold）在随后 **29** 步内持续放行，第 **181** 步（`+0.50 s`）顶面低于 `1.795`（$y \approx 1.333$）完全脱离平台且豁免条目自动回收 | 着陆阶段 `Enter == 1`；第 **151** 步当步精确产生 **`Exit == 1`**；第 152~190 步下落穿过期间无额外 `Enter / Exit` |
| **S6：下穿过期后重复进入**<br>（Repeated Entry After Drop-Through） | 接续 `S5`：在第 **185** 步（豁免已随几何分离自动清除）将 `Actor_S5` 赋予向上速度 `[0.0, +9.00]` 再次自下而上跃过 `Deck_Flat` 并回落（或复位至 `(0.0, 2.95)` 二次下落） | 上升穿过阶段再次无阻放行；越过顶面回落后再次稳态停在 $y \in [2.595, 2.605]$，不发生二次漏穿 | 二次上升阶段 `Enter == 0`；二次回落着陆阶段精确新增 **`Enter == 1`**（全流程累计 `Enter == 2, Exit == 1`） |
| **S7：无效引用与传感器排斥**<br>（Invalid References & Sensor Guard） | 脚本与原生测试依次调用：<br>① 已 `despawn` 的旧实体 ID；<br>② `SceneActive(false)` 失活实体；<br>③ 未挂碰撞体的空节点与 `is_sensor: true` 触发器实体；<br>④ `duration_sec = -1.0` 与 `f32::NAN`；<br>⑤ 对正处于下穿途中的 `Actor_Tmp` 执行 `despawn` | ①~④ 全部返回 `false`，`PassThroughTable2D` 条目数保持 `0`；传感器实体挂 `OneWayPlatform2D` 时从上下两侧穿过均正常触发 `TriggerEvent2D` 且记录 1 条去重 `OneWayOnSensorIgnored`；⑤ `cleanup` 当步回收条目，无 panic | 无效调用产生 **0** 条物理事件变更；传感器上下双向均精确产出 `TriggerEvent2D(Enter -> Exit)` |
| **S8：旧碰撞场景兼容与瓦片接缝**<br>（Legacy Compat & Tilemap Seam） | ① 加载不含 `one_way_platform_2d` 的 `legacy_two_way_ref.mscene.ron` 及 `MSCENE11` 二进制快照，从下方撞击普通双向平台；<br>② 在挂载 `TilemapCollider2D + OneWayPlatform2D` 的跨 Chunk（`chunk_size = 16`）水平单向瓦片桥面上以 `v_x = +4.0 m/s` 滑行越过分块边界 | ① 旧场景无损升级，普通平台挂 `ActiveHooks::empty()`，下方撞击被完全阻挡反弹；<br>② 瓦片桥下方上跳无阻穿过，上方跨分块滑行高度恒定无颠簸卡顿 | ① 旧双向平台下方撞击正常产出 `Enter == 1 -> Exit == 1`；<br>② 跨瓦片分块滑行期间 `Exit == 0`（无接缝伪断开） |

### 5.3 验证命令、产物路径纪律与批次测试登记

遵循仓库 `AGENTS.md` 文档与测试批次规范：

1. **临时产物隔离**：任何无头运行诊断 JSON、帧采样日志统一输出至 `tmp/docs-artifacts/physics-2d-one-way/`（如 `tmp/docs-artifacts/physics-2d-one-way/gym-report.json`），**严禁写入 `docs/` 或纳入 Git 暂存区**。
2. **推荐自动化测试与复现入口**（实现任务交付时随代码补充并按批次执行）：
   - 架构与资产配对快速检查（单任务提交前必跑）：
     ```powershell
     python scripts/check-arch.py
     npm run check:asset-meta
     ```
   - 物理内核与场景归档定向单测（覆盖 S1~S8）：
     ```powershell
     cargo test -p me-physics one_way
     cargo test -p me-scene one_way
     ```
   - Editor / Player 双端夹具一致性验收（累计满 3 个功能／修复任务批次合并执行）：
     ```powershell
     cargo run -p me-editor -- --headless-physics-2d-one-way assets/physics-2d-one-way/one_way_gym.mscene.ron --out tmp/docs-artifacts/physics-2d-one-way/editor-gym.json
     cargo run -p me-player -- --scene assets/physics-2d-one-way/one_way_gym.mscene.ron --steps 240 --report tmp/docs-artifacts/physics-2d-one-way/player-gym.json
     ```
   - 双端一致性判据：`editor-gym.json` 与 `player-gym.json` 在 S1~S8 各关键帧的刚体位置误差 `< 1e-5`、`CollisionEvent2D` 序列逐条完全一致，且 `Stop` 后编辑态实体坐标与 `PassThroughTable2D` 清零状态 100% 复原。
