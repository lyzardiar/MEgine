# task_9fc33ed6 · 2D 物理第 0 帧查询探针

依据 [2D 物理 §5.1、§8.3](../designs/physics-2d.md) 和 QA 记录 `docs/test-records/task_2736f17b.md`（`origin/agentcrew/task_2736f17b` 的 `080db84`）。

## 变更与验收范围

- `crates/me-editor/src/headless_canvas/physics/runtime.rs` 使用 `assets/physics-2d-mvp/scenes/Main.mscene.ron` 的 Play 世界检查帧号和固定步均为 0。默认单次射线命中 `Dynamic_Crate`（TOI 1.0）。将箱体临时设为 Layer 2 并同步查询后，排除 Layer 2 的射线命中 `Static_Floor`（TOI 7.5），箱体内点也被排除。恢复箱体原层后复查射线。点查询另覆盖箱体、传感器默认排除与显式包含、空点。
- `crates/me-editor/src/headless_canvas/physics.rs` 沿用相邻离屏验收器的 8 MiB 工作线程栈，修复 Debug 进程进入离屏验收前的主线程栈溢出。断言失败仍返回非零退出码。
- `assets/physics-2d-box-cast/assets/scripts/BoxCastChecks.js` 报出实际命中句柄。`crates/me-scene/src/box_cast_2d_probe.rs` 在 Play 世界解析句柄，核对实体名并将句柄换成数值型 `stable_id`。解析失败使该用例失败。定向测试从 `assets/physics-2d-box-cast/assets/scenes/Main.mscene.ron` 读取夹具记录，对账 15 个命中，并比较两种 QuickJS 会话的完整回执。

## 定向检查

所有证据路径以仓库根目录为基准。

| 命令 | 实际结果及退出码 | 证据 |
| --- | --- | --- |
| `cargo test --locked --offline -q -p me-scene --lib box_cast_script_entry_runs_at_f0_in_both_session_modes -- --nocapture` | 退出 0，1 项通过、0 项失败。两种 QuickJS 会话第 0 帧、第 0 固定步的 BC-01～05 回执一致，15 个命中的实体名和 `stable_id` 均与夹具一致。 | `tmp/docs-artifacts/task_9fc33ed6/box-cast-test.{log,exit}` |
| `& "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --nographics --verify-physics-2d-box-cast tmp/docs-artifacts/task_9fc33ed6/editor-box-cast --box-cast-project assets/physics-2d-box-cast` | 退出 0。Debug Editor 回执为第 0 帧、第 0 固定步，BC-01～05 全部通过；导出 JSON 与 RON 夹具对账退出 0，15 个命中均匹配。 | `tmp/docs-artifacts/task_9fc33ed6/editor-box-cast/box-cast-2d.json`、`editor-box-cast.{log,exit}`、`editor-box-cast-compare.{log,exit}`（同任务目录） |
| `cargo run --locked --offline -q -p me-editor --bin me-editor -- --nographics --verify-physics-2d tmp/docs-artifacts/task_9fc33ed6/raycast` | 首轮使用默认主线程栈，退出 −1073741571（`0xC00000FD`），尚未进入 F0 查询探针。 | `tmp/docs-artifacts/task_9fc33ed6/editor-physics.{log,exit}` |
| `cargo run --locked --offline -q -p me-editor --bin me-editor -- --nographics --verify-physics-2d tmp/docs-artifacts/task_9fc33ed6/raycast-retry` | 调整工作线程栈后的复跑正在受管队列中。 | `tmp/docs-artifacts/task_9fc33ed6/editor-physics-retry.{log,exit}` |
| `node --check assets/physics-2d-box-cast/assets/scripts/BoxCastChecks.js` | 退出 0。 | `tmp/docs-artifacts/task_9fc33ed6/js-check.{log,exit}` |
| `npm run check:asset-meta` | 退出 0，缺失、未跟踪、错误各 0。 | `tmp/docs-artifacts/task_9fc33ed6/asset-meta.{log,exit}` |
| `git diff --check`、`git diff --cached --check` | 退出 0。 | `tmp/docs-artifacts/task_9fc33ed6/diff-check.{log,exit}`（工作区检查） |

`box-cast-test.log` 的 SHA-256 为 `e5f0180bdf5d90e5dd286d7ff69ff4d1881201c9d74687d092eca4a389c47aaf`。

Debug Editor 导出的 `box-cast-2d.json` SHA-256 为 `00acdb88bf8774cc9eace0a3b40fa1a46a4d4b1b5b863b4705d5f05a472e1b97`。

定位首轮栈溢出时，复制 Debug Editor 到任务证据目录，将副本的 PE32+ 主线程栈保留量从 1 MiB 调为 8 MiB，同样以 `--nographics --verify-physics-2d tmp/docs-artifacts/task_9fc33ed6/raycast-stack-diagnostic` 运行。退出 0，F0 三次射线 TOI 为 1、7.5、1，点查询及完整离屏流程通过。诊断日志及退出码为 `tmp/docs-artifacts/task_9fc33ed6/stack-diagnostic.{log,exit}`，诊断副本已清理。

## 待批次验证

在同一集成 SHA 的冻结 Release 候选上，用 Editor、Player 分别执行 `--nographics --verify-physics-2d-box-cast <各端输出目录> --box-cast-project assets/physics-2d-box-cast`。逐字段对比各端的 `box-cast-2d.json`，核对命中实体名与夹具 `stable_id`；再执行 Editor 的 `--nographics --verify-physics-2d <输出目录>` 及 QA 记录的粒子查询回归。定向会话测试覆盖共享探针，冻结双端启动、打包和粒子回归留待该批验证。
