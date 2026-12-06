# task_868eab29：传送带夹具与比较器

- 变更：保留提交 `5f6cdd5` 的 `assets/physics-2d-surface-effector/meproject.ron`、`assets/scenes/Main.mscene.ron` 及 `.meta`、比较器；澄清 `docs/designs/physics-2d-surface-effector.md` §4.2，并修正 `scripts/verify-surface-effector-2d.py`。
- 范围：SFE-01～07 共 26 个变体，两端各自独立真值及逐固定步对账。SFE-04 第 121 步前仅抬升 Y，校验 `x[135]-x[120]=0.30`，Exit 在 121；第 122 步前反号。SFE-06 wake_reverse 在第 61／121 步切换。
- 合成验证：`python tmp/docs-artifacts/task_868eab29/selftest.py`，退出码 0。正确轨迹每端 26 个变体通过；SFE-02 位移错号、SFE-01 漏事件和错步分别退出 1；SFE-04 错误位移 0.28 在步 135 退出 1，Exit 移至步 122 在步 122 退出 1。逐项报告与回执位于 `tmp/docs-artifacts/task_868eab29/`，均为合成观测而非引擎实测。
- 资产 sidecar：原提交暂存检查 `npm run check:asset-meta` 退出码 0，missing/untracked/errors 均为 0。
- 待测：生产 Cook 和双端真实运行矩阵由 `task_a7a77bce` 执行；SFE-08～10 及视觉证据由对应任务覆盖。
