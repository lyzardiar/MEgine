# task_748ff30c｜AspectRatioFitter 规格交付记录

- 变更路径为 `docs/designs/canvas-aspect-ratio-fitter.md`、`docs/designs/canvas-auto-layout.md` §4 及本记录。规格编写基线为 `5a08bf4`。
- 在 PowerShell 将 Python 几何断言送入 `python -`，退出码 `0`。检查 AR-01～08 编号、Markdown 引用、四种模式、非中心枢轴、父框 Resize、Clip 探针与滚动钳制。16:9 下 `320×180` 双向一致，`400×300` 父框适配 `400×225`、覆盖 `1600/3×300`。内容收缩时滚动偏移由 `180` 钳到 `80`。
- `git diff --check` 退出码 `0`。提交前检查 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`。
- 纯文档交付。待候选验证 AR-01～08 的双端逐帧矩形、像素和命中，另测真实 Inspector 200 px、事务、旧档与 Play／Stop。风险集中在宽依赖文本测量、组槽位分配、fitted scroll 状态交接。复跑入口见规格 §5，候选原始产物路径为 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/`。
