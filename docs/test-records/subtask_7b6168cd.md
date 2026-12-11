# subtask_7b6168cd · SpriteShape2D 创建入口与 Inspector

基线 `16b2fca`。范围为 `SS2U-02`、`SS2U-03`、`SS2U-08` 和 `SS2U-12` 的编辑器创建、挂载、Inspector、资源槽及 Prefab 字段交互。

## 变更路径

- `crates/me-editor/src/inspector_sprite_shape_2d.rs` 与 `inspector_sprite_shape_2d/` 包含四分区布局、字段命令、独立资源槽、诊断、预览和定向测试。`inspector_2d.rs` 注册组件及折叠标题。
- `crates/me-editor/src/canvas_menus.rs`、`controls.rs`、`inspector_2d_actions.rs`、`keyboard.rs` 接入菜单、数值、搜索、拖放和取消。
- `crates/me-editor/src/canvas_color.rs`、`color_picker.rs`、`inspector_canvas_controls/appearance.rs`、`workspace.rs`、`scene_document.rs`、`scene_ops.rs` 接入预览和编辑状态切换。
- `crates/me-editor/src/panels.rs`、`inspector_prefab.rs`、`inspector_prefab_fields.rs` 接入 Hierarchy 徽章及 18 键覆写。`canvas_preview.rs` 与 `crates/me-render/src/sprite_shape_pass.rs` 发布每槽采样结果。

## 当前检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `python scripts/check-arch.py` | 26 个 crate，56 项告警，SpriteShape2D 新文件无软上限告警 | `0` |
| `git diff --check` | 无空白错误 | `0` |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <本任务 Rust 文件>` | Rust 语法检查完成 | `0` |
| `git merge-tree --write-tree --name-only agentcrew/task_9b4d45a0 HEAD` | 与 SpriteShape2D 集成分支 `494fb03` 合并预检通过 | `0` |
| `git merge-tree --write-tree --name-only rewrite/v2 HEAD` | 对主线 `8527968` 预检报告 `controls.rs`、`inspector_2d.rs`、`scene_ops.rs`、`viewport_tabs.rs` 冲突。主线整合处理这些文件 | `1` |
| `cargo check -p me-editor --message-format=short` | 首次检查在共享 `target/` 遇到 OS 错误 3。重试通过 `me-render`，在 `me-editor` 报 `E0432` 和 `E0433`。共享缓存未反映 `me-base` 当前源码中的 `Mat2` 和 `spline_crossing_point_2d`，已修复 `Resource` 派生宏所需的导入 | `1`（两次） |
| `cargo check -p me-editor --message-format=short --config profile.dev.package.me-base.debug=1` | 复用共享 `target/`，重编当前 `me-base` 并通过 `me-editor` 类型检查。Cargo 报告用时 1 分 36 秒 | `0` |
| `cargo test -q -p me-editor --bin me-editor sprite_shape_inspector` | 首次编译在 `me-render` 报 `E0425` 和 `E0507`。修正图集采样键借用并刷新依赖源码时间戳后，重试仍报 `E0425`。当前源码已定义 `validate_spline_shape_params_2d`。两次均未执行测试用例 | `1`（两次） |
| `cargo test -q --config profile.test.package.me-base.debug=1 -p me-editor --bin me-editor sprite_shape_inspector` | 复用共享 `target/`，4 项通过，0 项失败，409 项过滤。覆盖创建位置及挂载守卫、200 px 布局及预览互斥与撤销、Fill 断链隔离及清空撤销、Prefab 18 键命中及单键还原撤销 | `0` |

## 待批次验证与风险

- 接入 Scene 控点子单 `subtask_62419f0c` 的候选 `fa7d524`。Inspector 与 Scene 使用 `crate::controls::scene_2d_gizmo_input::sprite_shape_gizmo` 中的选择、诊断、恢复和预览事务。定向测试包含双向点选择及预览互斥断言。
- 整合验证覆盖实际菜单与资源选择交互、两槽拖放与热重绑、断链保存三元组、Atlas 回退、Play/Stop 快照及 Editor/Player 对拍。
- 此轮采用无头布局与事务测试。原始日志留在受管命令会话。本地未生成抓帧或导出包。
