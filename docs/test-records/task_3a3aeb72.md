# task_3a3aeb72 场景叠加对账

- 变更：`scripts/verify-additive-scene.py`、`scripts/test-verify-additive-scene.py`。
- 验证范围：报告步骤完整性、事件顺序、叠加身份隔离及卸载后新代次、部分主状态保留、错误码、Stop；无头子进程失败和报告缺失均拒绝。
- `python scripts/test-verify-additive-scene.py`：退出码 0，2 项测试通过；模拟缺报告、子进程非零、事件乱序、身份重复、状态漂移均被拒绝。模拟输出为临时目录，不构成真实候选证据。
- 待补：独立验证 A1–A5 全部断言及 C1、C2、C4–C6 的实际回执；当前脚本将 Single 矩阵标记未执行并始终返回 1，不能用于正式通过判定。尚未对冻结 Release 实跑；需要正式候选路径及其二进制验证。
- 风险：模拟正例并非由真实二进制生成，尚未证明对真实回执完全兼容。原始正式回执应写入 `tmp/docs-artifacts/task_3a3aeb72/`，当前无正式回执。

## 本轮增量（基线 668ba89）

- Player 叠加探针显式使用 Editor 输出的 `sandbox`；新增双端 Single 基础和 GPU 驻留探针启动、核心字段校验，Editor 额外校验 Stop；启动前删除各自旧回执，防止沿用过期证据。
- `python scripts/test-verify-additive-scene.py`：退出 0，2 项通过，覆盖缺报告、子进程非零、事件乱序、身份重复及状态漂移；仅为模拟检查。
- 用 `reconcile` 读取 `G:/work/github/MEgine/tmp/docs-artifacts/task_9f36c33e/debug-{editor,player}/verification.json`：两端均通过，属于现有真实回执兼容检查，不代表本次端到端启动通过。
- `crew-build -- python scripts/verify-additive-scene.py G:/work/github/MEgine/target/release --output tmp/docs-artifacts/task_3a3aeb72/current`：受管队列持续排队，未开始运行，已中断；无退出码或本次产物。拟测二进制 SHA-256：Editor `a6d96cef221ee5ff6cf60ffd6347c668a961c1195d727e72fff9141dd60447ed`；Player `b99b47a51829ff70c99ba40acaa980180a006b25a16bd6164a17caab2a10287c`。这不是冻结候选。
- 未完成：C1 双端标准启动、C2 旧工程标准启动与重排、Single 完整逐项核对及真实双端端到端复跑。汇总仍固定失败，不能交付正式验收；需要补齐并验证真实正例退出 0 后交 task_d451ba5c。
