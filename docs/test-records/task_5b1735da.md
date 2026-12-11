# task_5b1735da｜2D 浮力效应器规格校验

- 本次提交 [固定步浮力与阻尼规格](../designs/buoyancy-effector-2d.md) 和本记录。审查范围为水平液面、形状面积及质心、浮力和阻尼、过滤与多形状计量、旧档及 Cook 契约。
- `python tmp/docs-artifacts/task_5b1735da/check_spec.py` 退出码 `0`。独立使用圆截面数值积分、盒裁剪三角面积和有理数步进复算 BE2-01 至 BE2-06 的几何与数值；检查 BE2-01 至 BE2-07 编号连续、12 个本地链接有效，核对当前场景 schema 72 和 `MSCENE72`。控制台结果保存于 `tmp/docs-artifacts/task_5b1735da/spec-check.txt`。
- `git diff --cached --check` 和 `git diff --cached --name-status -- docs` 退出码均为 `0`。暂存区只含本任务的规格及记录。
- 待实现后按规格第 5 节执行固定步、归档和生产 Cook／无头 Player 验收。本轮是纯规格交付，未运行引擎。多形状用例需在物理层挂入同一刚体的两个实际形状，生产 Cook 用例需从打包 BIN 启动。运行证据存放于 `tmp/docs-artifacts/task_5b1735da/`。
