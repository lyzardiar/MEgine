# task_e1b1c1de：Canvas SpriteSwap 独立像素真值（部分完成）

- 变更：`scripts/audit-canvas-sprite-swap-fallback.py`，固定定义 fallback 的 8 组缺项，覆盖四个回放步、三个 ROI，并逐像素检查双端帧。来源为夹具 `fixture()` 中 NoTarget 的白色未绑定目标、Button 的作者图第 16 切片左半区及初始 On 第 11 切片，ROI 使用 `rois("fallback")`；非从候选截图取样生成。
- 候选 `c85ba264d8d3ca360a6eb38182b25df5a13e24cd`；原始审计 `G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/release-audit.json`；帧在同目录 `sprite-swap-matrix/fallback/`。原审计固定真值缺项 207：matrix 199、fallback 8。
- `python -B scripts/audit-canvas-sprite-swap-fallback.py G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/sprite-swap-matrix` 退出 0：8 组、16 次双端检查无差异。临时拷贝中篡改一个 ROI 像素及删除该帧，分别检出 1 和 2 项错误；临时目录已清理。脚本对任一错误退出非零。
- `python -B scripts/check-sprite-swap-source-truth.py` 退出 0：15 状态切片及源 RGBA 检查通过；此项不验证渲染。
- 未完成：matrix 的 199 组独立像素真值与覆盖门禁；本脚本仅审计上述 8 组，不能视为完整 207 组验收。候选原审计记录 keyboard Space 步 Editor/Player 48 像素不同、最大通道差 127，Player Toggle 为 Focused/13 而预期 Pressed/14；此真实失败未修复。原始矩阵报告 `sprite-swap-matrix/report.json`。

## 返工：Overlay 全覆盖（仍有待核实项）

- 新增 `scripts/audit-canvas-sprite-swap-overlay.py`：以独立回放状态表、槽位固定 RGBA、显隐及遮罩规则映射 matrix 42 步、8 个 ROI，合并 fallback 8 组，检查原审计 207 缺项与回放报告一致；额外检查所有 matrix ROI，包括原先已有真值的 keyboard/Toggle。报告每项回放步、控件、ROI、双端路径规则、期望及像素差。
- 命令：`python -B scripts/audit-canvas-sprite-swap-overlay.py G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/sprite-swap-matrix G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/release-audit.json --output tmp/docs-artifacts/task_e1b1c1de/overlay-audit.json`。退出 1；207/207 缺项有映射，688 次双端 ROI 比较。报告包含 keyboard/Toggle Player 48 像素差、最大通道差 127，与原始失败一致。
- 临时复制帧后执行探针：篡改像素、删除帧、删减缺项清单均被检出（探针退出 0）；脚本对任何审计失败退出非零。临时副本已清理。
- 尚未完成：禁用且已选中时独立勾选图按默认禁用乘色与直线 alpha 混合推导为 (136,180,185,255)，实际双端为 (136,191,194,255)，两步各 112 像素、最大差 11。尚未排除渲染色彩空间或合成细节导致计算假设有误；该两步预期为暂定值，不能签收为独立真值，也不能将其当成已确认引擎缺陷。须核实合成规则后更新并重审。不得据此声称 207 组全部通过。
