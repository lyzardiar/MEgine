# subtask_bbe2166f｜静态网格 LODGroup 场景与 Prefab 归档

- 变更路径为 `crates/me-scene/src/format.rs`、`format/{binary,lod_group,spawn,prefab_edit,lod_archive_tests}.rs`、`format/legacy.rs` 及 `format/legacy/`，另接入 `record_keys.rs`、`scene_copy.rs`、`removed_entity.rs`、`transaction.rs`、`prefab_instance{.rs,/references.rs}`、`prefab_diff/fields.rs`、`prefab_transaction/apply.rs`、`prefab_variant.rs` 和 `lib.rs`。
- 场景／Prefab 共用可选的 `lod_group`。归档保存本地参考球、有序阈值和成员 ID，保留显式 Missing 状态。实体创建后的第二遍将活动引用解析至带代际的 ECS 句柄。子树复制与 Prefab 投影使用现有映射，删除事务记录实际断开的成员槽，Undo 只对这些槽恢复绑定。无组件时 RON 省略字段。
- 当前分支写入 `MSCENE42`。静态比较基线 `426d4b9c74a26bd098a4d3f7f90dddbbc35888c7:crates/me-scene/src/format.rs` 的字段顺序、类型及 rkyv 跳过属性，`EntityV41` 的 66 个字段与 `SceneV41` 的 5 个字段一致，退出 0。历史见证来自 `d1a612f` 的 `assets/static-mesh-lod-group-history/assets/scenes/Legacy41.mscene.bin`，头部为 `MSCENE41`，14,944 字节，SHA-256 为 `403d65c0641466009228d5ba506b6d33d89dd3f61b8254159bd760657164aa69`。
- `cargo check -p me-scene --tests --message-format=short` 使用共享 `target/`，退出 0，Cargo 报 42.63 秒。隔离分支临时接入了同批 `subtask_b5592874` 的三个作者类型声明，检查后已移除，完整渲染实现随同批合流。日志 `tmp/docs-artifacts/lod-archive/check.log`，SHA-256 为 `19e6759e083c1061e8c8e7f52594b5a2326828e99bd92d54a24dd2cf4d5317f2`。架构检查和暂存差异检查均退出 0。
- 待批次执行 `cargo test -q -p me-scene --lib lod_archive_` 和旧档夹具单 `d1a612f` 的 `cargo test -q -p me-scene --test lod_legacy41`。定向用例覆盖当版 RON／二进制往返、旧 RON 字段缺省、Play 快照、删除／同名复建／Undo／Redo、同场景及跨场景复制、Prefab 实例及覆盖回退。本轮只做类型检查，实际执行结果随合流批次登记。
- 合流时核对同批场景归档是否占用 42，若占用则统一给合流后的现行布局分配编号。Editor／Player 画面与 Draw 等值由 LD-07 集成候选验收。
