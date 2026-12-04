# task_fba18cd8 · 2D 虚拟相机 Inspector 候选走查

依据 [Inspector UE §1–4](../designs/camera-virtual-2d-ue.md) 和[系统规格 VC-05](../designs/camera-virtual-2d.md#4-公共夹具与验收矩阵)。本单只变更本报告。冻结 Release 候选为 `c85ba264d8d3ca360a6eb38182b25df5a13e24cd`，目标 `x86_64-pc-windows-msvc`。

## 候选与证据

- 共享候选位于 `G:/work/github/MEgine/tmp/shared-release-candidates/c85ba26/`。重新计算 Editor SHA-256 为 `0157b47038726563fc96fb051afcd9343c172110a2c47a1480063b594fbd6a49`，Player 为 `96bd744cacaacfc99f028c458ff5d4e4d627a56b055004381bdb8d26964d0775`，均匹配冻结清单和 QA 回执。QA 兼容清单的构建来源限制沿用 [task_2876aeec](task_2876aeec.md)。
- QA 证据根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/run-92aed5bc7f09/`。`receipt.json` SHA-256 为 `3a48c0b88cd37024cfe891d3ee2d8c9cee2a25fbe9224ccb3c3c841581ebf64b`。双端 VC-05 宿主退出码均为 0，报告哈希与回执一致，场景指令哈希与各自报告一致。以下原批帧号以 `VC-05-editor/editor/frames.json` 为准，操作序列见 `fixtures/VC-05-editor.json`。
- 补测在本工作树 `tmp/docs-artifacts/task_fba18cd8/` 保存复现输入、原始 PNG、逐步记录和校验脚本。复用冻结 Editor，不涉及重新构建。抽看两张最长边 900 px 的 Inspector 裁图，原始 1600×900 PNG 用于像素测量与文字识别。

## 逐项判定

| 走查项 | 判定与对应证据 |
| --- | --- |
| 两个引用槽 | **已绑定态通过，拾取覆盖不足。** QA `inspector-preview_0.png` 和 `inspector-preview_2.png` 可见两个引用名、稳定 ID `#10`／`#20` 与各自的 Clear。帧 0–3 的绑定和场景哈希相同。夹具预绑两槽，本批缺空槽、重复槽、搜索确认、清除和拾取 Esc 的输入与焦点证据。 |
| 断链与 Base 后备 | **已观察到提示，删除撤销通过。** QA 帧 11 保留第二槽 ID `20` 并变为 `missing`，帧 12 Undo 恢复原实体绑定。补测 `fallback/inspector-preview_2.png` 识别到第二槽 `Missing (#20)`、`Missing reference`、候选禁用和 `To Base fallback`，`fallback/frames.json` 帧 2 得 `(-8,0,2)`。原批运行回放 `VC-01_02_03-small/editor/frames.json` 的 F8／F9 进入 Base 后备，进度为 0／4、1／4。仍缺打开预览时的端点失格、Undo 原位刷新及其焦点证据。 |
| A→B 预览 0／2／4 步 | **三帧数值通过，2／4 步取景通过，0 步用图不足。** QA 帧 1–3 依次为 `(0,0,4)`、`(6,3,6)`、`(12,6,8)`。帧 0–3 的场景哈希、脏标记和 Undo 深度一致，`input_events` 均为空。原 2／4 步图取景全黑，作者夹具只有相机和无渲染组件的跟随目标。补测在世界 `(8,3)` 放置洋红标记，`marker/inspector-preview_2.png` 和 `marker/inspector-preview_4.png` 的标记中心距投影真值分别至多 0.50／0.625 px。原批及补测的 `inspector-preview_0.png` 中，0／4 读数和取景均位于可见区下方。 |
| 提交、Undo／Redo 与 Esc | **已执行路径通过。** QA 帧 4 将 B 优先级从 0 改为 11，Undo 深度 0→1。帧 5–7 拖时长、Undo、Redo，Undo 深度 1→2→1→2，Tick 保持 4，时长 6→4→6，预览 `(8,4,6.6667)`→`(12,6,8)`→`(8,4,6.6667)`。帧 8 键入时长 100 后 Esc，场景哈希、时长、读数、脏标记和 Undo 深度与帧 7 一致。夹具使用 4／6 时长组合。本批缺优先级 Undo／Redo、拖途中 Esc、预览 Esc 收起及焦点回归证据。 |
| Play／Pause 只读和 Stop | **Stop 恢复通过，运行只读反馈未实测。** QA 帧 9／10 的作者值、场景哈希、撤销深度与脏标记一致，帧 10 预览已释放，`playing=false`。 `VC-02-pause-step-stop/editor/frames.json` 的 F2–F5 证明运行值暂停保持、Step 推进和 Stop 复位。冻结源码的 Inspector 有 Play／Paused 标签、字段禁用及目的／进度分支。QA 的 `play_stop` 在退出后才采样，未拍到运行中的只读标签、目的／后备更新或验证控件确实拒绝输入。 |

## 复现与交接

从本工作树执行以下无头命令，输出目录可为新的空目录。原批复现保留完整 VC-05 动作，`marker` 与 `fallback` 均是同一作者夹具的定向变体。

```powershell
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/c85ba26/me-editor.exe'
$qa = 'G:/work/github/MEgine/tmp/docs-artifacts/task_ec440f35/run-92aed5bc7f09'
$out = 'tmp/docs-artifacts/task_fba18cd8'
& $editor --nographics --verify-virtual-camera-2d "$qa/fixtures/VC-05-editor.json" "$out/replay"
& $editor --nographics --verify-virtual-camera-2d "$out/marker.json" "$out/marker"
& $editor --nographics --verify-virtual-camera-2d "$out/fallback.json" "$out/fallback"
python -B "$out/verify-review.py"
```

- 原批复现命令的记录来自 QA，退出码 0。两次补测及证据校验实际退出码均为 0。文字识别摘录位于 `ocr.txt`。补测将 `marker.mscene.ron` 的作者场景加入第 0 层的洋红标记，`fallback.mscene.ron` 将 A 禁用并令 B 引用保持 `Missing(20)`，运行时长和端点真值沿用原口径。标记检查以 Inspector 画布 `(969,451)–(1592,801)` 的局部坐标复算。
- 可复现的取证偏差是 Preview 首次展开后，原图及补测 0 步原图都只拍到 Inspector 下沿的 Preview 入口，读数仍有日志。候选无头 `headless_frame_debugger.rs` 的 UI 树构建路径未调用正式窗口路径 `game_input.rs` 的 `reveal_focus`，后续步进的回放辅助函数会主动滚动找到控件。将此问题交程序／QA 补齐无头焦点滚动与 0 步完整取景。桌面同样裁切尚无证据。
- 共享候选验收需补录两槽完整交互与键盘焦点、200 逻辑像素窄栏、Play／Pause 内部抓帧及只读输入尝试。无头回放目前将 Play／Stop 合为一个动作，需要拆开取证。现有报告可签收表内实证通过的部分。
