# 3D 物理关节（FixedJoint3D / HingeJoint3D）Inspector 与 Scene 锚点轴向工具 UE 规格

- **关联任务**：`task_5a6a9745`（设计 3D 关节 Inspector 与锚点、轴向工具）
- **交互校准**：`task_ca67ed4c`（刚体选择、工具捕获、故障与窄栏验收）
- **上游技术规格**：[physics-3d-joints.md](physics-3d-joints.md)（`task_6dd3809a`）
- **同系视觉基线**：[physics-3d-events-and-layers-ue.md](physics-3d-events-and-layers-ue.md) · [physics-2d-joints-ue.md](physics-2d-joints-ue.md) · [unity-editor-alignment.md](unity-editor-alignment.md)
- **对齐源码基线**：`crates/me-editor/src/{inspector_components.rs, inspector_actions.rs, gizmo_drag.rs, menus.rs, scene_ops.rs}` · `crates/me-render/src/{overlay.rs, gizmo.rs}` · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 模块边界、创建入口与自绘 UI／视口隔离铁律

### 1.1 单文件 `<= 600` 行架构拆分契约（`scripts/check-arch.py`）

当前 `inspector_actions.rs`（`539` 行）、`menus.rs`（`537` 行）、`overlay.rs`（`561` 行）接近 `600` 行软上限，`controls.rs`（`974` 行）逼近硬上限。3D 关节编辑器交互按以下独立子模块落位，确保 `controls.rs` 净增 `0` 行且全部文件符合 `<= 600` 行门禁：

| 模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/inspector_joints_3d.rs` | `<= 420` 行 | 构建 `Fold_FixedJoint3D` 与 `Fold_HingeJoint3D` 折叠面板、本地与世界双坐标只读读数、轴向预设、角限／马达联动、11 分支失效诊断卡及 `200 px` 极窄栏堆叠布局。 |
| `crates/me-editor/src/inspector_joints_3d_popup.rs` | `<= 240` 行 | 提供可搜索 3D 刚体拾取浮窗 `Popover_ConnectedBody3D`（排除宿主自身 $A$、展示 `#stable_id` 与刚体类型徽章）及 Hierarchy 行拖拽重绑校验。 |
| `crates/me-editor/src/gizmo_joints_3d.rs` | `<= 430` 行 | 管理 `[Edit Joint]` 工具模式、Scene 3D 锚点／旋转轴／右手系角限手柄射线拾取、三维带符号缩放逆映射、拖拽中途 `Esc`／失焦零事务回滚及 `PointerUp` 单笔 `SceneOp::EditJoint3D` 提交。 |
| `crates/me-render/src/overlay_joints_3d.rs` | `<= 260` 行 | 生成双锚点、错位告警虚线、锁定正交基、Frisvad 铰链轴锥箭、马达转向弧与右手系角限扇区线框顶点（仅提交至 `Scene 3D`）。 |
| `crates/me-editor/src/headless_joints_3d.rs` | `<= 460` 行 | 承载 `--nographics --verify-physics-3d-joints <out_dir>`，执行四工位夹具、手柄拖拽撤销、删除支点 `Ctrl+Z` 重连、`200 px` 窄栏与双分辨率像素校验。 |

### 1.2 创建、挂载与工程统计入口矩阵

| 入口路径 | 固定控件 ID | 交互行为与单事务 `Undo` 契约（Play 态统一置灰禁用） |
| --- | --- | --- |
| `Component > Physics`<br/>`Add Component > Physics` | `AddComp_FixedJoint3D`<br/>`AddComp_HingeJoint3D` | • 无选中实体时置灰提示 `Select an object`；同实体已含同种 3D 关节时置灰提示 `Already added`（允许同一实体同时挂载 `1` 个 `FixedJoint3D` 与 `1` 个 `HingeJoint3D`）。<br/>• **自动补齐宿主刚体**：若宿主 $A$ 未挂 `RigidBody3D`，在同一笔 `TransactionBatch` 内自动补挂默认 `RigidBody3D`（`Dynamic`）与目标关节（`connected_body = Unassigned, auto_configure_connected_anchor = true`），单次 `Ctrl+Z` 同步撤回两组件。 |
| `GameObject > 3D Object` | `CreatePhys3dHingePendulumBtn` | 单笔事务创建静态支点 `Hinge_Pivot_3D`（`Fixed` + `Sphere`）与摆臂 `Pendulum_Arm_3D`（`Dynamic` + `Cube` + 已绑定 `HingeJoint3D`），自动选中摆臂并切入 `Scene 3D`。 |
| `Project Settings > Physics` | `SetPhys3d::info` | Play / Pause 运行态统计行扩展为：`Runtime · <B> rigid bodies · <C> colliders · <J> active joints`（直接读取 `world3d.joint_count()`，验证零隐藏虚设刚体）。 |

### 1.3 自绘 UI 与 Scene 3D 视口隔离三铁律

1. **装饰子节点 `"::"` 零死区冒泡**：Inspector 所有开关、刚体拾取框、轴向预设胶囊、修复按钮与 Scene 浮动读数牌内部的子标签／图标节点命名必须带 `"::"`（如 `Btn_Hj3dBodyPick::label`、`Btn_Hj3dAxisPreset_X::text`）。
2. **细线段与指示条 `corner_radius: 0.0` 防丢弃**：所有 `UiTree` 细分隔线、角度限位指示条与 `<= 4 px` 边框块显式设置 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认 `6.0` 圆角裁空片元。
3. **`Scene 3D` 严格纯净隔离**：3D 关节双锚点、错位虚线、正交帧、铰链轴向箭头、角限扇区及浮动角度读数**仅在 `Scene` 3D 视口（`!state.scene_is_2d, view_id = 0`）渲染**，严禁注入 `Scene 2D`、`Game` 视口（`view_id = 2`）或独立 `me-player`。

---

## 2. Inspector 组件字段、本地与世界双坐标读数及失效恢复

### 2.1 `FixedJoint3D` 与 `HingeJoint3D` 宽栏布局示意

两面板位于 `Collider 3D` 下方，采用 `component_header_checkable`（左侧复选框绑定 `enabled`，标题栏附 **`[Edit Joint]`** 手柄工具切换胶囊，右侧 `[⋮]` 菜单含 `Reset`、`Snap B to A Now`、`Remove Component`）：

```text
▾ [✓] Fixed Joint 3D                                   [Edit Joint]  ⋮
  Connected Body          [ 🎯 Carrier_Body (#10 · Kinematic) ▾ ] [◎] [✕]
  Collide Connected       [ ]     Auto Configure Connected [ ] [Snap B→A]
  Local Anchor A (m)      [ X  0.00   ] [ Y  1.00   ] [ Z  0.00     ]
    ↳ World Anchor A      (-8.100,  2.600,  0.000) m · Scale [0.7, 0.7, 0.7]
  Connected Anchor B (m)  [ X  0.40   ] [ Y -1.50   ] [ Z  0.00     ]
    ↳ World Anchor B      (-8.100,  2.600,  0.000) m · ✓ Δ = 0.000 m
  Reference Rotation      [Euler ° | ● Quat] [X 0.0] [Y 0.383] [Z 0.0] [W 0.924]

▾ [✓] Hinge Joint 3D                                   [Edit Joint]  ⋮
  Connected Body          [ 🎯 Limit_Pivot (#30 · Fixed)      ▾ ] [◎] [✕]
  Collide Connected       [ ]     Auto Configure Connected [ ] [Snap B→A]
  Local Anchor A (m)      [ X -0.50   ] [ Y  0.00   ] [ Z  0.00     ]
    ↳ World Anchor A      ( 1.500,  3.000,  0.000) m · Scale [1.6, 0.25, 0.25]
  Connected Anchor B (m)  [ X  0.00   ] [ Y  0.00   ] [ Z  0.00     ]
    ↳ World Anchor B      ( 1.500,  3.000,  0.000) m · ✓ Δ = 0.000 m
  Local Axis A            [ X  0.00   ] [ Y  0.00   ] [ Z  1.00     ] [+X][+Y][+Z]
  Connected Axis B        [ X  0.00   ] [ Y  0.00   ] [ Z  1.00     ] [Align B→A]
    ↳ World Hinge Axis    u_A = (0.000, 0.000, +1.000) · ✓ Skew 0.0° (RHR +Δθ)
  Reference Angle (°)     [ 0.00                                    ]
  Use Limits              [✓]   Min (°) [ -30.0  ]   Max (°) [  45.0 ]
  Use Motor               [ ]
  Runtime Telemetry       Active · Angle: -30.0° [AT MIN] · ω: 0.0°/s (Play 态)
```

### 2.2 完整字段、固定 Widget ID 与本地／世界坐标联动表

| 适用组件 | 字段与只读读数行 | 固定 Widget ID | 默认值与合法域 | 本地／世界换算读数与跨字段联动规则 |
| --- | --- | --- | --- | --- |
| 共用头部 | `Enabled` + `[Edit Joint]` + `[⋮]` | `Chk_Fj3dEnabled` / `Chk_Hj3dEnabled`<br/>`Btn_Fj3dEditTool` / `Btn_Hj3dEditTool`<br/>`Menu_Fj3d` / `Menu_Hj3d` | `enabled = true`<br/>`Edit Joint = false` | 关闭 `Enabled` 保留全部作者字段，面板内容降为次级灰且物理世界立即移除句柄并唤醒存活刚体。激活 `[Edit Joint]` 在 `Scene 3D` 专属激活关节三维手柄并暂挂实体 Transform Gizmo。 |
| 共用绑定 | `Connected Body` | `Btn_Fj3dBodyPick` / `Btn_Hj3dBodyPick`<br/>`Btn_*BodyLocate` / `Btn_*BodyClear` | `Unassigned`（显示 `None (Rigidbody 3D)`） | 点击打开 `Popover_ConnectedBody3D`（列出同场景除宿主 $A$ 外的存活 `RigidBody3D` 实体及顶部 `None`）；支持开启 `🔒 Lock Inspector` 从 Hierarchy 拖拽行绑定（自身 $A$ 描红拦截返回 `InvalidJointSelfConnection`）。从 `Unassigned` 首次绑入有效 $B$ 且 `auto_configure == true` 时，同事务自动反算写入 `local_anchor_b` 及 `reference_rotation`／`local_axis_b`，实现零跳变装配。 |
| 共用碰撞 | `Collide Connected` | `Chk_Fj3dCollide` / `Chk_Hj3dCollide` | `false` | 开启允许 $A, B$ 实心碰撞体产生接触冲量与 `CollisionEvent3D`；运行期由 `true -> false` 同子步补发 `1` 条 `CollisionExit3D`（传感器始终独立触发）。 |
| 共用配置 | `Auto Configure Connected` | `Chk_Fj3dAutoConfig` / `Chk_Hj3dAutoConfig`<br/>`Btn_Fj3dSnapNow` / `Btn_Hj3dSnapNow` | `true` | `true` 时锁定 `Connected Anchor B`（及 `Fixed` 的 `Reference Rotation`、`Hinge` 的 `Connected Axis B`）为 `(Auto-derived)` 只读派生；`false` 时开放手动输入、独立手柄拖拽与右侧 `[Snap B→A]` 单步对齐按钮（记 `1` 笔事务）。 |
| 共用锚点 | `Local Anchor A (m)`<br/>**`↳ World Anchor A`** | `Input_*AnchorA_X/Y/Z`<br/>`Lbl_*WorldAnchorA` | `[0.0, 0.0, 0.0]`（未旋转未缩放局部米） | 下方常驻等宽只读读数行，按 `TransformFrame3D` 实时显示世界坐标 $P_{A,\text{world}} = p_A + q_A(\tilde{s}_A \odot \text{local\_anchor}_A)$（精确到 `0.001 m`）与有效带符号缩放 $\tilde{s}_A$（如工位 B `Motor_Rotor`：`Local [0, -0.5, 0] -> World (-3.000, 2.900, 0.000) m`）。 |
| 共用锚点 | `Connected Anchor B (m)`<br/>**`↳ World Anchor B & Δ`** | `Input_*AnchorB_X/Y/Z`<br/>`Lbl_*WorldAnchorB` | `[0.0, 0.0, 0.0]` | 当 $B$ 有效时，下方常驻显示 $P_{B,\text{world}} = p_B + q_B(\tilde{s}_B \odot \text{local\_anchor}_B)$ 及世界间距 $\Delta = \|P_{A,\text{world}} - P_{B,\text{world}}\|_2$：$\Delta \le 10^{-3}\text{ m}$ 显示翠绿 `✓ Δ = 0.000 m`，$\Delta > 10^{-3}\text{ m}$ 显示琥珀 `⚠ Gap <Δ> m`（如工位 B 父节点 `scale [2, 1.5, 1]` 下 `Local [0.25, 0, 0] -> World (-3.000, 2.900, 0.000) m · ✓ Δ = 0.000 m`）。 |
| `Fixed` | `Reference Rotation` | `Seg_Fj3dRotMode`<br/>`Input_Fj3dRefEuler_X/Y/Z`<br/>`Input_Fj3dRefQuat_X/Y/Z/W`<br/>`Btn_Fj3dCaptureRot` | `[0, 0, 0, 1]`（单位四元数 XYZW） | `!auto_configure` 时可编辑，支持在 `Euler (°)` 与精确 `Quat XYZW`（如工位 A `[0, 0.3827, 0, 0.9239]` 对应 `+45° Yaw`）间无损切换，并提供 `[Capture Current]` 将当前 $\operatorname{canonical\_quat}(q_B^{-1} q_A)$ 写入作者字段。模长 `< 1e-6` 或非有限时提示运行态回退单位四元数。 |
| `Hinge` | `Local Axis A`<br/>`Connected Axis B`<br/>**`↳ World Hinge Axis`** | `Input_Hj3dAxisA_X/Y/Z`<br/>`Btn_Hj3dAxisPreset_X/Y/Z`<br/>`Input_Hj3dAxisB_X/Y/Z`<br/>`Btn_Hj3dAlignAxisB`<br/>`Lbl_Hj3dWorldAxis` | `[1.0, 0.0, 0.0]`（非零三维向量） | 提供 `[+X] [+Y] [+Z]` 一键预设与 `[Align B→A]` 按钮。下方常驻只读世界轴读数行：展示归一化世界单位轴 $\hat{u}_{A,\text{world}}$，并在绑定 $B$ 时计算两世界轴夹角偏差 $\text{Skew} = \arccos(\hat{u}_{A,\text{world}}\cdot \hat{u}_{B,\text{world}})$（`<= 0.1°` 标翠绿 `✓ Skew 0.0°`，否则标琥珀提醒运行期将产生轴向拉齐力矩）。模长 `< 1e-6` 报 `InvalidJointAxis3D` 并提示回退 `+X`。 |
| `Hinge` | `Reference Angle (°)` | `Input_Hj3dRefAngle` | `0.0°`（规范化至 `(-180°, 180°]`） | 定义相对转角 $\Delta\theta = 0^\circ$ 的基准偏置角（右手螺旋绕 $+u_{\text{world}}$ 为正）。 |
| `Hinge` | `Use Limits`<br/>`Min / Max Angle (°)` | `Chk_Hj3dUseLimits`<br/>`Input_Hj3dLimitMin`<br/>`Input_Hj3dLimitMax`<br/>`Btn_Hj3dSwapLimits` | `false`<br/>`[-45.0°, +45.0°]`（闭区间 `[-180°, 180°]`） | 勾选后展开上下限输入（如工位 C `[-30°, +45°]`）。输入超出 `[-180, 180]` 提示合法区间；若手写或输入 `Min > Max`，显示琥珀提示 `"Min > Max: runtime clamps Max to Min"` 并提供 `[Swap Min/Max]` 一键对调修复（记 `1` 笔事务）。 |
| `Hinge` | `Use Motor`<br/>`Target Speed (°/s)`<br/>`Max Torque (N·m)` | `Chk_Hj3dUseMotor`<br/>`Input_Hj3dMotorSpeed`<br/>`Input_Hj3dMotorTorque` | `false`<br/>`0.0°/s`、`1000.0 N·m`（`>= 0.0`） | 对应 `MotorModel::ForceBased`（如工位 B `180.0°/s, 200.0 N·m`）。输入负力矩拒绝提交（手写负值显示运行态安全回退 `0.0 N·m`）；`Max Torque == 0.0` 时次级灰字提示 `"0 N·m: motor exerts zero torque (free-spinning)"`。 |
| Play 态 | `Runtime Telemetry` | `Lbl_J3dTelemetry` | 只读遥测栏 | 实时显示句柄状态（`Active` / `Paused`）；对 `HingeJoint3D` 额外显示 `Angle: <deg>°`、`ω: <speed>°/s`，且当 `use_limits == true` 且实时角距上下限 `<= 1.0°` 时亮起琥珀微标 **`[AT MIN LIMIT]`** 或 **`[AT MAX LIMIT]`**（如工位 C `F60..F120` 稳态停靠 `-30.0°`）。 |

### 2.3 Connected Body 选择、取消与失效恢复

1. 点击 `Btn_*BodyPick` 打开 `Popover_ConnectedBody3D` 并聚焦搜索。顶部常驻 `None (Unassigned)`，其余候选按 Hierarchy 顺序展示名称、`#stable_id` 和刚体类型。搜索支持名称和 ID。同名条目借路径与 ID 区分。方向键在可选项间移动，Enter 确认，Esc／外部点击取消并回到原拾取按钮。切选、失焦或进 Play 关闭浮窗并保留当前绑定。
2. 拾取与 Hierarchy 拖放共用相同准入。可绑定目标须属于当前场景、存活、有效激活且具有启用的 `RigidBody3D`。宿主自身、无刚体装饰节点和失活／禁用候选不可提交；悬停显示原因。拖放只在松手命中槽位并重新校验通过时提交。目标在确认前失效、投到槽外、点相同目标或者取消均为零事务。已有目标后来失效时保留引用，按下表显示诊断与恢复入口。
3. 选择新目标、选择 `None` 或点 `[✕]` 每次最多一个 `EditJoint3D`。在有效位姿与缩放、Auto 开启时，新绑定与 B 侧派生锚点及参考姿态／轴一并提交。Undo／Redo 同笔恢复目标稳定 ID 与作者字段。`Locate` 仅在 Hierarchy 定位当前对象并保持本关节的 Inspector 和工具归属，零事务。缺失状态禁用 `Locate`，可用清空或重绑。

下表归并上游 [physics-3d-joints.md §1.2、§2.4、§3.2](physics-3d-joints.md) 的可见故障。同一状态由 Inspector、Scene 标记和运行诊断读取同一结果。非法草稿用错误色加可读原因，Enter 拒绝提交，Esc 回退；磁盘已有无效值显示运行回退并在显式修复前保留原值。缺目标时 B 侧世界读数显示 `—`，Scene 仅在可解析 A 点标出断连状态。

| 诊断场景 | Inspector 槽位与诊断条反馈 | 引用保护与恢复动作 |
| --- | --- | --- |
| **1. `Unassigned`（默认待连接）** | 中性灰框 `None (Rigidbody 3D)` + 次级提示 `"Assign a Connected Body (Fixed/Kinematic/Dynamic) to activate constraint."` | 零句柄、零告警；不支持无目标隐式世界锚点，世界悬挂绑定 `BodyKind::Fixed` 支点实体（如工位 B `21`、工位 C `30`、工位 D `40/42`）。 |
| **2. `Missing(stable_id)`（目标 $B$ 已被删除）** | 槽位描绯红框 `pk::ERR`，显示 **`✖ Missing (Entity #<stable_id>)`** + 红字诊断 `"Connected GameObject was deleted · joint removed & host awakened"`（如 `BrokenRef` 工位 D2 `Missing(42)`） | **【撤销重连铁律】**：删除实体 $B$ 时保留 `Missing(stable_id)` 绝不擦除为 `Unassigned`；按 **`Ctrl+Z`** 复活 $B$（恢复原 `SceneRecordId(stable_id)`）时，`reconnect_missing_joints_3d` 自动将全场景指向该 ID 的关节升级回 `Entity { entity: B, stable_id }`（再按 `Ctrl+Y` 对称重回 `Missing`）。若不再恢复 $B$，可点 `[✕]` 清空或重选新刚体。 |
| **3. 目标 $B$ 存活但缺 `RigidBody3D`** | 槽位描琥珀框 `pk::WARN`，显示 `⚠ <Name> (No Rigidbody 3D)` | **保留 `Entity(B)` 引用**；提供 **`[Add Rigidbody 3D to Target]`（`Btn_J3dAddTargetRb`）** 单笔事务补挂刚体即刻恢复。 |
| **4. 目标 $B$ 或宿主 $A$ 失活／刚体禁用** | 琥珀次级条 `"Joint paused · host or connected body is inactive / Rigidbody 3D disabled"` | **保留 `Entity(B)` 引用**；待重新勾选 `SceneActive` 或 `Rigidbody 3D` 后同子步自动恢复约束。 |
| **5. 宿主 $A$ 缺失 `RigidBody3D`** | 顶部错误条 `"Host requires Rigidbody 3D"` | 提供 **`[Add Rigidbody 3D]`（`Btn_J3dAddHostRb`）** 一键补回。 |
| **6. 自连接 `Entity(A)`（手写场景注入）** | 槽位红框 `✖ Self-Connection (<Name>)`（`JointSelfConnection3D`） | UI 拾取与拖拽直接拦截自连接；手写场景提供 `[Clear Binding]` 一键归位 `Unassigned`。 |
| **7. 退化世界缩放（`|s_i| < 1e-4`）** | 琥珀诊断条 `"Joint paused · effective world scale < 0.0001 (auto-anchor writeback halted)"` | 隐藏三维拖拽手柄并中止逆变换写回以保护作者锚点；恢复非零缩放后当帧重建。 |
| **8. 手写非有限参数（`NaN / Inf`）** | 对应输入框描琥珀框并标注 `"Runtime uses fallback <val> · enter a finite number to repair"` | 首次只读打开不自动改盘标脏，提交合法数后消除告警。 |

---

## 3. Scene 3D 锚点、轴向与右手系角限手柄及拖拽撤销

### 3.1 三维线框、正交关节帧与角限扇区视觉规范（`overlay_joints_3d.rs`）

在 `Scene 3D` 中绘制当前选中实体的关节线框。顶栏 `Gizmos` 开启时额外绘制全场景激活关节的只读骨架和扇区。**可拾取手柄只属于当前选中实体上显式开启 `[Edit Joint]` 的一个关节组件**，且要求 Edit 模式、组件启用、宿主有效和参与逆映射的变换有效。仅展开 Inspector 保留只读线框。同一实体切换 Fixed／Hinge 工具、切选、切场景、切到 Scene 2D 或进入 Play 均先清理旧捕获；Play／Pause 只保留符合可见性规则的线框与运行读数。未分配连接时，有效宿主的 A 锚点仍可编辑，B 侧手柄和依赖 B 的限位拖柄禁用。

```text
          基准支点 B (p_B)                         右手系铰链法平面 (Frisvad 基底 e1_B, e2_B ⊥ u_world)
               ◆  AnchorB (#F5A524, !auto 可拖)                 ● MaxLimitHandle (+45°, #57E389)
               ┆  <-- Δ > 1e-3m 时绘琥珀错位虚线              ╱ ░░░╲
               ■═══► +u_world 铰链轴锥箭 (#FF9E3B)         ■═══════► 0° 基准线 (θ_ref)
              ╱│╲    + 右手螺旋转向弧 (Motor 开启带箭头)     ╲ ░░░╱  ───► 实时摆臂指针 (白, 触限变琥珀/红)
             Z Y X   <-- AnchorA 三轴微拖柄 (#38BDF8)         ● MinLimitHandle (-30°, #57E389)
```

| 三维图元／交互手柄 | 固定手柄标识 | 色彩与几何规格（自适应缩放 $s = \operatorname{gizmo\_scale\_at}(P_A)$） | 四工位夹具直观反馈映射 |
| --- | --- | --- | --- |
| **双端骨架与错位虚线** | 纯视觉透传 | $p_A \to P_{A,\text{world}}$ 亮青实线 `#38BDF8`，$p_B \to P_{B,\text{world}}$ 琥珀实线 `#F5A524`；禁用或 `Missing` 时切暗灰虚线 `#7F8796`；$\Delta > 10^{-3}\text{ m}$ 时在 $P_A \leftrightarrow P_B$ 间绘琥珀虚线。 | 工位 D1（`BrokenRef` 禁用）与 D2（`Missing(42)`）一眼呈现灰色断连虚线；工位 A/B/C 重合处零错位虚线。 |
| **固定关节正交锁帧** | 纯视觉透传 | 在 $P_{A,\text{world}}$ 与 $P_{B,\text{world}}$ 绘制 `0.28 * s` 三轴正交短十字基，直观验证 $q_B \cdot q_{\text{ref}}$ 与 $q_A$ 姿态锁死。 | **工位 A（`Fixed_Payload 11`）**：清晰呈现相对 `Carrier_Body (10)` 绕 `+Y` 锁定 `+45°` 偏航，随载体平移旋转保持刚性同步。 |
| **宿主锚点手柄 A** | `J3dHandle_AnchorA_{X\|Y\|Z\|Free}` | 中心 `8×8 px` 亮青八面体（自由相机平面拖拽）+ 沿实体 $A$ 旋转基 $q_A$ 的三根 `0.45 * s` 单轴微箭头。屏幕拾取半径 `10.0 px`（悬停变白 `#FFFFFF`）。 | **工位 B（`Motor_Rotor 22`）**：精确落于非均匀缩放 `[0.25, 1.2, 0.25]` 换算后的世界锚点 `(-3.0, 2.9, 0.0)`。 |
| **连接锚点手柄 B** | `J3dHandle_AnchorB_{X\|Y\|Z\|Free}` | `!auto_configure` 且 $B$ 有效时渲染琥珀菱形 + 沿 $q_B$ 的三根 `0.40 * s` 微箭头（拾取半径 `10.0 px`）；`auto_configure == true` 时仅绘只读外环，不拦截 `AnchorA` 命中。 | **工位 B（`Motor_Pivot 21`）**：计入父节点 `StationB_ScaledMount [2.0, 1.5, 1.0]` 后与 `AnchorA` 严丝合缝重合于 `(-3.0, 2.9, 0.0)`。 |
| **铰链轴向手柄与马达弧** | `J3dHandle_HingeAxisTip` | 自 $P_{A,\text{world}}$ 沿 $+\hat{u}_{A,\text{world}}$ 绘制 `0.85 * s` 亮橙锥头轴箭 `#FF9E3B`（拾取锥头球半径 `10.0 px`）及法向圆环（半径 `0.55 * s`）；开启 `use_motor` 且 `max_torque > 0` 时沿右手螺旋方向加绘带双箭头的亮青转速弧。 | **工位 B**：锥箭指向世界 `+X` `(1, 0, 0)`，转速弧指示绕 `+X` 正向 `+180°/s` 恒速旋转。 |
| **右手系角限扇区与边界柄** | `J3dHandle_LimitMin`<br/>`J3dHandle_LimitMax` | `use_limits == true` 时在垂直于 $u_{\text{world}}$ 的改进 Frisvad 基准平面 $(e_{1,B}, e_{2,B})$ 内（半径 `0.55 * s`）绘制 `[\theta_{\min}, \theta_{\max}]` 翠绿半透明扇弧 `#57E389`，两端配置 `10.0 px` 热区拖拽圆点；实时摆臂指针日常亮白，距限位 `<= 1.0°` 时变琥珀金 `#F5A524`。 | **工位 C（`Limited_Arm 31`）**：扇区位于 XY 平面（绕 `+Z`），覆盖 `[-30°, +45°]`；`Play` 至 `F60..F120` 时摆臂指针精确贴合 `-30°` 下限边并变色提示止挡生效。 |

### 3.2 手柄命中优先级、三维逆映射与拖拽取消／单次撤销

1. **零冲突命中优先级与原点防重叠机制**：
   - 当点击组件头 **`[Edit Joint]`** 激活关节工具时，自动暂挂实体级 `Translate / Rotate / Scale` 主 Transform Gizmo（按 `W / E / R` 自动退出 `[Edit Joint]` 切回主变换工具），彻底消除默认 `local_anchor_a == [0, 0, 0]` 时关节锚点与实体原点主轴箭头完全重合的拾取冲突。
   - 拾取顺序固定为：`Scene` 浮层 UI 控件 $\to$ `J3dHandle_LimitMin / Max` $\to$ `J3dHandle_HingeAxisTip` $\to$ `J3dHandle_AnchorA` $\to$ `J3dHandle_AnchorB`（`!auto_configure`）$\to$ 标准 Transform Gizmo $\to$ 场景网格 BVH 点选。同组重叠取投影距离较近者；等距按 `Min → Max`、`Free → X → Y → Z` 稳定排序。只读辅助图元和 Auto B 外环无命中，屏幕热区以逻辑像素计算。捕获后跨越其他手柄仍由原控件接收。
   - 悬停或拖拽任一手柄时，光标右下方显示跟手只读胶囊 `J3dHandleHud::badge`（如 `Anchor A · Local (0.00, -0.50, 0.00) · World (-3.000, 2.900, 0.000)` 或 `Min Limit: -30.0° · Current: 0.0°`）。
2. **三维带符号缩放精确逆映射**：
   - **单轴／平面拖锚点 $K \in \{A, B\}$**：单轴箭头用 `ray_line_closest` 求世界轴向位移（按住 `Ctrl` 吸附网格步长），中心八面体用相机正交平面 `ray_plane_intersect` 求新世界点 $P_{\text{new}}$，经带符号缩放逆算：
     $$\text{local\_anchor}_K = \big(q_K^{-1} \cdot (P_{\text{new}} - p_K)\big) \oslash \tilde{s}_K$$
     拖 `AnchorA` 且 `auto_configure == true` 时，同帧按上游 §2.1 公式联动刷新 `local_anchor_b`。
   - **球面拖铰链轴 `J3dHandle_HingeAxisTip`**：将鼠标射线与以 $P_{A,\text{world}}$ 为球心、半径 `0.85 * s` 的辅助球（背向半球回退至过球心的相机切平面）求交得新世界单位方向 $\hat{u}_{\text{new}}$（按住 `Shift` 在 `8°` 锥角内自动吸附实体局部 `±X/±Y/±Z` 或世界 `±X/±Y/±Z` 主轴），写回 $\text{local\_axis}_A = \operatorname{normalize}\big((q_A^{-1} \hat{u}_{\text{new}}) \oslash \tilde{s}_A\big)$。
   - **法平面拖角限 `LimitMin / LimitMax`**：将鼠标射线与铰链法平面 $(P_{B,\text{world}}, u_{\text{world}})$ 求交（当视线近乎平行于平面 $|\text{ray.dir}\cdot u_{\text{world}}| < 0.08$ 时平滑回退至屏幕极角增量，杜绝掠射角数值飞逸），在改进 Frisvad 正交基 $(e_{1,B}, e_{2,B})$ 下按 $\operatorname{atan2}(y, x)$ 计算右手螺旋角（按住 `Shift` 按 `15.0°` 步进吸附），钳制于 `[-180.0°, 180.0°]` 且保持 `min <= max`。
3. **拖拽取消与单事务撤销状态机**：
   - **`PointerDown`**：锁存组件、稳定实体身份、命中手柄及拖拽基准、完整作者快照 `drag_before`（含 Auto 联动字段）与初始 `scene_dirty`、Undo／Redo 深度。
   - **`PointerMove`**：实时更新组件预览、Scene 图元与 Inspector 双坐标，**`0` 次写入 `TransactionLog`**，脏标保持。暂时求交失败时保持最后有效预览；参与变换退化或绑定改变时结束捕获。
   - **中途取消**：Esc、右键、窗口失焦、拖拽中 `Ctrl+Z`、工具切换、切选、切场景或进入 Play 均丢弃预览，恢复仍存活对象的拖拽前作者值与脏标，释放捕获，产生 **`0` 笔关节事务**。拖拽中 `Ctrl+Z` 本次只取消，不弹出历史。外部删除或失效的独立事件照常保留，取消不会复活目标或覆盖该事件。窗口恢复后，持续按住或迟到的 `PointerUp` 无法完成旧拖拽。
   - **`PointerUp`**：重新校验对象、绑定与坐标基准，合法且存在变化时完整提交**唯一 `1` 笔 `SceneOp::EditJoint3D`**。同值或校验失败为零事务，预览回退；成功后一次 `Ctrl+Z`／`Ctrl+Y` 往返全部作者字段。Inspector 连续拖动遵循相同契约。

### 3.3 叠层提交与视口隔离

关节骨架、正交帧、扇区、手柄、诊断标记与 `J3dHandleHud` 都由 `Scene 3D` 编辑叠层在场景物体出图后提交。浮层控件的输入优先于手柄，HUD 标签只读且不挡命中。Scene 2D、Game、Game 离屏捕获及 Player 的帧提交中，关节叠层图元和命中项计数均为 `0`。在相同仿真步、相机、分辨率下，切换 Scene 选择、`Edit Joint` 或 `Gizmos` 的 Game 捕获应满足全帧 RGBA 最大通道差 `0`。

---

## 4. `200 px` 极窄栏响应式、键盘流与 `Play / Stop` 周期

1. **三档宽度与 `200 px` 极限窄栏布局**：
   - **`w >= 300 px`（标准窗）**：左标签（`38%`）+ 右三轴 `X / Y / Z` 同排三列；只读世界坐标读数单行展示。
   - **`260 px <= w < 300 px`（紧凑窗）**：长标签（`Auto Configure Connected`、`Connected Anchor B (m)`）自动置顶独占一行，下方三轴框占满 `100%` 行宽；`[+X][+Y][+Z]` 移至 `Local Axis A` 次行右对齐。
   - **`200 px <= w < 260 px`（`880×640` 小窗／`200 px` 极窄栏）**：全部属性标签置顶；当 `w < 220 px` 时三轴 `X / Y / Z`（及四元数 `X / Y / Z / W`）自动拆分为**独立全宽单列行**（每框宽 `>= 160 px`，完整容纳负号 `-180.0` 与小数）；世界坐标读数按词折为两行；`[Snap B→A]`、`[Swap Min/Max]` 与故障恢复按钮全宽排布，`Popover_ConnectedBody3D` 自动限宽于窗口安全区内，面板 `overflow_x == 0 px`。
2. **键盘流与快捷键保护**：`Tab / Shift+Tab` 依视觉顺序遍历组件开关、`[Edit Joint]`、拾取器、三轴框与预设钮（自动跳过只读派生框）；数值输入聚焦（`FocusedInput::InspectorCanvas`）时完整屏蔽 `Q / W / E / R / T / F / Delete` 全局视口热键。
   - `200 px` 以逻辑像素计，左右各 `8 px` 的内边距下净宽 `184 px`。标题、`Edit Joint`、菜单无法同排时折为两行。选择槽占满有效宽，`Locate` 与清空按钮折入次行；长路径和故障原因可换行，浮窗列表纵向滚动。所有可操作控件热区至少 `20×20 px`，滚至完全可见后中心命中自身、零重叠且零横向溢出。键盘返焦后焦点框完整可见。
3. **`Play -> Pause -> Step -> Stop` 对称生命周期**：
   - **`Play`**：先自动取消任何在途手柄拖拽，保存 `EditWorldBackup`、`TransactionLog` 与 `pre_play_dirty`，锁定 Inspector 关节作者字段为只读，隐藏 `Scene 3D` 全部交互拖拽柄（保留实时跟随的骨架、轴向与角限扇区指针），展开底部 `Runtime Telemetry`，首拍即完成 `sync_joints_3d`（`Main` 初始 `joint_count() == 5`）。
   - **`Pause / Step`**：`Pause` 冻结句柄、位姿与遥测读数零漂移；每次 `Step` 精确推进 `1/60 s` 七步管线并同步刷新世界坐标与转角读数。
   - **`Stop`**：清空运行态 `PhysicsWorld3D` 全部句柄与去重诊断锁存，从快照 **100% 复活运行期被销毁的支点实体（如 `Removable_Anchor 42`）**，还原四工位初始变换、关节绑定、撤销栈与 `pre_play_dirty`，恢复编辑手柄。

---

## 5. 固定候选可复现走查步骤与四工位夹具验收映射

### 5.1 四工位夹具与编辑器界面反馈双向映射总表

严格绑定上游 [physics-3d-joints.md §4.1–4.3](physics-3d-joints.md) 的 `Main.mscene.ron` 与 `BrokenRef.mscene.ron` 四工位参数、固定步真值及双分辨率采样点：

| 夹具工位与实体（`stable_id`） | 核心物理机制 | Inspector 读数与 Scene 3D 工具预期反馈 | 固定步与像素验收真值（`1280×720` / `1024×768`） | 关联走查编号 |
| --- | --- | --- | --- | :---: |
| **工位 A：固定关系**<br/>`Carrier_Body (10)` + `Fixed_Payload (11)` | `FixedJoint3D` 刚性锁定三维位置与 `+45°` 偏航四元数 | `11` 显示 `Local Anchor A [0, 1, 0]`、`World Anchor A (-8.100, 2.600, 0.000)`，与 `10` 的 `Local [0.4, -1.5, 0]`（`scale [1, 0.4, 1]`）重合 `✓ Δ = 0.000 m`；`Quat` 读数 `[0, 0.3827, 0, 0.9239]`；`Scene 3D` 正交锁帧随载体 `+60°/s` 同步偏航。 | `F0 -> F60 -> F120` 锚点差 `<= 0.010 m`、四元数漂移 `<= 0.5°`；720p 的三个检查点依次在 `(254,355)`、`(290,353)`、`(322,353)` 命中 `IsOrange`，背景条件见系统规格表 4-2。 | `J3DUE-02`<br/>`J3DUE-08` |
| **工位 B：缩放与轴向旋转**<br/>`StationB_ScaledMount (20)` $\to$ `Motor_Pivot (21)` + `Motor_Rotor (22)` | 父级非均匀缩放 `[2.0, 1.5, 1.0]` + 自身缩放 `[0.25, 1.2, 0.25]` 下绕 `+X` 恒速 `180°/s` 马达旋转 | `22` 的 `Local [0, -0.5, 0]` 与 `21` 的 `Local [0.25, 0, 0]` 双双换算为 **`World (-3.000, 2.900, 0.000) m · ✓ Δ = 0.000 m`**；`World Hinge Axis = (1, 0, 0) · Skew 0.0°`；`Scene 3D` 绘制 `+X` 橙色轴箭与正向马达弧；Play 态遥测显示 `ω ≈ 180.0°/s`。 | `F30` 转至 `+Z` 前侧 `(489,313) IsGreen`，`F60` 转至底端 `180°` `(501,351) IsGreen`，`F120` 整圈回顶 `360°` `(499,267) IsGreen`。 | `J3DUE-03`<br/>`J3DUE-04`<br/>`J3DUE-08` |
| **工位 C：右手系角限反馈**<br/>`Limit_Pivot (30)` + `Limited_Arm (31)` | 绕 `+Z` 轴重力下摆触碰 `-30°` 下限位止挡（及 `+45°` 上限位测试） | `World Anchor A/B = (1.500, 3.000, 0.000) m`；`Scene 3D` 在 XY 法平面绘制 `[-30°, +45°]` 翠绿扇区与两端手柄；`Play` 至 `F60..F120` 时实时摆臂指针停在 `-30°` 变琥珀色，Inspector 亮起 **`Angle: -30.0° [AT MIN LIMIT]`**。 | `F60` 与 `F120` 稳态 `Δθ_Z ∈ [-32°, -29°]`，命中 `(760,333) IsGold`，下方未限位反事实点 `(709,362)` 全程严格背景零穿透。 | `J3DUE-05`<br/>`J3DUE-08` |
| **工位 D：禁用、移除目标与撤销重连**<br/>`40+41`（D1）与 `42+43`（D2）+ `Drop_Sensor (44)` + `Catch_Floor_D (45)` | 禁用关节／删除支点 `42` 转 `Missing(42)` 强制唤醒下落，以及 Edit 态 `Ctrl+Z` 自动重连 | • Edit 态删除 `Removable_Anchor (42)`：`43` 槽位变红 **`✖ Missing (Entity #42)`**，线框切灰虚线；按 **`Ctrl+Z`** 复活 `42` 后 `43` 自动恢复 `Entity(#42)` 有效连接；<br/>• `BrokenRef` 与 `Main F30` 动态销毁：`joint_count` 由 `5 -> 3`，休眠箱体当步唤醒下落穿过传感器落稳地板。 | `Main F0..F120` 悬停空中 `y = 2.00`；`BrokenRef F60`（及动态失效 `F90`）落稳 `y = 0.400 ± 0.020`，命中地板采样 `(905,423) IsMagenta` 与 `(1015,423) IsRed`。 | `J3DUE-06`<br/>`J3DUE-07`<br/>`J3DUE-08` |

### 5.2 固定候选后台复现脚本与逐项走查清单（`J3DUE-01 ~ J3DUE-10`）

> [!IMPORTANT]
> 所有验证副本、日志与截图统一输出至 `tmp/docs-artifacts/testing-batches/physics-3d-joints/`，严禁向 `docs/` 提交任何截图、JSON 或运行快照；批次结束后清理临时目录，仅将结论与指标记入 [testing-batches.md](../testing-batches.md)。

```powershell
$ErrorActionPreference = 'Stop'
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/physics-3d-joints' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
npm run check:asset-meta

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

# 1. 在固定 Release 候选上运行 Editor 离屏全链路验收（覆盖 J3D-01..08 与 J3DUE-01..10）
& $editor --nographics --verify-physics-3d-joints "$proof/editor" 2>&1 |
    Tee-Object -FilePath "$proof/editor-verify-joints3d.log"
if ($LASTEXITCODE -ne 0) { throw "verify-physics-3d-joints failed ($LASTEXITCODE)" }

# 2. 运行独立 Player 双分辨率（1280x720 & 1024x768）四工位与 BrokenRef 离屏对照抓图
$project = "$proof/editor/project"
foreach ($c in @(
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      F = 0;   W = 1280; H = 720; Tag = 'main-f0-720p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      F = 30;  W = 1280; H = 720; Tag = 'main-f30-720p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      F = 60;  W = 1280; H = 720; Tag = 'main-f60-720p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      F = 120; W = 1280; H = 720; Tag = 'main-f120-720p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/Main.mscene.ron';      F = 60;  W = 1024; H = 768; Tag = 'main-f60-768p' },
    @{ Scene = 'assets/physics-3d-joints/scenes/BrokenRef.mscene.ron'; F = 60;  W = 1280; H = 720; Tag = 'broken-f60-720p' }
)) {
    & $player --project $project --scene $c.Scene --frames $c.F --width $c.W --height $c.H `
        --headless-capture "$proof/$($c.Tag).png" 2>&1 | Tee-Object -FilePath "$proof/$($c.Tag).log"
    if ($LASTEXITCODE -ne 0) { throw "me-player $($c.Tag) failed ($LASTEXITCODE)" }
}
```

| 编号 | 走查维度 | 可复现操作步骤 | 验收通过判据 |
| :---: | --- | --- | --- |
| **`J3DUE-01`** | 架构门禁、创建补刚体与视口隔离 | 运行 `check-arch.py`；向无刚体空实体挂载 `FixedJoint3D` 与 `HingeJoint3D`，核查重复挂载拦截、`Ctrl+Z` 及 `Scene 3D / Game / Player` 渲染通道。 | 单文件全部 `<= 600` 行且 `controls.rs` 净增 `0` 行；子标签均带 `"::"`；同实体可共存 `1 Fixed + 1 Hinge` 且同类二次挂载置灰；补刚体合为 `1` 笔事务；`Game` 与 `Player` 零关节 Gizmo 泄漏。 |
| **`J3DUE-02`** | **工位 A**：固定关节与参考四元数 | 打开 `Main.mscene.ron` 选中 `Fixed_Payload (11)`，核对本地／世界双锚点读数、`Euler <-> Quat` 切换、`[Snap B→A]` 与 `[Capture Current]`。 | `World Anchor A/B` 精确相等（`Δ = 0.000 m`），`Quat` 读数匹配 `+45° Yaw`；开启 `Auto Configure` 锁定 B 侧派生值，关闭后可手动编辑并单步 `Snap` 对齐。 |
| **`J3DUE-03`** | **工位 B**：非均匀／负缩放双坐标与轴向工具 | 选中 `Motor_Rotor (22)`（及注入父级负缩放 `[-2.0, 1.5, 1.0]` 副本），核对 `World Anchor A/B`、`World Hinge Axis`、`[+X][+Y][+Z]` 预设与马达负力矩拦截。 | 父子非均匀与镜像缩放下 Inspector 世界锚点、Scene 手柄坐标与 Rapier 求解点误差 `<= 1e-5 m`；`[+X][+Y][+Z]` 一步切轴，`Max Torque < 0` 贴字段报错拒绝提交。 |
| **`J3DUE-04`** | **手柄命中优先级、拖拽取消与单次撤销** | 激活 `[Edit Joint]`（验证 `local_anchor_a == [0,0,0]` 时不误触主 Transform Gizmo）；连续拖拽 `AnchorA`、`HingeAxisTip`（含 `Shift` 吸附）与 `LimitMin` 各 10 步后松手，再次拖拽中途按 **`Esc`** 及触发失焦。 | `[Edit Joint]` 下关节手柄 100% 优先命中且显示跟手双坐标胶囊；中途 `Esc`／失焦产生 **`0` 笔事务**且完整还原 `drag_before` 与 `scene_dirty`；松手精确合并为 **`1` 笔 `EditJoint3D` 事务**，`Ctrl+Z / Ctrl+Y` 单步往返。 |
| **`J3DUE-05`** | **工位 C**：右手系角限扇区、掠射防飞逸与止挡遥测 | 选中 `Limited_Arm (31)`，分别在正面与侧向掠射视角拖拽 `LimitMin / LimitMax`（含 `Shift` `15°` 吸附），测试输入 `Min > Max` 的 `[Swap Min/Max]`，并运行至 `F60..F120`（及 `+120°/s` 上限位子用例）。 | 扇区严格遵循右手螺旋定则，掠射角拖拽平滑无数值跳变；`F60..F120` 稳定停靠下限 `[-32°, -29°]`（上限用例停靠 `[44°, 47°]`），Scene 指针变琥珀且遥测栏显示 `[AT MIN LIMIT]`／`[AT MAX LIMIT]`。 |
| **`J3DUE-06`** | **工位 D2**：**移除目标保留 `Missing` 与撤销自动重连** | 在 Edit 态删除 `Removable_Anchor (42)`，检查 `Orphaned_Crate (43)` 面板与线框；随后依次执行 `Ctrl+Z`、`Ctrl+Y`、`Ctrl+Z`，并保存重开 `BrokenRef.mscene.ron`。 | 删除 `42` 当帧 `43` 显示红框 `✖ Missing (Entity #42)` 且线框切灰虚线；`Ctrl+Z` 复活 `42` 后 **`43` 自动无损恢复 `Entity(#42)` 有效连接**（多次 `Undo/Redo` 完全对称）；`BrokenRef` 保存重开保留 `Missing(42)` 且仅记 `1` 条去重告警。 |
| **`J3DUE-07`** | 选取准入、既有目标恢复与 `collide_connected` 结算 | 在弹层搜索、用键盘取消，分别拖入同场合法刚体、宿主、无刚体装饰节点、失活刚体。随后移除已绑定目标的刚体并执行一键补挂；运行期切换 `collide_connected: true -> false`。 | 新选取非法候选或取消时引用、栈与脏标不变；合法换绑与 Auto 联动为一笔；既有目标缺刚体时保留 ID，显示琥珀框并允许单笔补挂；关闭 `collide_connected` 同子步补发 `1` 条 `CollisionExit3D`。 |
| **`J3DUE-08`** | **`Play -> Pause -> Step -> Stop`** 与四工位双端对账 | 在 `Main` 进入 `Play`，`Pause` 重绘 10 次，`Step` 单步推进，在 `F30` 禁用 `41` 关节并销毁 `42` 跑至 `F90` 后点击 `Stop`；与 `me-player` 对照 `1280×720` / `1024×768` 抓图。 | `F31` 同子步 `joint_count == 3` 且休眠箱体强制唤醒下落触发 `Drop_Sensor`；`Stop` 后运行态句柄清零、`42` 完整复活、四工位位姿与 `pre_play_dirty` `100%` 还原；双端坐标差 `<= 1e-5 m` 且表 4-2 像素断言全通过。 |
| **`J3DUE-09`** | `200 px` 极限窄栏与键盘无障碍焦点环 | 在 `1600×900`、`1024×720`、`880×640` 窗口及 `200 px` 宽 Inspector 下展开两类 3D 关节并打开拾取浮窗，执行 `Tab / Shift+Tab` 与数值输入测试。 | `< 220 px` 时三轴与四元数自动拆为全宽单列行，世界坐标折行完整可读，`overflow_x == 0 px`、零重叠；输入框聚焦时安全屏蔽 `W/E/R/Delete`。 |
| **`J3DUE-10`** | 归档升版与既有 2D／3D 场景零回归 | 执行 `.mscene.ron`／`.mscene.bin` 往返保存，加载 `pbr-showcase`、`orca-bistro` 等 5 套 3D PBR 场景、`physics-3d-events-layers` 与 `physics-2d-joints` 夹具。 | `.meta` GUID 零变动；全部既有 2D／3D 物理与 PBR 标杆场景 `scene_dirty == false`、零告警、零行为退化。 |

**交互校准附加断言（`task_ca67ed4c`）**：`J3DUE-01` 按 §3.3 记录 Scene 2D／Game／Player 的图元数及 Game 选中态截图差。`J3DUE-04` 记录捕获手柄 ID、字段快照、`undo/redo/dirty`，补测失焦后左键仍按下时重新移动以及迟到松手，两者均不产生编辑。`J3DUE-09` 补测 `200 px` 栏宽与弹层的中心命中、长路径／异常信息换行和 Esc 返焦。实体输入与实际 DPI 由原生复核记录，离屏探针按逻辑尺寸对账。

### 5.3 Inspector 与 Scene 锚点走查回填（task_90092a0b）

固定 Windows x64 Release Editor 为 `target/physics-3d-joints-release-d2dfd15/bin/me-editor.exe`，提交 `d2dfd15`，SHA-256 `300af09f445a48d0d01ada491bdc6d8bbc8b1430e8c650fdb050f34a91d9b598`。本轮复算 Editor、Player 指纹及 QA 十组帧对指纹。从同提交的资产树提取四工位夹具，配独立 `meproject.ron`，逐一核对 9 个文件与 ZIP。使用固定 Editor 的 `--project <隔离工程> --scene <相对路径> --hub-result <回执> --nographics` 分别打开 Main／BrokenRef，两次退出 `0`，均返回 Editor Ready，夹具文件指纹保持。 [固定候选][j3due-native-candidate] · [隔离工程及启动证据][j3due-native-index] · [夹具 ZIP][j3due-native-zip]

| 编号 | 固定候选后台结果与覆盖范围 | 证据 |
| --- | --- | --- |
| J3DUE-01 | 补刚体与挂 Fixed 合并为 1 笔，Undo 同时移除。铰链摆锤预设生成两实体，Undo／Redo 后稳定 ID 保持。架构检查通过。Game／Player 同配置十对画面一致，原生选中态与跨视口 Gizmo 隔离待测。 | [Editor 探针][j3due-native-editor] · [双端及架构回执][j3due-native-qa] |
| J3DUE-02 | 工位 A 的 F0 偏航实测 `45°`。本地／世界读数与 Euler／Quat、Auto、Snap、Capture 的逐个界面操作无现场记录。 | [Editor 探针][j3due-native-editor] |
| J3DUE-03 | 工位 B 世界锚点实测 `(-3.0, 2.9000001, 0.0) m`，两侧差值小于 `1e-5 m`。负缩放已有 J3D-03 回执。原生切轴、读数与非法力矩提示待测。 | [Editor 探针][j3due-native-editor] · [QA 台账][j3due-native-ledger] |
| J3DUE-04 | 内部输入探针命中 Anchor A 并注入 10 次移动。预览期间栈和脏标不变，直接调用取消路径后恢复原字段，松手新增 1 笔，Undo／Redo 往返通过。窗口失焦事件、迟到松手与轴向／角限拖动无现场记录。 | [锚点事务探针][j3due-native-editor] |
| J3DUE-05 | 工位 C 的 F60／F120 下限为约 `−30°`，正马达上限为 `+45°`。正面与掠射拖动、Shift 15° 吸附和遥测显示待原生核对。 | [限位探针][j3due-native-editor] |
| J3DUE-06 | 删除支点 `42` 后保留 `Missing(42)`，Undo 按稳定 ID 重连，Redo 恢复失效。BrokenRef 后台启动及 RON／MSCENE28 往返、侧车不变通过。红槽与灰虚线外观待原生核对。 | [Editor 归档与撤销][j3due-native-editor] · [启动证据][j3due-native-index] |
| J3DUE-07 | 拾取器输入 `#21` 可中心命中，内部 Esc 不改历史并返焦。关闭 `collide_connected` 在 F2 产生 1 条 CollisionExit3D，关节句柄保持。原生合法绑定及非法拖入、缺刚体修复待测。 | [Editor 探针][j3due-native-editor] |
| J3DUE-08 | F31 剩 3 关节，F51 按 `41 → 43` 记录两条传感器进入，Stop 恢复通过。双端五检查点最大位置差 `0 m`，两档十对全帧差 `0 LSB`，138 个色度探针全过。 | [双端回执][j3due-native-qa] |
| J3DUE-09 | `880×640` 逻辑画布、`200 px` Inspector 的 Anchor A 三轴单列，字段宽至少 `160 px`。拾取搜索框、结果行中心命中，内部 Esc 返焦发起按钮。其他窗口档位、实体 Tab 和实际 DPI 无现场记录。 | [布局与拾取探针][j3due-native-editor] |
| J3DUE-10 | MSCENE26／27 见证和 MSCENE28 样本指纹保持。旧 2D 焦点、2D 关节、3D 四轨、五套 PBR 加载抓帧和 Prefab Apply 通过。PBR 本次沿用加载／抓帧冒烟范围。 | [受影响回归][j3due-native-qa] |

#### 原生桌面差额

本轮实际窗口、DPI、Inspector 逻辑栏宽无原生数据。以下项目需要交互式 Windows 桌面、物理键鼠和窗口焦点。按行将环境、字段、栈深、脏标及证据写入 `tmp/docs-artifacts/testing-batches/physics-3d-joints/task_90092a0b/`。 [证据索引][j3due-native-index]

| 现场项目 | 操作与采证 | 本轮判定 |
| --- | --- | --- |
| 刚体绑定 | 工位 B 搜索并选取合法刚体，核对稳定 ID、Auto 联动和一次撤销。分别尝试宿主、无刚体节点及失活刚体，记录拒绝后的引用、栈深、脏标与 Esc 返焦。 | 未执行。需真实 Inspector 与 Hierarchy 输入。 |
| 锚点、轴向与角限 | 工位 A／B／C 分别拖 Anchor A、轴尖、Limit Min／Max，含 Shift 吸附和掠射视角，记录手柄 ID、字段、松手后的事务标签和 Undo／Redo。 | 未执行。需原生 Scene 3D 鼠标拖动。 |
| 失焦回滚 | 持左键拖动时切出窗口，复焦后先继续移动再松手。核对捕获解除、字段及 `undo/redo/dirty` 回到初态，再验证新一次拖动产生一笔事务。 | 未执行。需外部窗口切换及原生鼠标捕获。 |
| 窄栏命中和键盘返焦 | 三档窗口测实际 DPI、客户区和 200 px 栏宽。点击字段及拾取弹层中心，检查横向溢出、重叠、Tab／Shift+Tab 和 Esc 返焦。 | 未执行。需真实停靠窗口与实体键盘。 |
| Scene 3D 隔离 | 同一选中态切换 Scene 3D、Scene 2D 和 Game，登记锚点、轴线、角限及诊断的可见性与命中，复核 Game 选中前后像素并关联 Player 固定帧。 | 未执行。需可切换的原生视口与选中态画面。 |

[j3due-native-candidate]: ../../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_38dad766/retest-d2dfd15/candidate.json
[j3due-native-qa]: ../../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_38dad766/retest-d2dfd15/receipt.json
[j3due-native-editor]: ../../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_38dad766/retest-d2dfd15/capture/editor/editor-receipt.json
[j3due-native-index]: ../../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_90092a0b/evidence-index.json
[j3due-native-zip]: ../../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_90092a0b/native-fixture-d2dfd15.zip
[j3due-native-ledger]: https://github.com/lyzardiar/MEgine/commit/96e58c130bbf352255e81d8ec9b5fbfe938f9c93
