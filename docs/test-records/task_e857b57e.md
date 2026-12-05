# Input Actions｜Editor 无头双尺寸验收入口

- 规格 `docs/designs/input-action-bindings.md` §5.2～5.3。实现位于 `crates/me-editor/src/headless_input_actions.rs`，继续使用 `assets/input-action-bindings/repros/action-truth.ron` 及原有两个场景。前置 `task_6ee1ef99` 已包含在当前基线。
- 入口 `--nographics --verify-input-actions <out> [--width <px>] [--height <px>]`，默认 1280×720。输出目录中的 `run-*/input-actions.jsonl` 记录实际 Game 槽位、渲染目标尺寸、F01～F18 的有序动作事件及按住集，以及 RB-LEGACY 的点击坐标、计数和精灵排序变化。旧工程仍检查内置 Jump 绑定、Stop 恢复干净状态及未生成 `ProjectSettings/`。双尺寸按照 Game 槽位核验，渲染目标尺寸受 Editor 的超采样设置影响。

## 本次定向检查

- `git diff --check` 退出 `0`。
- `python -B scripts/check-input-action-truth.py` 退出 `0`，离线检查 18 个有序真值检查点。
- 首轮 `cargo build --locked -p me-editor --bin me-editor --message-format=short` 退出 `0`。首轮无头运行两档均退出 `1`，暴露出初版断言将 Game 槽位与 1.25× 超采样的渲染目标等同。当前实现已按实际 Game 槽位核验，并在回执中记录两者。修正后的 Debug 构建和双尺寸复跑已排入受管队列。
- 本地产物在主工作区 `tmp/docs-artifacts/testing-batches/input-action-bindings/task_e857b57e/`，首轮日志为 `1280x720-first-attempt.log` 和 `1024x768-first-attempt.log`。

## 批次验证

`task_f22d7740` 在同一冻结的 Editor／Player 候选上分别运行 1280×720、1024×768 的 F01～F18 和 RB-LEGACY。核对报告中每帧动作事件与按住集，并重点复验 F12 只有一次 `Gameplay/Jump Started`。同次批次完成覆盖重开和原生输入。Debug 无头取证不替代该批次。

从仓库根目录运行，`$editor` 指向对应候选的 `me-editor.exe`。

```powershell
$out = 'tmp/docs-artifacts/testing-batches/input-action-bindings/editor'
& $editor --nographics --verify-input-actions "$out/1280x720" --width 1280 --height 720
& $editor --nographics --verify-input-actions "$out/1024x768" --width 1024 --height 768
```
