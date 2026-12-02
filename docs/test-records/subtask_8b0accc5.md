# subtask_8b0accc5 LOD Group Inspector 与作者事务

- `crates/me-editor/src/inspector_lod_group.rs`、`crates/me-editor/src/inspector_lod_group/input.rs` 实现阈值条、纵向作者字段、成员选择、级增删、参考球编辑和 Scene 临时预览。菜单、指针、键盘和 Inspector 滚动接线位于 `crates/me-editor/src/`。
- `crates/me-scene/src/lod_group_transaction.rs` 接入事务、撤销重做与 Prefab 字段跟踪。重算把有效网格局部 AABB 的八角沿局部层级变换到组空间，合并后一次写入中心和直径。

## 本次快速检查

| 命令或操作 | 实际结果 |
| --- | --- |
| Inspector 源码契约核对 | 通过，退出码 0。核对 10 个探针 ID、Remove LOD → Add LOD → Reference Sphere → Scene Preview 的源码顺序、24 px 行高和 8 px 内边距。 |
| `cargo check -p me-editor --message-format=short` | 已进入共享构建队列，退出码待补。Scene 宿主来源为 `299b6b7`。 |
| `git diff --cached --check` | 通过，退出码 0。 |
| `git diff --cached --name-status -- docs` | 退出码 0，仅新增本任务记录。 |

## 待批次验证

- LD-07 与 LD-UE-01 由同批探针在 `880×640` 的 `200 px` Inspector 运行。核对控件与裁剪交集、24 px 行高、Tab 滚动、阈值条撤销、1／8 级边界、缺失引用、Play／Pause 和预览隔离。
- 运行入口为 `--nographics --verify-static-mesh-lod`，原始证据写入 `tmp/docs-artifacts/static-mesh-lod/`。本单快检无离屏帧或运行结果。
