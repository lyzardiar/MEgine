# 2D 恒力 Inspector UE

任务 `task_52708913`。字段、有效刚体和持久化采用 [2D 恒力固定步规格](constant-force-2d.md) §2、§4 与 CF2-11。界面沿用 [2D 物理 Inspector](physics-2d-ue.md) 的组件头、数值框和场景撤销入口。

## 1. 添加、撤销与恢复

从 `Component > Physics 2D > Constant Force 2D` 或 Inspector 的 `Add Component > Physics 2D` 进入。两个入口调用同一操作。无实体选中时禁用并显示 `Select an object`，当前实体已有恒力时禁用并显示 `Already added`，包括孤立或禁用的恒力。保留当前实体选择。成功后展开恒力区段并滚动至组件头。新增的 `Rigidbody 2D` 排在恒力之前。下列英文为界面文案，事务名供现有 Undo／Redo 反馈使用。

| 操作 | 事务与即时反馈 |
| --- | --- |
| 添加到同实体已有刚体的对象 | 一笔 `Add Constant Force 2D`。新增恒力并显示默认值。原刚体的类型、启用和其他设置保持原值。状态区显示 `Added Constant Force 2D.`，按 §3 显示当前资格。一次 Undo 只移除恒力，一次 Redo 恢复它。 |
| 添加到同实体缺少刚体的对象 | 一笔 `Add Constant Force 2D and Rigidbody 2D` 同时创建默认动态刚体和启用且全零的恒力。状态区显示 `Added Constant Force 2D and Rigidbody 2D. Undo removes both.` 一次 Undo 移除两者，反馈包含两组件事务名，焦点回到 Inspector 的 `Add Component`。一次 Redo 同时恢复两者，反馈包含同一事务名并再次显示展开的恒力。 |
| 从刚体菜单移除 `Rigidbody 2D` | 一笔刚体移除事务。恒力保留原 `Enabled` 和全部值，立即显示 §3 的缺失诊断。若焦点位于被移除的刚体区段，转到恒力组件头。Undo 恢复原刚体设置并重新计算诊断，Redo 恢复孤立状态。 |
| 从恒力菜单选择 `Remove Component` | 一笔 `Remove Constant Force 2D`，焦点返回 `Add Component`。刚体继续存在。Undo 恢复恒力的开关、数值及当前诊断，Redo 再移除恒力。 |

孤立时展开恒力即可看到诊断。Edit 态可通过现有 `Add Component > Physics 2D > Rigidbody 2D` 补回默认动态刚体，单笔添加只写刚体，立即重新计算资格。保存孤立对象再关闭、重开场景，重新选择同一实体并展开恒力，仍能看到保留的开关、数值和重新计算的缺失诊断。重开采用现有 Inspector 折叠和滚动规则。

## 2. 360／200 px 布局与字段

宽度指 Inspector 停靠栏的逻辑像素。左右各留 8 px，内容净宽为 344／184 px，再扣除主题实际占用的滚动条宽。内容净宽达到 280 px 用同行布局，低于 280 px 用堆叠布局。组件头从左至右是折叠、`Enabled` 复选框、标题、`⋮` 菜单。标题完整可见，空间不足时换行并增加头部高度。状态和错误行占满内容宽并自动换行。沿用现有纵向滚动。

```text
360 px                                200 px
▾ [✓] Constant Force 2D       ⋮       ▾ [✓] Constant Force 2D   ⋮
  World Force (N)   [X 0] [Y 0]         World Force (N)
  Local Force (N)   [X 0] [Y 0]         [X 0]      [Y 0]
  Torque (N·m)      [  0      ]         Local Force (N)
                                        [X 0]      [Y 0]
                                        Torque (N·m)
                                        [  0           ]
```

360 px 使用 112 px 标签列和 8 px 列间距。XY 双框等宽，中间留 8 px。200 px 将标签移到输入上方，XY 仍同行等宽，扭矩占满下一行。轴标与单位始终可见。长数值在框内跟随光标横向移动，纵向滚动只作用于 Inspector。资格诊断位于组件头下、字段之前。旋转锁定说明与扭矩输入相邻，输入错误位于该字段组下方并标明具体轴。折叠时保留复选框和菜单，展开可读诊断。

| 标签 | 作者字段 | 默认与含义 |
| --- | --- | --- |
| `Enabled` | `enabled` | 默认勾选，下一实际固定子步读取。 |
| `World Force (N)` | `world_force.x/y` | 默认 `0, 0`，采用世界 XY 轴。 |
| `Local Force (N)` | `local_force.x/y` | 默认 `0, 0`，采用每个固定子步开始时的刚体本地 XY 轴。 |
| `Torque (N·m)` | `torque` | 默认 `0`，绕世界 `+Z`，正值逆时针，负值顺时针。 |

Tab 顺序为折叠、`Enabled`、菜单、世界 X／Y、局部 X／Y、扭矩。`Shift+Tab` 反向。收起时跳过字段，状态文字和错误说明不占焦点。焦点移出可视区时滚到控件。复选框按 `Space` 切换一次，菜单关闭后焦点返回菜单按钮。两档沿用主题的焦点环和错误描边，状态由文字表达。

## 3. 资格、禁用和输入反馈

在 Edit 态，开关与数值均可编辑，禁用、刚体不合格或旋转锁定时仍可预配。Play／Pause 只读显示字段和状态，停用添加、移除及编辑。状态按以下优先级显示首个宿主原因。组件禁用提示独立显示，孤立且禁用时可同时看到两条。锁旋转时仅在宿主其余条件有效的情况下显示扭矩说明。

| 条件 | 文案与表现 |
| --- | --- |
| 同实体缺少刚体 | 警告 `Missing Rigidbody 2D. Constant Force 2D is inactive.` 父级或子级刚体、同实体碰撞体均不能消除提示。 |
| 层级失活 | `Object is inactive. Force and torque are not applied.` |
| 刚体已禁用 | `Rigidbody 2D is disabled. Force and torque are not applied.` |
| `Fixed` 或 `KinematicPosition` | `Requires a Dynamic Rigidbody 2D. Force and torque are not applied.` |
| 动态刚体显式冻结 | `Rigidbody 2D is frozen. Force and torque are not applied.` |
| Play／Pause 时合格的作者刚体缺少运行时注册 | `Rigidbody 2D is not registered. Force and torque are not applied.` Edit 态按作者数据判断，避免将未启动仿真显示为故障。 |
| 恒力组件已禁用 | 复选框空置，显示 `Constant Force 2D is disabled.` 已配置数值保持可读。 |
| 合格动态刚体锁定旋转 | 扭矩旁显示 `Rotation is locked. Torque is not applied.` 世界力和局部力仍可生效。 |
| 合格、启用且未锁旋转 | 正常字段外观。全零值和未挂碰撞体均可正常配置。 |

每次确认只写当前标量或开关，并创建一笔场景事务。数值框接受能表示为有限 `f32` 的有符号数，无变化和 `Esc` 取消均新增零笔事务。`-0` 显示为 `0`，保存遵循上游 §2。空白、无法解析、`NaN`、正负无穷和超出 `f32` 范围的值一律拒绝。按 `Enter` 提交失败时仅保留框内草稿，保持焦点并显示对应字段的 `Enter a finite number.`。XY 组错误文字带 `X` 或 `Y`。离开无效字段时恢复上次有效值，现有状态区提示 `Invalid number. Reverted to the last valid value.`。按 `Esc` 取消草稿并清除错误。错误及草稿不入档，Undo／Redo 只应用已提交的作者值。

## 4. 同候选离屏验收

每档使用独立的夹具副本，从 Edit 态重放操作。夹具包含无组件实体、有已配置动态刚体的实体，以及可切换状态的刚体和恒力。给恒力写入世界力 `(384, -192)`、局部力 `(-32, 64)` 和扭矩 `-256`，五个标量均可区分。撤销用例开始前放置一笔重命名作为栈标记，比较操作前后的作者字段和栈顶。用同一 QA Release Editor 候选记录源码提交、Editor SHA-256、离屏回放命令、实际栏宽、用例结果和退出码。保留两档的布局与命中数据、场景重读结果及关键帧于 `tmp/docs-artifacts/<走查任务ID>/`。

| 编号 | 操作与通过条件 |
| --- | --- |
| CF2-UE-01 | 两档分别在空实体上从两个入口添加。核对默认动态刚体、启用且全零的恒力、两组件添加反馈、选中实体与展开位置。重复入口不可执行。一次 Undo 同时移除两者，前一笔重命名仍在，一次 Redo 同时恢复。 |
| CF2-UE-02 | 360 px 在已有配置刚体上添加，核对同行标签、单位和 XY 值，写入夹具值。添加仅一笔，已有刚体配置逐项相同。每次有效确认仅存当前值并可独立 Undo／Redo。移除恒力、Undo、Redo 时核对刚体和恒力各自的存在状态。 |
| CF2-UE-03 | 200 px 核对标签堆叠与 XY 同行。在正常、缺失刚体和非法输入时记录控件、文字和焦点环边界。零水平溢出、零重叠裁切，中心可命中。用 Tab／Shift+Tab 和纵向滚动访问全部可用控件。 |
| CF2-UE-04 | 两档分别关闭恒力、Undo、Redo、再开启。核对复选框、禁用说明和预配能力。保存禁用状态后重开，核对 `enabled=false` 及五个标量。Play／Pause 核对编辑被锁定。 |
| CF2-UE-05 | 两档在缺刚体、失活、刚体禁用、`Fixed`、`KinematicPosition`、显式冻结和 Play／Pause 缺句柄时核对诊断。恢复合格动态刚体后原因消失。锁旋转只标明扭矩，线力设置保持可读可编辑（Edit 态）。 |
| CF2-UE-06 | 两档分别在世界 X、局部 Y 和扭矩中覆盖空白、文本、`NaN`、`inf`、`-inf` 和 `1e100`。核对位置、文本、焦点、失焦回退及 `Esc`；作者值、场景脏标记和撤销栈均与操作前相同。随后以合法负值更正，恰好一笔事务。 |
| CF2-UE-07 | 两档对已配置对象分别以启用及禁用恒力的状态移除刚体。确认孤立诊断即时出现，Undo 恢复原刚体，Redo 恢复孤立。保存、关闭并重新从该档案打开，按稳定 ID 定位，核对刚体缺席、恒力及五个标量和开关留存，缺失诊断重算。再显式添加刚体，缺失诊断解除，Undo 后再次出现。 |
| CF2-UE-08 | 按 CF2-11 核对 Prefab 实例与变体覆盖、复制和实体删除 Undo 的开关与五个标量。用合格夹具运行 CF2-04 后 Stop，读取 Inspector 作者值，再进 Play 核对 F0 和首步。 |
