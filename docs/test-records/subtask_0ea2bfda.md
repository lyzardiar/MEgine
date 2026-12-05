# subtask_0ea2bfda · Player Animator 2D 固定步探针

实现路径为 `crates/me-player/src/args.rs`、`main.rs`、`headless_capture.rs` 和 `animator_step_events.rs`（后三个文件与 `args.rs` 同目录）。探针在普通无头抓帧中按输入顺序于编号步前设置 Bool 或触发 Trigger，`--frames 0` 与空数组可采集 F0。目标帧按 Animator 输出 `AnimatorStep`，同帧复用 `Animation2D` 状态、姿态和图集采样日志。

## 定向校验

| 命令 | 退出码与实际结果 |
| --- | --- |
| `python scripts/check-arch.py` | `0`，通过架构检查，45 条文件行数软限制提示。 |
| `npm run check:asset-meta` | `0`，100 项，缺失、未跟踪及错误均为 0。 |
| `git diff --cached --check` | `0`，暂存区空白检查通过。 |
| `cargo check -p me-player --message-format=short` | `0`，单包通过，Cargo 报告工作区未用依赖提示和共享 Editor 证据代码的 3 条未用项警告。 |
| `cargo build -p me-player --message-format=short` | `0`，生成定向离屏验证用 Debug Player。 |
| `& "$env:CARGO_TARGET_DIR/debug/me-cli.exe" cook tmp/docs-artifacts/subtask_0ea2bfda/project` | `0`，临时夹具烘焙出 2 个图集、2 页。 |
| `python tmp/docs-artifacts/subtask_0ea2bfda/player-smoke.py "$env:CARGO_TARGET_DIR/debug/me-player.exe"` | `1`，原始历史激励 8/11 帧符合真值，BlendInterrupt F52、F59、F65 不符。 |
| `python tmp/docs-artifacts/subtask_0ea2bfda/player-smoke.py "$env:CARGO_TARGET_DIR/debug/me-player.exe" --clear-loop-bools` | `0`，临时把两个 Bool 的复位由 F60 移至 F46 后，11/11 帧通过，含图集绑定，最大属性误差 `4e-6`。正常捕获无 `AnimatorStep` 且含 `Animation2D`，Frame Debug 单独使用、混用 Canvas 输入、F0 激励均按预期退出 `1`。 |

原始激励在 F45 进入 `Idle` 后，两个 Bool 仍为真，使可打断的 T2 随即进入 `Charge` 再进入 `Dash`。F52、F59 预期 `Idle`，F65 预期 `Charge`，三帧实测均为 `Dash`。夹具维护方可将历史验收脚本的两个清零事件移至 F46，保留 F65 的 `GoCharge` 和 F70 的 `DoCancel`。本单使用临时输入验证这一调整，提交范围为 Player 与本回执。

修正激励下，BlendDual F44 的权重为 `0.5`，世界 Sprite 从上一帧切到图集切片 `3`。BlendInterrupt F70 为 `Cancel`，混合清空，`DoCancel` 为 `false`，Canvas Image 使用图集切片 `4`。旧场景 F29/F30 分别为 `Idle` 和 `Alert`，图集切片从 `7` 切到 `19`。

## 批次范围与产物

- 以 `docs/designs/animator-blend-2d.md` §5.2～5.4 为准，在集成候选上覆盖所有规格帧、Editor/Player 姿态对账及 sRGB 像素容差。Player 定向日志只覆盖所选抓帧终点，Editor/Player 像素对账仍需对应 Editor 证据。
- 本地夹具、命令脚本和离屏输出保存在 `tmp/docs-artifacts/subtask_0ea2bfda/`，夹具来自 `b3e8626`。原始和修正后的日志摘要分别为 `smoke-summary.log` 和 `corrected-summary.log`，修正摘要 SHA-256 为 `6a1fd7544001ac29a1789f5cd15a41da4c5c35cb4de641dea898182160e21cae`。
