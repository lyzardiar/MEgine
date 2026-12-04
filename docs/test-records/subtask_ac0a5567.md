# subtask_ac0a5567 · Sprite 部件换装无头回放

依据 `docs/designs/sprite-skinning-2d-part-swap.md`（`adb00b9`）§4–5 和换装 Inspector 视觉规格（`7d85226`）。

## 变更范围

- `crates/me-scene/src/{lib.rs,sprite_swap_replay.rs}` 提供双端共用的夹具调度和生产渲染提取日志。F0～F30 记录动画 tick、共享矩阵求值累计次数、成员稳定 ID、作者／生效／待消费部件、源 Sprite GUID 与切片、世界顶点、袖端和去重后的拒绝。F31～F33 补测同类别有效／无效交错和重复入队。
- `crates/me-editor/src/{headless_canvas.rs,headless_skinning_2d.rs,headless_skinning_2d/swap.rs}` 从 Editor Game compositor 离屏读取像素，经现有 Inspector 和 Play／Pause／Step／Stop 控件取证，覆盖正常／200 px 窄栏、无效项、作者保存重开、历史场景解码及 Stop 快照恢复。
- `crates/me-player/src/{main.rs,sprite_swap_replay.rs}` 从 Cook 场景使用 Player 固定步和 Presentation 离屏回放，共用生产换装队列。单独的故障入口消费 Player 启动预检结果。
- `scripts/verify-sprite-skinning-2d-swap.py` 消费同一冻结候选的三程序，核对逐步日志、六帧颜色探针和双端 RGBA、Pause 重绘、七种隔离故障变体、作者事务与归档，以及旧蒙皮基线和 Inspector 证据。

## 本次局部校验

| 命令或操作 | 实际结果 |
| --- | --- |
| `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only --fixture-root ../task_62a650eb` | 退出 0。父工作树的夹具提交 `cfea322`，7 对资产、3 组网格、6 帧探针，SHA-256 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。 |
| 对脚本执行 Python `ast.parse`，对三个新增 Rust 模块分别运行 `rustfmt --edition 2024 --emit stdout <file>` | 退出 0，语法解析通过。 |
| 用 `python -B -` 经 `runpy.run_path` 调用驱动的 `mutate` 和 `same_pixels` | 退出 0。七种变体各自写入 `tmp/docs-artifacts/swap-smoke-*` 隔离项目，原夹具指纹保持一致。相同 RGBA 通过，单像素差异报出精确数量。临时样本已清理。 |
| `cargo check -p me-editor --message-format=short` | 退出 1。当前任务分支基于 `15f52c6`，`me-scene` 报 E0432，缺少上游 `crate::sprite_parts_2d`，检查在依赖包停止。运行时和 Inspector 合入后须按原命令复验。 |

## 冻结候选复现

需要 Python 3.11+ 和 Pillow。候选目录提供同一集成 SHA 的 `me-cli`、`me-editor`、`me-player`。基线目录提供实现前对应 SHA 的 Editor、Player。缺少基线参数时，报告将 SW-04 标为未执行。

```powershell
crew-build -- python -B scripts/verify-sprite-skinning-2d-swap.py --binary-dir "tmp/shared-release-candidates/<shortSha>" --commit "<sha>" --baseline-dir "<baselineDir>" --baseline-commit "<baselineSha>"
& "<candidateDir>/me-editor.exe" --nographics --verify-sprite-skinning-2d-swap replay "<sourceProject>" assets/sprite-skinning-2d-swap/scenes/Swap.mscene.ron "<newEditorOutput>"
& "<candidateDir>/me-player.exe" --nographics --verify-sprite-skinning-2d-swap replay "<cookedProject>" assets/sprite-skinning-2d-swap/scenes/Swap.mscene.bin "<newPlayerOutput>"
```

在 `tmp/docs-artifacts/` 下指定新的输出目录。驱动默认使用 `tmp/docs-artifacts/sprite-skinning-2d-swap/<runId>/`，保留 `report.json`、实际命令、退出码、二进制与夹具指纹、逐步日志和离屏 PNG。Editor 的 `session`、`inspect`、`inspect-narrow` 模式会保存场景，请使用隔离项目副本。

## 待批次验证

`task_3ea5fbda` 负责冻结 Release 和执行 SW-01～05，范围包括 Player 启动阻断、Cook 依赖与归档、六帧双端像素和旧版基线。`task_b8c3769e` 使用同候选的常规／窄栏离屏证据走查 Inspector。当前隔离分支仍待运行时与 Inspector 接口合入，夹具通过记录仅覆盖数据和真值。
