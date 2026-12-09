# subtask_0431a7e9 · Relative Joint 2D 作者界面

## 变更

- `crates/me-editor/src/physics_2d/relative.rs`、`relative_form.rs` 和 `joints_tests.rs` 及同目录共用控件接入组件菜单、Inspector、连接拾取、拖放、字段草稿和诊断。
- `crates/me-editor/src/controls.rs`、`controls/drag.rs`、`controls_ctx.rs`、`scene_2d_gizmo_input.rs`、`scene_ops.rs` 接入点击、焦点及事务边界。
- `crates/me-scene/src/{canvas_transaction,record_keys,transaction,lib}.rs` 将提交后捕获与触发编辑合为一条历史，保留稳定连接 ID。
- `crates/me-editor/src/physics_2d/joints_gizmo/relative.rs` 使用 `crates/me-physics/src/world2d.rs` 的实时刚体位姿绘制 Play／Pause 导引。

## 定向验证

| 命令 | 范围 | 结果与退出码 |
| --- | --- | --- |
| `git diff --check` | 工作树差异空白 | 通过，0 |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true <文件>` | 20 个改动 Rust 文件的语法解析 | 通过，0 |
| `python scripts/check-arch.py` | 仓库架构门禁 | 通过，0。输出文件行数软限制警告 |
| `cargo check -p me-editor --tests --message-format=short` | Editor 与定向测试的类型检查 | 101。`joints_tests.rs` 夹具闭包触发 E0282，已补 `Entity` 类型标注，由下方命令复验 |
| `cargo test -p me-editor relative_joint -q --message-format=short` | 添加与捕获、父级变换、撤销重做、稳定 ID 恢复、两档布局、非法 XY 和 Scene 投影 | 通过，0。3 通过，0 失败，386 已过滤 |

定向验证使用共享 `target/`。用于本地验证的 solver `5812663` 和 archive `8ef106c` 通过临时覆盖接入。验证辅助文件位于 `tmp/docs-artifacts/subtask_0431a7e9/`。

## 待批次验证与风险

- 验证子单在包含三条实现线的同一 Editor 候选上执行 `RJ-UE-01`～`RJ-UE-07`。覆盖两档实测控件、鼠标与键盘回放、Play／Pause／Stop、选中态 Scene 裁剪及 Gizmos 开关。
- 当前归档加载在 Inspector 可读前已经归一数值，只保留归档日志。每组件一次的 `Stored values normalized.` 字段清单仍缺归档诊断传递。复现可用含负力上限或越界修正系数的 Relative Joint 2D 存档重开，检查展开状态区。
- 验证分支 `727da0e` 的 `RJ-UE-03` 当前检查丢失连接后不存在任何导引节点。规格 §5 要求在宿主位姿仍可用时显示灰色实际标记及 `Inactive`。需在回放中分别断言目标和误差消失、灰色实际标记保留。
