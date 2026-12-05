# subtask_ccc61e1a Canvas 拖放组件、归档与事务重绑

## 变更

- `crates/me-scene/src/canvas_drag_drop.rs` 定义并公开运行态与归档态的拖放组件、声明式绑定和数值清洗。
- `crates/me-scene/src/format.rs`、`format/{drag_drop,spawn,binary,upgrade,prefab_edit}.rs` 接入 RON、MSCENE58 与两遍绑定解析。`format/legacy/v57.rs` 冻结 MSCENE57 的归档布局，旧版转换器为两个新增字段填充空值。
- `crates/me-scene/src/{canvas_transaction,control_bindings,record_keys,removed_entity}.rs` 接入组件编辑、绑定槽、稳定 ID 占用判定及删除重连。`prefab_instance/references.rs`、`prefab_diff.rs`、`prefab_diff/fields.rs` 与 `prefab_variant.rs` 接入 Prefab 引用投影和字段覆盖。
- `crates/me-ui/src/{lib,drag_drop}.rs` 同步运行组共享接口，供候选独立检查。共享模块与运行组源码一致。

## 定向验证

| 命令或操作 | 实际结果 |
| --- | --- |
| `cargo check -p me-scene --message-format=short` | 退出码 0。工作区已有 `me-nav` 未使用依赖警告。 |
| `cargo test -q -p me-scene --lib format::drag_drop_tests` | 退出码 0。4 通过、0 失败、361 过滤，用例执行 0.01 秒。首轮的 E0432 已通过改用 `me_base::Vec3` 修正。第二轮共享 `target/debug/build` 的依赖文件写入遇到系统错误 3，第三轮沿用共享缓存重试成功。 |
| `python scripts/check-arch.py` | 退出码 0。扫描 26 个 crate，45 条文件软行限警告。 |
| 与 `rewrite/v2` 上的 MSCENE57 布局逐项比较 | 旧实体 78 个字段、场景 6 个字段，顺序与类型一致。 |
| `git merge-tree --write-tree --name-only rewrite/v2 19ff9e5` | 退出码 0。与主干合并预检无冲突，树指纹 `11998e87f518a645a7cba6a311a58b5cf68e6f96`。 |
| 行数与差异检查 | `canvas_drag_drop.rs` 207 / 380 行，`format/drag_drop.rs` 45 / 220 行，`canvas_transaction.rs` 净增 17 / 90 行，`transaction.rs` 净增 0 行。 |

定向单测覆盖旧 RON 省略两个字段、MSCENE57 解码、MSCENE58 与 RON 往返、UTF-8 清洗幂等、Prefab 实例内部绑定隔离、删除后稳定 ID 保留及撤销重连、拖放组件单次撤销自动补齐的 RectTransform。

待批次验证包括运行组、脚本组和编辑器组整合后的 DD-01 至 DD-08 无头回放与双分辨率视觉走查。本单验证使用共享 Cargo 增量缓存，无落盘原始快照或 UI 产物。
