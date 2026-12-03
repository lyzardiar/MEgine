# 2D Sprite 蒙皮 · 换装 Inspector 状态图例

任务 `task_ef29b710`。状态与事务依据 [共享骨架与部件换装规格 §2、§3、SW-05（adb00b9）](sprite-skinning-2d-part-swap.md)。成员卡沿用 [首版 UE §2.2、§5.1、§5.3](sprite-skinning-2d-ue.md) 的折叠、焦点和窄栏约定。以下是实现线框与验收预期。

## 1. 组根与成员图例

图中方括号表示可操作控件，`▾` 表示展开或可打开选择器。`#` 后为稳定 ID，名称为主要显示值。采用 SW-05 夹具的类别及部件 ID，`Swap Root`、`Swap Parts`、`Swap Skeleton` 为线框示例名称。

### 组根 · Edit

**常规栏宽（≥ 320 px）**

```text
▾ Shared Sprite Skeleton
Library    [Swap Parts ▾]   [Locate] [Inspect Library]
Skeleton   Swap Skeleton   [Inspect Skeleton]
Members
  Badge #10    [Select Badge]   ✓ Ready · Green #101
  Sleeve #20   [Select Sleeve]  ✓ Ready · Cyan #201
```

**200 px 栏宽**

```text
▾ Shared Sprite Skeleton
Library
[Swap Parts ▾]
[Locate] [Inspect Library]
Skeleton
Swap Skeleton
[Inspect Skeleton]
Members
  Badge #10
  ✓ Ready · Green #101
  [Select Badge]
  Sleeve #20
  ✓ Ready · Cyan #201
  [Select Sleeve]
```

`Locate` 定位 Project 中的库资产，`Inspect Library` 打开其资产 Inspector。库检视显示「类别名称 #ID → 部件名称 #ID」，在无效条目下显示具体原因。Skeleton 为库解析结果，`Inspect Skeleton` 打开可解析的骨架资产。组根成员行按库的类别顺序显示成员、状态和当前部件。未绑定类别显示 `Unassigned`，并省略成员导航。重复占用时在同一类别下列出冲突成员和各自的导航。

### 成员 · Edit

**常规栏宽（≥ 320 px）**

```text
▾ Sprite Skin 2D
[✓ Enabled]
Binding Mode   [Shared ▾]
Group Root     [Swap Root ▾]   [Select Root]
Category       [Sleeve #20 ▾]
Author Part    [Cyan #201 ▾]
✓ Ready · <J> Joints · <V> Vertices · <T> Triangles
Inherits SpriteRenderer (<Layer>, Order <N>)
[✓ Show Bones]  [ ] Mesh Wire
```

**200 px 栏宽**

```text
▾ Sprite Skin 2D
[✓ Enabled]
Binding Mode
[Shared ▾]
Group Root
[Swap Root ▾]
[Select Root]
Category
[Sleeve #20 ▾]
Author Part
[Cyan #201 ▾]
✓ Ready · <J> Joints
<V> Vertices · <T> Triangles
Inherits SpriteRenderer
(<Layer>, Order <N>)
[✓ Show Bones]
[ ] Mesh Wire
```

`Binding Mode` 提供 `Independent Rig` 和 `Shared`。独立模式沿用既有 Rig 行。共享模式按组根、类别、作者部件逐级选择。类别列表包含当前类别及该根下未占用的类别。部件列表只枚举该类别，损坏项显示名称、ID 和原因，并禁用确认。切换模式或改组根／类别导致下游值失配时，在选择流程内保留草稿，待完整绑定有效后一次提交，同时清理另一模式的字段。同一类别内更换作者部件时，确认即形成一条场景事务，更新网格与 Sprite，Undo／Redo 同步恢复选值和画面。

## 2. 无效绑定与损坏候选

已保存的无效值保留在原字段旁，能解析名称时显示名称与 ID，其余显示已保存的 ID。诊断跟随首个失效字段，写明对象、原因和可执行的下一步。库路径/GUID 无法解析时保留引用提示，使用现有选择器重选。可解析的库或骨架提供对应资产导航，组根 ID 无效时省略 `Select Root`。重复类别标在 `Category`，并标明占用实体。共享成员的绘制模式冲突标明 `SpriteRenderer` 需为 `Simple`，Edit 提供既有修复按钮。

```text
常规 · 组根成员行
Sleeve #20  [Select Sleeve]  ✖ Invalid Binding
  Amber #202 · Skeleton GUID differs from library
  Fallback: static SpriteRenderer

200 px · 成员 Author Part 区域
Author Part
[Amber #202 ▾]
✖ Invalid Binding
Amber #202 uses a different
skeleton from the library.
Fallback: static
SpriteRenderer
[Inspect Library]
```

组根库或骨架损坏时，在相应字段下显示原因，受影响成员各自显示回退。Editor 仅让受影响成员绘制自己的静态 Sprite。另有有效作者选值时，候选列表中的坏部件只在该项标 `Unavailable` 和原因，成员卡保留 `Ready` 与当前画面。例如 `Cyan #201` 为作者值时，`Amber #202 · Unavailable · Missing Sprite slice` 在列表中可阅读，Enter 无法确认。错误、回退和禁用均有文字，颜色与图标用于辅助辨识。

## 3. Play／Pause 与 Stop

组根保留只读库、骨架和资产导航，成员行显示与成员卡一致的当前部件和请求状态。换装请求统一从成员的 `Request Part` 发出，选部件并确认即入队。Play／Pause 中，所有写作者字段的控件（包括 Enabled、绑定模式和库）显示只读值，资产导航与现有纯视图开关仍可用。

```text
常规 · Pause F14 · Sleeve 成员
Binding Mode   Shared · read-only
Group Root     Swap Root             [Select Root]
Category       Sleeve #20
Author Part    Cyan #201 · read-only
Active Part    Cyan #201
Request Part   [Choose part ▾]
◷ Queued      Amber #202 · next fixed step

200 px · Pause F14 · Sleeve 成员
Author Part
Cyan #201 · read-only
Active Part
Cyan #201
Request Part
[Choose part ▾]
◷ Queued
Amber #202
Next fixed step

常规 · Pause F16 · 组根成员行
Sleeve #20  [Select Sleeve]  Active: Amber #202
  ✖ Rejected #101 · Part is not in Sleeve #20

200 px · Pause F16 · 组根成员行
Sleeve #20
Active Part
Amber #202
✖ Rejected #101
Part is not in Sleeve #20
[Select Sleeve]
```

请求状态区按同一组根和类别显示待消费请求与最近一次处理结果。两者同时存在时分行显示。单步内同类别最后一条有效请求决定当前部件，拒绝结果与其请求目标绑定。下表文案在两档栏宽含义相同，200 px 按标签、值、原因从上到下换行。

| 检查点 | 作者部件 | 当前显示部件 | 请求区与可见反馈 |
| --- | --- | --- | --- |
| Play F0 | Cyan #201，只读 | Active Part · Cyan #201 | 尚无换装结果。 |
| Pause F14，选择 Amber #202 | Cyan #201，只读 | Active Part · Cyan #201 | `◷ Queued · Amber #202 · next fixed step`，重绘仍保持 F14 的青色袖件。 |
| Step 至 F15 | Cyan #201，只读 | Active Part · Amber #202 | `✓ Applied · Amber #202 · F15`，袖件随 F15 姿态变为琥珀色，排队行消失。 |
| Step 至 F16，消费规格的越类重放请求 | Cyan #201，只读 | Active Part · Amber #202 | `✖ Rejected · #101 · Part is not in Sleeve #20`。拒绝目标及原因独立显示，运行中的袖件仍为 Amber。 |
| Pause 再排 Cyan #201，随后 Stop | Cyan #201，可编辑 | 回到作者 Cyan #201 | 消费前显示 Queued，Stop 后整段运行字段消失，组根行恢复 `✓ Ready · Cyan #201`。 |
| 再次 Play F0 | Cyan #201，只读 | Active Part · Cyan #201 | 使用作者值启动，新会话请求区为空。 |

重复请求当前生效部件按运行入口回执呈现 `Already active`，并保留当前部件。F16 的 #101 来自规格的无头重放入口，交互选择器始终只提供 Sleeve 的候选。Stop 恢复作者绑定、原选中项、撤销位置、脏标记和进入 Play 前挂起的 Edit 预览刻度；采用 SW-03 的 tick 7 观察恢复。运行字段和状态区的出现或更新均不主动抢焦点。

## 4. 键盘与窄栏

两档栏宽采用下列卡内顺序，`Shift+Tab` 反向。离开卡片后继续当前 Inspector 的可操作控件流。

| 面板与状态 | Tab 顺序 |
| --- | --- |
| 组根 Edit | 折叠头 → Library → Locate → Inspect Library → Inspect Skeleton → 逐类别的 Select Member。字段下的修复操作紧随所属字段。 |
| 组根 Play／Pause | 折叠头 → Locate → Inspect Library → Inspect Skeleton → 逐类别的 Select Member。 |
| 成员 Shared Edit | 折叠头 → Enabled → Binding Mode → Group Root → Select Root → Category → Author Part → Show Bones → Mesh Wire。诊断中的操作插在相关字段及其常驻导航之后。 |
| 成员 Independent Rig Edit | 折叠头 → Enabled → Binding Mode → Rig Asset → Locate → Edit → 可用诊断动作 → Show Bones → Mesh Wire。 |
| 成员 Shared Play／Pause | 折叠头 → Select Root → 可用的只读状态导航（例如 Inspect Library）→ Request Part → Show Bones → Mesh Wire。 |
| Stop | 恢复作者态顺序。若原焦点随运行区移除且仍在同一成员 Inspector，回到 Author Part；若恢复了另一选中项，使用其 Inspector 首个可操作控件。Stop 工具栏按钮已有焦点时保留该焦点。 |

- 折叠后卡内仅折叠头进 Tab。只读值、状态文字、禁用控件和不可用的导航跳过。空的下游选择器在上游值有效后才进入焦点链，可修复的上游控件保持可达。
- Enter 打开聚焦的选择器。↑／↓ 移动活动项，损坏项可被浏览且原因可读，Enter 只确认合法项。Esc 取消草稿／关闭弹层并返回触发控件，保持作者事务和运行队列的原值。Tab／Shift+Tab 离开弹层时取消未确认候选，继续下一／上一可操作项。
- 选择器打开时由弹层接管方向键、Enter、Esc 和 Tab。Inspector 控件编辑时遵循首版 UE 快捷键防穿透，树级实体删除和视口操作均留在各自焦点域。作者确认、Undo／Redo 走场景 `TransactionLog`。
- 200 px 指 Inspector 逻辑栏宽。标签上移，字段控件全宽，短动作可在下方单独双列，长修复动作独占一行。状态、原因及长名称按宽度折行，长 ID 或 GUID 允许断行。弹层限制在可用边界内，列表内部竖向滚动，键盘高亮与 Tab 焦点滚入可见区域。InspectorBody 负责正文竖向滚动。常规和 200 px 均检查零重叠、零横向裁切、可见焦点轮廓，以及按钮子节点 `::` 命中冒泡。

## 5. SW-05 离屏走查交接

在同一冻结 Release 候选上，以常规 `1600×900`／Inspector ≥ 320 px 和极窄 `880×640`／Inspector 200 px 两档运行。由 `task_3ea5fbda` 提供集成 SHA、`me-editor` 哈希、夹具指纹及实际无头入口参数，`task_b8c3769e` 用该候选核对下列预期。截图和交互日志保存于 `tmp/docs-artifacts/`。

| 检查 | 需留证据 |
| --- | --- |
| Edit 组根与成员 | 两档分别记录展开态与键盘序列。键盘确认 201→202，Undo→201、Redo→202，再恢复作者 201。记录 Esc 前后作者值与事务位置，验证反向 Tab、滚动露出焦点和两个卡片的折叠行为。 |
| 已保存无效绑定与未激活损坏条目 | 使用隔离变体分别观察字段诊断、资产导航、受影响成员静态回退、正常成员仍 Ready，以及禁用候选 Enter 无提交。 |
| Play F0、Pause F14、Step F15、F16 拒绝 | 两档记录组根与成员读数，关联请求目标、固定步与 Active Part。F14 重绘保留队列，F15 生效，F16 使用重放拒绝。Play／Pause 的 Tab 越过只读作者字段，仍可到达请求控件与可用导航。 |
| 有未消费请求时 Stop | 两档对比 Stop 前后 Inspector，记录作者 201、恢复的选中项／撤销位置／脏标／tick 7 和重新 Play F0。 |
