# subtask_561da9a5 Animator 双端固定步及图兼容复验

- 候选：`735f657157d098d1c9f01802586832e2d3abbc73`，Windows x86_64 Release，复用 `G:/work/github/MEgine/tmp/shared-release-candidates/735f657/candidate.json`。Editor SHA-256 `447a25bed983aa652d3ecd8acefff6ab368878110a3bb2ac6104ec9221805608`；Player SHA-256 `d7de134d868ce6b27b9101a25655cb523d8a4e00b24170577b50c15a70d9e911`，均与候选清单一致。
- 本任务只新增此记录；执行输入为 `scripts/verify-animator-override-layer.py` 和候选程序。原始日志、隔离工程、轨迹、运行脚本与回执位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_f1ad6e6e/735f657/runtime/`。
- 执行：`python G:/work/github/MEgine/tmp/docs-artifacts/task_f1ad6e6e/735f657/runtime/run-regression.py`，退出码 `0`。各子命令及退出码完整记录于 `receipt.json`。脚本执行 `--prepare`、Editor `--nographics --verify-animator-override-layer`、Player `--nographics --animator-override-layer-trace`，双端分别执行 `--check`、`--check-special`，以及 Editor `--compatibility`；各子命令均退出 `0`。
- 11 对完整 JSON 轨迹逐项相等：`weight-0`、`weight-25`、`weight-50`、`weight-100`、`override-transition`、`override-missing-tracks`、`legacy-with-override`、`legacy`、`override-interrupt`、`override-locked`、`override-budget`，均通过。检查器覆盖缺轨 F4、旧档 F30、打断冻结、锁定触发器及共享事件预算。
- 兼容图：1D 三案、2D 五案、子状态机一案，基础图分别与覆盖权重 0 和 0.5 对照，全部通过。
- `receipt.json` SHA-256：`8b25236ba8ed1697818dfbced4207c43d84adaa8414947013ee0531ade6de76c`；`compatibility/compatibility.json` SHA-256：`5ddafda9a306376b3176612ac0b1a9d9dc623ab0dc2d74834851145f9045067c`。
- 未执行项：作者三档和骨骼四案依任务要求复用父任务 `6559782` 的结果；Cooked Player VFS 不在本单范围。无本次回归失败项。
