# task_d86f5f8d｜Canvas 文本溢出规格交付记录

- 基线 `bbad66c`，变更为 `docs/designs/canvas-text-overflow.md` 与本记录。规格引用 `canvas-font-assets.md` §2、`canvas-text-links.md` §4、`canvas-text-inline-sprites.md` §3～5 的现行契约。
- PowerShell 将 Python 断言送入 `python -`，退出码 `0`。检查 TO-01～08 编号、文档引用、前缀宽度、组合字素保留、图标位置与透明孔、多行高度及 RTL 夹具的字符方向类别与分片算式。该检查基于夹具预定推进宽，实际字体整形由候选验证。
- `git diff --check` 退出码 `0`。提交前核对 `git diff --cached --name-status -- docs` 与暂存差异格式。
- 待候选验证 TO-01～08 的实际字体整形、双端像素及矩形、链接捕获取消、语义、旧档和作者事务。本轮为纯文档交付。主要风险是 BiDi 区间合并、重新整形后的源范围、视觉与语义快照同步。候选入口见规格 §5，原始产物路径为 `tmp/docs-artifacts/canvas-text-overflow/`。
