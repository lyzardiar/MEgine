# Canvas 拖放失效取消与幽灵像素

任务 `task_9092eb1d`。验证依据为 `docs/designs/canvas-drag-drop.md` §2.3、DD-04／05，以及 `git show 0aa5219:docs/test-records/task_d4f324bc.md` 中的 `6bf8a3e` 回执。

## 改动

- `crates/me-ui-bridge/src/canvas_drag_drop.rs` 在共享会话因接收者失效结束活跃拖放时先写 `Canvas cancel: reason=ReceiverInvalid`，再派发接收区退出及源端取消。源已销毁时终点为 `DragAbort(<despawned>)`。按钮捕获在 `DragCapture` 阶段已被取消，活跃拖放由会话记录自己的失效事件。
- `crates/me-editor/src/headless_canvas/drag_drop/{truth,replay}.rs` 校验失效所在帧的完整事件顺序、残余 Move／Release 的事件及最终计数，并按照夹具对 Editor Game 离屏帧做 RGBA 采样。
- `crates/me-editor/src/headless_canvas/drag_drop.rs` 为无头 worker 配置 8 MiB 验证线程栈。首次 Debug 复现的默认 1 MiB 主线程栈在初始化后溢出，worker 退出 `0xc00000fd`，外层退出 1。扩大临时二进制的栈保留量后，同一验证入口退出 0，临时二进制已清理。
- `assets/canvas-drag-drop/repros/visual-truth.json` 修正两类幽灵颜色的期望，容差保持每通道 3，同时在 DD-04 步骤 4 和 9 各加入一个位于前帧幽灵范围内的 Bag 取样点。`docs/designs/canvas-drag-drop.md` §2.3 记录合成公式。

## 色值复算与对照

`crates/me-ui-bridge/src/canvas_draw/drag.rs` 将作者颜色交给投影图元，并将 alpha 乘以 CanvasGroup 和预览 alpha。夹具两源的有效 alpha 均为 `1 × 1 × 0.75 = 0.75`。`crates/me-gpu/src/ordered_quad.wgsl` 解码作者 sRGB，`crates/me-gpu/src/ordered_quad/stream.rs` 对投影图元执行源 alpha 混合，sRGB 目标编码输出。黑底上的 8 位 RGB 可用 `round(255 × E(0.75 × D(rgb)))` 复算，其中 `D` 为标准 sRGB 解码，`E` 为其逆函数。底层 alpha 为 1，输出 alpha 为 `0.75 + 1 × (1 − 0.75) = 1`。旧夹具对 sRGB 编码值直接乘 0.75。

| 取样 | 作者 sRGB | 量化前 RGB（0–255） | 夹具 RGBA | 冻结候选实测 RGBA |
| --- | --- | --- | --- | --- |
| DD-01.5／DD-03.2，双档 4 点 | `(0.30, 0.62, 1.00)` | `(66.2741, 138.6564, 224.6104)` | `[66,139,225,255]` | `[66,139,225,255]` |
| DD-05.7，双档 10 点 | `(0.92, 0.68, 0.26)` | `(206.5148, 152.2281, 57.2263)` | `[207,152,57,255]` | `[206,152,57,255]` |

冻结候选 `6bf8a3e` Player 对照采集 14 帧，进程全部退出 0，42 个像素断言通过（包含原 14 个色差点）。步骤 4 和 9 双档新增点均为 `[184,184,184,255]`。报告 `tmp/docs-artifacts/task_9092eb1d/control/targeted.json`，SHA-256 `46d50b6273c2b550a27ecb1d670ae5e04b95549ea3f4675af104be352568134a`。该对照只验证颜色期望和原有取消清场，取消轨迹仍缺失约定事件。

## Debug 定向回执

| 命令 | 实际结果 |
| --- | --- |
| `cargo build --locked -p me-editor --bin me-editor --message-format=short` | 初次与扩栈修复后均退出 0。最终 Editor SHA-256 `8c3fadd49993f5dd0ce558a7c300344cd88884def4c9842e1666a680c2bd0069`。 |
| `& "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --nographics --verify-canvas-drag-drop "$E/editor"` | 最终 worker 和外层均退出 0。两档 DD-01～07 验证通过，34 个 RGBA 断言通过（包含 14 个幽灵内点）。保留 `editor/editor.log` 和各用例独立轨迹。 |
| `cargo build --locked -p me-player --bin me-player --message-format=short` | 退出 0。Player SHA-256 `4b80af05565c77faafacc3a1881b6661e5df4011950e324d74cc1d8781da7cad`。 |
| `python "$E/targeted.py" "$env:CARGO_TARGET_DIR/debug/me-player.exe" "$E/player" "$E/editor-stack-diagnostic"` | 退出 0。14 个进程退出 0，42 个像素断言通过。随后将留存的 Player 轨迹与最终 Editor 轨迹再次逐行对账，四组全等。复跑时末参可直接用 `"$E/editor"`。 |
| `npm.cmd run check:asset-meta` | 退出 0。141 项，0 错误。 |

`E` 为 `tmp/docs-artifacts/task_9092eb1d`，证据保存在共享主工作区同路径。Player 驱动按 720p／540p 回放夹具前缀，以 `--headless-capture` 读取 PNG 原始 RGBA。报告 `player/targeted.json` 保存全部命令、退出码、取样坐标和逐点判定，SHA-256 `52fb04b8d7caff7da30c1c5a61bc69198254aff1958898811a6983883783f514`。

- DD-04 两档的 Editor／Player 全轨迹各 147 行，逐行相同。步骤 4 与 9 都先记录一次 `ReceiverInvalid`，再退出 Bag，分别以 `Potion.DragCancel` 和 `DragAbort(<despawned>)` 终止。步骤 9 同帧记录 `despawned_id=103`，两处取消当步均已退出悬停并清除幽灵，四个取消帧取样均回到 `[184,184,184,255]`。步骤 5／6／10／11 零点击、零投递，最终回到 Idle。
- DD-05 两档的 Editor／Player 全轨迹各 119 行，逐行相同。竖拖滚动 20 逻辑像素，横拖锁定滚动进度 0.50，遮罩外五个内点与一个外点都符合夹具，释放只提交一次 Equip 投递。

最终对账和 Editor 实测采样在 `final-reconcile.json`，SHA-256 `9b2280f8ca97a251a9575b32145fe9092edfa22b8955c8b7e72c745d2384e3e6`。实现提交 `fef31a2ef19f9a61c2abe4ed13d88b7fde79a335` 的架构门禁退出 0，26 个 crate 通过、45 条软上限告警。

待批次验证为同候选 Release 的全量双端 DD-01～08 和后续视觉走查。本单使用共享 Debug 缓存及专项离屏回放。
