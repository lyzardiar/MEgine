# task_1d24bb6f · 2D Sprite 蒙皮共享骨架与部件换装

- 变更路径为 [换装规格](../designs/sprite-skinning-2d-part-swap.md)、[首版规格 §5.3](../designs/sprite-skinning-2d.md) 和本记录。基线为本任务工作树提交 `7fa61fc`。
- 在 PowerShell 中用 `@'…'@ | python -` 读取换装规格 §4 的表格，按 `world = ((px+0.5−160)/20, (90−py−0.5)/20)` 取像素中心。将袖件探针绕 `(1,0)` 反向旋转 `3n°` 后与表内绑定矩形比较，验证帧号、刻度、角度和部件 ID，并检查 Markdown 文件链接与首版回链。六帧、18 个探针及链接检查通过，退出码 0。
- 待验证 SW-01～SW-05，含 Cook 后的 Player、Editor Game、历史归档及旧场景逐像素对照，见换装规格 §5。关键风险是部件切换后残留旧切片或网格、组根时钟重置，以及 Stop 后运行覆盖泄漏到作者态。
- 本轮为纯规格校验，命令输出保留在任务回执，无本地产物。后续原始证据写入 `tmp/docs-artifacts/`。
