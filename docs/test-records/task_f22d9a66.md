# task_f22d9a66｜2D 点重叠查询规格验证

变更 `docs/designs/physics-2d-overlap-point.md` 与本记录。纯文档任务，功能批次计数为 0。

| 范围 | 命令或操作 | 实际结果 |
| --- | --- | --- |
| 物理入口、宿主与 SDK | `rg -n 'intersect_point\|capsuleCast2D\|overlapPoint2D' crates`，复核点查询、脚本分发与 TypeScript 声明 | 退出码 `0`。已有 Rust 点查询和 Editor 原生探针，现有脚本接口缺少点查询。 |
| OP2-01 至 OP2-09 文档真值 | `python tmp/docs-artifacts/task_f22d9a66/check-spec.py` | 退出码 `0`。独立复算 41 条几何与快照预期、11 条过滤预期，校核排序键与回执 JSON 示例。脚本在本地临时目录。 |
| 提交完整性 | `git diff --cached --check` 与 `git diff --cached --name-status -- docs` | 退出码均为 `0`。暂存区只含规格和本任务测试记录。 |

待实现后的无头运行时验收覆盖 OP2-01 至 OP2-09 和热重载作用域。无运行时构建、截图或报告。高风险边界为边链阈值等号、Tilemap 跨 chunk 去重、旧实体句柄在同索引复用后仍正确，以及发布前后的脚本可见性。双端报告按规格第 4 节写入 `tmp/docs-artifacts/task_f22d9a66/`。
