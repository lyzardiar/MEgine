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

- 帧接线消费 `CanvasFrame::aspect_fit_status`。批次覆盖滚动偏移保持及诊断去重、双端 Release 的像素和命中、旧档回放及 Inspector／Scene 作者交互。
- 单包日志目录为 `tmp/docs-artifacts/subtask_521387a8/`。当前风险在于双端投影、滚动和作者入口的集成行为仍待批次实测。

## 父分支合流

- 对父分支 `agentcrew/task_296d0358` 的 `b79d99a` 执行 `git merge -X ignore-cr-at-eol agentcrew/task_296d0358`，初次退出码 `1`，唯一冲突为双方新增 `crates/me-ui-bridge/src/canvas_content_fit/aspect_math.rs`。
- 保留父分支 `aspect_math.rs` 的实现和 8 个边界单测。`canvas_content_fit.rs` 将其作为常规模块加载，`canvas_content_fit/aspect.rs` 通过同一模块完成派生、枢轴定位与父框居中。暂存区无未合并路径，`git diff --cached --check` 退出码 `0`。
- `cargo test --locked -q -p me-ui-bridge --lib aspect_math` 通过 8 项，失败 0 项，退出码 `0`。`cargo test --locked -q -p me-ui-bridge --test canvas_aspect_ratio_layout` 通过 8 项，失败 0 项，退出码 `0`。两项均通过共享 `target/` 无头运行。
- `cargo check --locked -p me-ui-bridge --test canvas_aspect_ratio_fitter --message-format=short` 退出码 `101`。父分支新增的夹具有 4 处 `E0599`，均为 `CanvasRuntime::take_aspect_fit_diagnostics` 尚未接入此合流点。帧接线候选 `agentcrew/subtask_0fab0b2f` 的 `e49c79c` 含该接口。该候选合流后运行 `cargo test --locked -q -p me-ui-bridge --test canvas_aspect_ratio_fitter`，覆盖包括 AR-06 滚动在内的父分支夹具。
- 合流日志位于 `tmp/docs-artifacts/subtask_521387a8/`，分别为 `merge-math.log`、`merge-layout.log` 和 `merge-parent-fixture.log`。
