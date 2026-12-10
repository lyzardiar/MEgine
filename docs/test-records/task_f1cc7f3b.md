# task_f1cc7f3b｜CPU 2D 粒子运行状态规格校验

## 变更与检查范围

- `docs/designs/particles-2d-script-state.md` 定义读取接口、快照发布、播放状态、清空与失效边界，包含 PST-01 至 PST-08。
- 对照 `crates/me-vfx/src/runtime.rs`、`crates/me-vfx/src/simulation.rs`、`crates/me-vfx/src/emission.rs`、`crates/me-script/src/lib.rs`、`crates/me-editor/src/scene_ops.rs`、`crates/me-player/src/main.rs` 的现有时序与模拟行为。

## 本轮检查

| 命令或操作 | 实际结果 | 退出码 |
| --- | --- | --- |
| `node -`，用 `node:fs` 和 `node:assert/strict` 检查规格表格、相对链接，以 `0 <= 当前步 - 出生步 < 2` 复算默认寿命，并从作者窗口和存量复算有限会话状态 | 8 个连续用例、7 个相对链接通过。复算通过的存量序列包括非循环耗尽 `0,2,2,0,0`、暂停及单步 `2,2,2,2,0`、Clear 后 F2 的 1 粒、Restart 后 F4 的 2 粒、仅手动会话 `0,1,1,0,0` 及环形保留至清空 `0,1,1,1,1,0`。 | 0 |
| `git diff --cached --name-status -- docs` | 暂存区仅新增规格与本任务记录。 | 0 |
| `git diff --cached --check` | 暂存差异检查通过。 | 0 |

## 待实现与批次验证

- 接口落地后按规格第 4 节执行共享模拟、脚本主机和无头端到端验收。优先验证固定回调与步后回调观察到的发布顺序、暂停单步、零步生命周期更新及索引复用。本次为纯文档交付，运行时测试未执行。
- 本次检查输出仅在终端。实现后的原始验收证据保存至 `tmp/docs-artifacts/task_f1cc7f3b/`。
