# task_8563ea1f｜2D 接触点查询规格校验

## 变更与检查范围

- `docs/designs/physics-2d-contact-query.md` 定义脚本结果、固定步发布、筛选、排序和生命周期，包含 CT2-01 至 CT2-10。
- 对照 `crates/me-physics/src/world2d/step.rs`、`crates/me-physics/src/world2d/report.rs`、`crates/me-physics/src/colliders2d.rs`、`crates/me-physics/src/events2d.rs` 和 `crates/me-script/src/lib.rs` 中的现有时序与表示。

## 本轮检查

| 命令或操作 | 实际结果 | 退出码 |
| --- | --- | --- |
| `python -`，用 `Path` 和正则检查用例编号、Markdown 表格列数和相对链接，并用 `fractions.Fraction` 复算圆对、相切、间隙、双点接触、块顺序和层位 | 10 个连续用例、7 个相对链接通过。CT2-01 至 CT2-04 所列分数与排序核验通过。 | 0 |
| `git diff --cached --name-status -- docs` | 暂存区仅新增规格与本记录。 | 0 |
| `git diff --cached --check` | 暂存差异通过空白及冲突标记检查。 | 0 |

## 待实现与批次验证

- 接口实现后，按规格第 4 节执行共享物理测试及无头 Editor Play、Cooked Player 脚本验收。CT2-10 随配对忽略接入验证。当前文档任务无运行时通过或失败计数。
- 实现验证重点为求解锚点的发布时点、零步撤销槽代及实体索引复用。保存实现验收产物至 `tmp/docs-artifacts/task_8563ea1f/`，本轮命令输出仅在终端，无本地原始产物。
