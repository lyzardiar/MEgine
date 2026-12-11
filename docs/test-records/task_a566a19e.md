# task_a566a19e｜2D 区域效应器 UE 规格校验

- 变更为 `docs/designs/area-effector-2d-ue.md` 与本记录。覆盖单选作者入口、200 px Inspector、区域反馈与显式禁用、撤销重做、Scene 投影与可见范围。 [UE 规格](../designs/area-effector-2d-ue.md)
- `git diff --exit-code 2b8191a HEAD -- docs/designs/area-effector-2d.md` 退出 `0`，当前前置规格与获批版本一致。用 `python -` 检查 AE2-U01 至 AE2-U07 连续编号、九态顺序及线型、4 个本地链接，并独立以 `旋转 × (缩放 × Offset) + 平移` 复算两组锚点，以物理角加局部角复算朝向。退出 `0`，结果为锚点 `(3.5,5)`、`(3,2)`，朝向 `120°`、`300°`。
- `git diff --cached --check` 与 `git diff --cached --name-status -- docs` 退出 `0`，暂存范围为本任务的两份 Markdown。
- AE2-U01 至 AE2-U07 的候选运行走查待集成批次执行。使用共享验证单提供的 Windows Editor／Player 及二进制 SHA-256。历史 AF 已有作者与画面对照，可复用为基线。200 px 实际回放、缺区域与关闭并存、显式关闭档往返及所有可见范围切换需按新用例分别取证。 [历史 AF 验证记录](task_bf15c973.md)
- 本轮为纯文档变更，未执行构建、候选运行或离屏抓帧。检查结果输出到控制台，无本地原始产物。候选验证产物路径为 `tmp/docs-artifacts/task_a566a19e/`。
