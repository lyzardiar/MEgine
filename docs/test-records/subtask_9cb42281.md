# subtask_9cb42281 · AspectRatioFitter 真实 Inspector 无头探针

- 改动路径为 `crates/me-editor/src/headless_canvas.rs`、`headless_canvas/aspect_ratio_fitter_authoring.rs`、`headless_canvas/aspect_ratio_fitter_authoring/input.rs`、`headless_canvas/content_fit.rs` 和 `headless_canvas/content_fit/authoring.rs`。`headless_canvas::verify_aspect_ratio_fitter_authoring(&Path)` 及同名单独 CLI 可由 `task_52e180ed` 调用。
- 在 `880×640` 工作区内以真实拖拽取得 `200 px` Inspector。记录实际裁剪、滚动量、模式中心／箭头、比例中心、边外命中，以及五项菜单文字和勾选。Tab、Shift+Tab、方向键、Enter、Esc、失焦、Ctrl+Z、Ctrl+Y、Play／Stop 都走工作区输入路由。
- Game 离屏夹具为 `800×600`、父框 `400×300`、比例 `16/9`。检查 Fit、Envelope、Undo、Redo 的尺寸、像素和命中，保留作者锚点、枢轴、位置、尺寸差、模式、比例与 Undo／Redo 深度。检查比例草稿拒绝、比例确认、会话内编辑及 Stop 恢复，覆盖 RON／二进制保存重开。此外检查坏档、结果溢出、合法零尺寸、屏幕根降级、世界根单轴及无父框反馈。

## 定向复跑

```powershell
cargo check -p me-editor --message-format=short
cargo run -q -p me-editor -- --nographics --verify-canvas-aspect-ratio-fitter-authoring tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_9cb42281
```

- 对五个改动的 Rust 文件执行 `rustup run stable rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，退出 `0`，只做解析检查。`git diff --check` 退出 `0`。
- `cargo check -p me-editor --message-format=short` 退出 `0`，报告 `polygon_vertices.rs` 的既有未读取字段警告。完整工作区验收依赖 `task_296d0358` 共享 CanvasFrame 和 `task_75bf3361` Inspector／Scene 实现的合流。
- 以当前基线 `1d3848d` 加本次改动运行上述无头命令，实测客户区为 `880×640`，`InspectorBody` 为 `[680,69,200,547]`，随后因缺少 `CanvasPick_AspectMode` 节点退出 `1`。验证了失败回执和退出语义，后续命中、作者事务与帧断言尚未执行。回执 SHA-256 为 `fe399d52ff1ad6b262f9274fe0daf97c12fa7933008be9caa5af58aa68a8aa02`。
- 回执与离屏 PNG 在 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_9cb42281/`。`editor-authoring-report.json` 保存首次失败及之前各步数据。旧档同宿主对照、Editor／Player 同提交 Release 批次及冻结画面走查由 `task_52e180ed`、`task_54419eec` 汇总。
