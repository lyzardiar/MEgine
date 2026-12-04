# task_39a6ed2c Prefab 单层嵌套

## 变更

- `crates/me-scene/src/prefab_instance.rs` 与 `prefab_instance/{registry,variant_source,nested}.rs` 保留父文档内的链接，逐位置校验子成员及引用，按 GUID 解析并缓存有效模板。场景仍把父资产作为直接来源。
- `crates/me-scene/src/prefab_instance/nested/workspace.rs` 提供父资产独立工作区。支持字段编辑、分范围还原、撤销重做、位置移动及插入，以及列出覆盖和入站引用后移除失效位置。
- `crates/me-scene/src/prefab_diff/` 与 `prefab_transaction/` 共用两级合并及既有 Apply 确认、原子替换和刷新恢复。Editor 可通过 `scene_position`、`revert_scene_position`、`PrefabApplyPreview::nested_position` 查询或执行。
- `crates/me-cli/src/package_scenes.rs` 在作者 RON 的发布预检阶段采用同一物化入口。CLI 测试比较失败前后正式目录内全部文件的 BLAKE3 指纹。
- `crates/me-editor/src/asset_db.rs` 在创建变体入口阻止选用含嵌套位置的基础资产。

## 定向检查

| 范围 | 命令 | 实际结果 |
| --- | --- | --- |
| PN-01～04 场景与文档 | `cargo test -q -p me-scene --test prefab_nested` | 退出码 0，2 个通过。覆盖双位置隔离、分层还原和撤销重做、确认失效原子性、混合依赖循环优先及同 GUID 原地恢复 |
| PN-05 CLI Cook、BIN 与发布目录 | `cargo test -q -p me-cli --test prefab_variant_cook nested_prefab_cook_keeps_published_output_on_missing_child_and_cycle` | 退出码 0，1 个通过。正常 cook／build、BIN 有效值、源文件隔离均通过。缺源和循环时两条命令均失败并定位活动场景、父源、子源及位置，正式目录逐文件 BLAKE3 一致 |
| Rust 语法和差异空白 | `rustfmt --edition 2024 --config skip_children=true --emit stdout <本单新增及修改的 18 个 Rust 文件>`、`git diff --check` | 退出码 0 |

## 待批次验证

共享四位置夹具、Editor 界面入口和双端离屏像素验收由各下游任务接续。该任务没有运行 Release、全套普通实例和变体回归、Player 抓帧或 200 px 界面走查。定向用例创建的本地隔离副本位于 `tmp/docs-artifacts/task_39a6ed2c/`，由测试清理。
