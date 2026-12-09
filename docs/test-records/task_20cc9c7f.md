# task_20cc9c7f｜2D 相对关节 UE 验证记录

- 变更路径为 [relative-joint-2d-ue.md](../designs/relative-joint-2d-ue.md) 与本记录。复核 [相对关节约束契约](../designs/relative-joint-2d.md) §1～5、2D 物理 Inspector、现有关节选择器、表单及 Scene 2D 图元入口。
- 执行 `python tmp/docs-artifacts/task_20cc9c7f/verify_spec.py`，退出码 0。验证 3 个相对链接、RJ-UE-01～07 连续编号、实体与世界偏移捕获、Scene 目标位姿和输入边界归一值。本地校验脚本位于 `tmp/docs-artifacts/task_20cc9c7f/`。
- 执行 `git diff --cached --check` 与 `git diff --cached --name-status -- docs`，退出码均为 0。暂存区仅含本任务的两份 Markdown 文档。
- 待实现候选完成后离屏回放 RJ-UE-01～07。需要同一 Windows Release Editor 候选、源码提交和 Editor SHA-256。重点复核窄栏错误态边界、连接失效时的原 ID 保留、自动捕获与变换同事务撤销、图元透传及视口隔离。实际界面与运行时未执行，约束与生产 Cook 采用上游 RJ-01～09 的批次验证。
