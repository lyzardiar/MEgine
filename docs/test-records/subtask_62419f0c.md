# subtask_62419f0c · SpriteShape2D Scene 手柄与编辑事务

## 变更与接口

- `crates/me-editor/src/sprite_shape_gizmo.rs` 持有实体归属、控点选取、最近合法轮廓和拖动快照。以 `select`、`selected_point`、`set_mode`、`set_editing`、`insert_midpoint`、`delete_point`、`diagnose`、`recover` 提供 Inspector 操作。
- `commit(state, app, entity, shape)` 和 `preview(state, app, entity, shape)` 都接收完整 `SpriteShape2D`。 `begin(state, app, entity)` 捕获数据和脏标。 `finish(state, app, publish)` 返回操作是否已消费，按 `publish` 决定提交或取消。预览直接更新组件。提交先恢复原始数据，再用现有 `UpdateSpriteShape2D` 写一笔历史。
- `crates/me-editor/src/scene_2d_gizmo_input.rs` 挂接输入和 Scene 叠层。手柄按 P1、P2、P3 顺序命中。 `sprite_shape_gizmo_draw.rs` 绘制接缝双环、手柄、冲突段和交点。 `sprite_shape_gizmo_diagnostics.rs` 提供可撤销恢复。
- `crates/me-base/src/spline_shape_2d.rs` 提供通过同一去重采样边定位的交点。 `crates/me-render/src/sprite_shape_pass/projection.rs` 共享世界变换合法性判定。

## 定向检查

| 命令 | 实际结果 |
| --- | --- |
| `python scripts/check-arch.py` | 退出 0。26 个 crate，56 项基线软告警。 |
| `git diff --check` | 退出 0。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <任务内 Rust 文件>` | 退出 0。20 个文件通过语法解析，源文件未重排。 |
| `git diff --numstat -- crates/me-editor/src/controls.rs crates/me-editor/src/scene_ops.rs` | 两个文件均净增 0 行。 `state.rs` 无修改。 `sprite_shape_gizmo.rs` 343 行。 `viewport_tabs.rs` 575 行。 |
| `cargo check -p me-editor --message-format=short` | 首轮退出 1。`me-editor` 的 `glam` 导入触发 E0432，已改用 `me-base` 数学类型。使用修复后的定向测试完成单包编译验证，取消排队中的重复快检。 |
| `cargo test --locked -q -p me-editor --bin me-editor sprite_shape_gizmo::tests` | 退出 0。7 通过，0 失败，402 个无关用例已过滤。用例耗时 0.15 秒。 |

7 个用例覆盖 P1/P2/P3 命中、接缝双环、切线耦合和模式切换、等形插点、点数守卫、取消与单笔提交、跨删撤销重绑、冲突定位与恢复、事务实体归属和 Play/Stop。Game 视口与 Play 期间的 Scene 叠层检查均通过。

## 待批次验证

- QA 在集成候选执行 `me-editor --nographics --verify-sprite-shape-2d <sandbox_dir>` 和双端离屏对拍，检查 SS2U-04～07、SS2U-12 的整链路与视觉结果。Inspector 控件接线通过独立子单集成。
- 集成验证重点为 Inspector 连续预览与 Scene 捕获交接、自交段离屏表现及 Game 与 Player 画面隔离。
- 无头用例使用 `tmp/docs-artifacts/sprite-shape-gizmo-<pid>-<index>/` 隔离工程。完成后检查残留工程数为 0，静态检查未生成临时产物。
