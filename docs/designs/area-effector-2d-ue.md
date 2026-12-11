# 2D 区域效应器｜Inspector 与 Scene UE

任务 `task_a566a19e`。面向单选实体的 Physics 2D Inspector 与 Scene 2D。运行、归档和旧档以已签收的固定步施力规格 §1–4 为准。沿用现有 `Area Directional Force 2D` 组件名、组件卡样式和层掩码控件。 [固定步施力规格](area-effector-2d.md) · [既有区域定向力 UE](physics-2d-area-force-ue.md)

## 1. 添加、移除和面板布局

- 编辑态单选可编辑场景实体时，从 `Add Component → Physics 2D → Area Directional Force 2D` 或顶栏 `Component → Physics 2D → Area Directional Force 2D` 添加。可先添加效应器，再配置同一实体的 `Collider 2D`。添加后保留选择和 Collider、Rigid Body 配置，展开卡片，滚动并聚焦组件标题。已有组件时禁用重复添加，提示 `Already added`。显式关闭仍视为已添加。空选、多选、播放会话期间禁止添加。
- 标题从左到右布置折叠、启用复选框、组件名和 `⋮`。各操作有独立命中区。`⋮ → Remove Component` 只删除效应器，保留选择和 Collider、Rigid Body 配置。移除后焦点回到 `Add Component` 或原位置后的组件标题。折叠只隐藏表单和状态，复选框仍反映启用值，Scene 按 §4 显示。
- 可用栏宽以 Inspector 内容区的逻辑 px 计。`≥ 300 px` 时标签与控件同排。`260–299 px` 时数值可同排，`Affected Layers` 标签放到按钮上方。`200–259 px` 时各字段的标签在上、控件在下，状态和修复提示自动换行。200 px 时标题可分为 `Area Directional`、`Force 2D` 两行，保留折叠、复选框和菜单的命中区域。栏内只纵向滚动，完整显示字段单位、焦点轮廓和 `Layer 31`。掩码弹层限制在窗口内，层列表独立滚动，`Cancel`、`Apply` 保持可达。
- 编辑态 Tab 依次经过折叠、启用、`Direction (°)`、`Force (N)`、`Affected Layers`、`⋮`，再到下一 Inspector 入口。Shift+Tab 逆序，折叠时跳过三个字段。焦点移到视区外的控件时自动纵向滚动。标题开关、菜单和层弹层支持键盘操作，输入按键由当前控件接收。

## 2. 属性与作者事务

| 控件 | 默认值与提交规则 |
| --- | --- |
| 标题启用复选框 | `enabled = true`。关闭时复选框取消勾选，标题灰显，以下字段仍可编辑。重新启用沿用关闭期间保存的值。 |
| `Direction (°)` | `direction_degrees = 0`。局部 `+X` 为 `0°`，逆时针为正。提交有限数后归一到 `[0, 360)`，如 `-90` 显示 `270`，`360` 显示 `0`。 |
| `Force (N)` | `force_newtons = 0`。单位 N。接受有限小数，提交时负值和负零显示 `0`。 |
| `Affected Layers` | `affected_layers = 0xFFFFFFFF`。全部显示 `Everything`，空掩码显示 `Nothing`，单层显示层名或 `Layer N`，其他部分选择显示 `N layers`。在弹层按 0–31 排列，方向键移动、Space 切换。`Everything` 和 `Nothing` 修改弹层草稿。此掩码筛选受力目标层，运行仍检查双方 Collider 的碰撞组与掩码。 |

- 数值在 Enter 或失焦时提交。Esc 恢复编辑前的值。空白、非法文本和非有限输入提示 `Enter a finite number`。Enter 校验失败保留焦点，失焦恢复上一个有效值。旧档显示规范化后的值。
- 掩码只在 `Apply` 时提交。`Cancel`、Esc、点击弹层外均丢弃草稿。键盘关闭后焦点回到掩码按钮。拖动或连续输入在一次有效提交时记一笔，添加、移除、开关及一次有效掩码提交也分别记一笔。取消、校验失败、规范化后无变化均为零笔。
- 撤销和重做同时恢复组件存在性、开关、字段、反馈和 Scene 导引。显式关闭保存为有组件且 `enabled=false`，未添加或移除保存为组件缺省。重开场景或 Prefab 后按归档值呈现。Play、Pause 和 Step 期间属性只读，Stop 恢复作者快照、脏标记和撤销／重做栈。 [固定步施力规格 §3](area-effector-2d.md)

## 3. 区域反馈

展开时在字段下显示首条匹配状态。缺失或失效使用现有警告样式，修复提示另起一行。复选框始终显示实际启用值，因此区域缺失与显式关闭可以同时辨认。区域资格恢复后，当前值和辅助线在下一次绘制更新。

| 优先级从上到下 | Inspector 文案与操作提示 | 方向箭头 |
| --- | --- | --- |
| 实体或祖先停用 | `Object or parent is inactive` | 隐藏 |
| 同一实体缺少 `Collider 2D` | `No Collider 2D on this object`。在同一实体添加 `Collider 2D` 并开启 `Is Trigger`。 | 隐藏 |
| Collider 停用 | `Collider 2D is disabled`。启用该 Collider。 | 隐藏 |
| Collider 为实心 | `Collider 2D is not a Sensor`。开启 `Is Trigger`。 | 隐藏 |
| Sensor 几何或物理位姿无效 | `Sensor geometry is invalid`。检查 `Shape` 和 `Transform`。 | 隐藏 |
| 有效 Sensor，效应器关闭 | `Area force is disabled` | 灰色虚线 |
| 有效 Sensor，力为零 | `Force is 0 N` | 灰色虚线 |
| 有效 Sensor，作用层为空 | `No affected layers selected` | 灰色虚线 |
| 有效 Sensor，效应器启用、力大于零、作用层非空 | `Ready to apply force` | 青色实线 |

`Ready to apply force` 表示作者配置就绪。实际受力取决于固定步的有效重叠、动态目标和过滤条件。状态反馈只读，修复通过对应 Collider 或实体控件完成。

## 4. Scene 区域和施力方向辅助线

- 区域轮廓使用同一实体有效 Sensor 的既有 Scene 2D 碰撞线框。沿用 Sensor 青色虚线和普通碰撞线框可见规则。非凸轮廓保留凹口，内部拆分边不画入区域轮廓。添加、关闭或移除效应器不改变 Collider 线框的可见策略。箭头只在 Scene 2D 中选中区域实体、实体未隐藏、`Gizmos` 开启且有有效 Sensor 时显示。关闭 `Gizmos` 时，仍可按既有规则显示选中 Collider 的线框。
- 箭头每区域一支。锚点取有效 Collider 世界中心，包含 Offset。朝向取物理位姿提取的世界 Z 角加局部配置角，直接复用施力方向转换。偏移只参与锚点定位，父级旋转、镜像和非均匀缩放按物理位姿提取结果解释。投影锚点和单位方向后，箭杆从锚点到尖端长 `36` 逻辑 px，开放箭翼各 `7` 逻辑 px、向后偏 `30°`，线宽 `2` 逻辑 px。就绪用 `#38BDF8` 实线，停力用主题灰色虚线杆和实线箭翼。箭头随视口裁剪，指针穿透，绘于区域轮廓上方和可交互手柄下方。
- 编辑态移动实体、修改 Collider 或提交字段、撤销和重做后，下一次绘制更新导引，无需运行固定步。Play、Pause 和 Step 中以当前有效运行物理姿态显示。切到 Scene 3D、Game（含停靠与最大化）时无效应器导引和物理区域线框。独立 Player 无这两类编辑器图元。切回 Scene 2D 后按当前选择和开关重算。

## 5. 无头验收

| 用例 | 操作与通过条件 |
| --- | --- |
| AE2-U01 200 px 与键盘 | 实测内容区宽度为 `200` 逻辑 px，另测 `280` 和 `300` px。验证标签、数值、单位、按钮和焦点矩形在内容区内且无重叠。正反 Tab 可到达所有控件。弹层滚到 `Layer 31`，取消后回焦且零事务，应用后为单笔事务。折叠后跳过字段。 |
| AE2-U02 区域缺失与恢复 | 在无 Collider 的实体添加组件，保持 `90°`、`60 N`、层 2，依次配置实心 Collider、开启 Trigger、停用 Collider、使形状无效、停用祖先。每次按 §3 核对文案和箭头，并检查三个值保持。组件关闭与区域缺失并存时，复选框仍是关闭态。恢复有效 Sensor 后显示关闭文案和灰色虚线，再启用后恢复青色实线。另验零力与空掩码。 |
| AE2-U03 添加与移除 | 两个入口分别从新初态添加，确认标题展开且获得焦点，默认值为 `true / 0° / 0 N / Everything`，重复添加不可用。通过键盘打开菜单并移除。组件卡和方向箭头消失，选中实体及 Collider、刚体配置保持，焦点落到约定入口。 |
| AE2-U04 事务往返 | 从无组件开始，依次添加、提交 `-90°`、提交 `60 N`、应用层 31、关闭、移除。逐步撤销应恢复关闭卡、启用卡、全层、零力、零角、无组件。重做按原顺序恢复。检查每步仅一笔及状态、线型同步。另测 Esc、非法输入、角度 `270°` 再输 `-90°` 和无修改掩码 Apply，事务计数均保持。 |
| AE2-U05 区域与投影 | 用 Box 验证实体平移 `(3,4)`、旋转 `+90°`、Offset `(1,-0.5)`、局部角 `30°`，世界锚点为 `(3.5,5)`，朝向为 `120°`。再用父级平移 `(3,4)`、旋转 `+90°`、缩放 `(-2,3)`、子局部平移与旋转为零、Offset `(1,0)`、局部角 `30°`，世界锚点为 `(3,2)`，物理角 `270°`，朝向 `300°`。两档相机缩放下，视口内未裁剪箭杆长度均为 `36 ± 1` 逻辑 px，屏幕锚点和尖端各与独立投影相差 ≤ `1` 逻辑 px。有效 U 形 Sensor 保留缺口，只画一支箭。 |
| AE2-U06 可见范围 | 对同一有效区域分别折叠卡片、取消选择、隐藏实体、关闭 Gizmos、切 Scene 3D、切停靠与最大化 Game。每步核对箭头有无和普通 Sensor 线框的独立可见规则。Play／Pause／Step 时验证 Inspector 只读和 Scene 箭头取运行位姿。单独采集 Player 同夹具画面，确认无两类编辑图元。 |
| AE2-U07 保存与重开 | 分别保存启用、关闭及无组件三档。启用与关闭档均设 `90°`、`60 N`、层 2，重开后逐字段比对并核查反馈与线型。无组件档和旧档均无组件卡、无方向箭头。对关闭的 Prefab 实例覆盖和 Play／Stop 快照核验同一结果。运行与归档对照沿用 AE2-03、AE2-04。 |

使用 QA 同批冻结的 Windows Editor／Player 候选。记录源码提交、两端二进制 SHA-256、命令与退出码。现有 `--nographics --verify-physics-2d-area-force` 和 `--area-force-project assets/physics-2d-area-force` 可复用 AF 作者事务和固定步回放。布局、键盘、区域反馈和投影使用无窗口 UI 树或应用内回放，典型画面使用 Editor `--capture-editor` 与 Player `--headless-capture`。回放按用例记录逻辑宽度、缩放、焦点序列、事务计数、图元有无和投影点。证据写入 `tmp/docs-artifacts/task_a566a19e/`。 [现有回放命令与历史覆盖](../test-records/task_bf15c973.md)
