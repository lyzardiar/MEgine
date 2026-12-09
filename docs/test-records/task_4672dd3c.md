# task_4672dd3c｜2D 刚体点速度规格校验

- 变更路径为 `docs/designs/rigidbody-2d-point-velocity.md` 和本记录。交付范围为世界点和局部点脚本契约、物理发布时序及 PV2-01 至 PV2-10 验收定义。
- 核对共享物理登记、同步和固定步、脚本宿主、原生与 Web 分派、SDK 声明及 Editor Play 与 Player 的启动路径。
- 数值复核执行 `python tmp/docs-artifacts/task_4672dd3c/check_truth.py`，退出码 0。检查 10 个连续用例编号，并以旋转轨迹中心差分复核 PV2-01 至 PV2-05 和 PV2-08 共 8 组世界点与局部点，最大分量误差为 `1.35e-9`。另复核 PV2-07 的初始分离条件和 PV2-09 的运动学速度商。临时检查脚本位于上述本地路径。
- 提交前执行 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`，退出码均为 0，暂存区仅包含本规格与本记录。
- 实现后待测 PV2-01 至 PV2-10 的运行时结果，重点覆盖原生命令应用与物理发布之间的可见性、失效与同索引新代数、Editor Play 与 Player 一致性，以及原生与 Web 脚本分派。此轮为纯规格交付，未执行运行时测试或构建。
