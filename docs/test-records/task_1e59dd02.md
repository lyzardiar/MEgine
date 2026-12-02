# task_1e59dd02｜RuleTile 外观变体 200 px Inspector 状态设计

- 变更为 `docs/designs/tilemap-rule-tile-variant-ue.md` 与本记录。对照 `tilemap-rule-tile-variant.md` §4、RV-02、RV-05～06，并复用 `crates/me-editor/src/rule_tile_ui.rs` 的窄栏布局和作者动作约定。
- 将 Python 静态断言送入 `python -`，退出 `0`。核对相对链接、基础／ID／命中精灵／覆盖／最终取图字段、继承／休眠／断链／回退状态和三组走查编号，核算 `200−2×8=184=90+4+90`，并核对 RV 夹具的右侧格采样 `(160,96)` 和 `(160,32)`。提交前以 `git diff --cached --check` 和 `git diff --cached --name-status -- docs` 检查空白及范围。
- 本轮为纯规格交付。实际窄栏命中、草稿撤销、Scene 取图与坏引用提示由 `task_dc95af7e` 使用 `task_00181310` 的冻结 Release Editor 验证。重点核对规则级继承与默认槽、休眠 ID 恢复、坏覆盖回退和坏基础占位。复跑入口为功能规格 §6 的 `--nographics --verify-rule-tile-variant`。本轮未运行候选，原始证据目录为 `tmp/docs-artifacts/tilemap-rule-tile-variant/`。
