# 2D 物理关节（FixedJoint2D / HingeJoint2D）Inspector 与 Scene 锚点手柄 UE 规格

- **任务编号**：`task_352f462e`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[physics-2d-joints.md](physics-2d-joints.md)（`task_89cecdc8`，Phase 2C／3B）
- **关联界面基线**：[physics-2d-ue.md](physics-2d-ue.md) · [physics-2d.md](physics-2d.md) · [unity-editor-alignment.md](unity-editor-alignment.md) · [canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md)
- **源码衔接锚点**：[physics_2d.rs](../../crates/me-editor/src/physics_2d.rs) · [form.rs](../../crates/me-editor/src/physics_2d/form.rs) · [popup.rs](../../crates/me-editor/src/physics_2d/popup.rs) · [focus.rs](../../crates/me-editor/src/physics_2d/focus.rs) · [wireframe.rs](../../crates/me-editor/src/physics_2d/wireframe.rs)（严守 `scripts/check-arch.py` 单文件 `<= 600` 行门禁）

---

## 1. 设计目标、模块门禁切分与创建挂载入口

### 1.1 核心交互目标与 `<= 600` 行模块切分

在已落地的 2D 物理编辑器体系（`RigidBody2D`、`Collider2D`、层掩码与 `Scene · 2D` 线框）之上，打通 **`FixedJoint2D`（2D 固定关节）** 与 **`HingeJoint2D`（2D 铰链关节）** 的挂载创建、跨实体刚体拾取与拖拽重绑、自动／手动局部锚点校准、Scene 2D 双锚点与右手系角限扇区交互手柄、八类失效状态非破坏诊断、`200 px` 极窄栏折行及 `Play / Pause / Step / Stop` 确定性恢复。

鉴于 `crates/me-editor/src/physics_2d.rs` 已达 `494` 行，禁止向其继续堆叠关节表单与手柄交互逻辑，统一按以下子模块边界拆分（单文件严格 `<= 600` 行）：

| 模块路径 | 行数上限 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/physics_2d/joints_form.rs` | `<= 360` 行 | 构建 `P2FoldFixedJoint` 与 `P2FoldHingeJoint` 折叠面板、同场景刚体拾取槽与 Hierarchy 拖拽校验、自动锚点联动、角限／马达子分组、Play 态实时转角读数、八类失效诊断恢复卡及 `200 px` 窄栏堆叠布局。 |
| `crates/me-editor/src/physics_2d/joints_gizmo.rs` | `<= 340` 行 | 调用 `me_physics::effective_joint_gizmo_2d` 在 `Scene · 2D` 绘制双锚点、错位告警虚线、右手系角限扇区与实时指针线，管理 `AnchorHandleA/B` 与 `Min/MaxAngleHandle` 拖拽预览、取消回滚与单事务提交。 |
| `crates/me-editor/src/physics_2d/popup.rs`（增量） | 总行数 `<= 280` 行 | 复用可滚动弹层底座扩展 `ConnectedBodyPopup`（含搜索过滤、排除宿主自身实体 $A$、`None (Unassigned)` 清空项与刚体类型徽章）。 |
| `crates/me-editor/src/headless_canvas/physics_joints.rs` | `<= 420` 行 | 承载 `--nographics --verify-physics-2d-joints <out>` 下的创建挂载、手柄拖拽单步撤销、镜像缩放锚点对齐、`BrokenRef` 故障恢复、`200 px` 窄栏几何与四工位仿真校验。 |

### 1.2 自绘 UI 与视口手柄三条强制铁律

1. **装饰子节点与纯视觉线框 `"::"` 透传／冒泡规则**：Inspector 所有按钮、拾取槽、复选框子标签命名必须包含 `"::"`（如 `"P2FixedBodyPick::label"`）以确保命中冒泡至父控件；Scene 2D 中非可拖拽的关节连线、扇区弧与指针线命名必须带 `"scene_view::"` 前缀以透传指针，仅可拖拽手柄使用独立交互 ID（`P2Handle_*`）。
2. **细线段与小手柄显式 `corner_radius: 0.0`**：所有通过 `UiTree` 生成的 `1 px ~ 2 px` 线框段、`6 × 6 px` / `8 × 8 px` 方形或菱形锚点视觉块及角限射线点**必须显式设置 `corner_radius: 0.0`**，杜绝 `SDF_UI_WGSL` 默认 `6.0` 圆角丢弃片元。
3. **Scene 视口严格隔离红线**：全部关节连线、角限扇区与控制手柄**仅在 `Scene · 2D` 视口覆盖层渲染**，`Scene · 3D`、`Game` 视口与独立 `me-player` 渲染帧严禁包含任何关节 Gizmo 图元。

### 1.3 创建与组件挂载入口

在顶栏 `Component > Physics 2D`、Inspector `+ Add Component > Physics 2D` 以及 `GameObject > 2D Object` 同步扩展以下入口（Play 模式下统一置灰禁用）：

| 入口位置 | 菜单项文案 | 固定 Action ID | 默认生成结构与单事务 `Undo` 规则 |
| --- | --- | --- | --- |
| `Component > Physics 2D`<br/>`Add Component > Physics 2D` | `Fixed Joint 2D`<br/>`Hinge Joint 2D` | `P2Add_FixedJoint2D`<br/>`P2Add_HingeJoint2D` | • 未选中实体时置灰提示 `Select an object`；同实体已挂载同种关节时置灰提示 `Already added`（允许同一实体同时挂载 `1` 个 `FixedJoint2D` 与 `1` 个 `HingeJoint2D`）。<br/>• **自动补齐宿主刚体**：若选中实体 $A$ 尚未挂载 `RigidBody2D`，在同一笔 `TransactionBatch` 内自动补齐默认 `RigidBody2D::Dynamic` 并挂载目标关节（初始 `connected_body = Unassigned, auto_configure_connected_anchor = true`），单次 `Ctrl+Z` 同步回退两组件。 |
| `GameObject > 2D Object` | `Physics Hinge Pendulum`（快捷样板，可选） | `Menu_Create2DHingePendulum` | 单笔事务创建静态支点 `Hinge_Pivot`（`Fixed` + `Circle`）与水平摆臂 `Pendulum_Arm`（`Dynamic` + `Box` + 已绑定 `HingeJoint2D`），自动选中摆臂并切入 `Scene · 2D`。 |
| `Project Settings > Physics` | `Physics 2D (Rapier)` 运行时统计行 | `P2RuntimeCounts` | Play / Pause 态只读统计扩展为：`Runtime · <B> rigid bodies · <C> colliders · <J> active joints`（直接读取 `world.joint_count()`，验证无隐藏虚设刚体）。 |

---

## 2. Inspector 字段布局、刚体绑定与失效重绑规范

### 2.1 `FixedJoint2D` 与 `HingeJoint2D` 折叠面板布局

两类关节面板紧接在 `Collider 2D` 之后、`+ Add Component` 之前渲染，统一采用 `component_header_checkable`（左侧复选框绑定 `enabled`，右侧 `[⋮]` 菜单提供 `Reset`、`Snap Connected Anchor Now`、`Remove Component`）：

```text
▾ [✓] Fixed Joint 2D (P2FoldFixedJoint)                                     ⋮
  Connected Body          [ 🎯 Carrier_Body (#10 · Kinematic) ▾ ] [Locate] [✕]
  Collide Connected       [ ]
  Auto Configure Anchor   [✓]
  Local Anchor A          [ X  0.00      ] [ Y  0.75      ]
  Connected Anchor B      [ X  0.00      ] [ Y -0.75      ] (Auto-derived)
  Reference Angle (°)     [ 0.00                          ] (Auto-derived)

▾ [✓] Hinge Joint 2D (P2FoldHingeJoint)                                     ⋮
  Connected Body          [ 🎯 Hinge_Pivot (#20 · Fixed)      ▾ ] [Locate] [✕]
  Collide Connected       [ ]
  Auto Configure Anchor   [ ]                               [Snap B to A]
  Local Anchor A          [ X -1.50      ] [ Y  0.00      ]
  Connected Anchor B      [ X  0.00      ] [ Y  0.00      ]
  Reference Angle (°)     [ 0.00                          ]
  Use Limits              [✓]
    Lower Angle (°)       [ -60.0        ]   Upper Angle (°) [  0.0         ]
  Use Motor               [ ]
  Runtime Telemetry       Angle: -59.8° · Speed: 0.0°/s · Active    (Play 态)
```

### 2.2 完整字段、控件 ID、联动与消毒回退表

| 面板 | 字段标签 | 固定控件键 / ID | 默认值与合法域 | 交互联动与手写异常消毒提示规则 |
| --- | --- | --- | --- | --- |
| 共用头部 | `Enabled` | `P2FixedEnabled`<br/>`P2HingeEnabled` | `true` | Edit 态切换记 `1` 条事务；关闭时保留全部字段值，面板主体降为只读灰，Scene 手柄切换为禁用虚线态。 |
| 共用连接 | `Connected Body` | `P2FixedBodyPick` / `P2HingeBodyPick`<br/>`P2FixedBodyLocate` / `P2HingeBodyLocate`<br/>`P2FixedBodyClear` / `P2HingeBodyClear` | `Unassigned`（显示 `None (RigidBody 2D)`） | • **列表拾取**：点击弹出搜索弹层 `ConnectedBodyPopup`，列出同场景除宿主 $A$ 以外全部挂载 `RigidBody2D` 的存活实体（格式 `<Name> (#<stable_id> · Dynamic/Fixed/Kinematic)`）及顶部 `None (Unassigned)`。<br/>• **Hierarchy 拖拽绑定**：开启 `🔒 Lock Inspector`（或直接拖 `HierRow_<bits>` 至槽位）悬停时：合法其它刚体描青绿框 `#57E389`；拖入自身 $A$ 或无 `RigidBody2D` 实体描红框 `pk::ERR` 并提示拒绝原因（若无刚体实体支持点击诊断卡一键补挂刚体）。<br/>• 首次从 `Unassigned` 绑定至合法实体 $B$ 且 `auto_configure == true` 时，在同一笔事务内自动按当前位姿反算写入 `local_anchor_b`（`FixedJoint2D` 同步反算 `reference_angle_deg`），保证连接瞬间零位姿跳变。 |
| 共用碰撞 | `Collide Connected` | `P2FixedCollide`<br/>`P2HingeCollide` | `false` | 开启后允许 $A$ 与 $B$ 的实心碰撞体相互产生物理冲量与 `CollisionEvent2D`。 |
| 共用锚点 | `Auto Configure Anchor` | `P2FixedAutoAnchor`<br/>`P2HingeAutoAnchor`<br/>`P2FixedSnapBtn` / `P2HingeSnapBtn` | `true` | • 为 `true` 时：`Connected Anchor B`（及 `FixedJoint2D` 的 `Reference Angle`）置为只读派生展示，移动 $A/B$ 或修改 `Local Anchor A` 实时重算。<br/>• 为 `false` 时：`Connected Anchor B` 开放手动输入与独立手柄拖拽，右侧显示 `[Snap B to A]` 按钮（点击将 $P_{A,\text{world}}$ 逆变换写入 `local_anchor_b`，记 `1` 条事务）。 |
| 共用锚点 | `Local Anchor A`<br/>`Connected Anchor B` | `P2_FixedAnchorA_0/1`、`P2_FixedAnchorB_0/1`<br/>`P2_HingeAnchorA_0/1`、`P2_HingeAnchorB_0/1` | `[0.0, 0.0]`（未旋转、未缩放局部 XY） | 任意有限 `f32`。输入非有限值按 `Enter` 报错 `Enter a finite number`；手写 `.mscene.ron` 非有限分量显示 `Runtime uses 0 · enter a valid value to repair`（去重记 `InvalidJointAnchor2D`）。 |
| 共用基准角 | `Reference Angle (°)` | `P2_FixedRefAngle_0`<br/>`P2_HingeRefAngle_0` | `0.0°`（右手系逆时针为正） | `FixedJoint2D` 在 `!auto_configure` 时可编辑；`HingeJoint2D` 始终可编辑（作为 $\Delta\theta_{A/B} = \theta_A - \theta_B - \theta_{\text{ref}}$ 的 `0°` 基准轴）。 |
| 仅 `Hinge` | `Use Limits`<br/>`Lower / Upper Angle (°)` | `P2HingeUseLimits`<br/>`P2_HingeLimitMin_0`<br/>`P2_HingeLimitMax_0` | `false`<br/>`[-45.0°, +45.0°]` | 勾选 `Use Limits` 时展开角度上下界（单位：度，支持超出 $\pm 180^\circ$ 或限定子扇区如 `[-60°, 0°]`）。若输入 `Lower > Upper`，下方展示琥珀提示 `"Lower > Upper: runtime clamps Upper to Lower (locked at <min>°)"` 并提供 `[Swap Min/Max]` 快捷修复钮。 |
| 仅 `Hinge` | `Use Motor`<br/>`Motor Speed (°/s)`<br/>`Max Torque (N·m)` | `P2HingeUseMotor`<br/>`P2_HingeMotorSpeed_0`<br/>`P2_HingeMotorTorque_0` | `false`<br/>`0.0°/s`、`1000.0 N·m` | 勾选 `Use Motor` 时展开；`Max Torque` 要求有限且 `>= 0.0`（输入负数拦截提示 `Must be at least 0`；为 `0.0` 时次级灰字提示 `Zero max torque: motor applies no force`）。 |
| 仅 Play 态 | `Runtime Telemetry` | `P2JointTelemetry::lbl` | 只读状态行 | Play / Pause 期间实时调用 `fixed/hinge_joint_handle`、`hinge_angle_deg`、`hinge_angular_speed_deg` 显示活跃状态、实时相对角与角速度。 |

### 2.3 八类绑定失效、禁用与退化状态的诊断与重绑恢复

严格对齐上游规格 §3.3 清理矩阵，Inspector 在槽位与面板顶部提供无损自愈交互：

| 场景状态 | `Connected Body` 槽与诊断横幅表现 | 数据保护与一键恢复／重绑行为（单步 `Undo`） |
| --- | --- | --- |
| **1. `Unassigned`（新建默认待绑定）** | 槽位中性灰框 `None (RigidBody 2D)` + 柔和提示 `"Assign a Connected Body to activate this joint."` | 不注册物理句柄、零告警；用户从下拉或 Hierarchy 拖入目标刚体即刻激活。 |
| **2. `Missing(stable_id)`（目标实体 $B$ 已被删除）** | 槽位描红框 `pk::ERR` `#F04D58`，显示 `✖ Missing (Entity #<stable_id>)` + 诊断条 `"Connected GameObject was deleted · joint inactive"` | **【核心撤销重连铁律】**：Hierarchy 删除实体 $B$ 时**严禁清空 `Missing(stable_id)`**；此时按一次 `Ctrl+Z` 恢复实体 $B$，关节通过 `rebind_scene_entities` 自动无损恢复 `Entity { entity: B, stable_id }` 连接！若确认不再恢复 $B$，可点击槽位改绑新刚体或点 `[✕]` 清空为 `Unassigned`。 |
| **3. 目标实体 $B$ 存活但缺失 `RigidBody2D`** | 槽位描琥珀框 `pk::WARN` `#F5A524`，显示 `⚠ <Name> (No RigidBody 2D)` | **保留 `Entity(B)` 引用不抹除**；诊断条提供 **`[Add RigidBody 2D to Target]` (`P2JointAddBodyToTarget`)**，点击后单笔事务为 $B$ 挂载默认 `RigidBody2D` 并当即恢复关节约束。 |
| **4. 目标实体 $B$ 的 `RigidBody2D` 已禁用或 $B$ 失活** | 槽位次级琥珀提示 `<Name> (Inactive / Body Disabled)` | 保留引用，显示 `"Target RigidBody 2D is disabled or inactive · standby"`；待 $B$ 重新启用后自动生效。 |
| **5. 自连接 `Entity(A)`（手写场景注入）** | 槽位红框 `✖ Self-Connection (<Name>)` + 错误条 `"A joint cannot connect a body to itself"` | 去重记录 `JointSelfConnection`；提供 `[Clear Binding]` 一键重置为 `Unassigned`。 |
| **6. 宿主 $A$ 自身 `RigidBody2D` 被移除或禁用** | 面板顶部提示 `"Host requires an enabled RigidBody 2D"` | 若宿主 `RigidBody2D` 被移除，提供 **`[Add RigidBody 2D]` (`P2JointAddHostBody`)** 一键补回。 |
| **7. 两端均为 `Fixed` / 非动态刚体** | 蓝色次级信息条 `"Both bodies are non-dynamic · joint registered with zero relative motion"` | 正常注册句柄，不报错。 |
| **8. $A$ 或 $B$ 世界缩放退化（`< 1e-4`）** | 错误条 `"Joint paused · check zero/degenerate Transform scale"` | 去重记录 `DegenerateJointScale`，隐藏失真手柄，恢复合法缩放后自动重建。 |

---

## 3. Scene 2D 锚点手柄、右手系角限扇区与拖拽撤销规范

### 3.1 关节线框与四枚交互手柄视觉规范

沿用 `physics_2d/wireframe.rs` 可见性规则（当前选中实体的启用关节始终显示；开启顶栏 `Gizmos` 时同时显示同场景其它有效关节连线，但**仅当前选中实体在 `Edit` 态暴露可拖拽控制手柄**）：

```text
          Carrier / Pivot (刚体 B, 世界位姿 p_B, θ_B)
                     ◆  <-- AnchorHandleB (琥珀金菱形 #F5A524, auto_configure=false 时可独立拖拽)
                    /:\
                   / : \  <-- [当 ||P_A - P_B|| > 1e-3 时] 琥珀告警虚线指示装配错位!
                  /  :  \
                 +---■---+  <-- AnchorHandleA (亮青方框十字 #38BDF8, 位于 P_A,world, 始终可拖拽)
                 |       |
      θ_max=0°   |   ●======●───────> 0° 基准线 (θ_B + θ_ref) ── ● MaxAngleHandle (#57E389)
                 |  / ░░░░░/
                 | / ░扇区░    <-- 右手系逆时针角度扇区 [θ_min, θ_max] (半径 36 逻辑 px, #57E3892E)
                 |/ ░░░░░        实时刚体臂向指针线 θ_A (亮白实线 #FFFFFF)
                 ● MinAngleHandle (#57E389, 如 -60° 顺时针下限止挡位!)
```

| 视觉图元 / 手柄 | 固定命中节点 ID（仅 Edit 选中态生成） | 色彩令牌与线宽／尺寸（显式 `corner_radius: 0.0`） | 几何锚点与状态降级规则 |
| --- | --- | --- | --- |
| **刚体骨架连线** | `scene_view::joint_bone`（透传） | 激活态：`#38BDF8BF`（`1.5 px` 实线）；禁用／失效态：`#7F879680`（虚线） | 连接刚体 $A$ 中心 $p_A \to P_{A,\text{world}}$ 与刚体 $B$ 中心 $p_B \to P_{B,\text{world}}$。 |
| **锚点错位告警线** | `scene_view::joint_gap`（透传） | `pk::WARN` `#F5A524`（`1.5 px` 虚线，`DASH=4, PERIOD=8`） | 仅当 $B$ 有效且 $\|P_{A,\text{world}} - P_{B,\text{world}}\|_2 > 10^{-3}$ 时连接 $P_{A,\text{world}}$ 与 $P_{B,\text{world}}$。 |
| **宿主锚点手柄 A** | `P2Handle_FixedAnchorA_<bits>`<br/>`P2Handle_HingeAnchorA_<bits>` | 视觉 `8 × 8 px` 亮青空心方框配中心十字 `#38BDF8`（悬停／拖拽加亮 `#FFFFFF`），命中热区 `12 × 12 px` | 中心精确位于 $P_{A,\text{world}} = p_A + R(\theta_A)(\tilde{s}_A \odot \text{local\_anchor}_A)$（完整计入父子缩放与负缩放镜像 $\tilde{s}_A$）。 |
| **连接锚点手柄 B** | `P2Handle_FixedAnchorB_<bits>`<br/>`P2Handle_HingeAnchorB_<bits>` | `auto_configure == false`：`8 × 8 px` 琥珀金实心菱形 `#F5A524`（热区 `12 × 12 px`）；`auto_configure == true`：只读半透明同心环（不拦截拖拽，让点击直达重合的 `AnchorHandleA`） | 中心精确位于 $P_{B,\text{world}} = p_B + R(\theta_B)(\tilde{s}_B \odot \text{local\_anchor}_B)$；`Unassigned` 或 `Missing` 时不绘制手柄 B。 |
| **铰链角限扇区与指针** | `scene_view::hinge_sector`<br/>`scene_view::hinge_needle`（透传） | 扇区填充 `#57E38929`、弧边 `#57E389CC`（`1.5 px`）；实时摆臂方向指针 `#FFFFFFE6`（`2.0 px`） | 仅 `HingeJoint2D` 且 `use_limits == true` 时绘制：以 $P_{B,\text{world}}$（无有效 $B$ 时取 $P_{A,\text{world}}$）为圆心、屏幕恒定 **`36.0` 逻辑像素**半径，按右手系逆时针正方向扫过 $[\theta_B + \theta_{\text{ref}} + \theta_{\min},\; \theta_B + \theta_{\text{ref}} + \theta_{\max}]$；例如工位 B $\theta_{\text{ref}}=0, [-60^\circ, 0^\circ]$ 精确覆盖第四象限右下方 $60^\circ$ 摆动区。 |
| **角限边界拖拽手柄** | `P2Handle_HingeMin_<bits>`<br/>`P2Handle_HingeMax_<bits>` | `7 × 7 px` 翠绿方块点 `#57E389`（悬停 `#FFFFFF`，热区 `12 × 12 px`） | 分别位于扇区下界射线与上界射线距圆心 `36.0 px` 端点处；拖拽时手柄旁浮动跟手胶囊实时显示 `Min: -60.0°` / `Max: 0.0°`。 |

### 3.2 手柄拖拽逆变换、修饰键吸附与取消／单事务撤销

1. **命中优先级**：在 `Scene · 2D` 且未激活 `Tile Brush` 时，鼠标左键 `PointerDown` 优先检测 `P2Handle_*`（`12 × 12 px` 热区）$\to$ 其次 Transform / RectTool Gizmo $\to$ 最后场景实体点选，避免拖锚点时误切选中对象。
2. **实时拖拽逆映射（严格对齐上游 §2.4–§2.5）**：
   - 拖 `AnchorHandleA`：将鼠标世界坐标 $P_{\text{mouse}}$ 代入 $a_A^{\text{rapier}} = R(-\theta_A)(P_{\text{mouse}} - p_A)$、$\text{local\_anchor}_A = a_A^{\text{rapier}} / \tilde{s}_A$ 实时更新组件；若 `auto_configure_connected_anchor == true` 且 $B$ 有效且 `frame_b.valid_scale()`，同帧联动重算 `local_anchor_b` 令两锚点严丝合缝贴合。
   - 拖 `AnchorHandleB`（仅 `!auto_configure`）：仅将 $P_{\text{mouse}}$ 逆映射写回 `local_anchor_b`，保留 `local_anchor_a` 不变。
   - 拖 `MinAngleHandle` / `MaxAngleHandle`：计算指针相对圆心的极角 $\alpha = \operatorname{atan2}(y_m - y_c, x_m - x_c)$，换算相对基准角 $\delta = \operatorname{rad\_to\_deg}(\operatorname{wrap\_pi}(\alpha - \theta_B - \theta_{\text{ref}}))$（按住 **`Shift`** 时按 `15.0°` 步进吸附），实时更新 `min_angle_deg`（钳制 `<= max_angle_deg`）或 `max_angle_deg`（钳制 `>= min_angle_deg`）。
3. **拖拽取消与单笔原子撤销**：
   - `PointerDown` 锁存拖拽前关节组件完整快照 `before`；`PointerMove` 仅更新 `World` 预览，**不写 `TransactionLog`、不提前标脏**。
   - 拖拽中途若按下 **`Esc`**、触发 **`Ctrl+Z`**、窗口失焦 `Focused(false)`、切换场景或进入 `Play`，立即写回 `before` 快照并释放捕获（**`0` 条事务，`scene_dirty` 原封不动**）。
   - `PointerUp` 若当前组件值 `!= before`，先还原 `before` 再通过 `state.commit_tx` 提交 **唯一 `1` 条原子事务**（标签 `"Move Joint Anchor 2D"` 或 `"Set Hinge Angle Limits 2D"`）；单次 `Ctrl+Z / Ctrl+Y` 一步完整还原或重做整段拖拽。

---

## 4. `200 px` 极窄栏响应式、键盘流与 `Play / Pause / Step / Stop` 状态

### 4.1 三档宽度与 `200 px` 极窄栏自适应规则

完全复用 `physics_2d/form.rs` 的多档宽度布局引擎（覆盖 `1600 × 900`、`1024 × 720`、`880 × 640` 窗口及拖拽收窄至 **`200 px` 逻辑宽**的 Inspector）：

| 区域与控件 | 宽栏（`iw >= 300 px`） | 中窄栏（`260 <= iw < 300 px`） | 极限窄栏（`200 <= iw < 260 px` / `< 220 px`） |
| --- | --- | --- | --- |
| 通用字段行与刚体拾取槽 | 左标签（`126 px`）+ 右控件同行；槽位右侧并排 `[Locate] [✕]` | 左标签缩至 `100 px`，超宽标题自动置顶 | 标题独占上行；下方拾取槽（名称中间省略保留末尾与 `#id`）占满整宽，`[Locate]` 与 `[✕]` 缩为 `22 × 24 px` 纯图标钮或折入次行。 |
| 双轴锚点 `Local Anchor A / B` | `X` 与 `Y` 输入框同行双列 | `X` 与 `Y` 紧凑双列 | `220..259 px` 标题置顶 + `X/Y` 双列；**`< 220 px`（含 `200 px`）自动将 `X` 与 `Y` 拆为上下独立两行**（每框宽 `>= 150 px`），完整显示负号与多位小数。 |
| 铰链 `Lower / Upper Angle` | 同行双列或上下标准双栏 | 标准上下两行双栏 | 各自切换为“上行标题 + 下行全宽数值框”，`[Snap B to A]`、`[Swap Min/Max]` 与故障恢复按钮一律切换为全宽单列按钮，全部可交互节点 `width >= 20 px`、零横向裁切。 |

### 4.2 面板键盘无障碍焦点环

- 在 `FocusPanel::Inspector` 下按 `Tab / Shift+Tab` 按视觉顺序依次遍历：`P2FixedEnabled` $\to$ `P2FixedBodyPick` $\to$ `P2FixedBodyLocate` $\to$ `P2FixedBodyClear` $\to$ `P2FixedCollide` $\to$ `P2FixedAutoAnchor` $\to$ `P2_FixedAnchorA_0 -> 1` $\to$（手动模式下 `P2FixedSnapBtn` $\to$ `P2_FixedAnchorB_0 -> 1` $\to$ `P2_FixedRefAngle_0`），随后无缝进入 `P2FoldHingeJoint` 各展开字段；收起的折叠组与只读派生框自动跳过。
- 数值框聚焦（`FocusedInput::InspectorCanvas`）期间屏蔽 `Q / W / E / R / T / F / Delete` 全局单键快捷键，按 `Enter` 提交单条事务，按 `Esc` 还原原值。

### 4.3 `Play / Pause / Step / Stop` 四态交互矩阵

| 会话状态 | Inspector 关节面板表现 | Scene 2D 线框与手柄表现 | 物理句柄与快照还原保证 |
| --- | --- | --- | --- |
| **`Edit`** | 全部字段、拾取器、预设修复与 `Ctrl+Z / Ctrl+Y` 开放编辑；`auto_configure` 随 $A/B$ 位姿实时重算。 | 绘制连线、锚点与角限扇区；选中关节暴露 `P2Handle_*` 可拖拽手柄。 | `ImpulseJointSet` 为空（零编辑态物理推进）。 |
| **`Play`** | 顶部显示 `Read-only while playing`；结构与字段控件切换为 `::readonly` 锁死（防止误改覆盖编辑数据），底部实时刷新 `Runtime Telemetry`（当前角度、角速度、活跃态）与 `joint_count()`。 | **隐藏全部交互拖拽手柄**；关节骨架连线、错位虚线、角限扇区及实时摆臂指针线随运行态刚体位姿每帧动态同步。 | 第 `0` 帧即刻完成 `sync_joints_2d` 注册（工位 A–D `joint_count == 4`）；运行期脚本禁用或 `despawn` 支点同子步移除句柄并 `wake_up(true)` 唤醒重物下落。 |
| **`Pause / Step`** | 保持只读，显示 `Paused · Step advances one fixed tick`；遥测读数定格于当前子步。 | 冻结在当前子步几何位姿；每点一次 `Step` 精确推进 `1/60 s` 并刷新线框与转角指针。 | 暂停期间 `tick_edit_only` 零物理漂移。 |
| **`Stop`** | 褪去只读锁，恢复编辑态全部字段与失效前原始 `Entity(stable_id)` 绑定。 | 重新显示编辑态初始位姿线框与可拖拽控制手柄。 | 彻底清空 `impulse_joint_set`，复活运行期被 `despawn` 的 `Removable_Anchor`，4 个工位精确回到初始坐标，`scene_dirty` 与撤销栈 `100%` 还原。 |

---

## 5. 无窗口可复现走查步骤与 `JU-01 ~ JU-12` 验收清单

### 5.1 标准无窗口复现脚本与证据隔离边界

所有验证日志、JSON 报告、多分辨率 UI 截图与双端仿真抓帧统一写入 `tmp/docs-artifacts/testing-batches/physics-2d-joints/`（**严禁向 `docs/` 写入任何截图、JSON 或运行快照**；调用图像查看工具前须确认图片 `<= 250 KB` 且长边 `<= 1024 px`）：

```powershell
$ErrorActionPreference = 'Stop'
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/physics-2d-joints' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
npm run check:asset-meta
cargo test --locked -p me-physics -p me-scene -p me-script -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

# 1) 执行 Editor 无窗口全量走查：覆盖 JU-01..JU-12（含创建补刚体、刚体拾取/自连接拦截、
#    Scene 锚点与角限手柄拖拽/Esc取消/单步Undo、父级镜像缩放[-2,1.5]对齐、删除刚体Ctrl+Z重绑、
#    1600x900 / 1024x720 / 880x640 (200px 窄栏) 控件边界断言、F0->F30->F65->F90 动态解绑与 Stop 还原）
& $editor --nographics --verify-physics-2d-joints "$proof/editor" 2>&1 | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "verify-physics-2d-joints failed ($LASTEXITCODE)" }

# 2) 执行独立 me-player 四组固定步跨分辨率对照（对齐上游规格 §6.2 / §6.4）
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

- **离屏与独立桌面会话边界**：`--nographics` 完整覆盖组件创建、刚体绑定、手柄拖拽逆变换、单事务撤销、`200 px` 窄栏盒模型与双端固定步像素对账；真实物理鼠标在 `Shift` `15°` 角度吸附下的连续圆弧拖拽手感与跨窗口 `Alt+Tab` 失焦取消拖拽记入 `docs/testing-batches.md` 随独立非前台 Windows 桌面会话合并补验。

### 5.2 实现后界面审核逐项走查清单（`JU-01 ~ JU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| --- | --- | --- |
| **`JU-01`** | **架构门禁与视口隔离** | `python scripts/check-arch.py` 退出码 `0`（新增模块单文件 `<= 600` 行）；装饰子节点含 `"::"`、细线与小手柄显式 `corner_radius: 0.0`；`Game` 视口与独立 `me-player` 画面零关节 Gizmo 泄漏。 |
| **`JU-02`** | **创建挂载与自动补齐刚体** | `Component / Add Component > Physics 2D` 可挂载 `Fixed Joint 2D` 与 `Hinge Joint 2D`（重复挂载同种关节置灰提示 `Already added`）；对无刚体实体挂载时同笔事务自动补齐 `RigidBody2D`，单次 `Ctrl+Z` 同步撤销。 |
| **`JU-03`** | **刚体拾取、拖拽与自连接拦截** | `ConnectedBodyPopup` 支持搜索并排除宿主自身 $A$；开启 `🔒 Lock Inspector` 从 Hierarchy 拖入合法刚体高亮绑定，拖入自身 $A$ 描红拒绝；首次绑定且 `auto_configure == true` 时自动反算 `local_anchor_b` 零跳变对齐。 |
| **`JU-04`** | **手动／自动锚点与带符号镜像缩放** | 切换 `auto_configure_connected_anchor` 正确切换 `Anchor B` 只读派生与手动编辑态，`[Snap B to A]` 单步对齐；挂载在非均匀／负缩放父节点（如 `scale = [-2.0, 1.5, 1.0]`）下时，Scene 手柄世界坐标与 Rapier 约束锚点误差 `<= 1e-5`。 |
| **`JU-05`** | **Scene 锚点手柄拖拽与错位虚线** | `AnchorHandleA`（青色方框十字）与手动模式 `AnchorHandleB`（琥珀菱形）命中优先于实体点选，拖拽实时回写局部坐标；当 $\|P_{A,\text{world}} - P_{B,\text{world}}\|_2 > 10^{-3}$ 时准确绘制琥珀告警虚线。 |
| **`JU-06`** | **右手系角限扇区与角度手柄** | `HingeJoint2D` 开启 `use_limits` 时绘制 `36 px` 半径逆时针扇区与实时臂向指针线；工位 B `[-60°, 0°]` 扇区朝向与顺时针下摆 `-60°` 止挡稳态（`F90` `Δθ ∈ [-62°, -58°]`）完全一致；拖拽 `Min/MaxAngleHandle`（含 `Shift` `15°` 吸附）实时更新上下限。 |
| **`JU-07`** | **拖拽取消回滚与单事务撤销** | 拖拽锚点或角限手柄期间零历史写入；中途按 `Esc` 或失焦立即还原初值且 `scene_dirty` 不变；松开左键精确合并为 **`1` 条事务**，一次 `Ctrl+Z / Ctrl+Y` 完整往返。 |
| **`JU-08`** | **删除目标刚体保留 `Missing` 与重绑** | 删除被连接实体 $B$ 后槽位显示红框 `Missing (Entity #<stable_id>)`，按一次 `Ctrl+Z` 自动重连恢复有效关节；目标缺 `RigidBody2D` 时提供一键补挂按钮且保留实体引用。 |
| **`JU-09`** | **运行期禁用／解绑唤醒与传感器协同** | 工位 C 禁用关节、工位 D `despawn` 支点刚体（及 `BrokenRef` `F60`）均在当子步移除句柄、零悬垂崩溃、强制 `wake_up(true)` 唤醒休眠重物自由下落并触发下方 `Catch_Sensor` `TriggerEnter2D`；关闭交叠对 `collide_connected` 同子步补发 `1` 条 `CollisionExit2D`。 |
| **`JU-10`** | **`200 px` 极窄栏几何与焦点隔离** | 在 `880 × 640` 小窗及 `200 px` 宽 Inspector 下，标题置顶、`< 220 px` 时 `X/Y` 自动拆为上下两行，全部可交互控件 `width >= 20 px`、零横向越界、零重叠；输入框聚焦时不误触 `W/E/R/Delete`。 |
| **`JU-11`** | **`Play / Pause / Step / Stop` 确定性恢复** | Play 态 Inspector 锁死编辑并实时展示转角遥测与 `joint_count()`，Scene 隐藏拖拽手柄；`Step` 单步推进 `1/60 s`；`Stop` 后被销毁支点复活、四工位坐标与 `scene_dirty == false` `100%` 还原。 |
| **`JU-12`** | **归档迁移与旧物理场景零回归** | `.mscene.ron` 与 `.mscene.bin` 保存重开无损保留关节与 `.meta` 字节；双端 `F0 / F90 / BrokenRef F60` 世界坐标差 `<= 1e-5` 且截图一致；历史 `MSCENE06+` 与 `assets/physics-2d-mvp/` 全数零退化通过。 |
