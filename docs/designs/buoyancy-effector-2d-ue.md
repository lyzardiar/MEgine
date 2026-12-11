# 2D 浮力效应器｜Inspector 与液面辅助线 UE

任务 `task_9a085367`。面向单选实体的 Physics 2D Inspector 和 Scene 2D。组件资格、世界液面、数值归一化及作者归档以 `4347eae` 签收的固定步规格 §1–4 为准。沿用编辑器组件卡、层掩码和碰撞线框的交互。 [固定步浮力与阻尼规格](buoyancy-effector-2d.md) · [现有 2D 效应器交互](area-effector-2d-ue.md)

## 1. 添加、移除与窄栏

- 编辑态单选可编辑实体时，Inspector 的 `Add Component → Physics 2D → Buoyancy Effector 2D` 和顶栏 `Component → Physics 2D → Buoyancy Effector 2D` 均添加一个默认组件。保留选中实体，展开卡片，滚动到标题并聚焦折叠控件。已有组件时禁用重复添加并提示 `Already added`。显式关闭仍视为已添加。空选、多选和 Play／Pause／Step 会话禁用添加。
- 标题按折叠、启用复选框、`Buoyancy Effector 2D`、`⋮` 排列。`⋮ → Remove Component` 只移除该组件，保持实体选择，焦点回到下一组件标题或 `Add Component`。添加和移除保留同实体的 Collider、刚体及 Transform。折叠只收起属性和状态，启用开关及 Scene 辅助线按各自规则保留。
- 以 Inspector 内容区逻辑宽度计。`≥ 300 px` 时标签与控件同排。`260–299 px` 时数值可同排，层掩码标签在按钮上方。`200–259 px` 时标签在上，控件在下，状态和修复提示换行。200 px 时标题可分为 `Buoyancy` 和 `Effector 2D` 两行。折叠、开关和菜单的命中区彼此独立。纵向滚动时控件、单位、状态和焦点轮廓均可完整显示，横向滚动条不出现。层弹层限制在窗口内，层列表独立滚动，`Cancel` 与 `Apply` 常驻底栏。
- 正向 Tab 顺序为折叠、启用、`Surface Offset`、`Density`、`Linear Drag`、`Angular Drag`、`Affected Layers`、`⋮`，然后到下一 Inspector 入口。Shift+Tab 逆序，折叠时跳过五个字段。焦点进入视区外的控件时自动滚入视区。Space 切换当前复选框，Enter 或 Space 打开当前按钮，Esc 交给当前草稿或弹层处理。

## 2. 属性编辑与作者事务

| 控件 | 字段、默认值与行为 |
| --- | --- |
| 标题启用复选框 | `enabled = true`。关闭后保留全部字段和编辑能力。重新启用沿用当前字段。 |
| `Surface Offset (m)` | `surface_offset = 0`。沿世界 `+Y`，接受有符号有限数。显示单位 m，与只读 `Surface Y` 区分。 |
| `Density (kg/m²)` | `density = 1`。二维面密度。`0` 关闭浮力，两个阻尼率继续独立生效。 |
| `Linear Drag (s⁻¹)` | `linear_drag = 1`。全浸没时的线阻尼率。`0` 关闭线阻尼。 |
| `Angular Drag (s⁻¹)` | `angular_drag = 1`。全浸没时的角阻尼率。`0` 关闭角阻尼。 |
| `Affected Layers` | `affected_layers = 0xFFFFFFFF`。空掩码显示 `Nothing`，全选显示 `Everything`，单层显示层名或 `Layer N`，其余显示 `N layers`。弹层按 0–31 排列，方向键移动，Space 切换。`Everything` 和 `Nothing` 修改弹层草稿。此掩码筛选目标形状所有者的有效层，不受液面实体层和 Collider 接触掩码影响。 |

- 数值草稿仅在 Enter 或失焦时提交。Esc 恢复编辑前的值。空白、非法文本、NaN、无穷及超出字段可表示范围的数显示 `Enter a finite number`。Enter 校验失败时保留草稿和焦点，失焦遇无效草稿时恢复上个有效值。有效的负偏移保留。密度及两个阻尼率的有限负值提交为 `0`，本次提交显示 `Value set to 0`，下次开始编辑或刷新该字段时清除提示。四个数值字段的负零显示为 `0`。可表示的有限非负数按固定步规格存储，控件不另加上限。载入旧作者数据时显示归一后的值。
- 层草稿仅在 `Apply` 时提交。`Cancel`、Esc 或点击弹层外丢弃草稿，关闭后焦点回到层掩码按钮。数值草稿和层草稿均不更新辅助线或状态，成功提交后在下一次绘制更新。
- 一次有效数值或层提交记一笔撤销，添加、开关、移除各记一笔。取消、校验失败、折叠、展开和归一后与旧值相同均为零笔。Undo／Redo 恢复组件存在性、开关和所有字段，在同次刷新重算状态和液面。切换选择、切换文档或进入 Play 前丢弃尚未提交的草稿。Play／Pause／Step 会话中属性与组件菜单只读，Stop 恢复作者值、脏标记与撤销／重做栈。
- 保存场景和 Prefab 时记录作者字段，显式关闭以有组件且 `enabled=false` 保存，未添加和移除以组件缺省保存。Prefab 实例沿用字段覆盖和还原入口。重开后按保存值及当前层级重算状态和高度。旧档缺字段时无组件卡及液面辅助线，打开旧档不标脏。 [归档和 Prefab 契约 §4](buoyancy-effector-2d.md)

## 3. 高度与配置反馈

展开时在字段下显示只读 `Surface Y`，单位 m，值为 `h = world_origin.y + surface_offset`，来源与固定步液面资格检查共用。原点与高度可解析时显示数值，包括关闭或刚体不合规时。变换缺失、层级无法解析、原点或高度非有限时显示 `—`。该读数和下表状态均不写入作者数据。状态取从上到下第一项。资格问题显示警告图标、原因和修复提示，停用与无作用配置显示中性图标和文案。复选框始终反映实际启用值。状态不依赖附近是否已有目标。

| 条件 | 状态文案和修复提示 | 液面辅助线 |
| --- | --- | --- |
| 缺 `LocalTransform`、`WorldTransform` 或层级引用无法解析 | `Liquid transform is unavailable`。检查本实体的 Transform 与父级引用。 | 隐藏 |
| 实体或任一祖先停用 | `Object or parent is inactive`。启用对应实体。 | 隐藏 |
| 世界原点任一分量或 `h` 非有限 | `Liquid height is invalid`。修正变换或 `Surface Offset`。 | 隐藏 |
| 同实体刚体不是 Fixed，或存在但未启用 | `Liquid requires an enabled Fixed body or no body`。将同实体刚体设为 Fixed 并启用，或移除该刚体。 | 隐藏 |
| `enabled=false` | `Buoyancy effector is disabled`。 | 灰色虚线 |
| `affected_layers=0` | `No affected layers selected`。在 `Affected Layers` 至少选一层。 | 灰色虚线 |
| 密度和两种阻尼率均为 `0` | `Density and both drag rates are 0`。至少设置一项正值。 | 灰色虚线 |
| 其余有效配置 | `Liquid configured`。 | 青色实线 |

`Liquid configured` 表示作者配置可用。实际作用取决于固定步的有效重力、浸没面积、字段值及目标资格。首版目标为匹配层的活动、启用、未冻结动态刚体所挂的有效圆形或盒形实心碰撞体。Sensor、其他形状及未匹配目标不参与。液面实体可没有 Collider。面板不根据目标数量、当前速度或瞬时浸没改变状态。 [目标过滤 §1](buoyancy-effector-2d.md)

## 4. Scene 2D 液面与区域边界

- 世界边界为 `y=h`，液体侧为 `y≤h`。从当前世界变换取液面实体原点，沿世界 `+Y` 加偏移。实体旋转、镜像和缩放经层级影响原点时可改变高度。辅助线方向始终沿世界 X，随 Scene 2D 相机投影。编辑态移动实体、修改祖先变换、提交属性、Undo／Redo 后下一次绘制刷新，无需运行固定步。Play／Pause／Step 使用当前有效运行态的液面值。
- 将世界液面线投影后裁剪到 Scene 2D 内容视口。只有该边界绘制横线，不绘制封口、Collider 包围框或视口边框作为液体边界。沿裁剪后可见线段，在 `1/3`、`2/3` 位置各画一条 `6` 逻辑 px 的短刻线，指向投影后的世界 `−Y`，标出液体侧。可见段不足 `36` 逻辑 px 时仅画中点一条刻线，所有图元都裁剪到视口。边界完全在视口外时隐藏本组图元，`Surface Y` 读数仍可用于定位。液面穿过目标时，目标圆或盒线框保持普通样式，无面积染色或每体浸没标记。
- 就绪用 `#38BDF8`、`2` 逻辑 px 实线。关闭或无作用配置用主题次级前景灰、同线宽、`6 px` 实段和 `4 px` 间隔，刻线保持实线。资格问题按 §3 隐藏图元，状态文案提供具体原因。辅助线绘于普通 Collider 线框上方和交互手柄下方，指针穿透，无拖动手柄。通过 `Surface Offset` 或 Transform 编辑高度。Collider 包括同实体可选 Collider，均沿用各自的线框可见策略。
- 仅在 Scene 2D、单选液面实体、该实体未被编辑器隐藏且 `Gizmos` 开启时显示。折叠 Inspector 不改变可见性。取消选择、多选、编辑器隐藏、关闭 `Gizmos`、切到 Scene 3D 或 Game（停靠及最大化）时隐藏。独立 Player 无该图元。返回 Scene 2D 后按当前选择、变换、组件和可见开关重算。

## 5. 无头验收

| 用例 | 操作与通过条件 |
| --- | --- |
| BE2-U01 200 px 与键盘 | 在 `200` 逻辑 px 内容宽度验收，另测 `280`、`300` px 验证断点，并在 `200` px 复测 `150%` UI 缩放。字段、单位、状态换行、按钮命中区及焦点边框均完整可达。检查正反 Tab、焦点滚动、折叠跳过字段及菜单键盘操作。掩码列表滚至 `Layer 31`，取消回焦且零事务，应用仅一笔并显示层 31。 |
| BE2-U02 添加与配置反馈 | 从两个入口分别给无刚体、无 Collider 的实体添加，核对默认值 `true / 0 / 1 / 1 / 1 / Everything`、标题焦点、禁止重复添加及 `Liquid configured`。分别注入缺变换、断层级、父级停用、非有限原点或高度、Dynamic／Kinematic 和停用 Fixed，每种按 §3 核查提示和图元。并测父级停用且组件关闭时的优先级与复选框。修复为启用 Fixed 或移除刚体后恢复资格且字段保持。单试关闭、空层、三项全零，再置密度为 0 且线阻尼为 1，核对前者各自的灰线和后者的就绪实线。添加或停用同实体 Collider 时液面资格保持。 |
| BE2-U03 液面与区域边界 | 父级世界平移 `(3,4)`、旋转 `+90°`、缩放 `(-2,3)`，液面子实体局部平移 `(1,0)`，偏移 `-0.5 m`，得到世界原点 `(3,2)` 和 `Surface Y=1.5 m`。改变子实体自身旋转及缩放，应保持 `h=1.5 m`。分别用圆、旋转盒和尺寸很小的可选液面 Collider 作对照，在两档缩放及平移后比较边界投影，与独立投影的可见端点误差 `≤ 1` 逻辑 px。刻线指向投影后的世界 `−Y`。穿过圆或盒时仍仅画水平边界，视口底部与侧边无封口。将边界移出视口后无图元，读数保持。 |
| BE2-U04 作者事务 | 从无组件依次添加、提交偏移 `-0.5`、密度 `2`、线阻尼 `4`、角阻尼 `8`、应用仅层 31、关闭、移除。各操作一笔，逐步撤销再重做，核对存在性、字段、反馈、线型和焦点。另验输入 Esc、空白、NaN、无穷、溢出、无变化的 `Apply` 均零笔。逐个将三项非负字段从正值提交为负值，各归零一笔，已为零后重复输入负值或负零为零笔。偏移草稿期间液面不移动，提交和 Undo／Redo 后在下一绘制帧更新。 |
| BE2-U05 可见性与运行态 | 分别检查折叠、空选、多选、隐藏液面实体、Gizmos 关闭、Scene 3D、Game 停靠及最大化、切回 Scene 2D。核对液面与 Collider 的独立图元记录。Play／Pause／Step 中用应用内回放移动运行态液面，核对只读面板和新高度，Stop 恢复作者高度、脏标记及历史。独立无头 Player 同夹具无液面编辑图元。 |
| BE2-U06 保存与重开 | 对照 BE2-07，用稳定 ID 41 保存启用、显式关闭和移除三份场景，前两份均用世界原点 `Y=0.25`、偏移 `-0.25`、密度 `2`、阻尼 `4/8`、仅层 2。重新打开并选中后比较存在性、全字段、`Surface Y=0`、反馈及线型。移除档和缺字段旧档无卡片、无图元，旧档打开前后源文件哈希一致、文档未标脏。再测 Prefab 实例覆盖关闭及还原为继承，保存重开后按各自有效值显示。运行和 Cook 对照沿用 BE2-07。 |

实现后用 QA 同批冻结的 Windows Editor／Player 候选执行。Editor 无窗口回放应提供逐例报告，记录逻辑宽度、UI 缩放、控件与视口矩形、焦点顺序、作者值、事务计数、图元类型、线型和投影端点。沿用现有 `--verify-physics-2d-area-force` 的报告与正常编辑路径组织方式，并为浮力回放提供 `--nographics --verify-buoyancy-effector-2d <report>` 和 `--buoyancy-effector-project <fixture>` 入口。典型画面使用 Editor `--capture-editor` 与 Player `--headless-capture` 离屏取证。记录源码提交、二进制 SHA-256、实际命令和退出码，报告及抓帧写入 `tmp/docs-artifacts/task_9a085367/`。 [现有 Editor 无头回放入口](../../crates/me-editor/src/headless_area_force_2d.rs) · [固定步与 Cook 验收 §5](buoyancy-effector-2d.md)
