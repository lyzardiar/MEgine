# task_3169cd7b｜Canvas Scrollbar 规格交付记录

- 变更路径为 `docs/designs/canvas-scrollbar.md`、`docs/designs/canvas-standard-controls.md` §1.1 及本记录。规格编写基线为 `1200d91`。
- 快速检查覆盖 SB-01～08 编号、文档引用、手柄和滚动量算式、尺寸变化、独立模式以及半开轨道边界。通过 PowerShell 将 Python 断言脚本送入 `python -`，退出码 `0`。计算得到 `V=100/C=400/p=0.5` 时 `L=50/a=75/d=150`，目标内容变为 `250` 时 `L=80/a=60/d=75`。
- `git diff --check` 退出码 `0`。提交前对本任务三份 Markdown 执行 `git diff --cached --check` 与 `git diff --cached --name-status -- docs`。
- 待验证项为同一候选的 SB-01～08，含双端事件与几何对账、旧档、真实 Inspector `200 px` 命中、单笔撤销及 Play／Stop。候选复跑命令见规格 §6，原始产物路径为 `tmp/docs-artifacts/canvas-scrollbar/`。
- 实现风险集中在 fitted scroll 与常规 ScrollRect 的同步、捕获取消和历史归档重绑。验证记录须包含逐样本轴值、逻辑变更数和捕获结果。本轮为纯文档交付，功能验证状态待候选实现。
