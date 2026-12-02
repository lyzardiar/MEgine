# subtask_94cc6e0d｜Scrollbar Inspector 拾取与作者事务

## 变更范围

- `crates/me-editor/src/inspector_standard_control_actions.rs` 及子模块接入组件头、轴、Handle／ScrollRect 稳定引用、独立 Value／Size，以及按槽位的诊断与失败反馈。
- `crates/me-editor/src/inspector_canvas_control_actions.rs` 及子模块复用 Canvas 候选和输入入口。`controls.rs`、`keyboard.rs`、`inspector_2d_actions.rs`、`workspace.rs`、`physics_2d/focus.rs`、`inspector_prefab.rs`、`scene_document.rs`、`state.rs` 接入菜单、鼠标、键盘与槽位焦点恢复。反馈状态保存在 `inspector_canvas_controls/appearance.rs`。
- 轴切换按创建单的模板矩形更新轨道、手柄和轴，批量提交后一次 Undo 可恢复。轨道自定义尺寸和独立作者数值随绑定往返保留。重绑与清空复用 `BindCanvasControl`。
- 布局单使用 `scrollbar_binding_issue(world, owner, slot)` 读取当前引用的原因和修复文案，使用 `scrollbar_rejected_pick(state, owner, slot)` 读取该槽最近一次拒绝的原因。Locate 根据引用目标是否存活启用。

## 定向验证

单包验证使用共享 `target/`。当前隔离分支的验证临时组合创建单 `79b914cfc9f6f46450943223d6f0d3d188b5de68` 和布局单 `subtask_22174e55` 的源码快照，布局文件组合 SHA-256 为 `0415815252f035b61debd41f34e67085fccf273fc4526c39fe92a24d8e95fba2`。合入后的父分支可直接复跑。

| 命令或操作 | 实际结果 |
| --- | --- |
| `git diff --check` | 退出 0。 |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true` 逐文件解析 | 18/18 本任务 Rust 文件通过，退出 0。 |

相关回归用例覆盖轴切换、矩形 Undo／Redo、重复选择、过期的拾取项、重绑、清空、Missing 稳定 ID、存活失效目标 Locate、Play 写入拦截、实际点击和键盘取消。

## 待批次验证

父任务集成后按 SB-07 使用冻结候选测量 200 px 实际命中矩形与裁剪边界，并按 SB-08 核对双端 Play／Stop 保存与恢复。原始证据约定在 `tmp/docs-artifacts/canvas-scrollbar/`。本子单提供定向命令回执。
