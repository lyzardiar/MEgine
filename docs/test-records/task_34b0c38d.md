# task_34b0c38d · 2D 蒙皮权重笔刷独立对账

规格取自 `979c114` 的 `docs/designs/sprite-skinning-2d-weight-brush.md` §§4–5。交付 `scripts/verify-sprite-skin-weight-brush.py` 和本记录。脚本使用 Python、Pillow 和 blake3，复用现有 Sprite 蒙皮夹具及 PNG 解码，按规格独立核算六顶点、四槽权重和屏幕坐标。

## 本次验证

| 命令或操作 | 实际结果 | 退出码 |
| --- | --- | --- |
| `python scripts/verify-sprite-skin-weight-brush.py --fixture-only` | 11 组资产与侧车、128 个源纹素、4 个场景通过。模拟 WB-01～04 证据通过，模拟 F30 前后差 2 像素。20 处篡改均定位并拒绝，覆盖骨骼、命中、槽位、历史、投影、资产指纹、诊断、JSON 坐标、适配器、设备尺寸、RGBA 和 F0/F30 前后判定。 | 0 |
| 用 Python `unittest.mock` 替换 `Candidate.invoke`，对 `verify_candidate` 分别回放原始模拟产物和篡改后的 `after/player-f30.json` | 两轮各核对 7 次调度，完整模拟证据通过，篡改 `v1` 的 F30 横坐标后由 `vertices[1].screen_px[0]` 定位并拒绝。 | 正常 0，篡改 1 |
| `python scripts/verify-sprite-skin-weight-brush.py --binary-dir <不存在的候选目录> --out <本地回执目录>` | 按缺失的 `me-editor.exe` 路径报错，`verification.json` 记录 `passed=false`。 | 1（预期） |

本地证据保存在 `tmp/docs-artifacts/task_34b0c38d/mock-driver.json` 和 `tmp/docs-artifacts/task_34b0c38d/missing-candidate-438b4c48/verification.json`。

## 待批次验证

`task_32427295` 使用包含 `task_690c7f0f` 无头入口的冻结候选执行。命令在仓库根目录运行，使用独立的输出路径。

```powershell
crew-build -- python scripts/verify-sprite-skin-weight-brush.py --binary-dir tmp/shared-release-candidates/<shortSha> --out tmp/docs-artifacts/<run-id>/weight-brush
```

脚本保留 Editor 的 `report.json`，另写 `verification.json`，记录候选二进制 SHA-256、命令退出码、WB-04 最大屏幕误差、F30 差异像素数及首差像素。待验证范围为真实 WB-01～03 回放、同适配器 Editor／Player 逐像素对账及 WB-05 视觉审查。冻结候选与 Editor 报告结构需随集成提交核对，完整运行证据保存在上述 `--out` 目录。
