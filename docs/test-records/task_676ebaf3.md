# task_676ebaf3 · Animator 覆盖层作者 UE

## 变更范围

- [Animator 覆盖层作者 UE](../designs/animator-override-layer-ue.md)。定义层管理、作者权重、编辑预览及 Play 读数，交付 AOL-U01～07 离屏验收条件。
- 核对 [固定步规格](../designs/animator-override-layer.md) AOL-01～07、`crates/me-editor/src/animator_panel.rs` 的现有层页签、侧栏和保存入口，以及 [子状态机](../designs/animator-sub-state-machine-2d-ue.md) 与 [1D 混合树](../designs/animator-blend-tree-1d-ue.md) 的交互约定。

## 快速检查

- `python -`（标准输入临时校验），退出码 `0`。检查两份规格的 7 项编号、UE 相对链接和关键入口。用 `Decimal` 复算 AOL-05 四组 F0 的 Canvas x、ImageOpacity、SpriteFrame，并核对 `0.4999` 低于离散交接点 `0.5`。
- `git diff --cached --check` 与 `git diff --cached --name-status -- docs`，退出码均为 `0`。暂存项为两份任务 Markdown。
- 快检输出保留于命令回执。本次为设计文档任务，未产生运行、抓帧或构建产物。

## 待批次验证

- 在实现后的 QA 冻结候选执行 AOL-U01～07。使用 Animator 无头交互回放，按 200 px 与 228 px 抓取侧栏实际状态，再核对焦点、事务、保存重开与预览隔离。候选 SHA、入口命令、退出码及回放证据待执行时记录。原始产物目录为 `tmp/docs-artifacts/task_676ebaf3/`。
- 实现时需将预览试值与 Controller 权重及播放器已采样权重隔离，重点覆盖暂停后刷新、单步及 Stop 重播。运行时及 Cook 的 AOL-05～07 待测项沿用 [task_1e93934c](task_1e93934c.md)。
