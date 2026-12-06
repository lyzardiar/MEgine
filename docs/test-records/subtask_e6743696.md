# subtask_e6743696 · Sprite 双骨 IK Scene 叠层与目标手柄

## 变更范围

- `crates/me-editor/src/scene_ik2d_overlay.rs` 和 `scene_ik2d_overlay/{pose,input,tests}.rs` 实现 Scene 链解析、仿射环、五态和零权反馈、目标缺失提示、手柄捕获和定向回放。
- `crates/me-editor/src/viewport_tabs.rs`、`state.rs`、`rect_tool_layout/strokes.rs` 接入 Scene `view_id: 0`、默认开启的显示偏好和亚像素定位。
- `crates/me-editor/src/{controls,controls_ctx,keyboard,control_actions,scene_ops,scene_document,main}.rs` 与 `controls/{window,wheel}.rs` 接入输入、视图切换和场景操作。删除当前目标后选中按场景记录 ID 排序的第一个关联宿主，以便当帧显示缺失状态。
- `crates/me-editor/src/timeline_2d_actions/preview.rs` 在预览世界中应用正在拖动的目标位移，松手或取消时恢复按原动画通道采样。

## 验证

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `python scripts/check-arch.py` | 26 个 crate 检查通过。45 个软上限警告，`controls.rs` 999 行，`scene_ops.rs` 1000 行。 | 0 |
| `git diff --cached --check` | 暂存差异空白检查通过。 | 0 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <新增 .rs>` | 四个新增 Rust 文件均可解析。 | 0 |
| `cargo check -p me-editor --message-format=short` | 使用共享 `target/` 通过 Debug 类型检查，编译阶段 1 分 04 秒。现有未使用依赖、导入、变量及成员警告。 | 0 |
| `cargo test -q -p me-editor ik2d_scene_handle_priority_transaction_and_interruption` | 首次回放在显式切选后的拖拽开始断言失败。清除 Alt 单击和旋转按下的双击候选后，通过 1 项，失败 0 项，过滤 378 项，回放用时 1.23 秒。 | 首次 1，复测 0 |

定向回放覆盖靶标与常规骨骼重叠、Shift／Ctrl、旋转吸附、单笔提交、撤销恢复、Esc／失焦／Play／历史快捷键／切离 2D 回滚、Alt 显式切选、删除重连和 Game 节点隔离。

## 批次验证

- 用既有 K1～K5 夹具执行 IK-UE-03～09、11 的 Scene 批次。核对各档颜色及姿态、Timeline 刻度预览、非均匀仿射和 Game／Player 像素对照。
- 风险集中在多链同时可见及 Timeline 已驱动目标的交互。父单接入 Inspector 时使用同一取消入口，并通过 `ik2d_expanded_chain` 提升已展开链的叠层对比度。
- 本地证据来自命令输出，无独立产物。
