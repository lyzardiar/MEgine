# 2D 距离与弹簧关节（DistanceJoint2D / SpringJoint2D）Inspector 与 Scene 工具 UE 规范

- **任务编号**：`task_8f9657d6`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[physics-2d-distance-spring.md](physics-2d-distance-spring.md)（`task_81a30a32`，提交基线 `b53cf1b`）
- **关联界面与物理基线**：[physics-2d-joints-ue.md](physics-2d-joints-ue.md) · [physics-2d-joints.md](physics-2d-joints.md) · [physics-2d-ue.md](physics-2d-ue.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md) · [script-component-lifecycle.md](script-component-lifecycle.md)
- **源码衔接锚点**：[physics_2d.rs](../../crates/me-editor/src/physics_2d.rs) · [form.rs](../../crates/me-editor/src/physics_2d/form.rs) · [joints.rs](../../crates/me-editor/src/physics_2d/joints.rs) · [joints_form.rs](../../crates/me-editor/src/physics_2d/joints_form.rs) · [joints_gizmo.rs](../../crates/me-editor/src/physics_2d/joints_gizmo.rs) · [joints_picker.rs](../../crates/me-editor/src/physics_2d/joints_picker.rs) · [check-arch.py](../../scripts/check-arch.py)

---

## 0. 视觉令牌、架构门禁切分与自绘渲染铁律

### 0.1 模块行数门禁切分（严守单文件 `<= 600` 行与 `controls.rs` 零净增）

当前 `crates/me-editor/src/physics_2d.rs` 为 `522` 行、`crates/me-editor/src/controls.rs` 为 `999` 行。实现 `DistanceJoint2D` 与 `SpringJoint2D` 编辑器能力时，**严禁向 `controls.rs` 增加净行数**（复用已接入的 `physics_2d::handle_command`、`joints_gizmo::{press, motion, finish}` 与 `controls/window.rs::handle_window_focus_lost` 分发链路），并按表 0-1 控制各子模块体积：

| 模块路径 | 行数上限 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/physics_2d.rs` | `<= 555` 行 | 扩展 `has_joint` 覆盖四类关节，在 `Field::validate` 中补充距离（`[0.0, 1.0e6]`）与弹簧刚度／阻尼（`[0.0, 1.0e12]`）校验规则。 |
| `crates/me-editor/src/physics_2d/joints.rs` | `<= 420` 行 | 扩展 `KINDS` 为 `[Fixed, Hinge, Distance, Spring]` 全序数组，实现 `auto_configure_distance` 编辑态联动（B1–B4、B7）、`[Snap Distance]`／`[Snap Rest Length]`、`[Swap Min/Max]` 与单事务写回。 |
| `crates/me-editor/src/physics_2d/distance_spring_form.rs` | `<= 380` 行 | 构建 `P2FoldDistanceJoint` 与 `P2FoldSpringJoint` 面板、R1–R4 工况提示、弹簧阻尼比 $\zeta$ 三模态预览、无损消毒回退提示与 `Play / Pause` 实时距离／径向速度／弹簧力遥测（由 `joints_form.rs` 调用）。 |
| `crates/me-editor/src/physics_2d/joints_gizmo.rs` + `distance_spring_gizmo.rs` | 单文件 `<= 420` 行 | 在 `Scene · 2D` 绘制距离双止挡圆弧、行程标尺、越界虚线、8 匝 20 顶点锯齿弹簧波纹、原长刻度与重合圆环／兜底轴向标，处理 `P2Handle_Dist*` 与 `P2Handle_Spring*` 拖拽预览、取消回滚与单事务提交。 |
| `crates/me-editor/src/headless_physics_2d/`（或 `headless_canvas/physics_distance_spring/`） | 单文件 `<= 420` 行 | 承载 `--nographics --verify-physics-2d-distance-spring <out_dir>` 的创建挂载、手柄拖拽、镜像缩放、`200 px` 窄栏几何与 `Main`／`DegenerateAndRemoval` 双场景 `60 Hz` 真值校验。 |

### 0.2 关节与弹性反馈视觉色彩令牌

| 语义用途 | 令牌／色值 | 线宽／尺寸 | 适用控件与 Scene 2D 图元 |
| :--- | :--- | :--- | :--- |
| 骨架连线／平衡态／欠阻尼提示 | `SENSOR` `#38BDF8`（线框 Alpha `BF` / `E6`） | `1.5 px` / `8 × 8 px` | `scene_view::joint_bone`、`AnchorHandleA`、外止挡弧 `r_max`（`#38BDF8E6`）、平衡态弹簧波纹（`#38BDF8E6`）、欠阻尼模态提示。 |
| 刚性有效／受压态／临界与过阻尼 | `SOLID` `#57E389`（线框 Alpha `CC` / `E6`） | `1.5 ~ 2.0 px` / `7 × 7 px` | Hierarchy 合法刚体拖放高亮、行程标尺段 $S_{\min}\to S_{\max}$（`#57E389CC`）、受压弹簧波纹（`#57E389E6`）、原长手柄 `SpringRest`、$\zeta \ge 1$ 阻尼轴芯。 |
| 拉伸受拉态（胡克张力区） | `#FB923CE6`（暖橙） | `1.5 px` | `SpringJoint2D` 实时距离 $d > L_0 + \varepsilon_{\text{band}}$ 时的锯齿弹簧波纹 `scene_view::spring_coil`。 |
| 警戒／内止挡／越界／失配提示 | `pk::WARN` `#F5A524`（线框 Alpha `E6`） | `1.5 px` / `8 × 8 px` | `AnchorHandleB`、内止挡弧 `r_min`（`#F5A524E6`）、下界手柄 `DistMin`、距离越界虚线、重合兜底推开箭头、`Min > Max` 倒置告警。 |
| 错误／断链／自连接／非法输入 | `pk::ERR` `#F04D58` | `1.0 px` 描边 | `Missing(#id)`、`Self-Connection`、退化缩放告警条、越界／非有限数值输入框红框及行下错误文案。 |
| 禁用／休眠／零刚度虚线 | `#7F879680`（中性灰半透） | `1.5 px` 虚线（`4/8`） | `enabled == false`、绑定失效、或 `SpringJoint2D` 刚度 $k = 0$（含 `k=0, c=0` 自由态与 `k=0, c>0` 纯阻尼器外轮廓）。 |

### 0.3 自绘 UI 与视口隔离三条强制铁律

1. **装饰子节点与非交互线框 `"::"` 冒泡／透传铁律**：Inspector 内所有按钮、复选框、拾取槽的子级文本或图标节点 ID 必须包含 `"::"`（如 `"P2DistanceBodyPick::value"`、`"P2SpringAutoDist::label"`），确保点击事件冒泡至父级交互节点；`Scene · 2D` 内一切非拖拽纯视觉图元 ID 必须以 `"scene_view::"` 开头以透传指针，仅可拖拽控制手柄使用 `"P2Handle_*"` 独立命中节点。
2. **细线段与微手柄强制 `corner_radius: 0.0`**：所有通过 `UiTree` 构建的 `1.0 ~ 2.0 px` 线框段、圆弧折线段、20 顶点弹簧波纹段、刻度短线及 `7 × 7 px`／`8 × 8 px` 手柄视觉块**必须显式设置 `corner_radius: 0.0`**，防止 `SDF_UI_WGSL` 默认圆角裁剪细几何片元。
3. **Scene 2D 视口严格隔离铁律**：全部关节线框、圆弧、弹簧波纹、浮动读数胶囊与控制手柄仅挂载于 Editor `Scene · 2D` 视口覆盖层（`state.scene_is_2d == true`），**严禁渲染至 `Scene · 3D`、`Game` 视口或独立 `me-player` 输出帧**。

---

## 1. 组件创建、挂载规则与同实体多关节全序

### 1.1 菜单挂载入口与单事务自动补齐刚体

在顶栏 `Component > Physics 2D` 与 Inspector 底部 `+ Add Component > Physics 2D` 子菜单中，紧随 `Fixed Joint 2D`、`Hinge Joint 2D` 追加两项创建入口：

| 入口路径 | 菜单项文案 | 固定 Action ID | 启用前置条件与置灰提示（`hint`） | 默认生成结构与单事务 `Undo` 契约 |
| :--- | :--- | :--- | :--- | :--- |
| `Component > Physics 2D`<br/>`+ Add Component > Physics 2D` | `Distance Joint 2D` | `P2Add_DistanceJoint2D` | • `state.is_playing`：`Read-only while playing`（禁用）<br/>• 无选中实体：`Select an object`（禁用）<br/>• 已挂载 `DistanceJoint2D`：`Already added`（禁用） | • 若宿主实体 $A$ 尚未挂载 `RigidBody2D`，在同一笔 `TransactionBatch`（标签 `"Add Distance Joint 2D"`）内依次写入 `Edit::RigidBody2D(Some(RigidBody2D::default()))`（默认 `Dynamic`）与 `Edit::DistanceJoint2D(Some(DistanceJoint2D::default()))`，自动置 `state.scene_is_2d = true` 并展开 `P2FoldDistanceJoint`。<br/>• 单次 `Ctrl+Z` 同步撤除新关节与自动补齐的 `RigidBody2D`。 |
| `Component > Physics 2D`<br/>`+ Add Component > Physics 2D` | `Spring Joint 2D` | `P2Add_SpringJoint2D` | • `state.is_playing`：`Read-only while playing`（禁用）<br/>• 无选中实体：`Select an object`（禁用）<br/>• 已挂载 `SpringJoint2D`：`Already added`（禁用） | • 无 `RigidBody2D` 时在同一笔 `TransactionBatch`（标签 `"Add Spring Joint 2D"`）内自动补挂默认 `RigidBody2D::Dynamic` 与 `SpringJoint2D::default()`（`auto_configure_distance = true, rest_length = 1.0, stiffness = 50.0, damping = 2.0`），自动切入 `Scene · 2D`。<br/>• 单次 `Ctrl+Z` 原子回退两组件。 |
| `Project Settings > Physics` | `Physics 2D (Rapier)` 统计行 | `P2RuntimeCounts` | Play / Pause 态只读展示 | 显示 `Runtime · <B> rigid bodies · <C> colliders · <J> active joints`，其中 `<J>` 读取四类关节合计 `world.joint_count()`，`<B>` 恒等于启用态 `RigidBody2D` 实体数（验证零隐藏虚设刚体）。 |

### 1.2 单实体基数与四类关节并存展示顺序

1. **同种唯一、异种并存**：同一宿主实体 $A$ 上每种 2D 关节最多挂载 `1` 个实例；允许 `FixedJoint2D`、`HingeJoint2D`、`DistanceJoint2D`、`SpringJoint2D` 在同一宿主实体 $A$ 上任意组合并存（如同一对刚体同时挂载 `SpringJoint2D` 弹性恢复与 `DistanceJoint2D` R4 硬止挡，或夹具 `E1C` 同实体并存 R1 `(0, 0)` 零距销接与 `(L0=0, k=0, c=5)` 纯粘滞阻尼器）。
2. **固定渲染与同步全序**：Inspector 面板渲染顺序、键盘 `Tab` 遍历顺序及 `Scene · 2D` 同实体手柄绘制顺序统一遵循 `JointKind2D` 全序 **`Fixed (0) -> Hinge (1) -> Distance (2) -> Spring (3)`**，紧接在 `Rigidbody 2D` 与 `Collider 2D`／`Tilemap Collider 2D` 面板之后。

---

## 2. Inspector 表单布局、`auto_configure_distance` 锁定联动与错误定位

### 2.1 `DistanceJoint2D` 与 `SpringJoint2D` 折叠面板标准布局

两面板统一采用 `component_header_checkable` 构建折叠头：左侧 `20 × 20 px` 复选框绑定 `enabled`，标题图标采用 `ic::LINK`，右侧 `[⋮]` 菜单按钮（`P2DistanceMenu`／`P2SpringMenu`）提供三项操作：`Reset`（恢复组件默认值）、`Snap Distance Now`／`Snap Rest Length Now`（按当前世界锚点间距采样写回目标距离并保持当前 `auto_configure_distance` 开关状态）、`Remove Component`（移除当前关节组件，保留宿主 `RigidBody2D`）。

```text
▾ [✓] Distance Joint 2D (P2FoldDistanceJoint)                               ⋮
  Connected Body          [ 🎯 D2A_Anchor (#20 · Fixed)       ▾ ] [Locate] [✕]
  Collide Connected       [ ]
  Auto Configure Distance [ ]                               [Snap Distance]
  Max Distance Only       [ ]
  Local Anchor A          [ X  0.00      ] [ Y  0.00      ]
  Connected Anchor B      [ X  0.00      ] [ Y  0.00      ]
  Min Distance (m)        [ 1.00                          ]
  Max Distance (m)        [ 2.50                          ]
  Solver Mode             Mode: Distance Window [1.00, 2.50] m
  Runtime Telemetry       Dist: 1.259 m · Speed: -2.46 m/s · Active (R4)   (Play 态)

▾ [✓] Spring Joint 2D (P2FoldSpringJoint)                                   ⋮
  Connected Body          [ 🎯 S1_Anchor (#30 · Fixed)        ▾ ] [Locate] [✕]
  Collide Connected       [ ]
  Auto Configure Distance [✓]
  Local Anchor A          [ X  0.00      ] [ Y  0.00      ]
  Connected Anchor B      [ X  0.00      ] [ Y  0.00      ]
  Rest Length (m) (Auto-derived)
                          [ 2.00                          ] (Read-only lock)
  Stiffness (N/m)         [ 40.0                          ]
  Damping (N·s/m)         [ 1.0                           ]
  Damping Regime          Underdamped (ζ = 0.08 · c_crit = 12.6 N·s/m · d_eq = 2.25 m)
  Runtime Telemetry       Dist: 2.437 m (Δ +0.437 m) · Speed: -0.00 m/s · Force: -17.46 N · Active
```

### 2.2 字段规格、固定控件 ID 与双向联动矩阵

| 归属 | 字段标签 | 固定控件 ID / 数值键 | 默认值与合法域 | 双向联动、锁定只读反馈与操作契约 |
| :--- | :--- | :--- | :--- | :--- |
| 共用头部 | `Enabled` | `P2DistanceEnabled`<br/>`P2SpringEnabled` | `true` | Edit 态点击提交 `1` 条事务；置 `false` 时保留全部字段原值，面板内所有子控件切为 `::readonly` 灰显，`Scene · 2D` 隐藏交互手柄并改绘灰色虚线。 |
| 共用连接 | `Connected Body` | `P2DistanceBodyPick` / `Locate` / `Clear`<br/>`P2SpringBodyPick` / `Locate` / `Clear` | `Unassigned` | • 点击弹出复用 `ConnectedBodyPopup`（搜索框 `P2ConnectedBodySearch`、清空项 `P2ConnectedBodyNone`、实体行 `P2ConnectedBody_<bits>`），大小写不敏感过滤，自动排除宿主自身 $A$。<br/>• 支持从 Hierarchy 拖拽 `HierRow_<bits>` 至槽位：悬停合法刚体描翠绿框 `SOLID`（`#57E389`）；悬停自身 $A$ 或无 `RigidBody2D` 实体描红框 `pk::ERR` 并即时展示拒绝原因，松手不入栈（`0` 事务）。<br/>• `[Locate]` 在 Hierarchy 展开并高亮目标 $B$；`[✕]` 重置为 `Unassigned`（`1` 条事务）。 |
| 共用碰撞 | `Collide Connected` | `P2DistanceCollide`<br/>`P2SpringCollide` | `false` | 控制实心碰撞体接触与 `CollisionEvent2D`（不影响 `is_sensor == true` 触发器）。若同对刚体 $\{A, B\}$ 间存在另一活跃关节设 `collide_connected == false`，当前勾选 `true` 的面板下方追加次级提示 `"Solid collision suppressed · another active joint on this pair disables Collide Connected"`。 |
| 共用锁定 | `Auto Configure Distance` | `P2DistanceAutoDist`<br/>`P2SpringAutoDist`<br/>`P2DistanceSnapBtn` / `P2SpringSnapBtn` | `true` | 详见 §2.3：开启时将 `Max Distance`／`Rest Length` 锁为只读自动派生态；关闭时解锁手动输入与 `Scene · 2D` 距离手柄，并在有效绑定下展示全宽按钮 `[Snap Distance]` 或 `[Snap Rest Length]`。 |
| 共用锚点 | `Local Anchor A`<br/>`Connected Anchor B` | `P2_DistanceAnchorA_0/1`、`AnchorB_0/1`<br/>`P2_SpringAnchorA_0/1`、`AnchorB_0/1` | `[0.0, 0.0]`<br/>有限 `f32`（米） | **与固定／铰链关节的关键差异**：距离与弹簧关节维持两锚点间的空间跨度，两端局部锚点在 `Edit` 启用态**始终独立可编辑、可拖拽**（不受 `auto_configure_distance` 锁死）。修改任一端锚点且 `can_auto_configure(A, B)` 成立时，同帧自动重算写回 `max_distance` 或 `rest_length`。 |
| 仅 `Distance` | `Max Distance Only` | `P2DistanceMaxOnly` | `false` | • 勾选为 `true` 时切入 **R2 纯单边最大绳长模式**：保留组件 `min_distance` 作者原值不覆写，将 `Min Distance (m)` 输入框置为只读灰显（标题 `"Min Distance (m) (Ignored: 0 m)"`），并隐藏 `Scene · 2D` 内止挡弧与 `P2Handle_DistMin`。<br/>• 取消勾选恢复 `Min Distance (m)` 编辑与内止挡手柄。 |
| 仅 `Distance` | `Min Distance (m)`<br/>`Max Distance (m)` | `P2_DistanceMin_0`<br/>`P2_DistanceMax_0` | `0.0`、`1.0`<br/>`[0.0, 1.0e6]` | • `Min Distance` 在 `!max_distance_only` 时可编辑；`Max Distance` 在 `!auto_configure_distance` 时可编辑。<br/>• 底部只读辅助行 `P2DistanceRegime::lbl` 实时标示当前命中的求解器工况（`R1 Pin Joint 0 m`、`R2 Max-Distance Rope`、`R3 Rigid Rod`、`R4 Distance Window`）。 |
| 仅 `Spring` | `Rest Length (m)`<br/>`Stiffness (N/m)`<br/>`Damping (N·s/m)` | `P2_SpringRest_0`<br/>`P2_SpringStiffness_0`<br/>`P2_SpringDamping_0` | `1.0` (`[0, 1e6]`)<br/>`50.0` (`[0, 1e12]`)<br/>`2.0` (`[0, 1e12]`) | • `Rest Length` 在 `!auto_configure_distance` 时可编辑；`Stiffness` 与 `Damping` 始终可编辑。<br/>• 底部只读辅助行 `P2SpringRegime::lbl` 实时计算广义有效质量 $m_{\text{eff}}$、临界阻尼 $c_{\text{crit}} = 2\sqrt{m_{\text{eff}} k}$、阻尼比 $\zeta = c / c_{\text{crit}}$ 与竖直悬挂静平衡参考长 $d_{\text{eq}}$，直观反馈模态（见 §2.4）。 |
| Play 遥测 | `Runtime Telemetry` | `P2DistanceTelemetry::lbl`<br/>`P2SpringTelemetry::lbl` | Play / Pause 态只读 | 实时读取 `PhysicsWorld2D` 公开查询方法（`joint_anchor_distance_2d`、`joint_radial_speed_2d`、`spring_joint_force_2d`）展示实时距离、拉伸偏差 $\Delta = d - L_0$、径向相对速度 $\dot{d}$、末子步径向弹簧力与句柄活跃态。 |

### 2.3 `auto_configure_distance` 自动锁定反馈与手动覆盖契约

严格对齐上游规格 [physics-2d-distance-spring.md](physics-2d-distance-spring.md) §1.3 表 1-2，前置合法谓词定义为 `can_auto_configure(A, B)` $\iff$ `auto_configure_distance == true` 且 $B \ne A$ 存活启用、$A$ 与 $B$ 均满足 `valid_pose() && valid_scale()`（$\min(s_x, s_y) \ge 10^{-4}$）且 $d = \|P_A - P_B\|_2 \le 10^6$ 有限：

1. **开启态（`auto_configure_distance == true`）只读锁定与联动写回**：
   - `DistanceJoint2D` 的 `Max Distance (m)` 与 `SpringJoint2D` 的 `Rest Length (m)` 渲染为只读框 `P2Readonly::P2_DistanceMax_0`／`P2Readonly::P2_SpringRest_0`（文本色 `pk::MUTED`、标题追加 `(Auto-derived)`，点击不进入草稿输入，键盘 `Tab` 自动跳过）；`Scene · 2D` 中 `P2Handle_DistMax` 与 `P2Handle_SpringRest` 切换为非交互锁定刻度。
   - **B1（绑定／改绑 $B$ 或开关 `false -> true`）**：当即采样当前 $d$ 写回 `max_distance = d`（若 `!max_distance_only && min_distance > d`，同笔钳制 `min_distance = d`）或 `rest_length = d`，合并入同一笔 `TransactionBatch`，单次 `Ctrl+Z` 同时还原绑定／开关与原距离值。
   - **B2（编辑态平移／旋转／缩放 $A$、$B$ 或其父级）**：Gizmo 拖拽期间每帧实时预览刷新派生距离，松手或回车提交时将变换操作与关联关节距离更新打包进**唯一 `1` 条 `TransactionBatch`**；中途按 `Esc` 取消变换时同步回滚关节距离且 `0` 入栈。
   - **B3（编辑态修改或拖拽 `Local Anchor A / B`）**：同帧重算更新 `max_distance`／`rest_length`，松手或回车合并为 `1` 条事务。
   - **B4（只读加载磁盘场景）**：打开 `.mscene.ron / .bin` 时**严禁触发自动重算覆写归档距离**，确保 `scene_dirty == false` 且撤销栈为空。
   - **B7（空绑定／断链／退化缩放保护）**：当处于 `Unassigned`、`Missing(id)` 或任一端缩放 `< 1e-4` 时中止重算，100% 保留上一次合法距离值，标题显示 `(Auto-paused)`。
2. **关闭态（`auto_configure_distance == false`）手动覆盖与一键采样**：
   - 解锁 `CanvasEdit_P2_DistanceMax_0`／`CanvasEdit_P2_SpringRest_0` 数值输入及 `Scene · 2D` 的 `P2Handle_DistMax_<bits>`／`P2Handle_SpringRest_<bits>` 拖拽手柄；移动刚体或拖拽锚点时保持作者设定的 `max_distance`／`rest_length` 恒定不变。
   - 当连接有效刚体 $B$ 且双端缩放合法时，紧接在 `Auto Configure Distance` 下方显示全宽按钮 **`[Snap Distance]`（`P2DistanceSnapBtn`）** 或 **`[Snap Rest Length]`（`P2SpringSnapBtn`）**：点击后按当前世界锚点间距 $d$ 采样写回 `max_distance`（必要时钳制 `min_distance <= d`）或 `rest_length`，提交 `1` 条 `"Snap Joint Distance 2D"` 事务，同时保持 `auto_configure_distance == false`。

### 2.4 弹簧阻尼模态预览、非法参数定位与目标失效自愈

#### 2.4.1 `SpringJoint2D` 刚度／阻尼预览反馈（`P2SpringRegime::lbl`）

为消除作者调参时的“盲填刚度／阻尼”痛点并直观暴露 `inv(0)` 零力边界，面板根据当前清洗后有效参数 $(L_0, k, c)$ 与双端刚体广义有效质量 $m_{\text{eff}}$（公式见上游 §2.2；若尚无有效动态刚体对则按单位参考质量 $1.0\text{ kg}$ 标注 `ref 1 kg`）实时渲染一行语义状态：

| 参数判定条件（子步 $\Delta t_s = \Delta t / 4$） | 预览文案格式（`P2SpringRegime::lbl`） | 文本色彩令牌 |
| :--- | :--- | :--- |
| $k = 0$ 且 $c = 0$（或 $\Delta t_s(\Delta t_s k + c) \le 10^{-19}$） | `Zero force (k = 0, c = 0 · bodies move freely)` | `pk::MUTED` |
| $k = 0$ 且 $c > 0$（如 `E1C` 纯阻尼器） | `Pure Dashpot (k = 0 · viscous F = -c·v_r, ignores Rest Length)` | `SENSOR` `#38BDF8` |
| $k > 0$ 且 $c = 0$ | `Undamped Spring (ζ = 0.00 · f₀ = <f0:.2> Hz)` | `pk::WARN` `#F5A524` |
| $k > 0$ 且 $0 < \zeta < 0.995$（如 `S1` $\zeta \approx 0.08$） | `Underdamped (ζ = <ζ:.2> · c_crit = <c_crit:.1> N·s/m · d_eq = <d_eq:.2> m)` | `SENSOR` `#38BDF8` |
| $k > 0$ 且 $0.995 \le \zeta \le 1.005$ | `Critically Damped (ζ ≈ 1.00 · fastest non-overshoot · d_eq = <d_eq:.2> m)` | `SOLID` `#57E389` |
| $k > 0$ 且 $\zeta > 1.005$（如 `S2` $\zeta \approx 1.26$） | `Overdamped (ζ = <ζ:.2> · monotonic no-overshoot · d_eq = <d_eq:.2> m)` | `SOLID` `#57E389` |

*注：仅当其中一端为 `Fixed`/`Kinematic`、另一端为正质量 `Dynamic` 且场景重力 $|g| > 0$ 时追加 `· d_eq = <L0 + m|g|/k:.2> m` 静平衡长度提示。*

#### 2.4.2 交互输入拦截与手写归档无损消毒定位

1. **编辑框交互输入实时校验**：
   - 输入非有限值（空串、字母、`NaN`、`Inf`）：输入框描红框 `pk::ERR`（`#F04D58`），紧贴该行下方显示错误条 `{group}Error`：`"Enter a finite number"`（按 `Enter` 保持焦点供修正；点击外部失焦则回退原值并在状态栏提示 `"Enter a finite number · Reverted to the last valid value"`，`0` 事务）。
   - 输入负数（`min_distance < 0`、`max_distance < 0`、`rest_length < 0`、`stiffness < 0`、`damping < 0`）：描红框并提示 `"Must be at least 0"`。
   - 距离或原长超出 `1.0e6`：描红框并提示 `"Must be at most 1000000"`；刚度或阻尼超出 `1.0e12`：描红框并提示 `"Must be at most 1e12"`。
2. **手写 `.mscene.ron` 越界／非有限字段无损定位**：
   - 严禁在加载或渲染 Inspector 时偷偷覆写 ECS 原始字段。
   - 对任一触发 `sanitize_distance_joint_2d` 或 `sanitize_spring_joint_2d` 回退／钳制的字段，将其输入框描红框 `pk::ERR`，并在该字段行正下方定位展示 `{group}Fallback`：`"Runtime uses <effective> · enter a valid value to repair"`，同时按 `(Entity, JointKind2D, code)` 去重输出 `1` 次 `InvalidJointAnchor2D`、`InvalidDistanceRange2D` 或 `InvalidSpringParams2D` 控制台告警；作者输入合法值后立即消除红框与锁存记录。
3. **`DistanceJoint2D` 上下界倒置定位与一键交换**：
   - 当 `!max_distance_only && min_distance > max_distance`（如手动将 `Min Distance` 改为 `3.0` 而 `Max Distance` 为 `2.0`）时，在 `Max Distance` 下方显示琥珀色告警横幅 `P2DistanceRangeOrder`（`pk::WARN`）：`"Min > Max: runtime clamps Max to Min (locked at <min> m)"`，并紧跟全宽修复按钮 **`[Swap Min/Max]`（`P2DistanceSwapRange`）**，点击单笔事务互换上下界即可恢复合法区间。

#### 2.4.3 目标刚体失效、退化缩放与单步 `Ctrl+Z` 重绑矩阵

完整对齐 `joints_form.rs` 既有八态自愈模型并扩展至四类关节：

| 失效／边界场景 | 槽位外观与面板内定位横幅 | 数据保护与一键恢复交互（单事务） |
| :--- | :--- | :--- |
| **1. `Unassigned`（默认待绑定）** | 中性灰框 `None (RigidBody 2D)` + 柔和灰字 `"Assign a Connected Body to activate this joint."` | 零物理句柄、零告警；拾取或拖入目标刚体即激活。 |
| **2. `Missing(stable_id)`（目标实体 $B$ 已删除或归档悬空，如 `R1_Missing` `#50`）** | 红框 `pk::ERR` `✖ Missing (Entity #<stable_id>)` + 红字 `"Connected GameObject was deleted · joint inactive"`（去重记 `JointConnectedBodyMissing`） | **【单步撤销重连铁律】**：删除实体 $B$ 时必须保留 `Missing(stable_id)` 严禁擦除为 `Unassigned`；按一次 `Ctrl+Z` 复活实体 $B$ 后，通过 `rebind_scene_entities` 自动无损恢复 `Entity { entity: B, stable_id }` 有效连接！也可重新拾取新目标或点 `[✕]` 清空。 |
| **3. 目标 $B$ 存活但缺失 `RigidBody2D`** | 琥珀框 `pk::WARN` `⚠ <Name> (#<id> · No RigidBody 2D)` + `"Connected target requires a RigidBody 2D"`（去重记 `JointConnectedBodyNoRigidBody`） | 保留 `Entity(B)` 引用不抹除；渲染全宽按钮 **`[Add RigidBody 2D to Target]`**（首现用 `P2JointAddBodyToTarget`，同面板多目标并存时带后缀 `P2JointAddBodyToTarget_Distance`／`_Spring`），点击单笔事务为 $B$ 补挂默认刚体并当即生效。 |
| **4. 目标 $B$ 失活或刚体已禁用** | 琥珀框 `<Name> (#<id> · Kind) (Inactive / Body Disabled)` + `"Target RigidBody 2D is disabled or inactive · standby"` | 保留引用，`B` 恢复启用后同子步自动重连。 |
| **5. 自连接 `Entity(A)`（手写归档注入）** | 红框 `pk::ERR` `✖ Self-Connection (<Name>)` + `"A joint cannot connect a body to itself"`（去重记 `JointSelfConnection`） | 拒绝注册物理句柄，渲染 **`[Clear Binding]`**（`P2DistanceClearBinding`／`P2SpringClearBinding`）一键重置为 `Unassigned`。 |
| **6. 宿主 $A$ 缺刚体／刚体禁用／失活** | 顶部琥珀横幅 `"Host requires an enabled RigidBody 2D"` | 若宿主缺失 `RigidBody2D`，渲染 **`[Add RigidBody 2D]`（`P2JointAddHostBody`）** 单笔补齐。 |
| **7. 两端均为 `Fixed`／`Kinematic`** | 青色信息提示（`SENSOR`）`"Both bodies are non-dynamic · joint registered with zero relative motion"` | 正常保留句柄以维持 `joint_count()` 一致，零报错、零 `NaN`。 |
| **8. 任一端世界缩放退化（`< 1e-4`）** | 顶部红字错误条 `pk::ERR` `"Joint paused · check zero/degenerate Transform scale"`（去重记 `DegenerateJointScale`） | 暂停句柄与自动距离重算，隐藏 `Scene · 2D` 交互手柄防逆矩阵除零；带符号非均匀有效缩放（如 `[-2.0, 1.5, 1.0]`）完全合法支持。 |

---

## 3. Scene 2D 锚点／范围手柄、弹性视觉预览与拖拽事务契约

### 3.1 轴向基向量与重合锚点（$d < 10^{-5}\text{ m}$）无奇点几何约定

设世界锚点 $P_A, P_B$ 实时向量 $\Delta P = P_A - P_B$，欧氏距离 $d = \|\Delta P\|_2$：
- 当 $d \ge 10^{-5}\text{ m}$ 时，世界径向单位向量取 $\hat{u} = \Delta P / d$（由 $P_B$ 指向 $P_A$），正交法向量取 $\hat{n} = (-u_y, u_x)$。
- 当 $d < 10^{-5}\text{ m}$（两端世界锚点重合，如 `DegenerateAndRemoval.mscene.ron` 的 `E1A`、`E1B`、`E1C` 第 `0` 帧）时，严格对齐上游 §2.4 求解器微扰方向，取宿主刚体 $A$ 的世界 $+X$ 轴为确定性兜底基向量：
  $$\hat{u}_{\text{fallback}} = (\cos\theta_A,\; \sin\theta_A), \qquad \hat{n}_{\text{fallback}} = (-\sin\theta_A,\; \cos\theta_A)$$
  全程禁止出现未受保护的 `1.0 / d` 或零向量归一化。

### 3.2 `DistanceJoint2D` 与 `SpringJoint2D` 视口线框及手柄视觉规范

可见性规则与既有 2D 关节一致：当前选中实体的启用关节始终绘制；开启顶栏 `Gizmos` 时同屏渲染场景内其它活跃关节连线／弹簧波纹，但**仅当前选中实体在 `Edit` 态且双端缩放有效时生成可拖拽 `P2Handle_*` 节点**。

```text
【DistanceJoint2D · R4 双边区间 / R2 单边绳索】
   Pivot B (p_B) ──◆ P_B ═══════●══════════════■ P_A ══════●════> +u 径向轴
                         (内弧) S_min                  (外弧) S_max
                         r_min  (#F5A524)              r_max (#38BDF8)
                    P2Handle_DistMin          P2Handle_DistAnchorA   P2Handle_DistMax

【SpringJoint2D · 8 匝 20 顶点应变着色波纹 + 静止原长刻度】
   Anchor B (p_B) ──◆ P_B ──╱╲╱╲╱╲╱╲╱╲╱╲╱╲╱╲──┼──────■ P_A
                    V0  V1  (16 交替波峰 ±7px) V18 R0   V19
                            平衡:#38BDF8 / 拉伸:#FB923C / 压缩:#57E389
                            ┼ R0 = P_B + L_0·u (原长刻度线 + P2Handle_SpringRest)
```

| 关节 | 图元／手柄名称 | 固定节点 ID | 几何构造与动态弹性／阻尼视觉反馈规则（全部 `corner_radius: 0.0`） |
| :--- | :--- | :--- | :--- |
| 共用 | 刚体骨架连线 | `scene_view::joint_bone` | 连接刚体中心 $p_A \to P_A$ 与 $p_B \to P_B$；活跃态 `1.5 px` `#38BDF8BF` 实线，禁用／断链态 `#7F879680` 虚线。 |
| 共用 | 宿主／目标锚点手柄 | `P2Handle_DistAnchorA/B_<bits>`<br/>`P2Handle_SpringAnchorA/B_<bits>` | • `AnchorA`：`8 × 8 px` 亮青空心方框配十字 `#38BDF8`（热区 `12 × 12 px`），位于 $P_A$。<br/>• `AnchorB`（仅有效绑定 $B$ 时绘制）：`8 × 8 px` 琥珀实心菱形 `#F5A524`（热区 `12 × 12 px`），位于 $P_B$；悬停／拖拽中均高亮为纯白 `#FFFFFF`。 |
| 共用 | 重合推开兜底指示标 | `scene_view::joint_fallback_axis` | 当 $d < 10^{-5}\text{ m}$ 且关节处于受压有源外推条件（`Distance` 的 $d_{\min,\text{eff}} > 0$，或 `Spring` 的 $L_0 > 0 \land k > 0$ 如 `E1B`）时，自 $P_A$ 沿屏幕投影 $+\hat{u}_{\text{fallback}}$ 绘制 `18 px` 琥珀短箭头 `#F5A524BF`，直观标示起振脱离方向。 |
| `Distance` | 行程标尺与拉紧／松弛态 | `scene_view::dist_ruler`<br/>`scene_view::dist_tether` | • 行程标尺段连接 $S_{\min} = P_B + d_{\min,\text{eff}}\,\hat{u}$ 至 $S_{\max} = P_B + d_{\max,\text{eff}}\,\hat{u}$（`1.5 px` 翠绿 `#57E389CC`；R3 定长杆 $|d_{\max}-d_{\min}| \le 10^{-6}$ 时绘制 `2.0 px` 实心连杆 $P_B \to S_{\max}$ `#57E389E6`）。<br/>• R2／R4 松弛区（$d_{\min,\text{eff}} + 10^{-3} < d < d_{\max,\text{eff}} - 10^{-3}$）连接 $P_B \to P_A$ 绘制半透虚线 `#38BDF899` 表示零冲量自由态；触界拉紧时转为高亮实线 `#38BDF8E6`。 |
| `Distance` | 外／内止挡圆弧 | `scene_view::dist_arc_max`<br/>`scene_view::dist_arc_min` | • 外弧 `dist_arc_max`（$r_{\max} \ge 10^{-4}\text{ m}$ 时绘制）：以 $P_B$ 为世界圆心、半径 $r_{\max} = d_{\max,\text{eff}}$，沿 $+\hat{u}$ 左右各扫 `35°`（共 `70°` 折线弧，`1.5 px` `#38BDF8E6`）。<br/>• 内弧 `dist_arc_min`（仅 `!max_distance_only && r_min >= 1e-4 && (r_max - r_min) > 1e-4` 时绘制）：以 $P_B$ 为圆心、半径 $r_{\min} = d_{\min,\text{eff}}$，沿 $+\hat{u}$ 左右各扫 `28°`（`1.5 px` `#F5A524E6`）。 |
| `Distance` | 越界告警虚线 | `scene_view::dist_violation` | 当 $d < d_{\min,\text{eff}} - 10^{-3}$（受压越界，如 `D2A` 初始 $d_0 = 0.70 < 1.0\text{ m}$）或 $d > d_{\max,\text{eff}} + 10^{-3}$（超伸越界）时，在 $P_A$ 与最近止挡点（$S_{\min}$ 或 $S_{\max}$）之间绘制 `1.5 px` 琥珀虚线 `pk::WARN` `#F5A524`。 |
| `Distance` | 上／下界距离手柄 | `P2Handle_DistMax_<bits>`<br/>`P2Handle_DistMin_<bits>` | • `DistMax`：`7 × 7 px` 亮青方块 `#38BDF8`（热区 `12 × 12 px`），位于 $S_{\max}$；**仅 `!auto_configure_distance && Bound(B)` 时生成交互手柄**（开启自动配置时改为 `8 px` 只读垂直锁线 `scene_view::dist_auto_lock`）。<br/>• `DistMin`：`7 × 7 px` 琥珀方块 `#F5A524`（热区 `12 × 12 px`），位于 $S_{\min}$；**仅 `!max_distance_only && Bound(B)` 时生成**。 |
| `Spring` | 8 匝 20 顶点弹簧波纹与阻尼芯 | `scene_view::spring_coil`<br/>`scene_view::spring_damper_axis` | • **正常跨度（$d \ge 10^{-4}\text{ m}$）**：在屏幕空间构造 20 顶点折线 $V_0 \dots V_{19}$：$V_0 = P_B^{\text{scr}}$，$V_1 = P_B^{\text{scr}} + 0.10\,\Delta P^{\text{scr}}$，中间 16 个波峰点（$m = 0 \dots 15$）取 $t_m = 0.10 + 0.80 \cdot \frac{m + 0.5}{16}$、$V_{m+2} = P_B^{\text{scr}} + t_m\,\Delta P^{\text{scr}} + (-1)^m \cdot 7.0\,\hat{n}_{\text{scr}}$（屏幕恒定半幅 `7.0 px`，缩放相机不失真），$V_{18} = P_B^{\text{scr}} + 0.90\,\Delta P^{\text{scr}}$，$V_{19} = P_A^{\text{scr}}$。<br/>• **应变三色映射**：设死区 $\varepsilon_{\text{band}} = \max(10^{-3},\; 0.01\,L_0)$。若关节禁用或 $k = 0$ 用灰虚线 `#7F879680`；若 $|d - L_0| \le \varepsilon_{\text{band}}$ 用平衡亮青 `#38BDF8E6`；若拉伸 $d > L_0 + \varepsilon_{\text{band}}$ 用张力暖橙 `#FB923CE6`；若压缩 $d < L_0 - \varepsilon_{\text{band}}$ 用受压翠绿 `#57E389E6`。<br/>• **粘滞阻尼视觉芯**：当 $c > 0$ 时沿 $V_1 \to V_{18}$ 中轴线叠加阻尼导杆（欠阻尼 $0 < \zeta < 1$ 用细青半透 `#38BDF84D`；临界／过阻尼 $\zeta \ge 1$ 用翠绿实芯 `#57E38999`；纯阻尼器 $k = 0, c > 0$ 叠加中点活塞横杠 `scene_view::spring_dashpot` `#38BDF8BF`）。<br/>• **重合退化保护（$d < 10^{-4}\text{ m}$）**：不绘制折线，改为围绕 $P_A^{\text{scr}}$ 绘制半径 `10.0 px` 的 16 段静止圆环 `scene_view::spring_coincident_ring`（按上述同色规则着色），确保零 `NaN`。 |
| `Spring` | 静止原长刻度与手柄 | `scene_view::spring_rest_tick`<br/>`P2Handle_SpringRest_<bits>` | • 在 $R_0 = P_B + L_0\,\hat{u}$ 处沿法向绘制总长 `10.0 px` 的亮白刻度短线 `#FFFFFFBF`（Play 态保留显示，供实时比对拉伸量 $d - L_0$）。<br/>• 当 `!auto_configure_distance && Bound(B)` 时在 $R_0$ 生成 `7 × 7 px` 翠绿方块手柄 `P2Handle_SpringRest_<bits>`（热区 `12 × 12 px`）。 |

### 3.3 手柄命中优先级、径向投影逆映射与取消／单事务撤销

1. **命中优先级与重合止挡消歧**：
   - `Scene · 2D` 左键按下（未激活 `Tile Brush`）时优先命中 `P2Handle_*`（`12 × 12 px` 热区）$\to$ Transform / RectTool 手柄 $\to$ 实体点选。
   - 当同一点位存在多个手柄时优先捕获距离范围手柄（`DistMin / DistMax / SpringRest`）再捕获锚点手柄（`AnchorA` $\to$ `AnchorB`）。若 `!auto_configure_distance && !max_distance_only && |min_distance - max_distance| <= 1e-6`（R3 定长重合手柄），首次外拖（投影距离 $> d_{\max}$）自动归属 `DistMax`，内拖（$< d_{\min}$）自动归属 `DistMin`。
2. **实时拖拽逆变换与 `Shift` 定步长吸附**：
   - **拖拽 `AnchorA` / `AnchorB`**：通过 `joint_anchor_world_to_local_2d`（含带符号缩放 $\tilde{s}_K$ 正逆换算）写回 `local_anchor_a` 或 `local_anchor_b`；若 `can_auto_configure(A, B)` 成立，同帧联动更新 `max_distance = d` 或 `rest_length = d`。
   - **拖拽 `DistMax` / `DistMin` / `SpringRest`**：在 `PointerDown` 锁存轴向射线基点 $P_B$ 与单位方向 $\hat{u}_{\text{drag}}$（防止拖拽过零点时方向翻转），将鼠标世界坐标投影为标量距离 $r_{\text{raw}} = \max(0.0,\; (P_{\text{mouse}} - P_B) \cdot \hat{u}_{\text{drag}})$；按住 **`Shift`** 时按 `0.1 m` 步进量化 $r = \operatorname{round}(r_{\text{raw}} / 0.1) \times 0.1$：
     - `DistMax`：$d_{\max} = \operatorname{clamp}(r,\; \text{if } \text{max\_distance\_only } \{ 0.0 \} \text{ else } \{ d_{\min} \},\; 10^6)$，浮动跟手胶囊 `scene_view::joint_dist_value` 显示 `Max: <val:.2> m`。
     - `DistMin`：$d_{\min} = \operatorname{clamp}(r,\; 0.0,\; \text{if } \text{max\_distance} \ge d_{\min,\text{before}} \{ d_{\max} \} \text{ else } \{ 10^6 \})$，浮动胶囊显示 `Min: <val:.2> m`。
     - `SpringRest`：$L_0 = \operatorname{clamp}(r,\; 0.0,\; 10^6)$，浮动胶囊显示 `Rest: <val:.2> m`。
3. **零入栈取消回滚与松手单事务提交**：
   - `PointerDown` 锁存拖拽前关节快照 `before`；`PointerMove` 仅刷新 `World` 组件预览，**严禁向 `TransactionLog` 追加中间帧记录，严禁提前改写 `scene_dirty`**。
   - **取消路径**：拖拽途中触发 **`Escape`**、**`Ctrl+Z`**、进入 **`Play`**、切换场景或窗口失焦 **`handle_window_focus_lost`** 时，立即调用 `joints_gizmo::finish(state, app, false)` 将 `before` 原样写回 `World` 并清空 `joint_drag`，确保 **`0` 条新增事务且 `scene_dirty` 与拖拽前完全一致**。
   - **提交路径**：左键松开 `PointerUp` 调用 `joints_gizmo::finish(state, app, true)`；当且仅当末态与 `before` 存在位级差异时，先还原 `before` 再经 `edit_components` 提交 **唯一 `1` 条 `TransactionBatch`**（标签区分 `"Move Joint Anchor 2D"`、`"Set Joint Distance Range 2D"`、`"Set Spring Rest Length 2D"`）。单次 `Ctrl+Z`／`Ctrl+Y` 精确一步往返。

---

## 4. `200 px` 极窄栏响应式、键盘流与 `Play / Pause / Step / Stop` 恢复

### 4.1 多分辨率与 `200 px` 极窄栏自适应布局规范

复用 `physics_2d/form.rs` 三档响应式断点，确保在 `1600 × 900`、`1024 × 720` 及 `880 × 640`（含手动将右侧 Inspector 收窄至 **`200 px` 逻辑宽**）下全部控件零裁切、零重叠：

| 控件组 | 宽栏（`iw >= 300 px`） | 中窄栏（`260 <= iw < 300 px`） | 极限窄栏（`200 <= iw < 260 px` 及 `< 220 px`） |
| :--- | :--- | :--- | :--- |
| `Connected Body` 拾取行 | 左标题 `126 px` + 拾取槽 + 同行 `[Locate]`（`54 px`）`[✕]`（`22 px`） | 标题置顶或缩至 `100 px`；动作钮下折为独立 `24 px` 行 | 标题置顶；拾取槽独占整行（`fit_label` 中间省略并保留 `#<id>` 尾缀），次行放置 `22 × 24 px` 纯图标 `[Locate]` 与 `[✕]`。 |
| `Local Anchor A / B` 双轴框 | 左标题 + 右侧 `X / Y` 同行双列 | 标题置顶 + `X / Y` 紧凑双列 | `220..259 px` 标题置顶双列；**`iw < 220 px`（含 `200 px`）自动拆分为 `X` 行与 `::Y` 独立次行**，单框宽度 `>= 150 px` 完整容纳负号与小数。 |
| 距离／刚度／阻尼标量框与动作钮 | 左标题 + 右全宽单输入框（带 `(Auto-derived)` 超长标题自动置顶折行） | 标题置顶或 `100 px` 左栏 + 输入框 | 统一为“上行折行标题 + 下行全宽输入框”；`[Snap Distance]`、`[Snap Rest Length]`、`[Swap Min/Max]` 及刚体修复按钮全部采用全宽单列 `24 px` 高按钮，所有可交互节点满足 `width >= 20 px, height >= 20 px`。 |
| 工况／阻尼模态／Play 遥测 | 单行或多词折行显示 | `Form::message` 按 `iw - 22 px` 自动词边界折行 | 按词边界折为 2–3 行 `11 px` 文本，严禁超出 Inspector 右边界。 |

### 4.2 键盘焦点环与单键工具屏蔽

- 在 `FocusPanel::Inspector` 下按 `Tab / Shift+Tab` 继 `P2FoldFixedJoint`、`P2FoldHingeJoint` 之后按序遍历：
  - `P2FoldDistanceJoint`：`P2DistanceEnabled` $\to$ `P2DistanceBodyPick` $\to$（有效时 `Locate`、`Clear`）$\to$ `P2DistanceCollide` $\to$ `P2DistanceAutoDist` $\to$（手动且已绑定时 `P2DistanceSnapBtn`）$\to$ `P2DistanceMaxOnly` $\to$ `P2_DistanceAnchorA_0 -> 1` $\to$ `P2_DistanceAnchorB_0 -> 1` $\to$（`!max_distance_only` 时 `P2_DistanceMin_0`）$\to$（`!auto_configure_distance` 时 `P2_DistanceMax_0`）。
  - `P2FoldSpringJoint`：`P2SpringEnabled` $\to$ `P2SpringBodyPick` $\to$（`Locate`、`Clear`）$\to$ `P2SpringCollide` $\to$ `P2SpringAutoDist` $\to$（`P2SpringSnapBtn`）$\to$ `P2_SpringAnchorA_0 -> 1` $\to$ `P2_SpringAnchorB_0 -> 1` $\to$（`!auto_configure_distance` 时 `P2_SpringRest_0`）$\to$ `P2_SpringStiffness_0` $\to$ `P2_SpringDamping_0`。
  - 折叠收起组与 `P2Readonly::*` 锁定派生框自动跳过。
- 当 `FocusedInput::InspectorCanvas` 或 `FocusedInput::PhysicsBodySearch` 激活时，严格屏蔽 `Q / W / E / R / T / F / Delete / Backspace` 触发视口工具切换或实体删除；同一双轴锚点组内切换 `X -> Y` 后按 `Enter` 合并提交 **唯一 `1` 条事务**。

### 4.3 `Play / Pause / Step / Stop` 四态行为与运行态遥测

| 会话状态 | Inspector 表单与遥测表现 | Scene 2D 线框与弹簧反馈表现 | 运行态锁定与快照恢复契约 |
| :--- | :--- | :--- | :--- |
| **`Edit`** | 开放编辑、刚体拾取、一键修复与 `Undo / Redo`；`auto_configure_distance` 随位姿实时重算。 | 渲染止挡弧、弹簧波纹与选中关节的 `P2Handle_*` 交互手柄。 | `ImpulseJointSet` 为空，零物理步推进。 |
| **`Play`** | 顶部显示 `Read-only while playing`，全部输入／开关／菜单切为 `::readonly` 锁死；面板底部实时刷新 `Runtime Telemetry` 与 `P2RuntimeCounts`。 | **隐藏全部 `P2Handle_*` 拖拽手柄**；距离连杆／松弛虚线、止挡圆弧、20 顶点锯齿弹簧波纹（随拉伸暖橙／平衡亮青／压缩翠绿实时变色）及原长刻度 $R_0$ 随物理步动态更新。 | `Enter Play` 先取消未完拖拽（`0` 入栈），执行 `F0` 零步同步并按首次配对位姿采样锁存 `locked_distance`；运行期 `despawn(B)` 同子步移除句柄、置 `Missing(id)` 并 `wake_up(true)` 唤醒宿主下落。 |
| **`Pause / Step`** | 保持只读并显示 `Paused · Step advances one fixed tick`；遥测距离、速度与弹簧力精确冻结在当前固定步。 | 几何线框与波纹伸长量定格；每次点击 `Step` 精确推进 `1 / 60 s`（4 子步）并同步刷新遥测与波纹。 | 暂停期零积分漂移，保留累积冲量与 `locked_distance`。 |
| **`Stop`** | 解除只读锁，恢复编辑态控件、原始 `Entity(stable_id)` 绑定及进入 Play 前的作者参数。 | 重新渲染编辑态初始位姿线框与选中实体的可拖拽手柄。 | 逆序销毁脚本 VM、清空 `PhysicsWorld2D` 句柄与诊断集，从 `edit_snapshot` 100% 复活运行期被销毁的支点（如 `R1_Removable_Anchor` `#50`），还原 `scene_dirty = pre_play_dirty` 与撤销栈。 |

---

## 5. 映射 `60 Hz` 真值表的可复现走查规程与 `DSU-01 ~ DSU-12` 验收清单

### 5.1 夹具工位与界面／视口走查一一映射表

走查直接复用上游规格 [physics-2d-distance-spring.md](physics-2d-distance-spring.md) §5.1–§5.2 定义的两套原创确定性夹具（`gravity = (0, -10)`，`fixed_dt = 1/60 s`，4 子步 $\Delta t_s = 1/240\text{ s}$，重锤质量均为 `1.0000000 kg`）：

| 夹具工位（实体 `#stable_id`） | 编辑态（`Edit` / `F0`）Inspector 与 Scene 2D 预期表现 | 运行态关键采样帧（`60 Hz` 真值表对齐）与 `Stop` 预期表现 |
| :--- | :--- | :--- |
| **`Main` · D1 定长连杆摆**<br/>`#10 D1_Pivot` + `#11 D1_Rod_Bob` | `#11` 面板显示 `Mode: Rigid Rod (fixed 2.00 m)`，`auto_configure_distance = false`；Scene 绘制 `2.00 m` 实心翠绿连杆与外弧，重合点支持内外拖消歧。 | `F0..F120` 大角度摆动期间 `Dist` 遥测恒在 `2.000 ± 0.005 m`（`F45` 底部 `2.00017 m`、`F90` `(-9.4963, 3.3779)`）；隐藏拖拽手柄。 |
| **`Main` · D2A 双边距离区间**<br/>`#20 D2A_Anchor` + `#21 D2A_Bilateral_Bob` | `max_distance_only = false`，`[1.00, 2.50] m`；因初始 $d_0 = 0.70 < 1.00\text{ m}$，Scene 准确绘制内弧 `1.0 m`、外弧 `2.5 m` 及 $P_A \to S_{\min}$ **琥珀越界虚线**。 | 步进外推使 `F6` 达 `>= 0.999 m`、`F15` `d = 1.25937 m`（松弛区虚线）、`F30` `d = 2.19167 m`、`F45..F120` 在上界 **`2.50000 m`**（`y = 1.5000, vy = 0`）拉紧实线零反弹静止。 |
| **`Main` · D2B 单边最大绳长**<br/>`#22 D2B_Anchor` + `#23 D2B_Rope_Bob` | `max_distance_only = true`，`Min Distance` 灰显 `(Ignored: 0 m)`（保留原值 `1.0` 不覆写），Scene **隐藏内弧与 `DistMin` 手柄**，仅绘外弧 `2.5 m`。 | `F15` 自由上冲至 **`d = 0.51771 m`**（`< 1.0 m` 不受内止挡推斥），随后自由落体至 `F60..F120` 在 **`2.50000 m`** 精确拉住。 |
| **`Main` · S1 欠阻尼振荡**<br/>`#30 S1_Anchor` + `#31 S1_Underdamped_Bob` | `L0 = 2.0, k = 40, c = 1`；模态行显示 `Underdamped (ζ = 0.08 · c_crit = 12.6 N·s/m · d_eq = 2.25 m)`；`F0` $d_0 = 2.0\text{ m}$ 波纹呈平衡亮青 `#38BDF8E6`。 | 释放后波纹转为拉伸暖橙 `#FB923CE6`（跨过 $R_0 = 2.0\text{ m}$ 白刻度）：`F30` 达首峰 **`2.43694 m`**、`F60` 回弹首谷 **`2.11022 m`**、`F90` 次峰 **`2.35452 m`**、`F120` 次谷 **`2.17185 m`**，振幅严格单调衰减。 |
| **`Main` · S2 过阻尼收敛**<br/>`#40 S2_Anchor` + `#41 S2_Overdamped_Bob` | `L0 = 2.0, k = 40, c = 16`；模态行显示 `Overdamped (ζ = 1.26 · monotonic no-overshoot · d_eq = 2.25 m)`，弹簧中轴叠加翠绿阻尼实芯。 | 全程单调伸长零超调：`F15` `2.10108 m` $\to$ `F30` `2.17963 m` $\to$ `F60` **`2.23489 m`** $\to$ `F90` **`2.24676 m`** $\to$ `F120` **`2.24931 m`** 平滑趋近 `2.25 m`。 |
| **`Main` · R1 移除支点脱离**<br/>`#50` 支点 + `#51` 重锤 + `#52` 传感器 + `#53` 承接台 | `F0..F30` `joint_count() == 6`，`#51` 保持 `y = 2.5000 m` 静止。 | `F30` 步末销毁 `#50` 后，`#51` 槽位即时变为红框 `✖ Missing (Entity #50)`、遥测变 `Inactive`、句柄清零并强制唤醒下落：`F45` `y = 2.1823`、`F59` 触发 `#52 R1_Catch_Sensor` `TriggerEnter2D`（至 `F60` `y = 1.2396` 累计 `1` 次）、`F120` 停于台面 `y = -2.2500`；点 **`Stop`** 后 `#50` 复活、`#51` 恢复绑定 `Entity(#50)` 与 `y = 2.5000`、`scene_dirty == false`。 |
| **`DegenerateAndRemoval` 四工位**<br/>`E1A` (`#60/#61`)、`E1B` (`#70/#71`)、`E1C` (`#80/#81`)、`R1_Missing` (`#51`) | • `E1A/B/C` 初始 $d_0 = 0\text{ m}$ 均退化绘制 `10 px` 静止圆环（零 `NaN`）；<br/>• `E1A` 显示 `Zero force (k = 0, c = 0)` 灰虚线环；<br/>• `E1B` 绘制受压翠绿环 + $+\hat{u}_{\text{fallback}}$（`+X`）琥珀箭头；<br/>• `E1C` 同实体并存 `Distance`（R1 `0 m`）+ `Spring`（`Pure Dashpot`）；<br/>• `R1_Missing` 初始即显示红框 `✖ Missing (Entity #50)`。 | • `E1A` 不发生 `inv(0)` 锁死，自由落体至 `F120` `(-4.0000, -2.2500)`；<br/>• `E1B` 沿 `+X` 微扰推开脱离奇点（`F15` `(0.7078, 3.5222), d = 0.85396 m` $\to$ `F120` `(-1.0863, 2.0508), d = 2.23147 m`）并恢复 20 顶点波纹；<br/>• `E1C` 全程 `d = 0.00000 m` 零抖动；<br/>• `R1_Missing` 单次去重告警，第 `29` 步触发传感器，`F120` 停于 `y = -2.2500 m`。 |

### 5.2 标准无窗口复现命令与临时产物零残留清理契约

所有验证输出统一写入 `tmp/docs-artifacts/testing-batches/physics-2d-distance-spring/` 并在 `finally` 中自动清理大体积抓图与临时工程副本（**严禁向 `docs/` 写入任何截图、JSON 或日志；调用读图工具前必须先校验文件 `<= 250 KB` 且长边 `<= 1024 px`，单轮最多查看 2 张**）：

```powershell
$ErrorActionPreference = 'Stop'
$root = 'tmp/docs-artifacts/testing-batches/physics-2d-distance-spring'
$work = Join-Path $root ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $work | Out-Null

try {
    python scripts/check-arch.py
    npm.cmd run check:asset-meta
    cargo test --locked -p me-physics -p me-scene -p me-script -p me-editor -p me-player
    cargo build --locked --release -p me-editor -p me-player

    $editor = '.\target\release\me-editor.exe'
    $player = '.\target\release\me-player.exe'
    Get-FileHash -Algorithm SHA256 $editor, $player | Out-File -Encoding utf8 "$root/latest-hashes.txt"

    # 1) 执行距离与弹簧关节全量无窗口走查（覆盖 DSU-01..DSU-12）并回归固定/铰链关节
    & $editor --nographics --verify-physics-2d-distance-spring "$work/ds" 2>&1 | Tee-Object -FilePath "$root/verify-distance-spring.log"
    if ($LASTEXITCODE -ne 0) { throw "verify-physics-2d-distance-spring failed ($LASTEXITCODE)" }

    & $editor --nographics --verify-physics-2d-joints "$work/fj" 2>&1 | Tee-Object -FilePath "$root/verify-joints-regression.log"
    if ($LASTEXITCODE -ne 0) { throw "verify-physics-2d-joints regression failed ($LASTEXITCODE)" }

    # 2) 执行独立 me-player 双场景、多帧、跨分辨率（1280x720 / 1024x768）对账
    foreach ($case in @(
        @{ Scene = 'assets/physics-2d-distance-spring/scenes/Main.mscene.ron'; Frames = 0;   W = 1280; H = 720; Tag = 'main-f0-720p' },
        @{ Scene = 'assets/physics-2d-distance-spring/scenes/Main.mscene.ron'; Frames = 60;  W = 1280; H = 720; Tag = 'main-f60-720p' },
        @{ Scene = 'assets/physics-2d-distance-spring/scenes/Main.mscene.ron'; Frames = 120; W = 1280; H = 720; Tag = 'main-f120-720p' },
        @{ Scene = 'assets/physics-2d-distance-spring/scenes/Main.mscene.ron'; Frames = 120; W = 1024; H = 768; Tag = 'main-f120-768p' },
        @{ Scene = 'assets/physics-2d-distance-spring/scenes/DegenerateAndRemoval.mscene.ron'; Frames = 120; W = 1280; H = 720; Tag = 'degen-f120-720p' }
    )) {
        & $player --project . --scene $case.Scene --frames $case.Frames --width $case.W --height $case.H `
            --headless-capture "$work/$($case.Tag).png" 2>&1 | Tee-Object -FilePath "$root/$($case.Tag).log"
        if ($LASTEXITCODE -ne 0) { throw "me-player $($case.Tag) failed ($LASTEXITCODE)" }
    }
    Get-FileHash -Algorithm SHA256 "$work/*.png" | Out-File -Encoding utf8 "$root/capture-hashes.txt"
}
finally {
    if (Test-Path $work) { Remove-Item -Recurse -Force $work }
}
```

- **离屏验证与独立 Windows 桌面会话边界（`DESK-*`）**：`--nographics` 完整覆盖组件挂载、刚体拾取、锚点／距离手柄逆变换、取消回滚、单事务撤销、`200 px` 窄栏盒模型与双端 `60 Hz` 真值表对账；物理鼠标在 `Shift` `0.1 m` 距离吸附下的连续拖拽手感及跨进程 `Alt+Tab` 真实窗口失焦取消拖拽归入 `docs/testing-batches.md` 独立非前台 Windows 桌面会话统一补验。

### 5.3 实现后界面走查逐项验收清单（`DSU-01 ~ DSU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`DSU-01`** | **架构门禁与视口隔离** | `python scripts/check-arch.py` 退出码 `0`（新增／改动 `.rs` 单文件均 `<= 600` 行，`controls.rs` 零净增行）；子装饰节点含 `"::"`、细线与小手柄显式 `corner_radius: 0.0`；`Game` 视口、`Scene · 3D` 与 `me-player` 零关节 Gizmo 泄漏。 |
| **`DSU-02`** | **创建挂载、全序并存与补刚体** | `P2Add_DistanceJoint2D` 与 `P2Add_SpringJoint2D` 支持同实体与 `Fixed`／`Hinge` 四类关节按序并存，同种重复挂载置灰 `Already added`；无刚体实体挂载时单笔事务自动补挂 `RigidBody2D::Dynamic`，一次 `Ctrl+Z` 同步撤除。 |
| **`DSU-03`** | **刚体拾取、拖拽与自连接拦截** | 复用 `ConnectedBodyPopup` 搜索过滤并排除宿主自身 $A$；Hierarchy 拖入合法刚体描绿绑定，拖入自身 $A$ 或无刚体实体描红拒绝且 `0` 入栈。 |
| **`DSU-04`** | **`auto_configure_distance` 锁定与手动 `Snap`** | 开启时 `Max Distance`／`Rest Length` 呈只读派生并随绑定、锚点编辑与实体变换单事务同步（只读打开场景 `0` 脏写）；关闭时开放数值输入、视口距离手柄与 `[Snap Distance]`／`[Snap Rest Length]` 单事务采样。 |
| **`DSU-05`** | **带符号镜像缩放与双端独立锚点** | 两端局部锚点始终支持独立编辑与拖拽；挂载于非均匀／负缩放父节点 `[-2.0, 1.5, 1.0]` 下时，`Scene · 2D` 锚点及止挡／原长点位与 Rapier 物理世界坐标误差 `<= 1e-5 m`。 |
| **`DSU-06`** | **距离关节 R1–R4 线框与 `Max Distance Only`** | 准确切换 R1–R4 工况标签；`D2A` 绘制内外双圆弧、行程标尺与越界虚线；勾选 `Max Distance Only`（`D2B`）将 `Min Distance` 灰显为 `(Ignored: 0 m)` 保留原值，并隐藏内弧与 `P2Handle_DistMin`。 |
| **`DSU-07`** | **弹簧 20 顶点应变着色、模态预览与重合退化** | `SpringJoint2D` 模态行准确显示零力／纯阻尼器／欠阻尼（`S1`）／临界／过阻尼（`S2`）及 $\zeta, c_{\text{crit}}, d_{\text{eq}}$；Scene 绘制 8 匝 20 顶点波纹（拉伸暖橙、平衡亮青、压缩翠绿、零刚度灰虚线）与 $R_0$ 原长刻度；$d < 10^{-4}\text{ m}$（`E1A/B/C`）平滑退化为 `10 px` 圆环与 `+X` 兜底箭头，零 `NaN`。 |
| **`DSU-08`** | **手柄拖拽取消回滚与单事务撤销** | `P2Handle_DistAnchorA/B/Max/Min` 与 `P2Handle_SpringAnchorA/B/Rest`（含 `Shift` `0.1 m` 吸附与重合止挡消歧）拖拽期零入栈；`Esc`、`Ctrl+Z`、进 `Play` 或 `handle_window_focus_lost` 失焦立即还原快照且 `scene_dirty` 不变；松手精确提交 `1` 条事务。 |
| **`DSU-09`** | **错误参数定位与 `Missing` 单步撤销重连** | 非有限／负数／越界输入描红拦截；手写 `.mscene.ron` 非法参数无损保留并在对应行下定位显示 `Runtime uses <val>`；`Min > Max` 提供 `[Swap Min/Max]`；删除目标刚体 $B$ 保留 `Missing(#id)`，按一次 `Ctrl+Z` 自动重连有效刚体。 |
| **`DSU-10`** | **`200 px` 极窄栏几何与输入焦点隔离** | 在 `1600×900`、`1024×720` 与 `880×640`（`200 px` Inspector）下，`< 220 px` 双轴拆为上下两行，全部可交互控件 `width >= 20 px`、零横向裁切、零重叠；输入框聚焦时屏蔽 `Q/W/E/R/T/F/Delete`。 |
| **`DSU-11`** | **`60 Hz` 双场景真值、动态脱离与 `Stop` 还原** | `Main` 六工位与 `DegenerateAndRemoval` 四工位 `F0..F120` 满足 T1/T2/T3 容差（双端差 `<= 1e-5 m`）；`R1` 在 `F30` 销毁 `#50` 后唤醒下落并在 `F59` 触发传感器；`Play -> Pause -> Step -> Stop` 实时更新遥测并在 `Stop` 后 100% 复活 `#50`、还原绑定与 `scene_dirty == false`。 |
| **`DSU-12`** | **归档兼容、Prefab 重映射与零残留** | 未挂载实体 `.mscene.ron` 零新增行，历史归档只读打开零写盘；Prefab／子树复制闭合重绑正确；验证脚本执行后 `tmp/` 无临时工程或大体积截图残留。 |
