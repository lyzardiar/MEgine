# subtask_4189802a · Scene 空间音频 Gizmo 与半径手柄

## 变更路径

- `crates/me-editor/src/audio_scene_gizmos.rs` 与 `audio_scene_gizmo_input.rs` 提供 Scene 专属绘制、命中、实时距离预览和拖拽事务。
- `crates/me-editor/src/audio_scene_overlay.rs` 复用 Scene overlay 入口。`audio_editor_input.rs` 保存手柄实体和会话状态，`controls.rs`、`controls/wheel.rs`、`controls/window.rs`、`keyboard.rs` 和 `scene_ops.rs` 接入输入与取消。
- `crates/me-editor/src/audio_scene_gizmo_tests.rs` 提供 SAAU-07/08 的无头回放。

## 验证

- `cargo test -q -p me-editor audio_scene_gizmo_ -- --test-threads=1` 退出码 0，3 过、0 败。覆盖 2D／3D 手柄命中与双圈联动、Shift 吸附、预览期间零事务、单步撤销与重做、Esc／失焦／Play 回滚和 Scene 漫游后读数稳定及 Game 无节点。使用主工作区共享 target 和无头音频。复现时合入同轮 Inspector 子单 `subtask_a9b01378`，以提供 `adjust_distance`、`commit_distance` 和 `effective_range`。此次无头回放在本分片临时叠加 Inspector 草稿运行。
- `python scripts/check-arch.py` 退出码 0，检查 26 个包，现有软上限告警 45 项，新增 0 项。`git diff --check` 与新增 Rust 文件语法检查退出码均为 0。

## 批次待测

- 使用组合候选执行 SAAU-07/08 的 Editor 离屏检查、Editor／Player 镜头隔离和混音采样对账。
- 在共享 `commit_distance` 核对撤销标签 `Edit Audio Source Distance`。组合检查使用的 Inspector 草稿中，事务标签为 `Edit Audio Distance`。
- 定向用例的原始结果见受管 Cargo 输出。本次无本地产物。
