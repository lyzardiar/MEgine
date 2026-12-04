# subtask_f8dc8cfd · Input Actions 共享双槽视图

## 变更范围

- `crates/me-editor/src/main.rs` 注册面板模块。
- `crates/me-editor/src/input_actions_panel.rs` 与同名目录提供共享 `build`、控件和物理输入入口、`iab-draft`、三档布局、焦点和捕键状态及运行时快照命令。
- `crates/me-editor/src/input_actions_panel/tests.rs` 覆盖 IAB-12 的实际 UiTree 几何、命中及激活边沿，以及鼠标五键、纯修饰键、冲突事务和 Play 草稿保护。

## 定向验证

| 范围 | 命令 | 实际结果 |
| --- | --- | --- |
| Rust 语法 | `rustfmt --edition 2024 --emit stdout crates/me-editor/src/input_actions_panel.rs` | 退出码 0 |
| 差异检查 | `git diff --cached --check` | 退出码 0。文档暂存区只包含本单记录 |
| 编辑器类型检查 | `cargo check -p me-editor --message-format=short` | 首次退出码 1，恢复按钮的 Lucide 图标引用少了子模块，已更正为 `me_ui::icons::lucide::ROTATE_CCW` |
| IAB-12 与面板行为 | `cargo test -q -p me-editor --bin me-editor input_actions_panel::tests -- --nocapture` | 首次退出码 101，绘制前的不可变借用跨越可变绘制调用。已改用局部只读值并启动同命令复验。首次回执 `tmp/docs-artifacts/subtask_f8dc8cfd/iab12-cargo-test-initial.log`，复验回执 `tmp/docs-artifacts/subtask_f8dc8cfd/iab12-cargo-test.log` |

## 批次联调

- 三处 Editor 宿主入口由 `task_17bd63db` 接入同一面板实例。点击释放宿主调用 `pointer_control`，按下激活宿主调用 `control` 并附按钮。宿主传入单调秒数、提交文字、失焦和成对的释放边沿，应用 `Close` 及 `Copy` 命令，布局后按需调用 `tooltip`。
- `task_c000cec9` 从运行时评估器提供 `ActionBindings` 和动作灯快照，并在捕键激活帧处理 `CaptureStarted`。Game 捕获态先处理 L0 的 `Ctrl+P` 和 `Ctrl+数字 1–5/8`，监听时将 `Shift+Space` 让给面板。捕键所有权期间将物理边沿标记为已消费后送入评估器跟踪松手。通过 `RuntimeCommand::apply` 写入实时评估器。Editor Play 保存路径传 `None`。
- IAB-12 使用无窗口定向测试。双端回放、Play/Stop 和覆盖文件落盘由批次联调覆盖。
