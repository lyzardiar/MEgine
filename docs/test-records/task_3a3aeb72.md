# task_3a3aeb72 场景叠加对账

- 变更：`scripts/verify-additive-scene.py`、`scripts/test-verify-additive-scene.py`。
- 验证范围：报告步骤完整性、事件顺序、叠加身份隔离及卸载后新代次、部分主状态保留、错误码、Stop；无头子进程失败和报告缺失均拒绝。
- `python scripts/test-verify-additive-scene.py`：退出码 0，2 项测试通过；模拟缺报告、子进程非零、事件乱序、身份重复、状态漂移均被拒绝。模拟输出为临时目录，不构成真实候选证据。
- 待补：独立验证 A1–A5 全部断言及 C1、C2、C4–C6 的实际回执；当前脚本将 Single 矩阵标记未执行并始终返回 1，不能用于正式通过判定。尚未对冻结 Release 实跑；需要正式候选路径及其二进制验证。
- 风险：模拟正例并非由真实二进制生成，尚未证明对真实回执完全兼容。原始正式回执应写入 `tmp/docs-artifacts/task_3a3aeb72/`，当前无正式回执。
