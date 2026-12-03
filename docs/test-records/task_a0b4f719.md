# task_a0b4f719 · 2D 蒙皮权重笔刷 Scene 状态图例

- 变更路径为 `docs/designs/sprite-skinning-2d-weight-brush-ue.md` 和本记录。规格冻结于 `origin/agentcrew/task_3ad18886@979c1142b6276e004e677e41532e5708541fcbcc`。
- `git rev-parse origin/agentcrew/task_3ad18886` 和 `git diff --exit-code 979c114 HEAD -- docs/designs/sprite-skinning-2d-weight-brush.md` 均退出 `0`。PowerShell 文档断言退出 `0`，核对了相对链接、五种状态、窄栏断点和固定笔画数值。
- PowerShell 固定笔画重算退出 `0`。以 `(0,0)` 到 `(8,0)` 的线段求六个顶点的最短距离，用 `r=8`、`s=.5` 重算目标权重并核对文档的标记和数值。拖动态 `v0` 为 `0 → .5`，`v1` 为 `.5 → .75`，`v2`～`v4` 位于零贡献边界，`v5` 在范围之外。核对参考屏幕端点 `(160,80)`、`(180,80)`、半径 `20 px` 及切线 `y=60`、`y=100`。
- `python scripts/verify-sprite-skin-weight-brush.py --fixture-only` 退出 `0`，核实 11 组资产配对、128 个手臂纹素和 4 个场景，并拒绝 20 个模拟证据异常。此模式只运行 Python 夹具检查，随运行清理临时模拟产物。
- WB-05 实机离屏验收未执行。当前工作树无 `tmp/shared-release-candidates/`，由 `task_32427295` 提供同 WB-04 的冻结 Release Editor、CLI、Player、适配器及指纹，再按 UE §4 执行。待测风险为窄栏焦点与命中、叠加层辨识度、取消帧恢复和 Game 画面隔离。批次产物路径为 `tmp/docs-artifacts/task_32427295/weight-brush/`。
