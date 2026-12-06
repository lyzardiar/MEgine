# Canvas EventTrigger 组件与场景归档

任务 `subtask_d53af1e3`。规格为 `docs/designs/canvas-event-trigger-round3.md` §1、§3、§5 和 ET-06。

## 变更路径

- `crates/me-scene/src/canvas_event_trigger.rs`、`lib.rs` 导出组件、归档类型、监听行和五种事件。
- `crates/me-scene/src/format.rs`、`format/` 捕获并两遍解析 `ui_event_trigger`。当前归档使用 MSCENE66，MSCENE65 使用冻结布局读取，既有迁移将 Trigger 留空。
- `crates/me-scene/src/canvas_transaction.rs`、`transaction/transient.rs`、`removed_entity.rs`、`record_keys.rs` 支持作者事务、删除目标后的缺失 ID、撤销重连及缺失 ID 占用。
- `crates/me-scene/src/scene_copy.rs`、`prefab_instance/references.rs`、`prefab_diff/fields.rs` 接入子树引用映射和 Prefab 字段。
- `crates/me-scene/tests/canvas_event_trigger_archive.rs` 和 `crates/me-scene/src/format/legacy/v65.rs` 覆盖往返、撤销、同名替换和旧档。

## 验证范围

- 定向验证五组列表的顺序、空行、缺失引用、焦点开关、同名替换、删除后的快照恢复及撤销重做。
- `crates/me-cli/src/package_scenes.rs` 的生产 Cook 调用 `save_scene_bin`，其编码器由本次测试调用。二进制由 Player 使用的 `restore_scene_from_vfs` 入口恢复。
- 定向用例在内存构造 RON、二进制和 VFS 挂载，无落盘验证产物。直接使用仓库内现有 MSCENE61 冻结夹具，并由冻结类型构造 MSCENE65 迁移样本。

## 本次检查

- `cargo check -p me-scene --message-format=short` 退出 `0`，使用主工作区共享 `target/`。
- `cargo test -q -p me-scene --lib --test canvas_event_trigger_archive canvas_event_trigger` 退出 `0`。库单测 `1` 通过（MSCENE65 迁移），集成测试 `3` 通过（RON／Cook 二进制往返、监听顺序及槽／实体删除撤销、MSCENE61 RON／二进制兼容），失败 `0`。
- `git diff --cached --check` 退出 `0`。`git diff --cached --name-status -- docs` 仅列本记录，退出 `0`。
- `rustfmt --edition 2024 --emit stdout --config skip_children=true crates/me-scene/src/canvas_event_trigger.rs crates/me-scene/src/format/legacy/v65.rs crates/me-scene/tests/canvas_event_trigger_archive.rs` 退出 `0`，检查新增 Rust 文件可解析。
- 对照基线写入器，MSCENE65 冻结解码器的 86 个实体字段声明保持相同类型与顺序。

## 待批次验证

在集成候选上跑正式 Cook CLI、Editor Inspector 宽栏和窄栏、Editor Game 与 Player 的 ET-06 回调顺序和计数。当前任务覆盖持久化数据和事务，双端回调与作者操作由集成候选验证。
