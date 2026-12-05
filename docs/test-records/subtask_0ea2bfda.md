# subtask_0ea2bfda · Player Animator 2D 固定步探针

实现路径为 `crates/me-player/src/args.rs`、`main.rs`、`headless_capture.rs` 和 `animator_step_events.rs`（后三个文件与 `args.rs` 同目录）。探针在普通无头抓帧中按输入顺序于编号步前设置 Bool 或触发 Trigger，`--frames 0` 与空数组可采集 F0。目标帧按 Animator 输出 `AnimatorStep`，同帧复用 `Animation2D` 状态、姿态和图集采样日志。

## 定向校验

| 命令 | 退出码与实际结果 |
| --- | --- |
| `python scripts/check-arch.py` | `0`，通过架构检查，45 条文件行数软限制提示。 |
| `npm run check:asset-meta` | `0`，100 项，缺失、未跟踪及错误均为 0。 |
| `git diff --cached --check` | `0`，暂存区空白检查通过。 |
| `cargo check -p me-player --message-format=short` | 已提交受管队列，当前未返回退出码。 |
| `cargo build -p me-player --message-format=short` | 已提交受管队列，用于本任务离屏验证，当前未返回退出码。 |

## 批次范围与产物

- 以 `docs/designs/animator-blend-2d.md` §5.2～5.4 为准，在集成候选上覆盖所有规格帧、Editor/Player 姿态对账及 sRGB 像素容差。Player 定向日志只覆盖所选抓帧终点，Editor/Player 像素对账仍需对应 Editor 证据。
- 本地夹具和探针验证产物保存在 `tmp/docs-artifacts/subtask_0ea2bfda/`，夹具来自 `b3e8626`。取得新版 Debug Player 后可运行 `python tmp/docs-artifacts/subtask_0ea2bfda/player-smoke.py "$env:CARGO_TARGET_DIR/debug/me-player.exe"` 执行定向离屏对账。
