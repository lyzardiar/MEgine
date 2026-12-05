# Canvas 拖放宿主输入与 Stop 接线

## 变更路径与接口

- `crates/me-editor/src/game_nav_bridge.rs`、`crates/me-editor/src/game_input.rs` 按物理到达顺序处理 Esc 和指针边沿，继续通过 Canvas 导航消费和共享动作路由发布输入。Game 退出只响应未被 Canvas 接管的 `canvas_cancel`。已排队的鼠标边沿在 Game 退出后仍更新动作路由的物理状态，供 `AwaitingNeutral` 恢复使用。
- `crates/me-player/src/canvas.rs` 在键鼠样本流内处理 Esc，保留重绑和文本／IME 分支。双端继续使用 `CanvasPointerEvent.consumed` 记录右键和左键归属，失焦先清理动作与 Canvas 焦点，再结束指针会话，保留 runtime 的 `FocusLost` 原因。
- `crates/me-editor/src/controls.rs`、`crates/me-editor/src/scene_ops.rs` 让工具栏 Stop 直接进入退出路径。宿主先丢弃排队输入，调用 `CanvasRuntime::reset_interaction` 静默清理，再执行场景快照恢复和实体重绑。
- `crates/me-editor/src/game_input/text/tests.rs` 和 Player `canvas.rs` 的测试覆盖工具栏 Stop 恢复作者文本、清理捕获，以及失焦后的首次点击。

## 定向检查

| 命令 | 实际结果 |
| --- | --- |
| `git diff --check` | 退出 0。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <变更的 Rust 文件>` | 6 个 Rust 文件解析通过，退出 0。 |
| `python scripts/check-arch.py` | 复跑退出 0，检查 26 个 crate，45 条软告警。 |
| `cargo check --locked -p me-player --message-format=short` | 退出 0，增量 Debug 类型检查通过。 |
| `cargo test --locked -q -p me-editor game_canvas_` | 退出 1，6 项通过、2 项失败。新增的工具栏 Stop 恢复和失焦后首点断言通过。 |
| `cargo test --locked -q -p me-player focus_lost_discards_queued_and_late_text_and_keys_but_applies_geometry` | 退出 0，1 项通过，覆盖失焦后残余松手及恢复后的首次点击。 |

## 批次验证

- Editor 定向测试失败可用上表命令复现。`game_canvas_text_handoff_commit_cancel_and_same_click` 在 `crates/me-editor/src/game_input/text/tests.rs:180` 预期退出文本编辑后仍处于 `Selected`，实测焦点为 `None`。`game_canvas_focus_step_advances_repeat_once_by_fixed_dt` 在同文件第 321 行单步后未按预期推进 Tab 焦点。已核对基线存在同样的文本焦点清理分支，尚未实跑基线。
- 在 runtime、宿主及夹具合入同一候选后，回放 Esc 和右键取消、残余左键释放、失焦至首点及 DD-07 的 Stop 回滚。核对失焦原因 `FocusLost`。
- runtime 草稿静态审查发现拖放 Esc 判断先于文本与 IME。在集成候选执行 `rg -n 'consume_canvas_drag_cancel|let (editing|composing)' crates/me-ui-bridge/src/canvas_nav_input.rs` 核对顺序。回放拖放与 IME 同时活跃时单按 Esc，预期优先取消组合输入并保持拖放，直到文本层交出 Esc。
- 原始产物路径为空。验证命令仅输出控制台结果。
