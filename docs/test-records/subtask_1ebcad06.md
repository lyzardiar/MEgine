# subtask_1ebcad06 · 复合碰撞体 2D Scene 轮廓与同快照状态

实现依据 `docs/designs/composite-collider-2d.md` §1～4 及 `docs/designs/composite-collider-2d-ue.md` §1、CO-UE-01～02。

## 变更与下游接线

- `crates/me-editor/src/composite_scene.rs` 和 `composite_scene/paint.rs` 构建 Scene 轮廓、岛号、图例和回退说明。组图例标注稳定 ID，同名来源显示各自稳定 ID。默认只画生效边界，作者轮廓开关只在编辑态作用于当前绑定来源。孔用短虚线，作者轮廓用细点线，有独立 Collider2D 槽的回退来源用长点划线。线型按投影后的逻辑像素保持节奏，图例和标签透传指针。
- `crates/me-editor/src/workspace.rs` 在构建 Scene 和 Inspector 前同步编辑态缓存。`viewport_tabs.rs` 接线；`physics_2d.rs`、`physics_2d/wireframe.rs`、`polygon_vertices/overlay.rs` 和 `rect_tool_layout/strokes.rs` 共用线框设施，滤去已接管或由复合预览负责的普通描边，保留原 Polygon 顶点、拖拽及错误提示。选择清理和换场景重置位于 `main.rs`、`state.rs` 和 `scene_document.rs` 的既有宿主接线。
- `crates/me-physics/src/world2d.rs`、`world2d/composite.rs` 和 `world2d/step.rs` 共用运行时的并集、独立注册和缓存同步。编辑态预览使用独立物理世界，无求解步、作者变换回写或引用修复。Play／Pause 借用真实运行时发布；失败时撤下旧组环，独立边界取已注册的单 Collider2D 槽和实际世界姿态。
- Inspector 和 probe 从 `composite_scene::frame(app, state)` 借用同一次发布，可读取 `composite_publication`、`composite_snapshot`、`composite_member_status`、`composite_group_issue`、`composite_members` 与 `independent_collider_2d`。不构建完整工作区的无头 probe 先调用 `refresh_edit_snapshot(app, state)`。开关入口为 `set_authored_source_visible(app, state, entity, visible)` 与 `authored_source_visible(state, entity)`。

## 检查与待测

- `git diff --check` 通过，退出码 0。实现提交 `5a808255b41ace913d44268c8768df3612de32ed` 的架构和资产配对钩子通过。
- 后台检查 `cargo check -q -p me-editor --bins --tests --message-format=short` 复用平台共享 `target/`。第一次退出码 1，`crates/me-editor/src/polygon_vertices/tests.rs` 的既有夹具缺少轮廓替换参数（E0061）。现已显式传入 `false`，保留独立 Polygon 的测试路径，复检已进入共享队列。
- `crates/me-editor/src/composite_scene/tests.rs` 新增无头回归，断言接缝、孔心查询、点接触岛、缩放线节奏、命中透传、失败后撤环、独立槽、同名区分、恢复、同名复建与 Play／Pause 发布边界。批次复跑用 `cargo test -q -p me-editor composite_scene_`。
- 待批次执行 CO-UE-01～02 的冻结 Editor 离屏抓帧、颜色关闭对照及 Inspector 状态和稳定 ID 对账。关注最窄 Scene 安全区内的同名标签与长原因可读性。批次原始证据进入 `tmp/docs-artifacts/composite-collider-2d/`。
