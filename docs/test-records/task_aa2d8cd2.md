# task_aa2d8cd2 · 一维混合树 Animator 侧栏交互图例

- 变更路径为 [animator-blend-tree-1d-ue.md](../designs/animator-blend-tree-1d-ue.md)。基准为 [一维混合树规格](../designs/animator-blend-tree-1d.md) `9cafe494a77068ef547a8967f3a9d57aebf8228a`，涉及 BT1-01、BT1-02、BT1-04。
- `git diff --exit-code 9cafe494 -- docs/designs/animator-blend-tree-1d.md` 退出 0。基准规格与当前工作树一致。
- `python -`（从标准输入运行文档断言）退出 0。检查规格内容、图例相对链接、宽窄栏尺寸预算、作者及错误态标记。逐项比对两档 Play 图例与 BT1-04 表格，F2 为 `-1 / 50-50-0 / B / tick 2`，F4 为 `3 / 0-50-50 / C / tick 4`，等权均由高阈值子主导。可用 `git show 9cafe494:docs/designs/animator-blend-tree-1d.md` 的 BT1-04 表与图例 §3 复核。
- `git diff --cached --check` 与 `git diff --cached --name-status -- docs` 均退出 0，暂存区仅含本任务两份 Markdown。
- 待候选验证范围为实际布局、键盘路由、错误后的文档与 Undo 状态、Play／Pause 快照及 Stop 恢复。共享验证单 `task_71a172ce` 提供同一 Release Editor／Player 候选、哈希与命令，`task_fda474af` 按图例 §4 核对 Editor 侧栏。主要走查风险为窄栏滚动条占宽、排序重绘后焦点丢失、Play 权重显示舍入掩盖真实主导判定。
- 本次为文档静态检查，无运行时原始产物。后续离屏侧栏帧与固定步 trace 归档到 `tmp/docs-artifacts/` 下对应的走查任务目录。
