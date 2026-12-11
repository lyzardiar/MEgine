# subtask_db99e865 · 虚拟列表场景归档、Prefab 与事务

## 变更与验证范围

- `crates/me-scene/src/canvas_virtual_list.rs`、`virtual_list_topology.rs`、`control_bindings.rs` 定义组件、运行数据和两个绑定槽，并提供拓扑裁决与去重诊断。
- `crates/me-scene/src/format.rs`、`format/virtual_list.rs`、`format/binary.rs`、`format/upgrade.rs`、`format/legacy/v57.rs` 将场景升至 schema 58，冻结 `MSCENE57` 布局，保留旧 ScrollRect 参数和 `Missing(id)`。
- `crates/me-scene/src/virtual_list_template.rs`、`scene_copy.rs`、`record_keys.rs` 和 `prefab_*` 接入两遍克隆、稳定 ID、Prefab 内部引用映射与字段覆盖。场景、子树、Prefab 和 ID 分配过滤瞬态实体。
- `crates/me-scene/src/transaction/`、`canvas_transaction.rs`、`removed_entity.rs` 拦截瞬态编辑，保留模板删除的稳定 ID 和绑定槽以供单次 Undo 恢复。
- `crates/me-scene/src/format/virtual_list_tests.rs` 与 `format/legacy/v57.rs` 覆盖历史 RON/BIN、新组件往返、Prefab 多实例、瞬态克隆与过滤、删除撤销和拓扑冲突。

## 本次定向检查

- `git diff --cached --check` · 退出码 0。
- `cargo check -p me-scene --message-format=short` · 退出码 0。工作区报告既有 `me-nav` 未使用依赖警告。
- `cargo test -q -p me-scene --lib virtual_list` · 退出码 0，6 通过、0 失败、361 筛除，测试执行 0.01 秒。

## 合入与批次验证

- `me-scene` 使用 `vl-math` 提交 `1c0bdbb` 提供的 `me_ui::virtual_list_identity` 和 `me_ui::virtual_list_math`。两份本地验证输入已逐文件与该提交的 Git blob 核对。父分支 `agentcrew/task_62f34ec1` 已包含该提交。
- 批次覆盖完整旧档语料库、编辑器与 Player 无头回归、作者工具的单次 Undo 和运行态池化接线。
- 本次定向检查使用终端回执，无额外本地产物。
