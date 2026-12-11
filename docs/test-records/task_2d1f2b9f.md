# task_2d1f2b9f · 已实现能力盘点

- **固定基线**　`rewrite/v2@dff1be3d46c21e042c8cf94fb0b6a47567439b45`。开工用 `git rev-parse 'dff1be3^{commit}'` 固定完整 SHA，之后以 `git ls-remote origin refs/heads/rewrite/v2` 核对，均退出 0。
- **变更**　[已实现能力盘点](../implemented-capabilities.md)、[路线图](../designs/unity-capability-roadmap.md) 的入口链接及本记录。沿用 §2 的 12 个索引，共 52 条能力记录。交接清单和 `task-board.jsonl` 用于定位，使用基线源码、入口注册、批次台账及原任务回执确定状态。
- **快速检查**　以 Python 检查盘点页的本地链接和 Markdown 锚点，以及路线图新增的回链。检查通过，126 个链接，退出 0。对 30 个重点实现或验收归档提交运行 `git merge-base --is-ancestor <提交> dff1be3`，全部退出 0。提交前运行 `git diff --check`、`git diff --cached --check` 和 `git diff --cached --name-status -- docs`，检查空白及文档提交范围。
- **待批次验证**　纯文档任务，未重复构建和运行既有测试，也未占用功能测试批次。各功能的待验项目、候选差异和历史失败见盘点页。
- **风险与原件**　候选验收适用于其记录的源码和宿主。跑批状态以相应回执为准。沿用原回执在各工作区 `tmp/docs-artifacts/` 下的产物，本任务未生成新的运行产物。
