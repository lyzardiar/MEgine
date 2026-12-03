# subtask_521387a8 · AspectRatioFitter 单帧排宽、排高与轴控制

## 变更与验证范围

- `crates/me-ui-bridge/src/canvas_content_fit.rs`、`crates/me-ui-bridge/src/canvas_content_fit/{aspect,aspect_math}.rs` 接入排宽前高度判定、单帧尺寸和槽位仲裁、`f64` 比例运算与降级记录。
- `crates/me-ui-bridge/src/{canvas,canvas_nodes,lib}.rs` 导出当帧尺寸和位置来源、未滚动矩形及降级原因，绘制和命中沿用共享几何。`crates/me-editor/src/canvas_content_fit_ui.rs` 补齐新增轴来源的显示分支。
- `crates/me-ui-bridge/tests/canvas_aspect_ratio_layout.rs` 覆盖 AR-01～05、07 的共享布局、首帧恢复、文本换行、Grid 和线性槽位、零尺寸命中及绘制命令、旋转枢轴和根节点限制。

## 本次快速检查

- 使用 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 解析变更 Rust 文件，并通过 `git diff --cached --check`，退出码均为 `0`。
- `cargo check -p me-ui-bridge --message-format=short` 通过，退出码 `0`，日志 `tmp/docs-artifacts/subtask_521387a8/check.log`。
- `cargo test -q -p me-ui-bridge --test canvas_aspect_ratio_layout` 使用共享 `target/` 无头运行，8 通过、0 失败，退出码 `0`。日志为 `tmp/docs-artifacts/subtask_521387a8/layout-test.log`，SHA-256 为 `774d3bd965c6ebc39aadc9b9ad8ff9cd6aeed993612b0746b3a1d247c6f725d2`。

## 待批次验证

- 批次覆盖双端 Release 的像素和命中、旧档回放及 Inspector／Scene 作者交互。共享帧层的滚动偏移与诊断去重已纳入下方合流后的定向验证。
- 单包日志目录为 `tmp/docs-artifacts/subtask_521387a8/`。当前风险在于双端投影、滚动和作者入口的集成行为仍待批次实测。

## 父分支合流

- 对父分支 `agentcrew/task_296d0358` 的 `b79d99a` 执行 `git merge -X ignore-cr-at-eol agentcrew/task_296d0358`，初次退出码 `1`，唯一冲突为双方新增 `crates/me-ui-bridge/src/canvas_content_fit/aspect_math.rs`。
- 保留父分支 `aspect_math.rs` 的实现和 8 个边界单测。`canvas_content_fit.rs` 将其作为常规模块加载，`canvas_content_fit/aspect.rs` 通过同一模块完成派生、枢轴定位与父框居中。暂存区无未合并路径，`git diff --cached --check` 退出码 `0`。
- `cargo test --locked -q -p me-ui-bridge --lib aspect_math` 通过 8 项，失败 0 项，退出码 `0`。`cargo test --locked -q -p me-ui-bridge --test canvas_aspect_ratio_layout` 通过 8 项，失败 0 项，退出码 `0`。两项均通过共享 `target/` 无头运行。
- 首次合流时，`cargo check --locked -p me-ui-bridge --test canvas_aspect_ratio_fitter --message-format=short` 退出码 `101`。父分支新增的夹具有 4 处 `E0599`，均指向当时尚未合入的 `CanvasRuntime::take_aspect_fit_diagnostics`。帧接线子单 `subtask_0fab0b2f` 合入后已通过复跑。
- 合流日志位于 `tmp/docs-artifacts/subtask_521387a8/`，分别为 `merge-math.log`、`merge-layout.log` 和 `merge-parent-fixture.log`。
- 同步包含帧接线的最新父提交 `4d9cc9c` 后，`cargo test --locked -q -p me-ui-bridge --test canvas_aspect_ratio_fitter --test canvas_aspect_ratio_layout` 退出码 `0`。父分支 AR-01～07 共享帧用例 11 项通过，本子单布局用例 8 项通过，失败 0 项。原始日志 `tmp/docs-artifacts/subtask_521387a8/merge-integrated.log`，SHA-256 `33748724ce051727fcd8a6d01153d76484a170f827275b617508a8d11c006ec8`。
