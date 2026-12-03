# task_aa6066b2 · WB-04 骨骼 tick 校验

## 变更

- `scripts/verify-sprite-skin-weight-brush.py` 的 `TwoJointArm.tick` 复用有限数值检查，按精确数值等值接受 JSON 整数和浮点数。`steps` 仍要求整数，几何、适配器、图像尺寸、RGBA 和采样断言保持原样。
- `--fixture-only` 同时覆盖浮点和整数 tick，新增对近似但不等的 tick、F0 布尔值和浮点 `steps` 的拒绝检查。

## 定向验证

在任务工作树执行以下命令。原始报告、帧和本地产物位于共享仓库 `G:/work/github/MEgine/tmp/docs-artifacts/`。

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `python -B scripts/verify-sprite-skin-weight-brush.py --fixture-only` | 模拟夹具通过，23 处篡改均被拒绝。 | `0` |
| `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_aa6066b2/replay-wb04.py G:/work/github/MEgine/tmp/docs-artifacts/task_32427295/b0d93dd/wb` | 直接调用修正后的 `check_projects`、`check_editor` 和 `verify_pixels`。F0/F30 的 4 个合法整数与浮点变体通过，20 个错误 tick、布尔值、字符串及非有限变体被拒绝，另有 2 个浮点 `steps` 被拒绝。 | `0` |
| `git diff --check` | 差异格式通过。 | `0` |

复用 b0d93dd 的原始 `report.json`、8 份几何报告和 8 张离屏帧。4 组 Editor／Player 解码 RGBA 均为零差，编辑前后 F0 为零差，F30 变化 166 像素，首差 `(170, 72)`。8 份几何报告的最大屏幕误差为 `3.5763e-6 px`，F30 固定采样全部通过。原始报告 SHA-256 为 `3d8e829c9d03b7a1ff16ed78a4e793faef26113cd77cdfc94b2b163c0b825ea4`。验证前后核对 22 个原始文件的 SHA-256。定向脚本和日志保存在共享仓库 `tmp/docs-artifacts/task_aa6066b2/{replay-wb04.py,replay-wb04.log}`。

## 待批次验证

由 `task_32427295` 使用冻结候选及新的输出目录复跑正式 WB-04 门禁。本次覆盖原始产物的离线对账，正式入口重新生成报告和抓帧的流程留给该批次。
