# Input Actions｜Editor 无头双尺寸验收入口

- 规格 `docs/designs/input-action-bindings.md` §5.2～5.3。实现位于 `crates/me-editor/src/headless_input_actions.rs`，继续使用 `assets/input-action-bindings/repros/action-truth.ron` 及原有两个场景。前置 `task_6ee1ef99` 已包含在当前基线。
- 入口 `--nographics --verify-input-actions <out> [--width <px>] [--height <px>]`，默认 1280×720。输出目录中的 `run-*/input-actions.jsonl` 记录实际 Game 槽位、渲染目标尺寸、F01～F18 的有序动作事件及按住集，以及 RB-LEGACY 的点击坐标、计数和精灵排序变化。旧工程仍检查内置 Jump 绑定、Stop 恢复干净状态及未生成 `ProjectSettings/`。双尺寸按照 Game 槽位核验，渲染目标尺寸受 Editor 的超采样设置影响。

## 本次定向检查

- `git diff --check` 退出 `0`。
- `python -B scripts/check-input-action-truth.py` 退出 `0`，离线检查 18 个有序真值检查点。
- `cargo build --locked -p me-editor --bin me-editor --message-format=short` 首轮及修正后均退出 `0`。首轮无头运行两档均退出 `1`，暴露出初版断言将 Game 槽位与 1.25× 超采样的渲染目标等同。修正后按实际 Game 槽位核验，记录两种尺寸。
- 复跑采用下方命令，默认 1280×720 场次省略尺寸参数。两档均退出 `0`，每档 F01～F18、RB-LEGACY、RB-SWAP、PLAY-STOP、HOST-CAPTURE、HOST-SHORTCUTS 通过。两档 F01～F18 的动作事件与按住集逐帧相同。F12 仅产生一次 `Gameplay/Jump Started`，按住集仅含 `Gameplay/Jump`。`--width 0` 按预期退出 `1`。
- RB-LEGACY 两档分别点击约 `(640, 665.20)` 和 `(512, 717.60)`，均得到 `Clicks: 1`、精灵排序 `1 → 10`、Stop 后 `scene_dirty == false`，工程未生成 `ProjectSettings/`。
- 本地产物在主工作区 `tmp/docs-artifacts/testing-batches/input-action-bindings/task_e857b57e/`，首轮日志为 `1280x720-first-attempt.log` 和 `1024x768-first-attempt.log`，复跑日志为 `1280x720.log`、`1024x768.log` 和 `invalid-width.log`。Debug Editor SHA-256 为 `4df7f4c29a4f5f1e1938890da636c82b1f9b8c06c83b8394ab47abc795bc2739`。

| 实际 Game 槽位 | 渲染目标 | 相对于产物根的回执路径 | 回执 SHA-256 |
| --- | --- | --- | --- |
| 1280×720 | 1600×900 | `1280x720/run-39884-1796440154785294000/input-actions.jsonl` | `f637c118973c690a9440e36fbaee1fe35e9b40313c4bc21dabe1bb972da14be6` |
| 1024×768 | 1280×960 | `1024x768/run-79620-1796440155829788400/input-actions.jsonl` | `586c5324f87548f3a1debe12283091e1ac4c4e928faf91e9c5e51886e4f31ff7` |

## 批次验证

`task_f22d7740` 在同一冻结的 Editor／Player 候选上分别运行 1280×720、1024×768 的 F01～F18 和 RB-LEGACY。核对报告中每帧动作事件与按住集，并重点复验 F12 只有一次 `Gameplay/Jump Started`。同次批次完成覆盖重开和原生输入。Debug 无头取证不替代该批次。

从仓库根目录运行，`$editor` 指向对应候选的 `me-editor.exe`。

```powershell
$out = 'tmp/docs-artifacts/testing-batches/input-action-bindings/editor'
& $editor --nographics --verify-input-actions "$out/1280x720" --width 1280 --height 720
& $editor --nographics --verify-input-actions "$out/1024x768" --width 1024 --height 768
```
