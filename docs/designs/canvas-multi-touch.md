# Canvas 多点触控｜独立指针路由

任务 `task_f82897cd`。Editor Game、原生 Player（含 Android）、Web Player 共用 Canvas 的布局、命中和控件路由。触点状态属于运行会话。场景、Prefab、Inspector 和现有脚本绑定格式沿用原有契约。

## 1. 宿主输入与触点身份

- 适配器将平台事件归一为 `Down`、`Move`、`Up`、`Cancel`，携带窗口、来源设备、原始触点 ID、本次接触代际、位置和宿主入队序号。同批触点按宿主提供的顺序依次入队，序号决定处理顺序。时间戳可相同。按下、释放、取消和宿主变化之间禁止合并事件。
- 现有 `CanvasPointerSample` 的鼠标 ID `0` 固定保留。每次触摸 Down 为当前接触分配独立的正整数 `pointer_id`。同一运行会话内单调分配，范围为 `1..=2^53-1`，可由现有脚本 `number` 精确表示。分配器耗尽时拒绝新接触并诊断，禁止回绕。触摸和其他非鼠标来源必须使用互斥的内部 ID。接触在 Down 时归属窗口和视图，后续采样沿原归属路由。
- 原始 ID 的活动映射以窗口、设备和原始 ID 为键。接触结束后释放映射、控件状态和宿主捕获，原始 ID 可在下一次 Down 复用。排队样本在入队时绑定代际，消费时丢弃旧代际、孤立 Move／Up／Cancel 及活动接触的重复 Down。合法新接触必须由平台提供新 Down。适配器不得在异步回调或消费队列时用当前映射补查旧样本。平台缺少代际时，以到达适配器时的 Down 和终止边沿划定生命周期。
- 只有在有效、接受运行输入的视图内容槽内 Down 才能开启该视图的触摸路由。槽内空白也建立接触记录，后续移动可重算命中，只有新的 Down 能建立按压。槽外起始的接触进入槽内时仍归宿主原路径。Editor 沿用 Game 的 Play／Pause／冻结门控，首次槽内 Down 可取得 Game 宿主焦点。Game 外的触摸沿编辑器原路径处理，触发宿主焦点转移时按 §3.3 清理。
- 原生端使用触摸事件的设备、ID 和物理位置。Web 使用 `pointerType=touch`、有符号 DOM `pointerId` 原值和客户端坐标，在 Down 时为该接触申请浏览器指针捕获。`pointercancel` 或活动接触的 `lostpointercapture` 映射为单指 Cancel。正常 Up 后产生的 `lostpointercapture` 按已终止样本处理。Web 失焦或页面隐藏走宿主批量取消。
- 触摸可复用内部 `PointerAction::Press(Left)`／`Release(Left)` 表示接触边沿。它们始终携带触摸来源和非零 ID，禁止写入鼠标光标、滚轮、左右键状态或游戏 `Mouse(Left)` 动作。宿主只过滤可明确归因于触摸的合成鼠标边沿。来源不明时在平台适配层择一订阅，禁止用坐标或时间邻近规则吞掉真实鼠标。真实鼠标与所有触点可并行；鼠标按钮、悬停、右键、滚轮、Tooltip 和 EventTrigger 指针事件沿用原行为。
- Android 已有单主指兼容契约的旧模式和旧回放保留原义。宿主启用独立路由后，全部触点直接进入 Canvas，并停止把主指注入 Canvas 鼠标路径。继续保留 Android 原始触点输入、DPI 防抖与取消收尾。一份平台触摸流每次只选择一个 Canvas 入口。 [Android Player §3.2.2](android-player-build.md)

宿主适配接在 Editor `game_input.rs`、原生 Player `native_canvas.rs`／`canvas.rs` 和 Web `runner/hooks.rs`。触点、捕获和焦点仲裁接在 `me-ui-bridge` 的 `canvas_input.rs` 与 `canvas_pointer.rs`。回放在宿主归一化队列边界注入，再进入相同的 `CanvasRuntime`。

## 2. 位置、即时命中与捕获坐标

1. 输入统一到左上原点的窗口物理像素 `P`。逻辑坐标乘事件对应的 DPI（winit 已给物理像素时直接使用）。Web 用 `(client − canvasClientRect.min) / canvasClientRect.size` 得到未裁切比例，再映射到该 Canvas 宿主物理矩形。禁止对该比值再乘一次 DPR。
2. 以实际 Game 内容槽 `S` 和最终目标纹理尺寸 `T` 求 `targetPx = (P − S.min) / S.size × T`。新按下和即时命中使用左上含、右下不含的槽边界。槽外点可传给同一视图内的捕获对象，坐标保持未裁切值。Camera／World 的即时命中还需落在实际相机可见矩形，Overlay 覆盖整个内容槽。节点使用已有 `hit_test_detail`／`window_to_local`、绘制逆序和 Clip、Raycast、CanvasGroup、Modal 规则。见 [Canvas 渲染模式与输入 §2.2～4](canvas-render-modes-and-input.md#22-坐标与-dpi)。
3. 新样本单独算即时 Hit。事件同时保留命中叶节点、捕获接收者和实际接收者。`point`／`previous_point` 在同一个接收者和同一当前布局版本上求值，允许捕获拖出节点或 Clip 后继续得到局部坐标。上一点仅取该触点上一次接收的有效位置。首个采样的上一点为空。相机射线无解时局部点为空，禁止沿用旧点或用零点驱动控件。
4. 槽、DPI、渲染倍率或布局变更与输入在同一顺序流提交。有效且身份不变的视图保留捕获，用新几何重新投影当前与上一位置。几何变更本身无 Move 和拖拽增量。视图身份或相机所有者变更、目标零尺寸及投影整体失效按 §3.3 取消受影响路由。非法 Down 不入路由；非有限的 Move 丢弃；无有效坐标的 Up 可送达仍存活的捕获者做清理，但点击／投放资格为空。

## 3. 接触状态、共享控件与终止规则

### 3.1 单次接触

| 输入 | 状态变化与副作用 |
| --- | --- |
| Down | 记录本触点按下叶、控件、根、实体代际、按下位置及拖拽候选。用现有接收链选择 Button、Slider、ScrollRect、拖放等接收者。可捕获者最多一个。阻挡命中仍可消费该触点。 |
| Move | 更新本触点即时命中和前后点。捕获期间持续给捕获者路由，当前命中的其他控件不取得按压或捕获。拖拽和滚动按现有阈值、轴向及控件优先级竞争，仅在本触点上接管。触摸 ScrollRect 阈值按原 Android 规则乘 `max(1, DPI)`，在窗口物理像素中比较。开始拖拽只发生一次。接管若取消子控件按压，应记录子控件取消，接触继续。 |
| Up | 用释放位置重新命中，把边沿交给仍有效的捕获者或原按压接收者。正常拖拽交给既有 Drop／End 链。轻点只有原按压目标在相同视图、Canvas 根和实体代际下确认资格才激活。允许移出再移回完成普通 Button 点击。跨控件释放、拖拽接管或失效后释放均无补点。清除该触点全部接收、视觉、消费和捕获状态。 |
| Cancel | 清理该触点且只执行一次取消收尾。无 Up、Click、Drop 或正常 DragEnd。活动拖放执行原 DragCancel 规则，Slider 恢复本指独占手势前的值，ScrollRect 保留已提交偏移并停止该惯性。释放宿主捕获。 |

### 3.2 同一控件与游戏输入

- 独立触点可同时按住不同节点。普通 Button 允许多指同按，分别判定点击。按压样式按仍合格的指针集合计算，单指终止只移除自己的贡献。触点结束无悬停残留，Tooltip 仍由真实鼠标驱动。
- Canvas 捕获与宿主指针捕获各自校验。Canvas 显式捕获请求须引用当前视图的活动接触和有效接收者，已有捕获只接受既有控件仲裁发起的接管。拒绝过期 ID、跨视图请求和其他接收者夺取。显式释放 Canvas 捕获时终止本次按压资格，宿主继续跟踪该物理接触直到结束。
- 同一个 Slider、Scrollbar、ScrollRect 运动通道、可拖拽源和弹层选择手势只允许一个写入者。首个依既有控件规则取得操作权的指针获锁。其他触点仍有即时命中和消费结果，禁止改值、夺取捕获、生成同控件点击或在原持有者结束后自动接管。待下一次 Down 才能争用。同一弹层仍按既有 Modal 规则拦截背景。不同控件间仍可并行；回退只写回本指持锁的资源。回收视图时锁和惯性按现有控件清理路径释放。
- 游戏输入消费按接触结算。Canvas 在 Down 消费的接触，其后续边沿留在该接触的 UI 所属路径，即使中途取消或滑出。Down 已交给游戏的接触不因移入控件而取得 Canvas 按压。该接触取消时向其原属的游戏输入发布取消边沿。单指消费不改变其他接触和真实鼠标的输入结果。

### 3.3 失效、窗口失焦与顺序

- 每次布局提交、结构／可交互状态变化后以及路由样本前重验活动接收者。节点禁用、销毁、不可交互、完全被 Clip 裁掉、被 Modal 排除、换根、虚拟列表行换绑等按现有失效链处理。只取消受影响接触。当前手指离开热区本身保留捕获。控件已销毁时只清理路由和诊断，禁止回调已销毁的对象。
- 接收者失效时触点进入抑制，清除控件捕获和按压，保留宿主接触记录及原消费归属至物理 Up／Cancel。后续采样不能重命中并建立按压，恢复同名节点或同一实体也不能挽回本次按压。物理终止完成后回收原始 ID。
- 单指系统 Cancel 只结束该接触。窗口 FocusLost／挂起、视图退出、Editor Stop／Pause／切离 Game／冻结按范围取消全部受影响指针（含鼠标），随后按现有宿主收尾清理共享焦点、IME、导航提交锁和未发布的输入边沿。窗口恢复后等待新 Down。批量取消按原 Down 入队顺序派发；同一个结束请求只能产生一次终止。布局或宿主边界产生的取消先于下一输入事件；回调引起的变更在下一次边界处理，禁止重入当前派发。
- 保留现有取消原因 `ReceiverInvalid`、`RowIdentityStale`、`CanvasInvalid`、`ViewChanged` 等。宿主取消用 `Host`，诊断再标记 `TouchCancelled`、`FocusLost` 等来源，供回放区分。暂停、销毁和拖放收尾沿用各功能的脚本生命周期约束。

## 4. 焦点仲裁

- 每视图一个 Canvas 焦点及一个文本编辑／IME 会话。第一根获准进入该视图的触点在 Down 时领到该轮焦点资格，即使它落在空白。该轮从活动触点数由零变为一开始，至全部终止为止。其余触点可命中、拖拽、提交合格的控件动作。它们不清焦、不取焦、不变更输入框光标或选区，不打开第二个 IME。第一指结束或取消后，本轮剩余触点不得晋升。
- 有资格的触点沿单指控件规则提交焦点。具备同一输入框编辑资格时可开始选区拖动；有效轻点在控件确认时提交焦点；取消不补发焦点提交。仅因接触取消时保留已提交焦点，焦点实体失效和窗口失焦继续走原失效恢复或清理链。触点资格与焦点状态分别回收。
- 真鼠标和键盘／手柄导航沿原规则参与仲裁。该轮触点资格开始后，若真鼠标提交焦点操作（含清焦或重新确认同一焦点），或键盘／手柄提交导航焦点变更，则收回本轮触摸焦点资格，防止随后抬指覆盖新焦点。真实鼠标悬停和未提交的导航输入不影响资格。焦点和 IME 只在提交焦点操作、焦点失效或宿主清理时变化。导航提交锁继续按现有导航协议运行，单指取消不得重置其他输入源的提交锁。

[Canvas 焦点导航](canvas-focus-navigation.md) · [Canvas 拖放](canvas-drag-drop.md) · [Canvas EventTrigger](canvas-event-trigger-round3.md)

## 5. 无头回放与验收

### 5.1 固定夹具和注入协议

每个用例从干净运行会话和无焦点开始。用同一 Overlay 根、同一组节点和相同动作配置，在 Editor Game 和 Player 共用输入路径运行。夹具根无默认选中且尺寸等于目标纹理，节点无旋转且用左上 pivot。坐标表为目标像素左上原点的 `[x,y,w,h]`。局部坐标 Y 向上，左上 pivot 对应局部 `[0,0]`。

| 节点 | 目标像素矩形 | 控件 |
| --- | --- | --- |
| A | `[80,80,80,80]` | Button + UiDragSource，拖拽阈值 6 物理像素（跨区步远大于阈值），无匹配 DropZone |
| B | `[480,80,80,80]` | Button |
| I | `[80,240,120,80]` | 可编辑 InputField |
| J | `[480,240,120,80]` | 可编辑 InputField |
| L | `[280,240,160,80]` | 水平 Slider，连续 0～1，初值 0.5 |

- `viewport` 为 `[DPI,S.x,S.y,S.w,S.h,T.w,T.h]`，槽为窗口物理像素。文字框无占位遮挡，按钮点击计数互相独立。所有控件空白图形均按现有矩形命中规则配置。
- `input` 的每个数组元素占一个输入边界，从 1 编号。一例的所有边界可在一次输入 flush 内处理，输入间按顺序提交布局与事件。触摸行是 `[down|move|up|cancel, rawId, generation, x, y]`（取消可省略坐标），鼠标行为 `[mouseDown|mouseMove|mouseUp,x,y]`，坐标均为宿主逻辑像素。`disable`／`enable` 提交指定节点全部可交互组件的状态；`blur`／`focus` 为宿主边界；`view` 提交第 2 节的几何输入。注入时使用宿主归一化队列及场景事务。`generation` 是采样入队时的代际，允许注入旧代际测试队列隔离。Down 以真实适配器分配 ID，报告映射到 `rawId.generation`。鼠标固定映射为 `m` 并断言实际 ID 为 0。
- `expect` 是逐步规范化路由记录 `[step,phase,pointer,hit,receiver,detail?]`，逐行逐序比较。Up 记录的是边沿接收事实，后列 End／Click 是该边沿的派生结论。报告排序不改变正式控件回调次序。普通 hover、Enter／Exit 和 InputField 激活用专项断言读取，不写入这组路由记录。`null` 表示无命中／接收。取消记录以失效边界为 step，Hit 为空，receiver 记旧接收者。`deny` 表示当前命中控件已被别的指针占用，只记录 DOWN 拒绝，后续终止清理时无控件事件。未列出的行不得发生。
- `checks` 是采样提交后的状态断言。键和取值见 §5.3。每例末尾断言触点映射、捕获、写锁和抑制记录均为零。鼠标的 hover 和已正常提交的单视图焦点可持续存在。

```json
{
  "version": 1,
  "viewport": [2,100,50,400,200,800,400],
  "cases": [
    {
      "id": "CMT-01",
      "input": [["down",7,1,80,50],["down",9,1,180,50],["move",7,1,180,50],["move",7,1,260,50],["up",7,1,180,50],["up",9,1,180,50]],
      "expect": [[1,"down","7.1","A","A"],[2,"down","9.1","B","B"],[3,"move","7.1","B","A"],[3,"begin","7.1","B","A"],[3,"drag","7.1","B","A"],[4,"move","7.1",null,"A"],[4,"drag","7.1",null,"A"],[5,"up","7.1","B","A"],[5,"end","7.1","B","A","RejectedNoTarget"],[6,"up","9.1","B","B"],[6,"click","9.1","B","B"]],
      "checks": [[3,"points","7.1",[520,100],[440,-20],[40,-20]],[3,"pressed","B",true],[5,"pressed","B",true]]
    },
    {
      "id": "CMT-02",
      "input": [["down",7,1,80,50],["down",9,1,180,50],["move",7,1,180,50],["cancel",7,1],["cancel",7,1],["up",7,1,180,50],["up",9,1,180,50]],
      "expect": [[1,"down","7.1","A","A"],[2,"down","9.1","B","B"],[3,"move","7.1","B","A"],[3,"begin","7.1","B","A"],[3,"drag","7.1","B","A"],[4,"cancel","7.1",null,"A","Host/TouchCancelled"],[4,"dragCancel","7.1",null,"A"],[7,"up","9.1","B","B"],[7,"click","9.1","B","B"]],
      "checks": [[4,"captured","9.1","B"]]
    },
    {
      "id": "CMT-03",
      "input": [["down",7,1,80,50],["down",9,1,180,50],["disable","A"],["enable","A"],["move",7,1,180,50],["up",7,1,80,50],["up",9,1,180,50]],
      "expect": [[1,"down","7.1","A","A"],[2,"down","9.1","B","B"],[3,"cancel","7.1",null,"A","ReceiverInvalid"],[7,"up","9.1","B","B"],[7,"click","9.1","B","B"]],
      "checks": [[3,"suppressed","7.1",true],[4,"suppressed","7.1",true],[5,"captured","9.1","B"]]
    },
    {
      "id": "CMT-04",
      "input": [["down",9,1,180,50],["down",7,1,80,50],["mouseDown",180,50],["blur"],["up",7,1,80,50],["focus"],["up",9,1,180,50],["mouseUp",180,50],["down",7,2,180,50],["up",7,2,180,50]],
      "expect": [[1,"down","9.1","B","B"],[2,"down","7.1","A","A"],[3,"down","m","B","B"],[4,"cancel","9.1",null,"B","Host/FocusLost"],[4,"cancel","7.1",null,"A","Host/FocusLost"],[4,"cancel","m",null,"B","Host/FocusLost"],[9,"down","7.2","B","B"],[10,"up","7.2","B","B"],[10,"click","7.2","B","B"]],
      "checks": [[4,"focused",null],[4,"ime",false],[4,"pressed","B",false]]
    },
    {
      "id": "CMT-05",
      "input": [["down",7,1,80,50],["cancel",7,1],["down",7,2,180,50],["move",7,1,80,50],["cancel",7,1],["up",7,1,80,50],["down",7,2,80,50],["up",7,2,180,50],["down",7,3,80,50],["up",7,3,80,50]],
      "expect": [[1,"down","7.1","A","A"],[2,"cancel","7.1",null,"A","Host/TouchCancelled"],[3,"down","7.2","B","B"],[8,"up","7.2","B","B"],[8,"click","7.2","B","B"],[9,"down","7.3","A","A"],[10,"up","7.3","A","A"],[10,"click","7.3","A","A"]],
      "checks": [[7,"captured","7.2","B"],[10,"distinctIds","7.1","7.2","7.3"]]
    },
    {
      "id": "CMT-06",
      "input": [["mouseMove",180,50],["mouseDown",180,50],["mouseMove",210,50],["mouseMove",180,50],["mouseUp",180,50],["down",7,1,180,50],["up",7,1,180,50],["mouseDown",180,50],["mouseMove",210,50],["mouseUp",210,50]],
      "expect": [[2,"down","m","B","B"],[3,"move","m",null,"B"],[4,"move","m","B","B"],[5,"up","m","B","B"],[5,"click","m","B","B"],[6,"down","7.1","B","B"],[7,"up","7.1","B","B"],[7,"click","7.1","B","B"],[8,"down","m","B","B"],[9,"move","m",null,"B"],[10,"up","m",null,"B"]],
      "checks": [[1,"mouseHover","B"],[5,"mouseHover","B"],[7,"mouseEdges",0],[7,"mouseHover","B"],[10,"mouseHover",null]]
    },
    {
      "id": "CMT-07",
      "input": [["down",7,1,180,50],["view",2,120,60,400,200,800,400],["move",7,1,182,52],["up",7,1,182,52],["down",9,1,260,50],["move",9,1,182,52],["up",9,1,182,52]],
      "expect": [[1,"down","7.1","B","B"],[3,"move","7.1","B","B"],[4,"up","7.1","B","B"],[4,"click","7.1","B","B"]],
      "checks": [[3,"points","7.1",[488,88],[8,-8],[0,0]]]
    },
    {
      "id": "CMT-08",
      "input": [["down",7,1,80,90],["down",9,1,180,90],["cancel",7,1],["up",9,1,180,90],["down",9,2,180,90],["up",9,2,180,90],["down",7,2,80,90],["mouseDown",180,90],["mouseUp",180,90],["up",7,2,80,90],["blur"]],
      "expect": [[1,"down","7.1","I","I"],[2,"down","9.1","J","J"],[3,"cancel","7.1",null,"I","Host/TouchCancelled"],[4,"up","9.1","J","J"],[5,"down","9.2","J","J"],[6,"up","9.2","J","J"],[7,"down","7.2","I","I"],[8,"down","m","J","J"],[9,"up","m","J","J"],[10,"up","7.2","I","I"]],
      "checks": [[4,"focused",null],[4,"ime",false],[6,"focused","J"],[6,"ime",true],[9,"focused","J"],[10,"focused","J"],[10,"ime",true],[11,"focused",null],[11,"ime",false]]
    },
    {
      "id": "CMT-09",
      "input": [["down",7,1,180,50],["down",9,1,180,50],["cancel",7,1],["up",9,1,180,50]],
      "expect": [[1,"down","7.1","B","B"],[2,"down","9.1","B","B"],[3,"cancel","7.1",null,"B","Host/TouchCancelled"],[4,"up","9.1","B","B"],[4,"click","9.1","B","B"]],
      "checks": [[3,"pressed","B",true],[4,"pressed","B",false]]
    },
    {
      "id": "CMT-10",
      "input": [["down",7,1,140,90],["down",9,1,150,90],["move",7,1,145,90],["cancel",7,1],["move",9,1,150,90],["up",9,1,150,90]],
      "expect": [[1,"down","7.1","L","L"],[2,"deny","9.1","L",null,"Busy"],[3,"move","7.1","L","L"],[4,"cancel","7.1",null,"L","Host/TouchCancelled"]],
      "checks": [[2,"writer","L","7.1"],[3,"slider","L",0.625],[4,"slider","L",0.5],[5,"writer","L",null],[6,"slider","L",0.5]]
    }
  ]
}
```

### 5.2 提取与运行入口

从仓库根目录提取 JSON，使用同一文件注入各宿主。PowerShell 7 可直接执行下面的提取命令。

```powershell
$out = 'tmp/docs-artifacts/canvas-multi-touch'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$spec = Get-Content -Raw -Encoding utf8 docs/designs/canvas-multi-touch.md
$block = [regex]::Match($spec, '(?ms)^```json\r?\n(.*?)^\x60\x60\x60\s*$')
if (!$block.Success) { throw 'CMT fixture missing' }
$fixture = $block.Groups[1].Value
$parsed = $fixture | ConvertFrom-Json -ErrorAction Stop
if ($parsed.version -ne 1 -or $parsed.cases.Count -ne 10) { throw 'CMT fixture header mismatch' }
$fixture | Set-Content -Encoding utf8NoBOM -LiteralPath "$out/fixture.json"
```

实现后提供共享回放测试 `cargo test -p me-ui-bridge --test canvas_multi_touch_replay`。程序验收入口为 Editor `--nographics --verify-canvas-multi-touch <fixture.json> <报告目录>` 和 Player `--verify-canvas-multi-touch <fixture.json> <报告目录>`，Player 入口直接执行无窗口路径。Android／Web 适配器在无头用同一输入与断言，Web 另测 CSS 坐标、浏览器指针捕获终止和真实鼠标来源过滤。入口用生产适配器、队列及控件路由。旧 `--canvas-event-script` 入口仍可回放 CMT-06 的鼠标子序列，触摸夹具使用新入口。

CMT-06 的旧入口使用 `800×400` 的满窗口 Player Overlay 夹具，窗口物理坐标与目标像素相同。依次执行以下 RON 事件，仅 B 点击一次。

```ron
[
  Move(520,100), Press(520,100), Move(640,100), Move(520,100), Release(520,100),
  Press(520,100), Move(640,100), Release(640,100),
]
```

### 5.3 验收判定

| 用例 | 必须观察到的行为 |
| --- | --- |
| CMT-01 | A 的捕获跨过 B 和视图边缘，A 接收拖拽，B 的按压维持到自己的 Up，只有 B 点击一次。 |
| CMT-02 | 单指系统取消只结束 A 的拖拽。重复取消和迟到抬起无派发，B 保持捕获并点击。 |
| CMT-03 | 禁用 A 的布局提交立即终止 A 的旧按压，恢复及后续移动均不接管。B 保持捕获并点击。 |
| CMT-04 | 焦点丢失依 Down 顺序取消两指和真实鼠标。迟到 Up 无提交，恢复后新接触可点击。 |
| CMT-05 | 回收原始 ID 三次，内部 ID 各异，丢弃旧代际三个边沿和重复 Down。 |
| CMT-06 | 真鼠标保持移出移回一次点击、框外释放零点击。单指触摸一次点击且不合成鼠标边沿。 |
| CMT-07 | 同视图槽变更不撤销捕获，上一点和当前点用同一新几何。右边界 Down 被拒绝。 |
| CMT-08 | 第一指取消后第二指不晋升。下一轮可取得唯一 IME。真实鼠标提交的输入框焦点不会被触摸晚到的 Up 覆盖。窗口失焦后清理已建立的焦点和 IME。 |
| CMT-09 | 同按钮两指按住时取消一指，按压样式仍由另一指维持。 |
| CMT-10 | 同滑杆仅一指写入，取消恢复值且旧副指不接管。夹具滑杆有效行程等于矩形宽度，值误差上限 `1e-4`。 |

`points` 比较目标点、接收者局部点、上一接收者局部点，误差均不超过 `1e-4`。 `pressed` 读控件按压样式状态，`captured` 读实际捕获者，`suppressed` 读等待物理终止记录，`focused`、`ime` 读逻辑焦点和 IME 请求。 `mouseEdges` 统计从本次触摸 Down 至当前边界产生的鼠标边沿，`mouseHover` 读真实鼠标悬停，`distinctIds` 检查对应生命期的非零内部 ID，`writer` 和 `slider` 读操作权与提交值。

录制每个边界的输入序号、触点代际、匹配到的实际内部 ID、即时 Hit、接收者、捕获、消费、坐标、取消原因、焦点及状态变化。跨宿主比较使用夹具名字和标准化指针引用。用事件计数和控件状态双重核对 Click／Drag／Cancel，无隐式鼠标事件或残留按压。报告记录候选提交、命令、退出码、CMT 通过／失败数，原始产物写入 `tmp/docs-artifacts/canvas-multi-touch/`。
