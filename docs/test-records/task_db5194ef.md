# 2D 碰撞体对忽略规格验证

- 变更路径为 `docs/designs/physics-2d-ignore-collision.md` 和本记录。验证范围为规格差异、相对链接、用例编号，以及与现有固定步、事件和查询入口的契约核对。
- 文档检查执行 `git diff --cached --check`、`git diff --cached --name-status -- docs`，并用 PowerShell 核对文档的相对链接与 IC2 编号。检查均退出 0。暂存区文档只有这两份 Markdown。
- IC2-01 至 IC2-10 的原生及双端无头执行待功能实现后纳入批次。需覆盖的重点是休眠配对刷新、CCD、传感器最终位姿补判和换柄时的事件去重。
- 本轮没有生成运行产物。实现验收的本地证据可写入 `tmp/docs-artifacts/task_db5194ef/`。
