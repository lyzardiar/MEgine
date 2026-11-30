# Physics 2D Inspector 与 Scene 线框 UE

任务 `task_2a904687` · Phase 2C · 设计就绪，待实现后离屏走查。

本页定义从菜单创建对象、在 Inspector 校准形状、配置两方层过滤和场景重力，到在 Scene 2D 比对运行轮廓的工作流。字段、有效碰撞形状、固定步进和场景序列化遵循 [2D 物理规格](physics-2d.md)。停靠位置、组件标题、紧凑属性行和键盘焦点沿用 [编辑器规范](unity-editor-alignment.md) 与 [Canvas 窄栏约定](canvas-render-modes-and-input-ue.md#5-窄窗与-200px-极窄面板自适应规则)。

## 1. 创建入口与编辑路径

| 入口 | 点击后的结果 |
| --- | --- |
| `GameObject > 2D Object > Physics Dynamic Sprite` | 创建并选中一个可见的纯色 Sprite，附带 `Dynamic` 刚体与默认 Box 碰撞体。 |
| `GameObject > 2D Object > Physics Static Platform` | 创建并选中一个纯色平台，附带 `Fixed` 刚体与默认 Box 碰撞体。平台对象初始缩放为 `(4, 1, 1)`。 |
| `GameObject > 2D Object > Physics Trigger Zone` | 创建并选中一个独立 Box 碰撞体，`Is Trigger` 初始开启。Scene 通过青色虚线显示区域。 |
| `Component > Physics 2D`、Inspector `Add Component > Physics 2D` | 对当前选中实体提供 `Rigidbody 2D`、`Box Collider 2D`、`Circle Collider 2D`、`Capsule Collider 2D`；创建胶囊时默认纵向。 |
| `File > Open Sample Scene > Physics 2D MVP` | 沿用现有场景打开与未保存提示，加载固定样例并聚焦 Scene，切入 `2D`。 |
| `Edit > Project Settings… > Physics` | 打开现有设置窗口中的 Physics 页面，在既有 3D 分组旁增设 `Physics 2D (Rapier)` 分组。 |

- 对象预设沿用现有 `2D Object` 的放置和选中规则，选中后展开新增组件并切入 Scene 2D。Sprite 使用默认白纹理乘纯色。整个预设作为一条事务，撤销删除整组，重做恢复对象和组件。
- 实体各可挂一个 `RigidBody2D` 和一个 `Collider2D`。没有选中实体时组件项禁用，提示 `Select an object`。已有对应组件时禁用所有重复添加项并提示 `Already added · use Shape to change`（刚体仅显示 `Already added`）。换形状在现有碰撞体的 `Shape` 下拉完成。
- 碰撞体单独使用或同实体刚体停用时，显示 `Standalone static collider`。移除刚体后，保留碰撞体并更新此状态。实体停用（含祖先停用）时显示 `Inactive in Hierarchy`，Edit 仍可预先调整已启用组件的字段。
- 常用路径为选中对象 → 修改尺寸和偏移 → 核对 Scene 轮廓 → 设置对象 `Layer` 和各碰撞体 `Collision Mask` → 保存 → Play、Pause 和 Step 验证 → Stop 恢复编辑态。

## 2. Inspector 布局与字段

两个组件接在现有 2D 组件后、`Add Component` 前。折叠标题保留组件名、启用复选框和 `⋮` 菜单。字段帮助沿用现有工具提示，错误提示直接放在对应字段下。

```text
Inspector
[✓] Dynamic_Crate             [ Layer: Player (7) ▾ ]
▾ Transform                                             ⋮
▾ [✓] Rigidbody 2D                                      ⋮
  Body Type                   [ Dynamic                 ▾ ]
  Gravity Scale               [ 1.0                       ]
  Linear Damping              [ 0.0                       ]
  Angular Damping             [ 0.05                      ]
  Initial Velocity            [ X 0.0     ] [ Y 0.0      ]
  Initial Angular Velocity    [ 0.0 rad/s                 ]
  Lock Rotation  [✓]          Continuous Detection [✓]
  Allow Sleep    [✓]
▾ [✓] Collider 2D                                       ⋮
  Shape                       [ Box                     ▾ ]
  Half Extents                [ X 0.5     ] [ Y 0.5      ]
  Offset                      [ X 0.0     ] [ Y 0.0      ]
  Is Trigger                  [ ]
  Collision Mask              [ Everything              ▾ ]
  ▸ Surface                     Friction · Bounciness · Density
[ + Add Component ]
```

示意中复选框为选中对象的示例值。新建组件后默认展开，两组物理组件独立记忆折叠状态。碰撞体几何与过滤在主体区，`Surface` 默认折叠，含 `Friction`、`Bounciness`、`Density` 三行。

### 刚体字段

| 字段 | 初始值与校验 | 可编辑条件和反馈 |
| --- | --- | --- |
| `Enabled` · `enabled` | 开 | Edit 可切换。关闭时保留各字段，内容区只读。 |
| `Body Type` · `kind` | `Dynamic`；可选 `Fixed`、`Kinematic`（`KinematicPosition`） | 切换后保留其他字段值。下拉项帮助注明固定、受力和按目标位姿移动三种行为。 |
| `Gravity Scale` · `gravity_scale` | `1.0`，有限数，可为负或零 | Dynamic 可编辑。负值反转场景重力方向。 |
| `Linear Damping`、`Angular Damping` · `linear_damping`、`angular_damping` | `0.0`、`0.05`，有限且 ≥ 0 | Dynamic 可编辑。 |
| `Initial Velocity`、`Initial Angular Velocity` · `linear_velocity`、`angular_velocity` | `(0, 0)` 世界单位/秒、`0` rad/s，分量均须有限 | Dynamic 显示初速度。Kinematic 改用 `Target Velocity`、`Target Angular Velocity`，帮助说明同一步内外部位姿优先。Fixed 只读。锁旋转时 Kinematic 目标角速度只读，保留原值。 |
| `Lock Rotation` · `lock_rotation` | 关 | Dynamic、Kinematic 可编辑，描述约束各自的物理或运动学 Z 轴旋转。Fixed 只读。 |
| `Continuous Detection` · `ccd_enabled` | 关 | Dynamic 可编辑，其他类型只读。帮助文案为 `Reduces tunnelling at high speeds`。 |
| `Allow Sleep` · `can_sleep` | 开 | 刚体启用时可编辑。帮助说明允许物理世界自动休眠。 |

### 碰撞体字段

| 字段 | 初始值与校验 | 可编辑条件和反馈 |
| --- | --- | --- |
| `Enabled` · `enabled` | 开 | Edit 可切换。关闭后保留字段，内容区只读，Scene 隐藏该轮廓。 |
| `Shape` · `shape` | 初始 `Box`；可选 `Box`、`Circle`、`Capsule` | 换形状填入该形状的缺省尺寸并保留偏移、材质与过滤数据；一次撤销恢复原形状及尺寸。 |
| `Half Extents X/Y` · `Cuboid.half_extents` | `(0.5, 0.5)`，每轴有限且 ≥ `0.0001` | 仅 Box 显示。标签帮助注明整宽与整高各为对应轴的两倍。 |
| `Radius` · `Ball.radius` / `Capsule*.radius` | `0.5`，有限且 ≥ `0.0001` | Circle、Capsule 显示，单位为缩放前的世界单位。 |
| `Direction`、`Segment Half Length` · `CapsuleX/Y.half_height` | `Y`、`0.5`，长度有限且 ≥ 0 | 仅 Capsule 显示。换向保留长度和半径，方向轴总长为 `2 × (Segment Half Length + Radius)`。长度为零显示圆形轮廓。 |
| `Offset X/Y` · `offset` | `(0, 0)`，每轴均须有限，可为负 | 各形状可编辑。根据有效世界位姿与带符号缩放更新线框。 |
| `Is Trigger` · `is_sensor` | 关 | 开启后紧随复选框显示 `Sensor · overlap events only`。过滤继续生效，求解器跳过接触推力与反弹。 |
| `Collision Mask` · `collision_mask` | `Everything`（`0xFFFFFFFF`）；可选任意 32 位组合 | 显示 `Everything`、`Nothing`、单层名称或 `N layers`。 |
| `Friction`、`Bounciness` · `friction`、`restitution` | `0.5`、`0.1`；有限，范围分别为 ≥ 0、`[0, 1]` | 实心碰撞体可编辑。传感器中只读并保留值，关闭 `Is Trigger` 后恢复可编辑。 |
| `Density` · `density` | `1.0`，有限且 ≥ `0.0001` | 同实体有启用的 Dynamic 刚体时可编辑，含传感器。帮助说明密度用于自动质量与转动惯量。其他状态保留值并只读。 |

### 两方层过滤

对象标题区的 `Layer` 是碰撞体自身归属，`Collision Mask` 是允许交互的其他对象层。两处均按数字顺序提供 0–31；命名层显示 `名称 (ID)`，未命名层显示 `Layer N`，确保 `Layer 31` 可区分。碰撞及触发须双方各自的掩码都勾选对方的层，`Nothing` 属于有效配置，Collider 仍显示轮廓。

```text
Collision Mask                      Current Layer: Player (7)
[ Everything ] [ Nothing ]
[ ] Default (0)
    …
[✓] Environment (6)
[ ] Player (7)
    …
[✓] Layer 31
                              [ Cancel ] [ Apply ]
```

弹层列表可滚动。快捷按钮修改草稿，`Apply` 原子提交整张掩码，`Cancel`、`Esc` 或点弹层外关闭并丢弃草稿。键盘上下移动、Space 切换、Tab 可到达底部按钮。示例为 Player 要进入 Environment 传感器，Player 勾 Environment，同时传感器勾 Player。切换对象自身 Layer 时保留掩码选项。

### 校验、异常与撤销

- 数值框以 Enter 或失焦提交，Esc 还原最后一次有效值。成组字段如 X/Y 轴在同组内切换焦点时保留草稿，提交时整组验证并产生一条事务。无变更或校验失败时，场景、线框、脏标记和撤销栈保持原值。
- 空白、非法字符、`NaN`、`Inf` 显示 `Enter a finite number`。越界数显示具体下界或区间，例如 `Radius must be at least 0.0001`、`Bounciness must be between 0 and 1`。Enter 校验失败时保留焦点及输入供修改。离开字段、切换选中项或进入 Play 时，撤销无效草稿并通过字段提示或 Status Bar 报出恢复原因。
- 手写场景中存在非法形状时，`Shape` 下显示 `Invalid shape · correct the highlighted dimensions`，可修正的原始值保持可见，Console 按实体与原因去重报告 `InvalidColliderShape2D`，线框隐藏。零或退化世界缩放显示 `Collider inactive · check Transform scale`，Console 记录 `DegenerateColliderScale`。修改尺寸或恢复有效缩放后，状态随下一次预览刷新恢复。
- 手写数据触发上游运行时回退时，相关字段提示 `Runtime uses <effective value> · enter a valid value to repair`，适用于重力、阻尼等存在定义回退值的字段。显式提交合法值后才写回场景。
- 数值、开关、形状、碰撞归属和掩码均走场景事务。撤销删除含物理的对象后，恢复组件、有效位姿、启用状态、归属层和线框。

## 3. 场景重力、窄栏与播放状态

```text
Project Settings / Physics
▾ Physics 2D (Rapier)
  Gravity                 [ X 0.0        ] [ Y -9.81     ]
                          [ Reset Earth  ] [ Zero-G      ]
  Saved with the active scene
  Runtime · 5 rigid bodies · 6 colliders       (Play 示例)
```

`Gravity` 对应当前场景 `physics_2d.gravity`，单位为世界单位/秒²。X/Y 可为任意有限数，成组提交。 `Reset Earth` 写入 `(0, -9.81)`，`Zero-G` 写入 `(0, 0)`，每次有效修改产生一次场景撤销并随场景保存。关闭设置窗口前可提交合法输入，非法输入按字段规则还原。计数来自实际运行中的 `PhysicsWorld2D`；Edit 显示 `Runtime counts available in Play`，Play/Pause 显示当时实际计数。

| 可用逻辑宽度 | 排版与输入 |
| --- | --- |
| Inspector ≥ 300 px | 现有标签与输入双栏，短开关可同一行。 |
| 260–299 px | 缩短标签列，长标签独立占上行。掩码和下拉控件保留状态与箭头。 |
| 200–259 px | 标签上移、输入占一行，长提示折行。低于 220 px 时 X/Y 拆为独立行，开关和重力快捷按钮纵排，掩码列表独立纵向滚动，底部按钮始终可达。 |

Inspector、设置内容区与弹层均可纵向滚动。200 px Inspector 及窄设置内容区保留负号、小数点、错误文案、`Layer 31` 和当前焦点。弹层限制在窗口内，工具提示或状态栏可读取因窄栏省略的完整层名。Tab/Shift+Tab 按标题、组件字段和动作依序移动，滚动使焦点可见。

| 状态 | Inspector、设置与线框 |
| --- | --- |
| Edit | 可创建、编辑、撤销及保存。线框基于当前已提交的场景数据即时更新，固定步数为零。 |
| Play | 新增、删除、组件字段、`Layer`、掩码、重力与快捷写入按钮锁定，组件区显示 `Read-only while playing`。菜单、鼠标和键盘动作共用此限制。选择、折叠、滚动和 Scene Gizmos 照常可用。轮廓与当前运行位姿同步。 |
| Pause / Step | 继续只读，提示 `Paused · Step advances one fixed tick`。暂停刷新保持上一次姿态；每次 Step 推进一个固定步并刷新轮廓与计数。 |
| Stop | 恢复 Play 前的位姿、组件、重力、层过滤、选中项、脏标记和撤销栈。已恢复的编辑值立即可改，线框切回编辑态。 |

## 4. Scene 2D 碰撞体线框

```text
Scene     [ 2D ] [ Shaded ▾ ] [ Grid ] [ Gizmos ] [ Frame ]
                 ┌────────┐        ┌ ─ ─ ─ ─ ┐
                 │ 木箱   │        │ Sensor  │
                 └────────┘        └ ─ ─ ─ ─ ┘
                 实线               虚线
```

- Scene 2D 中，当前选中的启用碰撞体始终可见；开启全局 `Gizmos` 时同时显示其他在层级中有效的启用碰撞体。Scene 3D、Game 和 Player 的呈现中均隐藏 Physics 2D 线框。禁用碰撞体、失活实体、非法形状和退化缩放从绘制集合中剔除。刚体停用时，有效碰撞体按独立静态形状绘制。
- 实心碰撞体用 `#57E389` 实线，传感器用 `#38BDF8` 虚线。常态线宽 1 逻辑像素，选中线宽 2 逻辑像素。虚线以屏幕逻辑像素保持可读节奏，选中后继续保留虚线。描边裁在 Scene 内容区内，放在世界画面之上、操作手柄与浮动工具条之下；描边及其装饰节点透传指针事件。
- 轮廓使用与 Rapier 一致的有效形状和位姿。Box 使用分别缩放的半宽高，Circle 半径乘世界 XY 最大缩放，Capsule 的直段沿方向轴缩放且半径按垂直轴缩放。偏移先乘带符号缩放再绕有效 Z 角旋转。复用现有 Scene 投影与视口坐标，覆盖平移、旋转、父级非均匀缩放和局部镜像。编辑通过 Inspector 字段和现有 Transform 工具完成。

## 5. 无窗口走查清单

实现后使用单一固定 Release 候选。记录提交全哈希、EXE SHA-256、图形后端、UI 缩放、场景与侧车哈希。按 [上游固定夹具](physics-2d.md#82-固定验收夹具assetsphysics-2d-mvp) 将样例复制到产物目录的临时工程副本，每个改写场景的用例从干净副本起步。

```powershell
# 从固定候选的工作树执行。使用该提交已构建的 Release Editor。
$proof = 'tmp/docs-artifacts/testing-batches/physics-2d/ue'
$editor = '.\target\release\me-editor.exe'
New-Item -ItemType Directory -Force -Path $proof | Out-Null
git rev-parse HEAD | Set-Content "$proof/commit.txt"
Get-FileHash -Algorithm SHA256 $editor | Format-List | Out-File "$proof/editor-sha256.txt"
& $editor --nographics --verify-physics-2d $proof 2>&1 | Tee-Object -FilePath "$proof/editor.log"
if ($LASTEXITCODE -ne 0) { throw "Physics 2D verification failed ($LASTEXITCODE)" }
```

`--verify-physics-2d` 是实现阶段的验收入口。复用现有 `headless_canvas.rs` 的事件注入和离屏绘制方式，通过 UI 树控件坐标模拟点击、拖分割条、滚动、键盘和文本提交。仅故障注入与固定夹具准备直接改临时场景。每项记录通过/失败、控件边界、相关运行状态及必要的 PNG，失败时进程返回非零。运行态轨迹与 Player 对照沿用 [上游固定步数验证](physics-2d.md#84-player-后台无窗口复现命令)。

| 编号 | 后台模拟 | 通过判据 |
| --- | --- | --- |
| UE-01 创建、去重与撤销 | 菜单打开样例；从 GameObject 建三个预设；从 Component 和 Add Component 加刚体与不同 Collider 类型；重复添加；分别撤销/重做。 | 预设值、初始选中和 Scene 2D 切换正确。重复项不可点。每个预设恰占一条事务，撤销与重做完整恢复。 |
| UE-02 刚体模式与校验 | 选 `Dynamic_Crate`，重力倍率依次提交 `-2`、`0`，线性阻尼尝试 `-1`，角阻尼尝试 `NaN`；动态 → Fixed → Kinematic → Dynamic。 | 合法值和事务各提交一次；非法值触发字段提示，场景和线框维持原值。模式切换正确限制编辑并保留已填数据，Kinematic 使用 Target 字段文案。 |
| UE-03 形状与材质边界 | Box → Circle → Capsule Y → Capsule X；半径输入 `0`、`0.0001`，直段半长输入 `0`；偏移输 `Inf` 后按 Esc；实心材质填入 `-1` 摩擦、`1.1` 弹性、`0` 密度。 | 零半径被拒绝，下界及零直段成功。换向保留尺寸，撤销恢复原形状、参数及线框。非法输入错误贴着字段，材质原值与撤销栈保持。 |
| UE-04 传感器与 32 层 | 在样例副本设 `Sensor_DropGate` 为 Environment (6)，`Dynamic_Crate` 为 Player (7)。分别运行双方允许、仅传感器拒绝、仅木箱拒绝三组，每组执行 90 Step。再设传感器为 Layer 31、木箱仅勾 Layer 31 并保存重开，验证高位和 `Nothing`、`Cancel`、撤销。 | 双方允许时此对各有 1 次 Enter/Exit，木箱穿过传感器并落到地板；任一拒绝时该对事件为 0。高位保存值为 `0x80000000`，重开后仍可触发此对事件；此时木箱的掩码排除地板层。`Nothing` 显示正确，取消保留原掩码。传感器轮廓为虚线，Surface 的摩擦与弹性锁定。 |
| UE-05 重力与保存重开 | Settings 中设 `(0, -5)`，执行 Zero-G、Reset Earth 及撤销/重做；输入无效 Y；保存并重开场景副本。分别以 Zero-G 和 Earth 启动 Play 并比较木箱前 10 步的 Y 坐标。 | 各合法操作只产生一次场景事务，非法轴值拒绝整个重力向量。木箱在 Zero-G 中保持初始高度，在 Earth 中下落，3D 重力设置未受影响。重开后重力、组件、掩码和归属层与保存值一致，`.meta` 字节保持。 |
| UE-06 线框与视口 | 对样例中的地板和 DropGate 获取 Scene 2D 截图：Gizmos 开、关闭且已选中、关闭并取消选中；切到 Scene 3D 与 Game。再对比偏移、旋转、缩放夹具的轮廓。 | 在线框独占边段采样时可辨识实线、虚线和选中宽度；开关/选中矩阵正确。将下方夹具的预期边界投影到实际 Scene 内容区，边段与预期相差 ≤ 2 物理像素（100% 缩放）。Game 中原有交互与渲染正常。 |
| UE-07 无效与停用 | 临时场景写入非法半径；加载后刷新十帧；修正半径，再通过 Transform 设 X 缩放为 0 并恢复。切换 Collider、Rigidbody 启用与祖先 Active。 | 两种异常各显示对应提示且每个实体/原因只报一次。修复后轮廓自动恢复。Collider 或祖先停用时无轮廓，单独停用 Rigidbody 后有效轮廓仍在并显示独立静态状态。 |
| UE-08 Play / Pause / Step / Stop | 记录样例编辑状态；通过界面进入 Play 后在首步前 Pause，尝试修改字段、归属层、掩码、重力和创建对象；做十次暂停刷新，再推进至累计 1、36、90 步并 Stop。 | 暂停零步，每次 Step 推进一步，运行位姿与 Scene 线框同帧更新。固定样例在 Play 首帧计数为 5 个刚体和 6 个碰撞体。编辑入口锁定且无新事务。Stop 恢复初始选中项、重力、形状、位姿（含层序 Z）与既有脏标记；以干净场景与含未保存编辑各做一次。 |
| UE-09 窄栏与键盘 | `1600×900`（2 by 3）、`1024×720`（Default）、`880×640`（Inspector 拖至 200 逻辑 px）。打开掩码列表滚到 Layer 31；遍历错误字段、底部按钮和 Gravity X/Y。 | 截图与控件矩形均证明无控件重叠、关键值截断或弹层越界。Tab/Shift+Tab 自动滚动到可见焦点，Esc 取消当前编辑或弹层。 |
| UE-10 输入透传 | 点击线框与 Sprite 的重叠点、拖动现有 Transform 手柄；对比开启/关闭轮廓后的选中对象、移动结果及撤销。 | 开关线框前后的原有 Scene 命中和一次拖拽的撤销结果相同；Gizmos 设置只影响显示。 |

**UE-06 计算夹具。** 给临时副本增加父对象，世界位置 `(2, 1)`、Z 旋转 `+90°`。其子对象局部位置 `(0, 0)`、旋转 `0°`、缩放 `(-2, 3, 1)`，碰撞体偏移 `(0.25, -0.5)`。有效中心为 `(0.5, 1.5)`。Box 半宽高 `(0.75, 0.25)` 对应世界包围范围 `X [-0.25, 1.25]`、`Y [0, 3]`；Circle 半径 `0.5` 对应有效半径 `1.5`；Capsule 直段半长及半径各 `0.5`，`Y` 胶囊有效直段半长 `1.5`、有效半径 `1.0`，`X` 胶囊则为 `1.0`、`1.5`。对比两种胶囊的端点与侧边，覆盖方向轴和半径轴互换。

系统级鼠标捕获（拖动时移出窗体）、真实 IME、Windows 混合 DPI 下的焦点与命中登记为独立会话待测。后台验收使用无窗口输入和离屏截图，产物保存在 `tmp/docs-artifacts/`。
