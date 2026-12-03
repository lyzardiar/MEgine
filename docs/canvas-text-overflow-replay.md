# Canvas 文本溢出逐帧回放

Editor Game 和原生 Player 共用 `CanvasTextOverflowReplay` RON 输入及 JSON 报告。用同一项目、场景与脚本分别运行 `320×180` 和 `640×360`。场景的 Canvas Scaler 以 `320×180` 为参考，脚本以该尺寸的左上坐标编写。字体、图标、颜色及用例真值见[策划规格 §4](designs/canvas-text-overflow.md)和[走查规格 §2](designs/canvas-text-overflow-ue.md)。

## 命令

在仓库根目录执行。`$editor`、`$player`、`$project` 和 `$scene` 分别是候选程序、夹具工程和工程内场景路径。单次启动从该场景重置，使用同一个 `$input`。`crew-build` 仍使用调用方的当前目录和环境。

```powershell
$root = 'tmp/docs-artifacts/canvas-text-overflow'
$input = "$root/input.ron"
foreach ($width in 320, 640) {
    $height = $width * 9 / 16
    $size = "${width}x${height}"
    crew-build -- $editor --nographics --verify-canvas-text-overflow "$root/editor-$size" --project $project --scene $scene --canvas-event-script $input --width $width --height $height
    crew-build -- $player --headless-capture "$root/player-$size/final.png" --project $project --scene $scene --canvas-event-script $input --canvas-text-overflow-report "$root/player-$size/frames.json" --width $width --height $height
}
```

Editor 默认读取 `$root/input.ron`，默认写到 `$root/editor-<宽>x<高>/frames.json`，缺省尺寸为 `320×180`。Player 用 `--canvas-event-script` 识别回放，报告路径默认为 `$root/player-<宽>x<高>/frames.json`。报告回放从场景初态直接开始，由每个脚本帧驱动一步固定更新。Player 的 `final.png` 取最后一个报告帧的同一份读回。两端都可将每个用例单独放入 `$root` 下的子目录。

## 输入

每帧必须有唯一、非空的 `id`。`before` 按列出的顺序写运行态组件，直到本次 Play 会话结束。`Mode("实体", Ellipsis)` 支持 `Legacy`、`Clip` 和 `Ellipsis`，`Size("实体", 宽, 高)` 写 `RectTransform.size_delta`，固定像素测试框应使用点锚。`Sprite("实体", "key", (path: "assets/missing.png"))` 改换采样引用，保留布局宽高与 `alt`。恢复时可提供原引用的 `guid`、`path` 和 `slice_id`。名称需要在场景中唯一。

`input` 复用 Canvas 回放的事件列表写法，支持 `Move`、`Press`、`Release`、`Wheel`、`StepMs`。事件按列出的顺序送给宿主。帧内先应用 `before`，再投影输入点、路由输入、执行固定更新、准备生产 Canvas 并离屏读回。缺省事件坐标是 `320×180` 逻辑点。设置 `input_local: Some("实体")` 后，该帧指针及滚轮位置使用实体矩形左上的局部偏移，经输入前的 Canvas 投影转到宿主坐标。

`texts` 指定布局观察对象，`semantics` 可指定用该对象作标签的控件。`points` 接受 `Logical(x, y)` 或 `Local("实体", x, y)`。像素和命中探针使用绘制帧投影，图内像素按目标坐标向下取整。未配置像素探针的帧自动保存生产 PNG，其余帧可用 `capture: true` 额外保存 PNG。`before`、`input`、`input_local`、`texts`、`semantics`、`points` 与 `capture` 均可省略。

以下实例保存为 `$root/input.ron`。夹具中的 `ClaimText`、`ClaimButton` 分别是 TO-05 文本框和采用该文本作名称的无副作用控件。

```ron
CanvasTextOverflowReplay(frames: [
    (id: "TO-07-press", before: [Mode("ClaimText", Ellipsis), Size("ClaimText", 56, 24)],
        input: "[Press(77,52)]", texts: ["ClaimText"], semantics: ["ClaimButton"], capture: true,
        points: [(id: "coin-edge", at: Logical(71,47)), (id: "coin-hole", at: Logical(77,52))]),
    (id: "TO-07-shrink", before: [Size("ClaimText", 18, 24)],
        texts: ["ClaimText"], semantics: ["ClaimButton"], capture: true,
        points: [(id: "coin-hole", at: Logical(77,52))]),
    (id: "TO-07-restore", before: [Size("ClaimText", 66, 24)],
        texts: ["ClaimText"], semantics: ["ClaimButton"], capture: true,
        points: [(id: "coin-edge", at: Logical(71,47)), (id: "coin-hole", at: Logical(77,52))]),
    (id: "TO-07-old-release", input: "[Release(77,52)]", texts: ["ClaimText"], semantics: ["ClaimButton"]),
    (id: "TO-07-extra-click", input: "[Press(101,52), Release(101,52)]", texts: ["ClaimText"], semantics: ["ClaimButton"],
        points: [(id: "extra", at: Logical(101,52))]),
])
```

- TO-04 的混排帧可用 `input: "[Press(75,52), Release(75,52), Press(85,52), Release(85,52), Press(95,52), Release(95,52)]"`，同时在 `points` 列出 `75`、`85`、`95` 三点。两次 `mixed` 点击之间的间隔应无链接命中。
- TO-05 的宽 `48` 帧以 `Logical(71,57)` 取尾标记实色，按单独的移动、按下、释放帧采集视觉状态。宽 `56` 后以 TO-07 示例的边缘、孔坐标对账。用 `Sprite` 修改及恢复同一 `coin` 的引用可观察缺图状态。
- TO-06 按规格逐帧应用 `Size("Multiline", 40, 48)`、`47`、`23` 等高度。Clip 高 `30` 时，在 `(45,69)` 和 `(45,70)` 放相邻采样点。旋转 Camera 或 WorldSpace 工位用 `Local("Multiline", 5, 29)` 和 `Local("Multiline", 5, 30)`，实际指针事件在相同 `input_local` 参考下写 `Press(5,29)` 等。

## 帧 ID 对账

- 以夹具场景、`frames[].target_size` 和 `frames[].id` 联结双端数据。`index` 从 1 开始，反映脚本帧序号。`png` 相对于报告目录，名称形如 `frames-frame-0002.png`。无独立 PNG 时，可直接使用该行 `points[].pixel` 和 `rgba`。
- 几何盒使用 `[x,y,w,h]`，投影四角按左上、右上、右下、左下记录，单位为目标物理像素。`visible` 对应生产可见快照，记录整形坐标、行基线、原子物理顺序和合成标记。`source_bytes`、`source_scalars` 是解析后逻辑文本的半开范围，内联精灵另有原标记的 `source_markup_bytes`。`paint_space` 区分目标像素与实体局部 Y 向下的绘制坐标。`clip_window_bounds` 为生产矩形裁剪后的窗口包围盒，逐点遮罩结果使用探针的 `in_clip` 及实际命中对账。
- `semantics` 记录 CanvasA11y 发布的控件名称及动作能力，未发布的实体值为 `null`。文本观察中的 `logical_semantic_text` 是布局为语义层提供的完整值，取名是否准入以 `semantics` 中指定控件的名称为准。
- `points[].link_hit` 是绘制帧的生产分片命中。`events` 记录该帧路由返回值及宿主排队取消，`queued: true` 表明消息来自取消队列。TO-07 在 `shrink` 帧计一条 `ClippedOrMovedOut`，`restore` 与 `old-release` 帧计零次点击，`extra-click` 帧计一次 `extra`；与同一行的 PNG、`points`、分片和名称并读。实体起码按名称对账，报告同时提供可用的场景稳定 ID。
