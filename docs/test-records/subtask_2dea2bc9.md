# subtask_2dea2bc9 · Scrollbar 共享组件、稳定引用与作者事务

## 变更路径

- `crates/me-scene/src/{canvas_controls,control_bindings,lib}.rs` 提供公开组件、轴、两个引用槽及共用校验。Inspector 使用槽位的 `validate_target`。运行时使用 `ScrollbarHandle.resolve` 和 `resolve_scrollbar_scroll_rect`，由布局另行判定实际几何。
- `crates/me-scene/src/{canvas_transaction,prefab_transaction,removed_entity,record_keys}.rs` 接入值规范化、组件交换、稳定 ID 占用及重放。失效校验保留原作者引用，清空 ScrollRect 槽进入独立模式。
- `crates/me-scene/src/scene_copy.rs` 捕获外部目标源句柄及作者 ID，供同世界沿用目标、跨世界保留 Missing 使用。子树内引用由归档并行单的第二遍解算重绑。
- `crates/me-scene/src/scrollbar_tests.rs` 覆盖拓扑失效、数值边界、同名替换、两条引用的删除与恢复、清空，以及重做时的稳定 ID。

## 验证范围

- `git diff --cached --check` 通过，退出码 0。
- `cargo check -p me-scene --message-format=short` 通过，退出码 0。使用受管队列和共享 `target/`。
- `cargo test -q -p me-scene --lib scrollbar_tests` 通过 5 项，失败 0 项，退出码 0。
- 定向测试日志路径 `tmp/docs-artifacts/subtask_2dea2bc9/scrollbar-tests.log`，SHA-256 为 `ce2fce11a5098419fb063b5c1d9361e7c8cf9f3880d957fb28e6e8481e11b7f2`。

## 待批次验证

合入归档并行单后跑新旧归档、Prefab 覆盖、Play／Stop 和跨世界复制用例。双端交互、视觉、布局与事件计数由对应下游候选验收。
