# subtask_abca4f05 · AspectRatioFitter Editor 动态帧与旧档滚轮

- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe/aspect_ratio.rs` 接入 `--verify-canvas-aspect-ratio-fitter`，沿用 `99453c9` 的共享 `AspectRatioProbe`。每帧先改夹具、同步 Game 布局，再路由输入并推进同一次 Play。Game 合成发布的 CanvasFrame 直接用于采样。`frames.json` 保存节点、投影与裁剪、滚动状态、指针、点击及 RGBA 采样，按需保存同帧 PNG。
- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe.rs` 与 `crates/me-editor/src/game_input.rs` 复用原生 Game Wheel 路由，并从实际路由结果记录指针和点击。旧探针的 argv、`game.png`、`report.ron` 及 AR-08 作者验收入口继续可用。

## 定向复跑

```powershell
cargo build --locked --offline -q -p me-editor
cargo run --locked --offline -q -p me-editor -- --nographics --verify-canvas-aspect-ratio-fitter <输出目录> --project <工程> --scene <场景> --canvas-event-script <探针RON>
cargo run --locked --offline -q -p me-editor -- --nographics --canvas-stack-probe <工程> scenes/Legacy40.mscene.ron 800 600 <旧滚轮RON> <输出目录> --frame-debug-capture --no-gpu-timestamps
```

- 本地证据位于 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_abca4f05/`。旧滚轮原脚本为 `(frames:[(),(input:"[Wheel(80.0,80.0,0.0,-2.0)]")])`，复跑二进制旧档时用 `scenes/Legacy40.mscene.bin`。额外的裁剪探针在滚轮后发送 `Move(80.0,80.0)`、`Move(148.0,80.0)`，检查命中 `Viewport`、未命中。保留脚本 `verify-editor-legacy.py` 和 `verify-editor-dynamic.py`。
- 初测旧 RON 原命令退出 `0`，Game 消费 Wheel，纵向位移 `48`，生成 `game.png`、`preview.png` 和 `report.ron`。三处 Rust 变更做 `rustfmt --edition 2024 --config skip_children=true --emit stdout` 解析及 `git diff --check`，均退出 `0`。
- `python -B verify-editor-legacy.py --editor <Debug Editor> --output <旧档验证目录>` 退出 `0`，旧 RON 和 MSCENE40 各完成静帧、原滚轮和裁剪探针，共 `6` 次通过。两种格式 Game 均消费 Wheel，偏移 `[0,48]`，裁剪内命中 `Viewport`（记录 ID `21`），裁剪外无命中，滚轮前后 PNG 最大 RGB 差均为 `159`。`legacy-recheck/legacy-receipt.json` SHA-256 为 `3df5e49524491e832e8189ef5a29a3a80d20e934df74d4a59f407626f8dfd717`。
- 余下整批工作由父单执行，包括同提交 Editor／Player 对照和历史冻结候选的全帧像素等价。当前子单证据针对 Editor 的动态事务、输入路由和错误退出。
