# task_27baf85f · Canvas 读屏 SR-05 复验

## 判定

**SR-05 未通过。** 26 次离屏回放全部正常退出 0，22 次通过，4 次失败。13 组双端规范化语义报告一致。透明与模态切换后的指针释放误触发同一个音乐开关，影响双端，阻断本候选的 SR-05 放行。滚动和遮罩驱动退出 0，动态驱动退出 1，正式 IME 驱动退出 0，汇总校验退出 1。

## 候选与范围

按 [Canvas 读屏 §4～5](../designs/canvas-screen-reader.md#4-固定夹具与验收矩阵) 验收 Windows x64 Release 候选 `500e0f359bed611ac1e3e617bc5814fdd099d347`。双端均用 `--nographics`、640×360、DPR 1 和 `--canvas-screen-reader-evidence`。复用上游冻结产物及驱动，在任务树运行同指纹夹具。IME 变体仅在临时场景中调整昵称控件的位置，以便同一滚动范围完全裁切它。提交范围为本测试记录。

原构建树的 HEAD、Git tree、工作区状态、Cargo.toml、Cargo.lock、构建日志和固定夹具均与清单匹配。实机 Rust/Cargo 版本与清单一致，Release 配置为 thin LTO、16 个 codegen units。当前任务树包含后续提交，复验结论归属于冻结版本。

| 核对项 | SHA-256 |
| --- | --- |
| 候选清单 | `81b83aed87c3069d37791005444a6efab3ebdd43960fa04d207277954dbbc7ad` |
| Editor | `e36a33c229899f72737c5d9cffb76d2269efe891524d171fef65c48c3e834705` |
| Player | `7ebf81ff30a35486765bdded81f236f7a68a9ca94a8b119227ba7ace5ddbfa8e` |
| 滚动与遮罩回执 | `411450928ab0d8cef7a35eb58f71c9dd6ec6f7fdeb88ad56b6d2bb289465a25b` |
| 动态回执 | `5679cd56e4ad526a1e306b44a373296bfab984617fcdfa907f617d2cbaa454d8` |
| 正式 IME 回执 | `dc871205de6e387e6ed65baadbafe1a5bbfd3947ac9907ff766e406805c6d1b0` |
| 总回执 `sr05-receipt.json` | `f1c56e525545f44ec332f66d907d80827a5a2dcfb45f8912ab3f2d16e78aa6b2` |

双端程序位于 `target/candidate-validation/500e0f359bed611ac1e3e617bc5814fdd099d347/windows-x64-release/`。主要输入为 `assets/canvas-screen-reader/scenes/Main.mscene.ron`、同目录树下的 `textures/Hole.png` 及其侧车、`repros/sr-truth.json`，另复用 `tmp/docs-artifacts/sr164-132908915989/inputs/scroll-editor.ron` 与同目录的 `scroll-player.ron`。

## 实测结果

| 分项 | Editor Game | Player |
| --- | --- | --- |
| 键盘滚动移出裁剪 | 退出 0。音乐离树，焦点转到音量。旧请求 `unknown_target`，松键前后开关累计回调 1 → 1。 | 退出 0。焦点、旧请求及计数与 Editor 一致。 |
| 指针按住后滚动移出裁剪 | 退出 0。音乐离树，焦点转到音量。旧请求 `stale`，松键前后累计回调 0 → 0。 | 退出 0。焦点、旧请求及计数与 Editor 一致。 |
| 遮罩透孔 | 退出 0。孔离树，边的边界为 `[350,144,8,8]`，焦点由开始转到边，`Focus` 回执 `applied`，零回调。 | 退出 0。节点、焦点、回执及计数与 Editor 一致。 |
| 遮罩断链 | 退出 0。孔和边均离树，焦点仍为开始，边的点击请求 `unknown_target`，零回调。 | 退出 0。节点、焦点、回执及计数与 Editor 一致。 |
| 动态透明，指针松开 | **失败**。退出 0。第 3 帧音乐离树，焦点转到音量。第 4 帧旧请求 `stale`，松开仍触发音乐 `toggle_value_changed`，累计 0 → 1。 | **失败**。退出 0，回调、焦点和旧请求与 Editor 一致。 |
| 动态模态，指针松开 | **失败**。退出 0。第 3 帧只剩确认，焦点转到确认。第 4 帧旧请求 `stale`，松开仍触发音乐 `toggle_value_changed`，累计 0 → 1。 | **失败**。退出 0，回调、焦点和旧请求与 Editor 一致。 |
| 动态透明和模态，手柄松键 | 两例均退出 0。焦点分别转到音量与确认，旧请求均 `stale`，松键前后累计回调 1 → 1。 | 两例均退出 0，焦点、旧请求及计数与 Editor 一致。 |
| 动态隐藏和禁用，指针与手柄 | 四例均退出 0。隐藏使音乐离树，禁用保留音乐并撤销动作。焦点均转到音量，旧请求均 `stale`，指针 0 → 0，手柄 1 → 1。 | 四例均退出 0，焦点、旧请求及计数与 Editor 一致。 |
| 组合中完全裁切 | **通过**。退出 0。第 5 帧组合态拒绝确认。第 6 帧昵称离树，焦点转到音量。第 7 帧旧请求 `stale`，裁切期间迟到的 IME 提交无回调。第 8～10 帧恢复值「阿青」并回到昵称，保持选中。第 11 帧首次确认进入编辑，随后组合态再次阻断确认。值变累计 1，覆盖第 3 帧写入「阿青」，提交累计 0。 | **通过**。退出 0。焦点、值、回执与事件计数和 Editor 一致。 |

透明和模态的指针松开归为同一 P1 缺陷。最小复现为焦点置于「音乐」，在 `(80,120)` 按下指针，按手柄 North 触发透明或模态切换，再于同一坐标松开指针并派发切换前排队的请求。帧 3 的原始差分确认音乐已移除，帧 4 的旧请求失效且仍出现指针回调。逐端复跑命令、输入 RON 与动态 JS 的 SHA-256 位于 `dynamic/receipt.json`。

冻结源码中，`crates/me-ui-bridge/src/canvas_input_field.rs` 的 `refresh` 在完全裁切导致 `input_valid` 失败时调用 `blur` 清除编辑会话。正式 IME 回放同时验证原始树差分、预编辑丢弃和重获焦点后首次确认零提交。

## 探测校正

- `ime-clip/receipt.json` 记录首次探测。双端进程退出 0，驱动退出 1。滚轮在 `(230,120)` 未命中可滚动控件，Editor 原始回放标记 `canvas_consumed: false`、`layout_changed: false`，昵称坐标原样。
- `ime-clip-r2/receipt.json` 记录第二次探测。双端进程退出 0，驱动退出 1。两端完成全裁切、拒绝旧请求，并丢弃裁切期间的迟到 IME 提交。恢复焦点后探测主动注入新的 `ImeCommit`，按 `crates/me-ui-bridge/src/canvas_nav_input.rs` 的文本输入路径进入编辑。正式回放以恢复后的空帧和首次确认观察编辑态，保留两个探测的原始报告及输入指纹。

## 复跑

以下命令在任务工作树执行，产物目录位于主工作区。运行时日志及报告可按回执中逐端的 `cwd` 和 `argv` 单独复跑。

```powershell
$base = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/canvas-screen-reader'
$upstream = "$base/task_74e058ca"
$candidate = "$upstream/release-500e0f3/candidate.json"
$proof = "$base/task_27baf85f/release-500e0f3"
$env:SR_CASES = 'scroll scroll-latched image-mask image-mask-missing'
$env:SR_SKIP_FOCUS = '1'
crew-build -- python -B "$upstream/accept.py" $proof
$LASTEXITCODE | Set-Content "$proof/accept-exit.txt"
crew-build -- python -B "$upstream/dynamic.py" $candidate "$proof/dynamic"
$LASTEXITCODE | Set-Content "$proof/dynamic-exit.txt"
crew-build -- python -B "$proof/ime-clip-r3.py" $proof
$LASTEXITCODE | Set-Content "$proof/ime-clip-r3-exit.txt"
python -B "$proof/summarize.py" $proof
```

原始证据根为 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_27baf85f/release-500e0f3/`。逐帧 TreeUpdate、差分及事件回调在 `reports/`、`dynamic/`、`ime-clip-r3/` 的双端 JSON 中。验收范围为 SR-05 机器回归。其他 SR 用例和 Narrator 播报由对应任务验收。
