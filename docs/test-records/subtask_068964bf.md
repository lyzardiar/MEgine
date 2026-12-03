# subtask_068964bf 复合碰撞体 2D 稳定引用、归档与场景事务

## 变更与交接

- `crates/me-scene/src/format.rs`、`format/composite_2d.rs`、`format/spawn.rs`、`format/binary.rs` 与 `format/legacy/` 新增两个可选作者字段。成员只持久化稳定组 ID 和引用状态，组句柄在第二遍解析。新写入 `MSCENE43`，`format/legacy/v42.rs` 冻结上一版布局，较早读取器为新字段补空值。
- `crates/me-scene/src/composite_2d_transaction.rs`、`transaction.rs`、`transaction/dry_run.rs`、`removed_entity.rs`、`canvas_transaction.rs` 和 `record_keys.rs` 接入 `SceneOp::SetCompositeCollider2D` 与 `SceneOp::SetCompositeMembers2D`。将增删操作放进同一个 `TransactionBatch` 可一次确认。清除时传入 `group_bits: None`。删除只标记实际连接的来源，并在 Undo 按实体恢复映射重绑这些来源。
- `crates/me-scene/src/scene_copy.rs`、`format/prefab_edit.rs`、`prefab_diff/fields.rs`、`prefab_instance.rs`、`prefab_instance/references.rs`、`prefab_variant.rs` 与 `prefab_transaction*` 接入引用投影、复制、Prefab 覆盖与回放。同场景复制可保留仍有效的外部组，跨场景外部组留下原稳定 ID 的 `Missing`。Play 快照调用现有恢复及历史重映射入口。

## 本次检查与待测

- 按原 `EntityRecord` 与 `SceneAsset` 逐字段核对 `MSCENE42` 冻结布局。67 个记录字段的类型、顺序及 `rkyv` 属性一致，旧解码器改动只补两个 `None`。静态校验退出码 `0`。
- 首轮 `cargo check -p me-scene --message-format=short` 退出码 `1`，报告 Prefab 引用遍历的 `E0499` 和批量快照的 `E0500`。修正借用范围后，测试目标检查退出码为 `1`，旧档夹具的圆形枚举名触发 `E0599`。夹具改用 `ColliderShape2D::Ball` 后，`cargo check -p me-scene --tests --message-format=short` 通过，退出码 `0`，复用共享 `target/`。
- `git diff --cached --check` 与提交钩子通过，退出码 `0`。架构检查提示 `prefab_transaction.rs` 超过 600 行软限制。暂存区的 `docs/` 变更为本测试记录。
- 新增 6 个定向用例，批次复跑 `cargo test -q -p me-scene --lib composite_archive`，覆盖批量归组／换组／清除与原子回滚、删除及恢复、同名复建和已有 Missing、同场景与跨场景复制、Prefab、Play 快照及历史、新 RON／二进制和含旧 LOD 数据的 `MSCENE42`。
- CO-07 双端 Editor 实际输入、Play／Stop 和旧碰撞体查询、事件、Tilemap 分块回归随集成候选验证。当前任务无需保留额外抓帧或原始运行产物，批次产物目录为 `tmp/docs-artifacts/composite-collider-2d/`。
