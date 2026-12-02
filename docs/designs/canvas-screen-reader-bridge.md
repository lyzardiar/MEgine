# Canvas 读屏共享接口与离屏回放

适用于 Windows Player 窗口与 Editor Game Play 视口。行为依据为 [Canvas 读屏规格 §1～3](canvas-screen-reader.md) 与 [Canvas 焦点导航规格 §3～6](canvas-focus-navigation.md)。

## 宿主接线

1. 每个 Game 视图持有一个 `me_ui_bridge::CanvasA11y`。布局收敛后调用 `sync(&CanvasRuntime, &World, CanvasA11yHostState)`，以同一快照发布有序 AccessKit 节点、焦点和版本。Editor 将 `snapshot.attach_to(&mut update, game_parent)` 挂到既有 Game 节点，Player 挂到窗口根。宿主提供本轮的父节点和回退焦点。节点 ID 的高位由桥接层保留，可用 `CanvasA11ySnapshot::owns_id` 分流 Game 请求和外壳请求。边界已经是客户区物理像素，包含 Canvas 内容区偏移和 DPI 布局结果。保持祖先坐标系与客户区一致，窗口原点换算由适配器完成。
2. `Withdrawn` 撤下 Game 节点和焦点，用于 Stop、Game Edit、已移除视口及场景切换。 `FROZEN` 保留上一快照的节点属性并撤下动作，用于 Pause、Frame Debugger 和宿主模态。 `READABLE` 刷新节点并撤下动作，用于后台窗口或尚未拿到 Game 操作资格的视口。 `OPERABLE` 发布动作与当前可导航的 Game 焦点。各活动状态都有 `publish_focus` 字段，窗口后台必须传 `false`。门控变化时立即同步，恢复时先刷新布局。实际运行的场景内模态区域另由桥接层过滤。
3. 将 `a11y.gate()` 的克隆交给原生动作处理器。为原生请求分配唯一 `u64`，经 `gate.prepare(id, request)` 得到不透明的 `CanvasA11yRequest` 再发给窗口事件循环。主线程通过 `a11y.dispatch(runtime, world, request)` 重验并消费，返回无载荷结果。换运行会话、撤树、视口切换、冻结和失焦都使既有队列项失效。
4. 在既有指针、滚轮和场景布局处理之后，将 `CanvasRuntime::route_nav_input` 替换为 `route_nav_input_with_a11y(world, input, |runtime, world, physical| { ... })`。在回调内按最新宿主门控调用 `sync` 并派发本帧队列。这个位置在键盘、手柄和 IME 之后、滑条帧末合并之前，保留同节点确认去重、IME 优先和滑条单次值变。Editor 若 `physical.canvas_cancel == Some(CanvasCancelSource::Escape)`，本帧回调按已失去 Game 操作资格处理。需要验证语义动作先成功时，可在指针或导航消费前先派发，之后仍要完成一次正常导航帧。
5. 帧末再次同步并提交原生树。AccessKit 适配器按宿主激活、停用和窗口焦点生命周期工作。离屏宿主通过同一入口显式发布快照和动作。Debug 构建所需的 `accesskit` 依赖已沿用工作区版本，`Cargo.lock` 由主程序合流更新。

Editor 的 Game 锚点使用实际内容槽的客户区物理矩形。Pixel Perfect Overlay 的裁后矩形按客户区像素边界发布，保持正面积的亚像素范围。纹理 Alpha 遮罩复用同一组驻留采样器、阈值、矩形裁剪和失效判定，以客户区像素中心测量语义边界。离屏回放的 `SetViewport.size`、`content_origin_px` 均为物理像素，`client_origin_px` 模拟客户区在屏幕上的原点，后者只加到规范化报告一次。

## RON 扩展

两端使用 `canvas_replay::load_a11y_event_script` 或 `parse_a11y_event_script`。现有 `Key`、`Text`、`ImePreedit`、`Resize`、指针和手柄事件保持原语法。外层每项是一帧，`Frame([...])` 组织同帧事件。先将帧的 `input` 交给宿主本身的离屏输入路由，再在上述回调中用一个跨帧保留的 `CanvasA11yReplay` 实例调用 `apply(a11y, runtime, world, host_state, frame.accessibility)`。

```ron
[
    A11y(Queue(1, Label("开始"), Click)),
    Frame([Key(Enter), A11y(Dispatch)]),
    Frame([A11y(Resubmit(1)), A11y(Dispatch)]),
    Frame([A11y(Queue(2, Label("音量"), SetNumber(99.0))), A11y(Dispatch)]),
    Frame([A11y(Queue(3, Label("昵称"), Focus)), A11y(Dispatch)]),
    Frame([A11y(Queue(4, Label("昵称"), SetText("阿青"))), A11y(Dispatch)]),
]
```

- `Queue(request_id, selector, action)` 走与原生适配器相同的门禁。定位器有唯一发布名称 `Label("…")`、从零开始的阅读序 `Index(n)`、规范化报告中的 `Id(n)`。动作有 `Focus`、`Click`、`Increment`、`Decrement`、`SetNumber(value)` 和 `SetText("…")`。
- `Resubmit(request_id)` 重投同一个已签发队列项，保留原请求资格及一次性消费状态。 `Dispatch` 在当前帧按 FIFO 派发全部排队项。没有 `Dispatch` 的帧保留队列。离屏宿主按真实 Game 生命周期设置本帧门控。
- 调用 `finish_frame(snapshot, runtime)` 采集可序列化报告。 `nodes` 为阅读序，`bounds` 为 `[x, y, width, height]`，按 0.0001 物理像素归一化并保留正面积，`focus` 使用报告本地 ID。 `events` 是运行会话内的真实累计点击、滑条值变、开关值变、文本值变和提交计数。 `receipts` 只记录本帧请求号、阶段及结果。密码节点只有角色、标签、范围与可用动作。正式验收的 JSON 产物写入 `tmp/docs-artifacts/`。

需要覆盖抢先确认时，在 `PlayerReplay(frames: [...])` 或 `EditorReplay(frames: [...])` 的帧中用 `before_input` 放入仅含 `A11y` 的 RON 帧，用 `input` 放入正常输入帧。`host` 里的视口与生命周期操作先于两个阶段。Player 生命周期示例在 `crates/me-player/tests/replays/canvas-screen-reader-window.ron`。Editor 回放在窗口重获焦点后以 `Capture(true)` 恢复 Game 操作资格，打开新场景后以 `Play` 进入新会话。

从仓库根目录运行候选的无窗口入口：

```powershell
$scene = 'assets/canvas-screen-reader/scenes/Main.mscene.ron'
$proof = 'tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_06544e33'
$script = "$proof/smoke.ron"
New-Item -ItemType Directory -Force $proof | Out-Null
@'
[
  Frame([A11y(Queue(1, Index(0), Click)), A11y(Dispatch), A11y(Resubmit(1)), A11y(Dispatch)]),
  Frame([A11y(Queue(2, Index(0), Click)), Key(Enter), A11y(Dispatch)]),
  Frame([A11y(Queue(3, Index(2), SetNumber(99.0))), A11y(Dispatch)]),
]
'@ | Set-Content -Encoding utf8 $script
& $editor --nographics --mscene $scene --width 640 --height 360 --canvas-screen-reader-script $script --canvas-screen-reader-report "$proof/editor.json"
& $player --nographics --project . --scene $scene --width 640 --height 360 --canvas-screen-reader-script $script --canvas-screen-reader-report "$proof/player.json"
```

`$editor` 和 `$player` 为同源候选程序的路径。示例预期四帧累计点击为 `0 → 1 → 2 → 2`，初始昵称裁剪后高 `24 px`，末帧音量钳位到 `10`。完整 SR-01～06 使用共享夹具真值和对应宿主驱动。

Editor 和 Player 命令均可加 `--canvas-screen-reader-evidence`，每帧额外记录 `evidence`。`tree_update` 是原生宿主交给 AccessKit 的完整 `TreeUpdate`，保留原始 ID、焦点和客户区物理矩形。Editor 使用 Game 分支，Player 使用原生窗口根。`tree_diff` 按原始 ID 记录相邻两帧新增或变化的节点、撤销的 ID 以及前后焦点，首帧为 `null`。`viewport` 记录客户区内容槽、渲染目标尺寸和 DPI。`client_origin_px` 记录回放的屏幕原点，原始树使用客户区坐标。`callbacks` 按派发顺序记录实际触发的按钮、滑条、开关及输入框绑定事件与载荷。密码事件只有实体、类别和事件次数，树、差分和请求回执也省略密码载荷。默认版本 1 报告可直接交给原对账器。
