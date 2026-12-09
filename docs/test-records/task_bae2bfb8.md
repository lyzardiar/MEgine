# task_bae2bfb8 · Canvas 像素对齐规格

- 变更 `docs/designs/canvas-pixel-snap.md` 和本记录。基线 `0d4167b`。
- 范围核对 Canvas Scaler、锚点、Overlay 投影、Image/RawImage、RectMask2D、输入和旧归档。直角分支现用局部逆变换判边，后续按 CPS-07 核对轴交换时的目标边界归属。
- 真值检查 `python tmp/docs-artifacts/task_bae2bfb8/check-truth.py`，退出码 `0`。脚本从规格读取两档边坐标，使用十进制算术独立计算投影、取整和矩形归属。通过 `64` 个边坐标值、`114` 项坐标断言和文档内本地链接检查。原始校验脚本和 `truth-check.txt` 保存在该本地临时目录。
- 文档检查 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`，退出码均为 `0`，暂存区为本规格和本记录。
- 待批次验证 CPS-01～09 的生产链路，包括 Editor Game 与 Player 离屏画面、实际 Click、旧档读写和原有视图回归。直角边命中、实际目标映射和精确栅格边缘由运行时夹具取证。本轮为规格交付，不计入功能测试批次。
