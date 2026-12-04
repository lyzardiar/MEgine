# task_e1b1c1de：Canvas SpriteSwap 独立像素真值（部分完成）

- 变更：`scripts/audit-canvas-sprite-swap-fallback.py`，固定定义 fallback 的 8 组缺项，覆盖四个回放步、三个 ROI，并逐像素检查双端帧。来源为夹具 `fixture()` 中 NoTarget 的白色未绑定目标、Button 的作者图第 16 切片左半区及初始 On 第 11 切片，ROI 使用 `rois("fallback")`；非从候选截图取样生成。
- 候选 `c85ba264d8d3ca360a6eb38182b25df5a13e24cd`；原始审计 `G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/release-audit.json`；帧在同目录 `sprite-swap-matrix/fallback/`。原审计固定真值缺项 207：matrix 199、fallback 8。
- `python -B scripts/audit-canvas-sprite-swap-fallback.py G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/sprite-swap-matrix` 退出 0：8 组、16 次双端检查无差异。临时拷贝中篡改一个 ROI 像素及删除该帧，分别检出 1 和 2 项错误；临时目录已清理。脚本对任一错误退出非零。
- `python -B scripts/check-sprite-swap-source-truth.py` 退出 0：15 状态切片及源 RGBA 检查通过；此项不验证渲染。
- 未完成：matrix 的 199 组独立像素真值与覆盖门禁；本脚本仅审计上述 8 组，不能视为完整 207 组验收。候选原审计记录 keyboard Space 步 Editor/Player 48 像素不同、最大通道差 127，Player Toggle 为 Focused/13 而预期 Pressed/14；此真实失败未修复。原始矩阵报告 `sprite-swap-matrix/report.json`。
