# subtask_3d0bc6cd · Sprite 双骨 IK 末端建点与绑定事务

## 变更路径

- `crates/me-scene/src/sprite_ik_transaction.rs` 封装宿主、链、父节点与局部位姿校验，创建同级目标、分配文档 ID、绑定及恢复原槽位。
- `crates/me-scene/src/transaction.rs`、`crates/me-scene/src/transaction/{dry_run,reverse,transient}.rs`、`crates/me-scene/src/{canvas_transaction,prefab_transaction}.rs` 接入场景操作、预检、撤销、重做和历史句柄重映射。
- `crates/me-scene/src/format/sprite_ik_tests.rs` 新增事务回归用例。

## 本次检查

| 命令 | 范围 | 实际结果／退出码 |
| --- | --- | --- |
| `git diff --cached --check` | 暂存区差异与空白错误 | 通过，0 |
| `cargo test -q -p me-scene --lib sprite_ik_2d` | IK-UE-01 与 IK-UE-08 的事务边界，包括同级建点、原槽位恢复、目标删除重连、克隆映射与失败回滚 | 7 通过、0 失败、394 过滤，0 |

## 待批次验证与风险

- 集成后按 IK-UE-01 验证 Inspector 使用宿主父节点空间换算末端位姿，确认建点当帧姿态和一次 Undo 的槽位反馈。
- 按 IK-UE-08 在 K5 验证删除、恢复及 Redo 的姿态、诊断和视口反馈。事务用例覆盖文档 ID 与 ECS 代际，双端固定帧证据由集成批次采集。
- 最终控制台日志位于 `tmp/docs-artifacts/subtask_3d0bc6cd/test-final.log`。初次编译的可变借用错误与初次测试使用分配索引计数的断言已修正，对应日志为同目录的 `compile-first.log` 与 `test-first.log`。
