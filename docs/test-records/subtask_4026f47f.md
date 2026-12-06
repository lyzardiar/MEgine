# subtask_4026f47f — Canvas EventTrigger 共享运行时

## 变更范围

- `crates/me-ui-bridge/src/canvas_event_trigger.rs` 按已提交 Canvas 边界重验悬停、按压及焦点，逐行调用定槽脚本，输出共享事件行和独立路由诊断。
- `crates/me-ui-bridge/src/canvas_input.rs`、`canvas_pointer.rs`、`canvas_focus.rs`、`canvas_nav_input.rs`、`canvas_drag_input.rs`、`canvas_a11y.rs` 接入输入、布局、实际控件激活和生命周期。普通节点焦点仅由合格鼠标释放取得，导航从普通焦点按空焦点规则唤醒。Stop 释放会话交互状态。
- `crates/me-ui-bridge/src/lib.rs` 发布 trace 行和诊断接口。回放用 `canvas_event_trigger_trace_step` 标记用例和步骤，通过 `take_canvas_event_trigger_trace`、`take_canvas_event_trigger_routes`、`take_canvas_event_trigger_diagnostics` 读取。既有可变世界的 `focus_lost` 入口提交活动失焦。宿主可以显式用 `set_canvas_event_trigger_input_active` 门控失焦与重新接管。暂停和单步沿用 `set_nav_paused`，Stop 或整场景替换沿用 `reset_interaction`。
- `crates/me-ui-bridge/tests/canvas_event_trigger.rs` 覆盖 ET-01～05、ET-07、ET-08 的定向运行时路由。四处既有测试／回放文件同步 `focus_lost` 的可变世界参数。

## 本地验证

| 命令 | 结果 | 退出码 |
| --- | --- | --- |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <改动的 Rust 源码>` | 语法解析通过，未改格式 | 0 |
| `git diff --check` | 通过 | 0 |
| `cargo check -p me-ui-bridge --message-format=short` | 复查通过。`canvas_virtual_list_script.rs` 有既有未使用导入警告 | 0 |
| `cargo test -q -p me-ui-bridge --test canvas_event_trigger event_trigger_committed_route` | 1 通过，0 失败。核对 ET-01～05、ET-07 和 ET-08 的共享运行时断言 | 0 |

单包检查使用主工作区共享 `target/`。场景组件与定槽调用依赖并行子任务，局部验证采用这两项接口的工作树快照，候选提交仅包含本单文件。局部依赖快照清单位于 `tmp/docs-artifacts/subtask_4026f47f/dependency-overlay.json`。

首次快检命中缺少定槽接口的缓存产物，报 `E0432`，退出码 `101`。首次定向测试执行了 1 项，在 ET-04 的 Enter 提交断言失败，退出码 `101`。夹具在最后一次鼠标 Release 与 Enter Down 之间增加空闲导航帧，沿用同帧重复激活保护。补测排队后再次命中缺少接口的依赖产物，退出码 `1`。重新触发 Cargo 对临时依赖源码的检查后复测通过。验证结束后核对并清理了全部 74 个临时覆盖文件。

## 待批次验证

同一冻结候选的 Editor Game 与 Player 无头回放、生产 Cook、ET-06 持久化、ET-07 编辑快照恢复及 Inspector 宽度走查由父任务集成验证。合入后以独立回放真值检查 API 收据、脚本调用计数和逐步顺序。
