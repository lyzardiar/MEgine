# 3D 物理层过滤、碰撞体／传感器反馈与工程设置界面 UE 规格

- **关联任务**：`task_0011f054`（设计 3D 物理层过滤与碰撞体反馈）
- **上游技术规格**：[physics-3d-events-and-layers.md](physics-3d-events-and-layers.md)（`task_de158de7`，Phase 3B）
- **同系视觉基线**：[physics-2d-ue.md](physics-2d-ue.md) · [physics-2d.md](physics-2d.md) · [unity-editor-alignment.md](unity-editor-alignment.md)
- **对齐源码基线**：`crates/me-editor/src/{inspector_components.rs, inspector_actions.rs, modal_windows.rs, menus.rs, physics_2d.rs}`、`crates/me-render/src/overlay.rs`、`crates/me-physics/src/world3d.rs`

---

## 1. 设计目标、入口矩阵与单文件行数拆分契约

### 1.1 核心交互目标

1. **全字段作者化与独立静态碰撞体可视化**：升级现有仅支持单滑轨的 `Rigidbody 3D`／`Collider 3D` 原型面板，完整暴露启用开关、五类几何形状（`Cuboid / Ball / CapsuleX / CapsuleY / CapsuleZ`）、三轴偏移、摩擦／弹性／密度、旋转轴锁、CCD、休眠以及无父刚体的**独立静态碰撞体／触发区（Standalone Static Collider / Sensor）**状态。
2. **双向 32 层与门过滤透明化**：对齐 Rapier `InteractionTestMode::And`，清晰区分实体归属层 `SceneLayer (0..=31)` 与目标交互掩码 `collision_mask: u32`，提供单向失配冲突预警、越界层号诊断与一键双向补齐动作，消除“单方勾选却直接穿模”的配置盲区。
3. **零悬垂句柄与双端确定性复原**：Scene 3D 实心翠绿实线与传感器亮青虚线实时反映层级三维缩放、运行期掩码热改、实体销毁清理与 `Play -> Pause -> Step -> Stop` 完整快照还原，且对既有 5 套 3D PBR 展示场景保持零回归。

### 1.2 创建、挂载与工程设置入口矩阵

| 入口路径 | 固定控件 ID | 交互结果与单事务 Undo 契约 |
| --- | --- | --- |
| `GameObject > 3D Object > Physics Dynamic Box` | `CreatePhys3dDynBoxBtn` | 创建含 `Cube` 网格、`RigidBody3D::default()`（`Dynamic`）与 `Collider3D::default()`（`Cuboid 0.5³`）的实体并选中，聚焦 `Scene 3D`，合为 `1` 条撤销事务。 |
| `GameObject > 3D Object > Physics Static Floor` | `CreatePhys3dStaticFloorBtn` | 创建缩放 `[10.0, 1.0, 10.0]` 的静态地板（`RigidBody3D { kind: Fixed }` + `Collider3D::default()`），合为 `1` 条事务。 |
| `GameObject > 3D Object > Physics Trigger Zone 3D` | `CreatePhys3dTriggerZoneBtn` | 创建**不挂 `RigidBody3D`** 的独立静态传感器实体（仅挂 `Collider3D { is_sensor: true, shape: Cuboid(1.0³), .. }`），Scene 3D 以亮青虚线框显示，合为 `1` 条事务。 |
| `Component > Physics` & `Add Component > Physics` | `AddComp_RigidBody`<br/>`AddComp_BoxCollider3D`<br/>`AddComp_SphereCollider3D`<br/>`AddComp_CapsuleCollider3D` | 无选中实体时置灰提示 `Select an object`；同实体已含 `RigidBody3D` 或 `Collider3D` 时对应项置灰并提示 `Already added · use Shape to change`（单实体最多 1 刚体 + 1 碰撞体）。 |
| 实体顶栏 `Layer` 下拉框 | `InspLayerBtn` | 选择实体归属 `SceneLayer (0..=31)`（命名层显示 `Name (ID)`，未命名层显示 `Layer N`，缺省 `Default (0)`），修改记 `1` 笔场景事务并保留原 `collision_mask`。 |
| `Edit / Window > Project Settings... > Physics` | `OpenProjectSettingsBtn` $\to$ `SettingsCat_Physics` | 在 `SettingsPhysicsContent` 顶部呈现升级版三轴 `Physics 3D (Rapier)` 重力配置与运行态活跃句柄统计（下方保持既有 `Physics 2D` 分组不变）。 |

### 1.3 单文件 `<= 600` 行架构门禁拆分方案（`scripts/check-arch.py`）

当前 `crates/me-render/src/overlay.rs` 已达 `533` 行、`crates/me-editor/src/inspector_actions.rs` 已达 `522` 行、`state.rs`（`622` 行）与 `scene_ops.rs`（`777` 行）已超软上限。所有新增 3D 物理编辑与线框代码必须按以下独立模块落位：

| 模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/physics_3d.rs` 及 `src/physics_3d/{inspector.rs, actions.rs, mask_popover.rs, settings.rs}` | 各文件 `<= 360` 行 | 对标 `physics_2d`：承载 `Fold_RigidBody`、`Fold_Collider`、32 层掩码弹层、单向层冲突检测、工程设置三轴 3D 重力及字段草稿校验；从 `inspector_components.rs` 与 `modal_windows.rs` 单行委托调用。 |
| `crates/me-render/src/overlay_physics_3d.rs` | `<= 280` 行 | 生成 `Cuboid`、`Ball`、`CapsuleX/Y/Z` 的实心翠绿实线与传感器亮青虚线顶点（含父级非均匀缩放与局部带符号偏移），由 `overlay.rs` 调用，确保 `overlay.rs <= 560` 行。 |
| `crates/me-editor/src/headless_physics_3d.rs` | `<= 420` 行 | 承载 `--nographics --verify-physics-3d <dir>`，执行 `P3D-01 ~ P3D-12` 离屏控件命中、层冲突诊断、四轨道固定步事件与 `200 px` 窄栏断言。 |

### 1.4 自绘 UI 两项强制防坑铁律

1. **装饰子节点 `"::"` 零死区冒泡**：所有组件头、枚举选择器、掩码行、快捷重力按钮与诊断修复按钮内部的子文本和图标节点必须包含 `"::"`（例如 `Col3dMaskBtn::label`、`Mask3dRow_31::name`、`Btn_Phys3dReciprocate::text`），确保点击子标签 100% 冒泡至父交互节点。
2. **细分隔线与选框 `corner_radius: 0.0` 防丢弃**：面板分隔线、32 层勾选框内部方格及 `<= 4 px` 装饰边条必须显式指定 `corner_radius: 0.0`，防止 `UiStyle::default()` 默认 `6.0` 圆角在 SDF 着色器中裁空片元。

---

## 2. `Rigidbody 3D` 与 `Collider 3D` Inspector 规范及传感器标识

### 2.1 双组件标准宽栏布局示意

```text
Inspector
[✓] Mid_Sensor                         [ Layer: TriggerZone (3) ▾ ]
▾ Transform                                                       ⋮
▾ [✓] Rigidbody 3D                                                ⋮
  Body Type                   [ Dynamic                         ▾ ]
  Gravity Scale               [ 1.0                               ]
  Linear Damping              [ 0.0       ]   Angular [ 0.05      ]
  Initial Velocity            [ X 0.0   ] [ Y 0.0   ] [ Z 0.0     ]
  Initial Angular Velocity    [ X 0.0   ] [ Y 0.0   ] [ Z 0.0     ]
  Lock Rotation               [ ] X   [ ] Y   [ ] Z
  Continuous Detection [ ]    Allow Sleep [✓]
▾ [✓] Collider 3D                      [Sensor · Trigger]         ⋮
  ℹ Standalone static collider (when no active Rigidbody 3D)
  Shape                       [ Capsule                         ▾ ]
  Direction                   [ X  | ● Y |  Z ]
  Radius                      [ 0.35      ]   Half Length [ 0.50  ]
  Offset                      [ X 0.0   ] [ Y 0.0   ] [ Z 0.0     ]
  Is Trigger                  [✓]  Sensor · TriggerEvents3D only
  Collision Mask              [ 2 Layers (0x00000009)           ▾ ]
  ▸ Surface (Read-only on Sensor)  Friction 0.6 · Bounce 0.1 · Density 1.0
```

### 2.2 `Rigidbody 3D`（`Fold_RigidBody`）字段与状态表

| 字段标签 | 固定 Widget ID | 默认值与合法值域 | 可编辑条件与交互反馈 |
| --- | --- | --- | --- |
| 标题栏 `Enabled` | `Chk_Rb3dEnabled` | `true` | Edit 态可切换。设为 `false` 时从 `rigid_body_set` 移除刚体，保留面板内已填参数（内容区置只读）；若同实体含启用 `Collider3D`，同子步无缝降级为独立静态碰撞体。 |
| `Body Type` | `RbKindPickBtn` | `Dynamic`（可选 `Static (Fixed)` \| `Kinematic`） | 切换保留全部其他字段值并原地迁移附属碰撞体句柄。 |
| `Gravity Scale` | `Input_Rb3dGravityScale` | `1.0`（任意有限 `f32`，可负或 `0`） | 仅 `Dynamic` 可编辑；`Static / Kinematic` 置灰只读。 |
| `Linear Damping`<br/>`Angular Damping` | `Input_Rb3dLinDamp`<br/>`Input_Rb3dAngDamp` | `0.0`、`0.05`（有限且 `>= 0.0`） | 仅 `Dynamic` 可编辑；输入负数提示 `Damping must be >= 0.0` 并拒绝提交。 |
| `Initial Velocity`<br/>（`Kinematic` 显示 `Target Velocity`） | `Input_Rb3dLinVelX/Y/Z` | `[0.0, 0.0, 0.0]`（各轴有限 `f32`） | `Dynamic` 与 `Kinematic` 可编辑（`Kinematic` 下附提示 `External Transform edit overrides velocity on that tick`）；`Static` 只读。 |
| `Initial Angular Velocity`<br/>（`Kinematic` 显示 `Target Angular Vel`） | `Input_Rb3dAngVelX/Y/Z` | `[0.0, 0.0, 0.0]`（`rad/s`，各轴有限） | `Dynamic` 与 `Kinematic` 可编辑（若对应轴勾选 `Lock Rotation`，`Kinematic` 下该轴角速度框置灰提示已锁）；`Static` 只读。 |
| `Lock Rotation` | `Chk_Rb3dLockRotX/Y/Z` | `[false, false, false]` | `Dynamic` 与 `Kinematic` 可编辑，映射 `LockedAxes::ROTATION_LOCKED_X/Y/Z`；`Static` 只读。 |
| `Continuous Detection` | `Chk_Rb3dCcd` | `false` | 仅 `Dynamic` 可编辑，悬停提示 `Prevents fast-moving dynamic bodies from tunnelling`。 |
| `Allow Sleep` | `Chk_Rb3dAllowSleep` | `true` | 刚体启用时可编辑；修改任一物理参数、掩码或位姿时强制 `wake_up(true)`。 |

### 2.3 `Collider 3D`（`Fold_Collider`）五形态字段与传感器标识规范

| 字段标签 | 固定 Widget ID | 默认值与合法值域 | 可编辑条件与视觉反馈 |
| --- | --- | --- | --- |
| 标题栏 `Enabled` | `Chk_Col3dEnabled` | `true` | Edit 态可切换。设为 `false` 时移除碰撞体句柄、向存活交叠对端补发 `Exit` 事件并隐藏 Scene 3D 线框。 |
| 挂载模式提示行 | `Lbl_Col3dAttachMode` | 只读状态提示 | 当同实体无 `RigidBody3D` 或 `rb.enabled == false` 时，常驻蓝灰信息条 `Standalone static collider`；当实体或祖先失活时显示琥珀条 `Inactive in Hierarchy`。 |
| `Shape` | `ColShapePickBtn` | `Box`（可选 `Box` \| `Sphere` \| `Capsule`） | 切换形状填入目标形状默认尺寸，完整保留 `offset`、`is_sensor`、`collision_mask` 与 `Surface` 参数；单步 `Ctrl+Z` 恢复原形状与原尺寸。 |
| `Half Extents`（仅 `Box`） | `Input_Col3dHalfX/Y/Z` | `[0.5, 0.5, 0.5]`（有限且 `>= 0.0001`） | 提示整尺寸为 `2 × Half Extents × |WorldScale|`。输入 `<= 0` 报错 `Half extent must be >= 0.0001`。 |
| `Direction`（仅 `Capsule`） | `Seg_Col3dCapsuleAxis` | `Y`（分段按钮 `X \| Y \| Z`，对应 `CapsuleX / Y / Z`） | 切换主轴方向时**完整保留当前 `Radius` 与 `Segment Half Length`**，Scene 3D 胶囊线框实时转轴。 |
| `Radius`（`Sphere / Capsule`） | `Input_Col3dRadius` | `Sphere: 0.5` / `Capsule: 0.35`（有限且 `>= 0.0001`） | `Sphere` 有效半径乘 `max(|sx|, |sy|, |sz|)`；`Capsule` 半径乘垂直于主轴的两轴最大缩放。 |
| `Segment Half Length`（仅 `Capsule`） | `Input_Col3dHalfHeight` | `0.5`（有限且 `>= 0.0`） | 允许 `0.0`（退化为球形轮廓，提示 `0.0 = spherical capsule`）；总轴向高 `= 2 × (HalfLength × |s_axis| + EffectiveRadius)`。 |
| `Offset` | `Input_Col3dOffsetX/Y/Z` | `[0.0, 0.0, 0.0]`（各轴有限 `f32`） | 乘带符号世界缩放 `(sx, sy, sz)` 后经世界旋转定位。 |
| **`Is Trigger`（传感器标识）** | `ColTriggerToggle`<br/>`Badge_Col3dSensor` | `false` | **开启 `is_sensor == true` 时的四重明确标识**：<br/>1. 组件标题栏右侧显示亮青胶囊 `Badge_Col3dSensor`（`[Sensor · Trigger]`，`#38BDF8`）；<br/>2. 复选框同行右侧显示亮青说明 `Sensor · overlap TriggerEvent3D only (no contact impulse)`；<br/>3. Scene 3D 线框立即由翠绿实线切换为**亮青色三维虚线**；<br/>4. 默认射线查询（`include_sensors = false`）自动跳过该碰撞体。 |
| `Collision Mask` | `Col3dMaskBtn` | `Everything`（`0xFFFFFFFF`） | 点击弹出 32 层双向过滤选择器 `Popover_Col3dCollisionMask`（详见第 3 章）。 |
| `Surface > Friction`<br/>`Surface > Bounciness` | `Input_Col3dFriction`<br/>`Input_Col3dBounce` | `0.6`（`>= 0.0`）、`0.1`（`[0.0, 1.0]`） | `is_sensor == false` 时可编辑；**`is_sensor == true` 时置灰只读并保留原值**（提示 `Surface contact response disabled on Sensor`），关闭 `Is Trigger` 后立即恢复。 |
| `Surface > Density` | `Input_Col3dDensity` | `1.0`（有限且 `>= 0.0001`） | 当同实体存在启用态 `Dynamic` `RigidBody3D` 时可编辑（含传感器），否则只读保留原值。 |

---

## 3. 双向 32 层过滤、层冲突／无效层诊断与工程设置

### 3.1 32 层掩码弹层（`Popover_Col3dCollisionMask`）与双向与门提示

点击 `Col3dMaskBtn` 打开可滚动弹层（宽 `>= 240 px`，高自适应限制在窗口安全区内）：

```text
┌ Collision Mask · Entity Layer: Crate_OneWay → Layer 1 ────┐
│ Both colliders must include each other's layer (AND rule) │
│ [ Everything ]  [ Nothing ]  [ Invert ]                   │
│ ───────────────────────────────────────────────────────── │
│ [ ] Default (0)                                           │
│ [ ] Layer 1                        (Self layer)           │
│ [✓] Layer 2            ⚠ 1 collider on L2 rejects Layer 1 │
│ [✓] Layer 3            ✓ Mutual with 1 collider on L3     │
│  …                                                        │
│ [✓] Layer 31                                              │
│ ───────────────────────────────────────────────────────── │
│                                      [ Cancel ] [ Apply ] │
└───────────────────────────────────────────────────────────┘
```

1. **摘要按钮文案规则**：`0xFFFFFFFF` 显示 `Everything`；`0x00000000` 显示 `Nothing`；仅勾选 1 位 `1 << k` 时显示该层名（如 `Layer 3` 或 `Environment (6)`）；勾选多位时显示 `<K> Layers (0x<HEX8>)`。
2. **草稿隔离与单笔提交**：弹层内勾选行（`Mask3dRow_0 .. Mask3dRow_31`）与 `[Everything]`（`Btn_Mask3dAll`）、`[Nothing]`（`Btn_Mask3dNone`）、`[Invert]`（`Btn_Mask3dInvert`）仅修改弹层内存草稿；点击 `[Apply]`（`Btn_Mask3dApply`）将整张 32 位 `u32` 作为 **1 条场景撤销事务**提交并唤醒关联刚体；点击 `[Cancel]`（`Btn_Mask3dCancel`）、按 `Esc` 或点击弹层外部丢弃草稿，零脏标、零历史污染。

### 3.2 单向层冲突预警、无效层与非法参数诊断恢复表

| 诊断类别 | 触发条件 | Inspector / 弹层视觉反馈 | 一键恢复与修改流程（单步 Undo） |
| --- | --- | --- | --- |
| **1. 单向层冲突预警（One-Way Layer Conflict）** | 当前碰撞体（处于 `Layer A`）在 `collision_mask` 中勾选了 `Layer B`，且当前场景内 `Layer B` 上存在启用态 `Collider3D`，但 `Layer B` 上的碰撞体**全部未勾选 `Layer A`**（例如夹具轨道 B：`Crate_OneWay(L1)` 勾了 `L2`，而 `Platform_Reject(L2)` `mask=0`） | 1. 弹层 `Layer B` 行显示琥珀标签 `⚠ One-way (L2 rejects L1)`；<br/>2. Inspector `Collision Mask` 下方显示柔和琥珀冲突提示条 `Lbl_Col3dLayerConflict`：`One-way mask conflict on Layer <B>: colliders on Layer <B> exclude Layer <A>, so pairs will pass through.` | 若属有意设计的穿透陷阱无需修改；若属漏配，点击提示条附带的 **`[Allow Layer <A> on Layer <B> Colliders]` (`Btn_Phys3dReciprocateMask`)**，在 **1 条复合场景事务**中为当前场景 `Layer B` 上的碰撞体补勾 `1 << A`（`Ctrl+Z` 一键撤回）。 |
| **2. 全零掩码（`Nothing` · `mask == 0`）** | `collision_mask == 0` | `Collision Mask` 下方显示蓝灰说明 `Lbl_Col3dMaskZero`：`Mask is Nothing: ignores all collisions & triggers (raycasts against Layer <A> still hit).` | 提供 **`[Reset to Everything]` (`Btn_Col3dMaskResetAll`)** 快捷按钮；Scene 3D 仍正常绘制该碰撞体线框。 |
| **3. 手写越界无效层（`SceneLayer >= 32`）** | 手改 `.mscene.ron` 写入 `SceneLayer(k)` 且 `k > 31` | 实体顶栏 `InspLayerBtn` 描红显示 `! Invalid Layer (<k> → 31)`，`Collider 3D` 顶部展开琥珀诊断卡 `Card_Phys3dInvalidLayer`：`SceneLayer <k> exceeds 0..31; runtime clamps to Layer 31 (0x80000000).`（Console 按实体去重记 `1` 次 `WARN`） | 点击 **`[Clamp Entity to Layer 31]` (`Btn_Phys3dClampLayer31`)** 或从 `InspLayerBtn` 重新选择 `0..=31` 合法层，提交 1 笔事务并消除告警。 |
| **4. 非法碰撞几何（`InvalidColliderShape3D`）** | 手改场景导致半径 `< 1e-4`、半高 `< 0` 或含 `NaN / Inf` | 对应维度输入框红框高亮，`Shape` 下方显示红字错误卡 `Invalid shape · correct highlighted dimensions (min 0.0001)`；运行时跳过注册、隐藏线框，Console 去重 `1` 次 `WARN`。 | 直接在红框字段输入合法正数提交，或点击 **`[Reset Shape Dimensions]` (`Btn_Col3dResetShape`)** 恢复当前形状默认尺寸，下一帧立即注册并显示线框。 |
| **5. 退化世界缩放（`DegenerateColliderScale3D`）** | 实体或父链缩放使世界缩放任一轴 `|s_i| < 1e-4` 或非有限 | `Collider 3D` 显示琥珀卡 `Collider paused · effective world scale has near-zero axis`，隐藏线框并暂停物理句柄（Console 去重 `1` 次 `WARN`）。 | 在 `Transform` 面板恢复非零缩放（或点击 `[Select Scaled Ancestor]` 跳转父节点），同帧自动恢复物理句柄与线框。 |
| **6. 非有限物理标量回退（`InvalidGravityScale3D` 等）** | 手改场景使 `gravity_scale`、阻尼、摩擦、弹性、密度或场景 `gravity` 含 `NaN / Inf` | 对应字段显示琥珀提示 `Runtime uses fallback <val> · enter a finite number to repair`（只读打开不自动改盘）。 | 提交合法有限值或点击字段旁 `[Apply Fallback]` 写回合法值（记 1 笔 Undo）。 |

### 3.3 `Project Settings > Physics 3D (Rapier)` 三轴重力与运行态统计

在 `ActiveModal::ProjectSettings` 的 `SettingsCategory::Physics` 页面顶部，替换原单轴滑轨为完整三轴场景重力配置：

```text
Project Settings / Physics
▾ Physics 3D (Rapier)
  Gravity (m/s²)          [ X  0.00   ] [ Y -9.81   ] [ Z  0.00   ]
                          [ Reset Earth ] [ Moon (-1.62) ] [ Zero-G ]
  Saved with the active scene (SceneAsset.physics_3d)
  Runtime · 7 rigid bodies · 9 colliders (2 triggers)
───────────────────────────────────────────────────────────────────
▾ Physics 2D (Rapier)     ...（保持既有 2D 物理设置分组不变）
```

- **控件 ID 与单事务提交**：`Input_Phys3dGravX`、`Input_Phys3dGravY`、`Input_Phys3dGravZ` 成组校验有限数，提交写入当前场景 `physics_3d.gravity` 并唤醒场景内全部 `Dynamic` 刚体；预设按钮 `ResetGravityBtn`（`[0.0, -9.81, 0.0]`）、`MoonGravityBtn`（`[0.0, -1.62, 0.0]`）、`ZeroGravityBtn`（`[0.0, 0.0, 0.0]`）各记 `1` 笔场景撤销事务，**绝不影响下方 `Physics 2D` 的 2D 重力**。
- **实时句柄统计行（`SetPhys3d::info`）**：Edit 模式显示 `Saved with active scene · Runtime counts available in Play`；Play / Pause 模式实时读取 `PhysicsWorld3D` 显示活跃刚体数、总碰撞体数与传感器数。

---

## 4. Scene 3D 线框、运行态热改与 `Play / Pause / Step / Stop` 反馈

### 4.1 Scene 3D 碰撞体与传感器线框规范（`overlay_physics_3d.rs`）

1. **视口隔离与可见性规则**：
   - 仅在 `Scene 3D` 渲染：当前选中的启用且几何／缩放合法的 `Collider3D` 始终绘制；当顶栏 `Gizmos` 开启时，同时绘制层级中所有激活实体的有效 `Collider3D`。
   - `Scene 2D`、默认 `Game` 视口与独立 `me-player` 不绘制 3D 物理辅助线框；禁用碰撞体、失活实体、非法尺寸与退化缩放立即从绘制集中剔除；`RigidBody3D` 禁用或移除而 `Collider3D` 启用时，按独立静态碰撞体照常绘制线框。
2. **实心 vs 传感器双色线型编码（全引擎 2D/3D 视觉统一）**：
   - **实心碰撞体（`is_sensor == false`）**：**翠绿实线 `#57E389`**（选中实体主线不透明度 `0.95` + 被遮挡深度虚影 `0.22`；非选中实体 `0.60`）。
   - **传感器触发器（`is_sensor == true`）**：**亮青三维分段虚线 `#38BDF8`**（每段按世界有效周长自适应切分，选中态高亮 `0.95`，一眼区分无冲量触发区与实心阻挡体）。
3. **五形态几何与层级非均匀缩放精确映射**：
   - 线框中心先将局部 `offset` 乘带符号世界缩放 `(sx, sy, sz)`，再应用实体世界旋转与世界平移；
   - `Cuboid`：半宽高分别乘 `(|sx|, |sy|, |sz|)` 绘制 12 条盒棱；
   - `Ball`：半径乘 `max(|sx|, |sy|, |sz|)` 绘制 XY、YZ、ZX 三个正交圆环；
   - `CapsuleX / CapsuleY / CapsuleZ`：直段半长乘对应主轴缩放 `|s_axis|`，半球半径乘其余两正交轴最大缩放，绘制 4 条侧母线、上下端环与 2 组正交半球弧；
   - 线框纯属 `EditorOverlayRenderer` 视觉层，**100% 透传鼠标点击拾取与 Transform Gizmo 拖拽**。

### 4.2 运行态生命周期与热改实时反馈

| 会话模式 | Inspector、工程设置与 Scene 3D 反馈行为 |
| --- | --- |
| **Edit（编辑态）** | 全部合法字段、归属层、32 层掩码与 3D 重力可自由编辑、单步 Undo/Redo 并随 `Ctrl+S` 持久化至 `.mscene.ron`（彻底移除旧 `PlayModeRuntimeBackup` 旁路内存表）。 |
| **Play（运行态）** | 作者编辑控件默认锁定只读并显示顶条 `Read-only while playing`；组件底部展开只读运行态遥测卡 `Phys3dRuntimeTelemetry`（显示 `Body: Dynamic/Fixed/Kinematic/StaticOnly`、`Active Contacts / Overlaps` 与最近触发事件计数）。若脚本或测试器在运行期热改 `collision_mask`、`is_sensor` 或销毁实体（如 `F45` 轨道 C 清零 `Gate_Platform` 掩码、轨道 D 销毁 `Blocker_Wall`）：Scene 3D 线框与遥测卡**同帧同步更新**（`Blocker_Wall` 线框当帧清零无幽灵残留，`HotMask_Box` 唤醒下穿实时跟随）。 |
| **Pause / Step（暂停与单步）** | 保持只读并提示 `Paused · Step advances 1 fixed tick`；暂停刷新 `10` 次位姿与事件计数恒定零漂移；每点一次顶栏 `Step` 精确推进 `1` 个固定步并同步刷新线框与句柄统计。 |
| **Stop（停止还原）** | 立即清空 `PhysicsWorld3D` 与 `PhysicsEvents3D`（不向编辑态派发伪 `Exit`），从进入 `Play` 前的 `edit_snapshot` **100% 恢复原实体集合（复活运行期被删的 `Blocker_Wall`）、初始位姿、层掩码、重力、选中项、`scene_dirty` 标志与完整 Undo/Redo 栈**。 |

---

## 5. `200 px` 极限窄栏、键盘流与 `P3D-01 ~ P3D-12` 走查清单

### 5.1 三档窗口与 `200 px` 极限窄栏响应式规则

| 可用内容宽度 `w` | Inspector `Rigidbody 3D / Collider 3D` 与掩码弹层 | `Project Settings > Physics 3D` |
| --- | --- | --- |
| **`w >= 300 px`**<br/>（`1600×900` 标准窗） | 左标签（`38%`）+ 右控件（`62%`）同行；三轴 `X / Y / Z` 同排三列；`Lock Rotation [X][Y][Z]` 同行。 | `Gravity` 三轴同排；`[Reset Earth] [Moon] [Zero-G]` 三钮同行。 |
| **`260 px <= w < 300 px`**<br/>（`1024×720` 紧凑窗） | 长标签（如 `Initial Angular Velocity`、`Segment Half Length`）自动置顶独占一行，下方三轴框占满全宽；诊断与冲突文案按词折行。 | `Gravity` 标签置顶，下方三轴数值框全宽并排，三枚预设钮折为双行。 |
| **`200 px <= w < 260 px`**<br/>（`880×640` 最小窗／`200 px` 极窄栏） | 全部标签置顶；当 `w < 220 px` 时三轴 `X / Y / Z` 自动拆为 **3 行独立全宽数值框**（每框宽 `>= 160 px`，完整显示负号 `-9.81`、小数 `0.0001` 与焦点边框）；传感器胶囊缩写为 `[Sensor]`；32 层掩码弹层自动限宽在窗口内并启用内部纵向滚动，确保 `Layer 31` 与底部 `[Cancel] [Apply]` 100% 可见可点。 | `Gravity X / Y / Z` 与三枚预设按钮全部转为单列全宽纵排，`SettingsPhysicsContent` 纵向滚动可达底端 `Physics 2D` 分组。 |

- **键盘流规范**：`Tab / Shift+Tab` 按视觉顺序遍历组件头勾选、下拉框、三轴数值框与修复按钮并自动滚动至可视区；掩码弹层内支持 `▲ / ▼` 移焦、`Space` 翻转当前层、`Enter` 提交 `Apply`、`Esc` 取消关闭（不穿透关闭外层窗口或清空选中实体）。

### 5.2 后台无窗口端到端复现命令

> [!IMPORTANT]
> 所有验证工程副本、截图与诊断日志统一写入 `tmp/docs-artifacts/testing-batches/physics-3d-events-layers/`，严禁向 `docs/` 提交任何截图、JSON 或临时快照。

```powershell
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/physics-3d-events-layers' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
npm run check:asset-meta

cargo build --locked --offline --release -p me-editor -p me-player
Get-FileHash -Algorithm SHA256 .\target\release\me-editor.exe, .\target\release\me-player.exe |
    Tee-Object -FilePath "$proof/hashes.txt"

# 1. 执行 Editor 3D 物理创建、层掩码与冲突诊断、四轨道固定步事件、Play/Stop 恢复、旧 3D 场景回归与 200px 窄栏验收
.\target\release\me-editor.exe --nographics --verify-physics-3d "$proof/editor" 2>&1 |
    Tee-Object -FilePath "$proof/editor-verify.log"

# 2. 执行 Player F0 / F30 / F60 固定步双端位姿、事件与像素一致性对账
$project = "$proof/editor/project"
foreach ($f in 0, 30, 60) {
    .\target\release\me-player.exe --project $project --scene assets/physics-3d-events-layers/scenes/Main.mscene.ron `
        --frames $f --width 1280 --height 720 --headless-capture "$proof/player-f$f.png" 2>&1 |
        Tee-Object -FilePath "$proof/player-f$f.log"
}
```

### 5.3 实现后界面走查逐项检查表（`P3D-01 ~ P3D-12`）

| 编号 | 走查维度 | 操作与复现场景 | 通过判据 |
| :---: | --- | --- | --- |
| **`P3D-01`** | 入口、去重与架构门禁 | 运行 `check-arch.py`；从 `GameObject > 3D Object` 创建三类物理预设，从 `Add Component > Physics` 测试挂载与重复挂载拦截及 `Undo / Redo`。 | `overlay.rs` 与全部新增模块符合行数上限（退出码 `0`）；子标签均带 `"::"` 零死区冒泡；重复添加项正确置灰，预设创建与撤销各为单笔事务。 |
| **`P3D-02`** | 刚体模式切换与校验 | 切换 `Dynamic -> Static -> Kinematic -> Dynamic`；测试负阻尼、`NaN` 重力倍率、三轴线／角速度与 `Lock Rotation [X/Y/Z]`。 | 模式切换保留已填参数并正确控制只读态；非法输入贴字段报错且不标脏、不入 Undo 栈；单次渲染帧跨 `3` 个固定子步时刚体句柄数 `1:1` 零重复。 |
| **`P3D-03`** | 五形态碰撞体与胶囊换轴 | 依次切换 `Box -> Sphere -> Capsule (Y -> X -> Z)`；测试半径 `0`（拒绝）与 `0.0001`（通过）、胶囊半高 `0.0`（球形通过）及三轴 `Offset`。 | 胶囊 `X / Y / Z` 换轴保留半径与半长，Scene 3D 线框实时转轴；单步 `Ctrl+Z` 恢复原形状、原参数与原线框。 |
| **`P3D-04`** | 传感器标识与独立静态挂载 | 在轨道 A 选中无刚体的 `Mid_Sensor`；切换 `Is Trigger` 开／关并运行 `F0..F90`。 | 无刚体时清晰展示 `Standalone static collider`；开启 `Is Trigger` 显示 `[Sensor · Trigger]` 徽章、Scene 3D 呈 `#38BDF8` 亮青虚线、`Surface` 摩擦／弹性锁定只读；`Drop_Ball` 无阻挡穿过产出各 `1` 次 `TriggerEnter3D / Exit3D` 后停在 `Solid_Floor`（`y ≈ 0.40`），`F0` 默认射线跳过传感器。 |
| **`P3D-05`** | 双向 32 层过滤与高位 `Layer 31` | 在弹层测试 `[Everything]`、`[Nothing]`、`[Invert]`、`Cancel` 与 `Apply`；将一对实心／传感器设为 `Layer 31`（`0x80000000`）保存重开验证。 | `Cancel / Esc` 零副作用；`Apply` 单笔事务生效；`Layer 31` 滚动可达，保存重开后高位掩码 `0x80000000` 无损恢复且双向事件正常触发。 |
| **`P3D-06`** | 单向层冲突预警与一键互认 | 在轨道 B 选中 `Crate_OneWay (L1)` 检视 `Platform_Reject (L2, mask=0)` 的单向冲突提示；验证默认运行穿透后再点击 `Btn_Phys3dReciprocateMask` 重跑。 | 初态准确显示 `One-way mask conflict on Layer 2` 琥珀提示，运行时箱子零事件穿过 `Platform_Reject` 落至 `Catch_Floor_B`；点击一键互认（1 笔复合 Undo）后 `Platform_Reject` 接住箱子。 |
| **`P3D-07`** | 无效层、非法形状与退化缩放诊断 | 在副本注入手写 `SceneLayer(40)`、半径 `-0.5` 及父节点缩放 `[1.0, 0.0, 1.0]`，验证告警去重与修复恢复。 | 三类异常分别展示精确诊断卡且 Console 按实体去重各仅记 `1` 条 `WARN`；点击 `Btn_Phys3dClampLayer31`、修正半径与恢复缩放后，物理句柄与线框当帧恢复正常。 |
| **`P3D-08`** | 运行期掩码热改与删除句柄清理 | 运行夹具轨道 C 与轨道 D 至 `F45`，热改 `Gate_Platform.collision_mask = 0` 并销毁 `Blocker_Wall`，观察 `F46..F90`。 | `F46` 当步轨道 C 立即补发 `1` 次 `CollisionExit3D` 并唤醒 `HotMask_Box` 穿台下落；轨道 D 立即补发 `1` 次 `TriggerExit3D`、`Blocker_Wall` 线框与句柄清零，`-Z` 射线同子步穿透命中后排 `Back_Target`（`toi ≈ 6.60`）。 |
| **`P3D-09`** | 工程设置三轴重力与 2D 隔离 | 在 `Project Settings > Physics` 修改 3D `Gravity` 为 `[2.0, 0.0, -3.0]`，测试 `Zero-G`、`Moon`、`Reset Earth`、`Ctrl+Z` 与保存重开。 | 每次合法修改记 `1` 笔场景事务并随 `SceneAsset.physics_3d` 持久化（`.meta` GUID 不变），`Physics 2D` 重力毫发无损。 |
| **`P3D-10`** | Scene 3D 线框投影与拾取透传 | 在含父级平移、旋转与非均匀带符号缩放的 3D 夹具上对比 `Scene 3D / Scene 2D / Game` 线框与鼠标点选／手柄拖拽。 | `Scene 3D` 实线 `#57E389` 与虚线 `#38BDF8` 顶点贴合有效物理边界，`Scene 2D / Game` 零混入；开关线框前后实体点选与 Gizmo 拖拽结果完全一致。 |
| **`P3D-11`** | `Play -> Pause -> Step -> Stop` 复原 | 在含未保存编辑（`scene_dirty == true`）的场景进入 `Play` -> `Pause` 刷新 10 次 -> `Step` 单步 -> 运行至 `F90`（含销毁与热改）-> `Stop`，并与 `me-player` 对照 `F0/F30/F60`。 | 双端位姿误差 `<= 1e-5`、事件序列完全一致；`Stop` 后被销毁的 `Blocker_Wall` 复活，位姿、掩码、重力、`scene_dirty` 与 Undo 栈 `100%` 还原。 |
| **`P3D-12`** | `200 px` 窄栏与既有 3D 场景回归 | 在 `1600×900`、`1024×720`、`880×640`（`200 px` 窄栏）核验布局与 `Tab` 导航；依次加载 `pbr-showcase`、`orca-bistro` 等既有 3D 场景与历史 `MSCENE*` 归档。 | `200 px` 下三轴拆行、负号小数完整、掩码弹层不越界；既有 3D PBR 场景加载 `physics_3d` 默认直通、零报错、画面与帧率零回归。 |
