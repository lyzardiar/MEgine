# task_adedf04c｜2D 车轮关节规格验证

变更 `docs/designs/wheel-joint-2d.md` 与本记录。范围为作者字段、悬挂约束、角驱动、绑定生命周期、场景和 Prefab 归档，以及 WJ2-01～07 独立真值。

| 检查 | 命令或操作 | 结果 |
| --- | --- | --- |
| 夹具编号、规格链接和独立数值 | `python tmp/docs-artifacts/task_adedf04c/check_wheel_oracles.py` | 退出码 0。静态下沉窗口最大位置偏差约 `3.7e−13 m`。F32 临界阻尼与无物理阻尼能量之比为 `0.02920042`。 |
| 暂存空白与文档路径 | `git diff --cached --check` 和 `git diff --cached --name-status -- docs` | 退出码均为 0。暂存规格和本任务记录两个 Markdown。 |

待测为实现候选的 Editor 和生产 Cook Player 无头 WJ2-01～07，包括固定步、接触过滤、Prefab 重映射和旧版真实归档迁移。本次交付为纯文档，运行态的求解排序、过滤生效时点和二进制布局待实现验证。

本地计算脚本与日志保存在 `tmp/docs-artifacts/task_adedf04c/`，日志为 `check-wheel-oracles.txt`。
