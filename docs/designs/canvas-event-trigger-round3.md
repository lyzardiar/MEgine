# Canvas EventTrigger 首版规格

任务 `task_1a92dacd`。路由沿用 [Canvas 渲染模式与输入 §3～4](canvas-render-modes-and-input.md)，宿主门控、输入刷新及会话沿用 [Canvas 焦点导航 §1.3～1.4](canvas-focus-navigation.md)，脚本槽沿用 [脚本组件生命周期 §2.2、§3～4](script-component-lifecycle.md)。

## 1. 组件与作者编辑

- 已布局的 Canvas 节点可在 Inspector 添加一个 `EventTrigger`。首版提供 `Pointer Enter`、`Pointer Exit`、`Pointer Click`、`Focus Gained`、`Focus Lost` 五种事件，各自保存有序的零到多条监听。每行选择同场景目标实体（可选自身）、目标 `slot_id` 和可调用的脚本方法名。只调用该槽对应的实例方法，使用既有脚本宿主及 `this`／上下文，无全局函数或按名称回退。首版无自定义参数、按下／抬起／取消监听、触屏及右键监听。
- `Click to Focus` 默认关闭，仅适用于普通节点。开启后，合格的鼠标左键点击可让它进入已有视图焦点状态。普通节点保有单一焦点，适用可见正面积、层级激活、画布有效、允许射线和有效 `interactable` 等守卫。该资格只对指针有效，首选、自动恢复候选、显式邻接、Tab 和方向键的导航候选保持既有规则。普通节点持焦时，导航移动按空焦点唤醒规则选取现有控件，有有效候选才切换。普通节点的 Submit 无动作。既有控件按原资格取得和失去焦点。
- Inspector 按上述顺序显示五个事件组及监听数，可展开查看监听。增加、删除、移动行和修改目标、槽、方法各是一笔编辑事务，取消选择不写入。更换目标或槽须在同一事务中清理不匹配的下级选项，重选相同值不入栈。移除组件或切换 `Click to Focus` 各是一笔。编辑态配置不执行脚本。Play 可只读查看绑定与状态。
- 宽栏能同时辨认目标、槽、方法和行操作。**200 px Inspector 内容宽度**下允许纵向堆叠，五个完整事件名、焦点开关、缺失状态及行操作可读可达，无横向滚动或控件遮挡。长实体、槽和方法名可截断，但键盘聚焦或指针悬停时提供完整名称。选择器应能区分同名实体和同资产的多个槽，显示层级路径和槽 ID。状态至少覆盖未设置、可用、缺失实体／槽／方法、禁用／故障。编辑态无法确认运行状态时显示静态可判断的状态。缺失行保留身份、顺序及重绑入口。

## 2. 共享路由与脚本派发

1. **即时命中。** 在 `me-ui-bridge` 的 `CanvasRuntime` 中接同一个布局／命中和输入时序，Editor Game 与 Player 共用。指针事件只归属于即时命中的实际 Canvas 节点，无祖先冒泡。按现有绘制逆序、视口投影和 Clip 链判定，遵守 Raycast 标志、CanvasGroup 和既有控件阻挡。一个挡板即使没有绑定也继续挡住下层。有效不可交互的命中仍可阻挡，但该节点不产生 Enter／Click 或普通节点焦点。Move 不改焦点。悬停用即时命中而非捕获对象，A→B 先 Exit A 再 Enter B；命中保持时不重发。视口、遮罩和层级改变后，在活动 Game 的下一次布局同步用最近有效位置重验；无指针样本时不得凭空 Enter。重复绘制和 Scene 预览不派发。
2. **点击和取消。** 只认鼠标 ID `0` 左键的一次 Press→Release，按下、释放必须命中同一节点代际、根和视图。移出再移回可完成点击。普通节点记录按压资格，参与现有捕获取消链，不抢滚动或控件捕获。若路由选中了既有控件或文本链接，只有该归属方确认了本次指针激活才产生 Trigger Click；Button 的 `CanvasClick`、滑杆／拖拽取值、InputField、链接等沿用原有动作或完成判定，拖动和仅改值不视为点击。Trigger 不重新执行内建动作，也不把键盘／手柄／无障碍或脚本 Submit 合成为 Pointer Click。滚动接管、已有控件取消、视口丢失、宿主取消、按下节点销毁／失活／换根／布局失效都终止按压资格，并记录一次取消原因；之后的 Release 不补发。临时移出矩形或因遮挡改变即时命中，本身保留按压资格，最终以释放命中为准。普通节点在合格 Release 时才取焦，Press 可按原路由结束文本编辑；有效的普通焦点候选可保留原选中焦点至 Release，接管或取消仍沿用原路由清理。
3. **提交顺序。** 每个输入样本或一次已提交的布局／宿主转换，先完成既有 Canvas 路由、控件状态提交和原有动作派发，再依次执行 `Pointer Exit → Pointer Enter → Focus Lost → Focus Gained → Pointer Click` 中本边界实际发生的事件。焦点按状态机提交前后比较，同一实体不因临时 clear/reselect 或输入框编辑子态变化重发。视图启用时的默认落焦也走这条线。每种事件按 Inspector 列表顺序调用，每行一次。后通知中的每行都重验接收脚本槽，事件顺序在本边界固定。回调造成的焦点请求、几何及层级变化在下一次正常同步／样本生效，禁止递归重入派发当前事件。控件回调与显式 Trigger 监听是两条绑定，若作者有意填写同一方法，分别调用一次。
4. **失效。** 脚本槽按 `(同场景稳定实体引用, slot_id, 方法名)` 解析，槽重排不影响绑定。目标缺失、失活、槽禁用、方法不存在或槽已故障时跳过该行并继续后续行，每会话按来源、事件、行和原因去重诊断。抛错沿用现有槽故障隔离。源失去命中或焦点时，只要旧源实体和 Trigger 仍存在，Exit／Lost 可用旧的来源根通知有效的外部槽，即使源刚失活。源已销毁或组件已移除时只更新状态，不执行其绑定。Enter／Gained／Click 须在调用前重验源资格。事件已发生时，失效的监听不回放，重新生效后等下一次真实事件。
5. **脚本参数。** 通过既有受控脚本调用约定传递事件数据。事件数据含 `kind`、源实体和画布的既有脚本引用、`pointerId`、`targetPx`（Canvas 目标像素坐标）。指针事件含最后关联样本的 `pointerId` 和可用坐标，宿主撤销位置时 `targetPx` 为空；焦点事件的这两项均为空。无原始 ECS 句柄、无借用共享的可变事件对象。验收追踪使用夹具稳定身份，不比较两端 ECS ID、窗口 ID 或绝对时钟。

## 3. 会话、存档与交付边界

- Play／Player 启动先初始化脚本会话，再在首个有效 Game 帧提交初始焦点和 `Focus Gained`。Edit / Scene 的选择、移动、绘制及保存一律零回调。暂停与 Frame Debugger 冻结保留已提交的悬停和焦点，取消在途按压；单步与恢复按既有门控，不积压输入，不合成 Release 或 Focus Gained。窗口失焦或活动 Game 输入释放时取消按压并清空悬停、焦点，活动会话对仍可通知的源按 §2 顺序发送 Exit／Lost 各一次。独立 Player 沿用现有 Escape 消费规则。Stop 和整场景替换直接丢弃交互状态和待派发记录，不执行收尾 Trigger 脚本；Editor Stop 恢复编辑快照、组件绑定、选中项、撤销栈和 Play 前脏状态。
- 只存组件配置和有序绑定。引用走现有同场景稳定 ID 与两遍解析，目标删除保留缺失 ID，撤销删除恢复原实体引用；脚本槽删除后保留原 `slot_id`，撤销恢复。新建同名实体、同路径槽均不接管旧绑定。RON 保存重开保留缺失行、顺序和焦点开关；二进制归档随主干实际 schema 演进，保留旧 RON／冻结归档读取，旧场景缺字段等价于没有 Trigger。生产 Cook 和 Player 加载要保留相同有效/失效语义。悬停、焦点、按压、去重记录和调用计数只属运行会话。
- 接线由 `me-scene` 持久化及事务、`me-ui-bridge` 共享路由、`me-script` 定槽调用、Editor Inspector 与 Editor／Player 宿主入口负责。已有入口参照 `crates/me-ui-bridge/src/canvas_pointer.rs`、`canvas_focus.rs`、`canvas_actions.rs`、`crates/me-editor/src/game_input.rs` 和 `crates/me-player/src/canvas.rs`。作者选择器参照 `crates/me-editor/src/inspector_anim2d_events/receiver.rs` 的实体／槽／方法选项。

## 4. 固定序列与独立真值

每个 `ET` 用例从独立新会话及未变更夹具开始，表内子例也各自复位。Overlay 目标 `320×180`、DPI `1`。矩形采用左／上含、右／下不含：下层 `A=[20,20,160,100)`，上层 `B=[80,20,180,100)`，`B` 的 RectMask2D 有效区 `[100,20,180,100)`，遮罩本身关 Raycast。`A`、`B` 为开启 `Click to Focus` 的普通 Image。按钮 `C=[200,20,260,60)`，导航可用，按钮图元本身命中，挂原有脚本 `onClick` 计数。可滚动分组的普通图元 `D=[20,120,100,160)` 在竖向 ScrollRect 内，阈值 `6 px` 且有滚动余量。默认 `first_selected=None`。点 `a=(90,40)` 在 B 原矩形内、有效区外；`b=(110,40)` 同时在 A 与 B 有效区；`c=(220,40)`；`d=(40,140)`；`z=(300,150)` 为空白。`A/B/C/D` 各有五种事件监听，默认每事件一行，接收者是独立活动脚本槽。以下 `E/X/K/G/L` 分别表示 Enter／Exit／Click／Gained／Lost，`O` 表示按钮原有动作，`!` 表示取消诊断（不是脚本回调）。每个输入边沿单独推进一步，`click(p)` 表示 `Down(p) → Up(p)`，不隐含 Move。表中未列出的回调均为 **0**。

需要先建立 Game 输入捕获的用例，在默认焦点为空的首帧执行 `click(z)`，两端使用相同步骤且期望零回调。ET-07③ 单独记录默认焦点首帧，并用表中的 `Down(a)` 建立首次 Game 输入捕获。

| 用例 | 输入或改动 | 严格有序结果与计数 |
| --- | --- | --- |
| ET-01 遮罩与重叠 | `Move(z), Move(a), Move(a), click(a), Move(b), click(b), Move(z), Down(z), Up(z)` | `A.E, A.G, A.K, A.X, B.E, A.L, B.G, B.K, B.X, B.L`。各节点五类各 `1`。变体在 `b` 上方放无绑定且可射线的挡板，`Move(b), click(b)` 对 A、B 均 `0`；关闭挡板 Raycast 后对同一点重开用例得到 `B.E, B.G, B.K`，各 `1`。 |
| ET-02 捕获与释放 | `Move(a), Down(a), Move(z), Move(a), Up(a)` | `A.E, A.X, A.E, A.G, A.K`，Enter `2`，Exit、Gained、Click 各 `1`。独立变体 `Move(b), Down(b), Move(z), Up(z)` 只得 `B.E, B.X` 各 `1`，Click `0`。 |
| ET-03 接管与失效 | ① `Move(d), Down(d), Move(40,134), Up(40,134)`；② `Move(a), Down(a),` 停用 A 并同步，`Up(a)`；③ 同②改为销毁 A | ① `D.E` 与 `ScrollCapture` 各 `1`，Click/Gained `0`，D 图元覆盖整个测试移动路径及滚动后的采样点。② `A.E, A.X` 各 `1`，失效取消 `1`，Click `0`。③ `A.E` 与失效取消各 `1`，Exit/Click `0`。 |
| ET-04 内建动作与焦点 | `Move(c), click(c), click(c), Enter Down, Enter Up, Move(b), click(b), Tab`。C 是唯一导航候选。 | `C.E, C.O, C.G, C.K, C.O, C.K, C.O, C.X, B.E, C.L, B.G, B.K, B.L, C.G`。C 原有动作 `3`、Trigger Click `2`、Gained `2`、Lost `1`；B 的 Enter、Gained、Click、Lost 各 `1`。 |
| ET-05 槽失效及顺序 | A 的 Click 列表为 `S1, S2, S3`。单次 `click(a)`，分别以 S2 被删、禁用、方法缺失、已故障、目标实体删除和槽均有效各跑一次；另测 S2 首次抛错。 | 每例 `A.E, A.G` 各 `1` 后，五种失效例均 `S1, S3` 各 `1`、S2 `0`；全有效依次 `S1,S2,S3` 各 `1`。抛错例 S2 尝试 `1`、成功 `0`，S3 仍成功 `1`。在失效会话再点一次验证 S1/S3 每次各 `1`，相同原因诊断仍 `1` 条。 |
| ET-06 保存／撤销／归档 | Inspector 在临时副本给 A 添加 Trigger，开 `Click to Focus`，加 S1/S3 并移动 S3 到 S1 前；撤销、重做该次移动；删除 S3 的槽再撤销；保存重开并 Cook。另一副本持久化 S3 缺失。另读旧 RON 和历史二进制。 | 编辑步骤回调 `0`。撤销移动得到 `S1,S3`，重做和撤销删槽后仍 `S3,S1`；保存重开与 Player Cook 版单次 `click(a)` 在 `A.E,A.G` 后 `S3,S1` 各 `1`。缺失副本保留原 ID，S1 `1`、S3 `0`；同名替换后 S3 仍 `0`。历史两版 Trigger 回调均 `0`，原有按钮照常 `1`。 |
| ET-07 会话门控 | ① `Move(a), click(a), Down(a), Focused(false), Up(a)`，重新捕获后新鲜 `click(a)`；② `Move(a), click(a), Down(a), Pause/Freeze, Up(a), Resume, Up(a)`；③ Editor 令默认焦点为 C，关闭 A 的 `Click to Focus`，先在 Edit 点／移动，再 Play 到首帧，`Down(a), Stop`，再 Play 到首帧。 | ① `A.E,A.G,A.K,A.X,A.L,A.E,A.G,A.K`，取消 `1`。② `A.E,A.G,A.K` 各 `1`、取消 `1`，Exit/Lost `0`，恢复后仍聚焦 A。③ 第一轮 `C.G,A.E,C.L` 各 `1`，第二轮 `C.G` `1`；Edit／Stop 的 Enter/Exit/Click/Gained/Lost 全 `0`。第二轮无残留悬停或按压，Stop 按 §3 核对编辑快照。默认 C 的首帧真值同时在 Player 启动验证。 |
| ET-08 同步时序 | `click(a)` 后，同一次活动布局同步中停用 A、把 B 的遮罩左界从 `100` 改为 `80`，使 B 接手最近指针位置。再同步两次，期间不发送 Pointer 或 Nav 输入。 | 初始 `A.E,A.G,A.K` 各 `1`。第一轮同步依次 `A.X,B.E,A.L` 各 `1`，普通节点 B 不参与焦点自动恢复；后两次同步均 `0`。 |

## 5. 证据与候选

- 主程序提供 Editor Game `--nographics --verify-canvas-event-trigger` 回放入口，Player 在既有 `--canvas-event-script`／`--headless-capture` 通道接入对应输入及事件报告。QA 负责可独立读取的输入夹具与真值，来自 §4 的明确序列。程序 trace 必须佐证实际路由（输入样本号、动作、命中、捕获取消）、脚本实际进入／完成回调以及内建动作计数，报告能区分 attempt／success／skip。双方交换格式为 JSON 行，每行含 `case`、`step`、`order`（步内从 0 起）、`kind`（`PointerEnter/PointerExit/PointerClick/FocusGained/FocusLost/BuiltInAction/Cancel`）、`source`（夹具名）、`slotId`、`method`、`result`、`reason`；无关字段为空。QA 先逐端对 §4 真值核验，再比较相同用例的有序事件及计数。Edit、Undo、Play/Stop、Editor Pause/Freeze 属 Editor 路径，其余可重放部分与 Player 对账。辅助诊断或宿主专属记录单独保留，不参与共享事件比较。
- Editor 作者走查使用同一候选的 Inspector 离屏实物，至少各留宽栏与 **200 px 内容栏**的可用、缺失绑定状态，检验 §1 与 ET-06 的真实作者操作。生产 Cook 源项目、归档和两端回放必须来自同一份输入。回归优先覆盖鼠标／导航按钮单次消费、ScrollRect、Canvas 遮罩命中及脚本槽生命周期。
- QA 在实现合入后使用同一主干 SHA 或同批（默认三个特性）的冻结 Release Editor／Player（生产 Cook 所需 CLI 同源），落在 `tmp/shared-release-candidates/<shortSha>/`。候选清单写完整提交、平台、逐件 SHA-256 和实物路径；存在符合输入条件的同版候选即复用。源码、固定证据清单按任务提交，运行报告、截图和日志放 `tmp/docs-artifacts/<任务ID>/`。回执记实际命令、退出码、用例判定、报告指纹和候选清单位置。所有运行、抓帧和作者走查用后台无头／离屏入口。
