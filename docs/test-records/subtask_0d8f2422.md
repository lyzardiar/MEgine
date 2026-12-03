# subtask_0d8f2422 权重笔刷离屏验收

候选 b0d93dd693affe7536335ac10e3683770d75f1c6，Windows x64 Release；candidate.json SHA-256 `814236d9fb8125402590ead8b8f1bf573e8ca8610eee590ec6e1824e18230a7f`。三个可执行文件的 SHA-256 与清单一致。适配器 Vulkan / AMD Radeon RX 6800 XT，vendor 4098，device 29631。

命令：`crew-build -- python -B scripts/verify-sprite-skin-weight-brush.py --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/b0d93dd --out G:/work/github/MEgine/tmp/docs-artifacts/task_32427295/b0d93dd/wb`。退出码 1。Editor 无图形入口、两次 cook、四次 Player 离屏抓帧退出码均为 0；完整参数见 verification.json。`python -B scripts/verify-sprite-skin-weight-brush.py --fixture-only` 退出码 0，11 对、128 纹素、4 场景，20 项模拟损坏被拒绝。

- WB-01：报告与独立脚本核对通过；v0 权重 (1,1) → (1,0.5)/(2,0.5)，v1 (1,0.5)/(2,0.5) → (1,0.25)/(2,0.75)。
- WB-02：报告与独立脚本核对通过，包含历史、取消、重做、共享 Rig、保存重开及资产不变量。
- WB-03：报告与独立脚本核对通过，包含六种非法权重、Play 禁写与外部修改冲突。
- WB-04：正式脚本在几何核对提前失败，尚未完成其正式像素门禁。对现有帧补充核算：编辑前 tick 0、30 及编辑后 tick 0、30，四组 320×180 Editor/Player RGBA 全帧差异均 0；Editor 编辑前后 tick 0 差异 0，tick 30 差异 166 像素。两端几何报告各顶点屏幕坐标最大误差 0.00000358 px；编辑后 tick 30 v0=(165,95)、v1=(172.5,87.5)。tick 30 采样 RGBA： (168,90) (255,0,0,255) → (0,255,0,255)；(173,85) (255,0,0,255) → (0,255,255,255)；(180,76) (0,255,255,255) → 同值；(164,84) (0,0,255,255) → 同值。补充核算不替代修复后的正式脚本重跑。

缺陷：`scripts/verify-sprite-skin-weight-brush.py:103` 整数期望值要求实际类型严格为 int；第 182 行将整数 tick 与报告中的 `0.0` 比较，导致 `expected 0, got 0.0`。用上述命令复现；建议修正数值类型比较并重跑 WB-04。原始证据 `G:/work/github/MEgine/tmp/docs-artifacts/task_32427295/b0d93dd/wb/`，其中 report.json SHA-256 `3d8e829c9d03b7a1ff16ed78a4e793faef26113cd77cdfc94b2b163c0b825ea4`，verification.json SHA-256 `1fe054cbe7cd4ba65fa4867edd4d41e4d395a448d8d2808e0f16a0cf39b9beaf`。图像在 `scene/{enter,hover,drag,cancel,invalid,narrow}.png` 和 `{before,after}/{editor,player}-f{0,30}.png`。
