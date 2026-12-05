# subtask_844d8e87 · Input Actions F10 焦点快照

## 修复与复现范围

- `crates/me-player/src/canvas_events.rs` 使用 `CanvasRuntime::input_caret_index` 校验输入框光标，并继续精确比较 `UiInputField.text`。
- `crates/me-ui-bridge/src/canvas_input_field.rs` 按输入框实体从当前 `TextEdit` 读取光标索引。`CanvasRuntime::input_state` 继续为几何调用方提供绑定文本节点、可视状态与布局结果。
- `assets/input-action-bindings/scenes/ActionArena.mscene.ron` 的 ChatInput 没有绑定 `InputText` 子节点。旧快照在解析绑定时提前返回，因此 `4da3040` 两种尺寸都在报告 `ChatInput/Editing` 后以 F10 缺少快照失败。旧日志在主工作区 `tmp/docs-artifacts/testing-batches/input-action-bindings/task_f22d7740-retest/full-1280.log` 与 `full-1024.log`，SHA-256 分别为 `9cb861acce6cee2343d45bc8b735c07a26424d87a13f57101affea1ba4253511` 与 `284a1770f2f151187b78a9bc72e64b331779b8e8ec9bda1b7e1bba2e4c077234`。
- 定向探针在临时工程中使用 `assets/input-action-bindings/repros/action-truth.ron` 原样截取的 F01～F13 前缀。F01～F09 建立 F10 所需的输入历史。将夹具复制到 `$out/project/assets/input-action-bindings`，将其 `ProjectSettings/InputActions.ron` 复制到 `$out/project/ProjectSettings/`，并复制 `assets/canvas-2d-mvp/Textures/hero_sentinel.png` 和 `.meta` 到临时工程中的同一相对路径。

## 验证命令

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/subtask_844d8e87'
foreach ($size in @(@(1280, 720), @(1024, 768))) {
    $width, $height = $size
    $argsForPlayer = @('--project', "$out/project", '--scene', 'assets/input-action-bindings/scenes/ActionArena.mscene.ron',
        '--event-script', "$out/through-f13.ron", '--input-overrides', "$out/overrides-$width.ron", '--width', $width,
        '--height', $height, '--headless-capture', "$out/player-$width.png")
    if ($width -eq 1280) {
        cargo run --locked -q -p me-player -- @argsForPlayer *> "$out/player-$width.log"
    } else {
        & (Join-Path $env:CARGO_TARGET_DIR 'debug/me-player.exe') @argsForPlayer *> "$out/player-$width.log"
    }
    Write-Output "$($width)x$height exit=$LASTEXITCODE"
}
python scripts/check-input-action-truth.py
git diff --check
```

## 实测结果与待批次验证

| Player 尺寸 | 退出码 | F10～F13 | 日志 SHA-256 |
| --- | --- | --- | --- |
| 1280×720 | 0 | 4/4 通过 | `78100ea263555655ee5564ff01ce4df540d255be9b79da484760dc05e09360b4` |
| 1024×768 | 0 | 4/4 通过 | `219602e3a5de4ba48e063621de7c3376be5bc2c0a93b49dcf435e0420c12600f` |

- 两种尺寸的 F01～F09 前置检查也全部通过。F10 的编辑光标为 `Some(0)`，唯一动作是 `MoveRight Canceled`。F11 保留 ` 你好`，清除编辑和导航焦点，动作队列为空。F12 仅 `Jump Started`，F13 仅 `Jump Canceled`。
- 原始证据均在 `$out`。实际前缀 `through-f13.ron` 的 SHA-256 为 `13c83883dd504530d9ad7ff42f087ec87adf428676159064320b0a27840607ab`。共享 Debug Player 的 SHA-256 为 `96bf8d7e10bb23fe5fb3981dd3932f951b5adfc08047a4093e1db9a2d52accd0`。
- `python scripts/check-input-action-truth.py` 退出 0，静态核对原夹具 18 帧。`git diff --check` 和 `git diff --cached --check` 退出 0。
- 待批次验证范围为 Editor 与 Player 双尺寸完整 F01～F18、持久化重开及 `input_state` 的字体与几何调用方。本次运行覆盖到 F13，完整回放与几何用例尚未执行。
