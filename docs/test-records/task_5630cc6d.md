# task_5630cc6d｜RuleTile 外观变体规格交付记录

- 基线 `cf3a4ca`。新增 `docs/designs/tilemap-rule-tile-variant.md` 与本记录。核对 `docs/designs/tilemap-rule-tile.md` §1～4、`crates/me-asset/src/rule_tile.rs`、共享绘制及物理解析入口和 `scripts/verify-rule-tile.py` 的独立包流程。
- PowerShell 将 Python 断言送入 `python -`，退出码 `0`。复核 RV-01～07 编号、源文件引用、混铺命中与对称姿态、调序和删除后的颜色、未复用 ID、方向采样点及负坐标块分界。
- `git diff --check` 退出码 `0`。提交前核对 `git diff --cached --name-status -- docs` 和暂存差异格式。
- 本轮为纯规格交付。待同一 Release 候选实测 RV-01～07，包括隔离 Windows 包、图集缺页回退、缺失诊断、固定步碰撞、实际 Inspector 撤销和基础 RuleTile 等值。主要风险为家族／实际身份用错、跨块混用资产代际及 Cook 载荷遗漏。复跑见规格 §6，原始产物路径为 `tmp/docs-artifacts/tilemap-rule-tile-variant/`。
