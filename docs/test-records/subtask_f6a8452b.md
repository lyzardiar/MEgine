# subtask_f6a8452b · 虚拟列表编辑器创建、Inspector 与 Play/Stop

## 变更范围

- `crates/me-editor/src/inspector_virtual_list_actions.rs` 与 `canvas_menus.rs`、`canvas_ops.rs` 接入共享创建命令，使用批事务建立五节点预设、绑定滚动框和隐藏模板。
- `crates/me-editor/src/inspector_virtual_list.rs`、`inspector_virtual_list/{input,status,tests}.rs` 实现 Inspector、Hierarchy 状态、拓扑修复、字段拖动与定向断言。
- `crates/me-editor/src/canvas_virtual_list_gizmos.rs`、`rect_tool.rs`、`panels.rs` 接入 Scene 2D 装饰与瞬态实体过滤。`canvas_preview.rs` 复用 Canvas 运行池，`scene_ops.rs` 在作者快照后隐藏模板并在还原快照前释放运行池。
- `crates/me-editor/src/asset_db.rs`、`crates/me-scene/src/{canvas_transaction,transaction,transaction/dry_run}.rs` 接入 Prefab 行模板单事务实例化、挂接与绑定。`controls.rs` 净增零行。

## 本次验证

| 检查 | 复现入口 | 实际结果 |
| --- | --- | --- |
| Rust 源码语法 | 对改动的 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>` | 退出码 0 |
| 变更与行数预算 | `git diff --check`、`git diff --numstat -- crates/me-editor/src/controls.rs`，对规格列出的三个模块统计行数 | 退出码 0，`controls.rs` 3 增 3 删，三个模块在规格预算内 |
| 单包类型检查 | `cargo check -p me-editor --message-format=short` | 首轮退出 1。当前基线缺少 `UiVirtualList`、闭式几何和运行池接口。首轮同时发现的 Prefab 路径类型、菜单项构造和浮点类型问题已修正。复跑日志路径为 `tmp/docs-artifacts/subtask_f6a8452b/cargo-check.log` |

## 待批次验证

- 先集成闭式几何、运行池和场景归档前置，再运行 `cargo test -q -p me-editor inspector_virtual_list::tests::`。新增测试断言预设创建与单步撤销、静态预览内容高度、字段连续拖动单笔历史与取消零历史、200 px 表单横向边界及 Unicode 光标令牌插入。
- 按验收单实现的 `me-editor --nographics --verify-canvas-virtual-list <out_dir>` 跑 UE-VL-01～06。四处入口真实点击、20 行同帧预览、模板 Prefab 拖放、Play/Stop 还原可见性和 dirty、删除后重连、诊断自愈及 Scene 2D／Game 隔离尚未实测。
- 预留验证产物路径 `tmp/docs-artifacts/testing-batches/canvas-virtual-list/`。本任务未生成抓帧或报告快照。

## 实现限制

- 运行态遥测显示点击和取消次数，当前池状态接口未提供逐列表最近一次取消原因。
