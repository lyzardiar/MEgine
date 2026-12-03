# RectMask2D Softness｜MS-06 无头作者回放

变更位于 `crates/me-editor/src/headless_canvas.rs`、`crates/me-editor/src/headless_canvas/rect_mask_softness_authoring.rs`、`crates/me-editor/src/headless_canvas/authoring_input.rs` 和 `crates/me-editor/src/headless_canvas/text_overflow_authoring.rs`。新入口复用 Text Overflow 的 Inspector 滚轮、裁剪、键盘、指针和 Game 抓帧路径，主报告可调用 `headless_canvas::verify_rect_mask_softness_authoring(output)`。 [主体规格](../designs/canvas-rect-mask-softness.md)

回放在 880×640 的离屏 Editor 驱动停靠分隔条，校验 200 px Inspector 的 X／Y 字段、轴标、间隔及祖先裁剪。它回放 Tab／Shift+Tab、单轴确认、连续拖动、Esc、失焦、非法及同值、Undo／Redo、RON／MSCENE44 重开、旧字段缺省及非零数据、Play／Stop。JSON 记录实际命中、焦点、Undo 深度与增量、Game 采样、帧名和 BLAKE3，断言失败会保留已完成步骤并返回 1。

在仓库根目录复跑合流后的候选。

```powershell
cargo run -q -p me-editor --bin me-editor -- --nographics --verify-canvas-rect-mask-softness-authoring tmp/docs-artifacts/canvas-rect-mask-softness/authoring
```

报告位于 `tmp/docs-artifacts/canvas-rect-mask-softness/authoring/editor-authoring-report.json`，同目录含离屏 Editor／Game PNG 及 `authoring-project/` 下的生成夹具和归档。发布候选可直接使用同样的 CLI 参数。

- `cargo check -p me-editor --message-format=short` 使用主工作区共享 `target/`，最终退出 0，耗时 54.88 秒。编译输出仅有 `polygon_vertices.rs` 的既有未使用字段警告。`git diff --cached --check` 退出 0。
- 完整回放由父任务合流后执行，覆盖 Inspector 事务、渲染和 Scene 引导。Game 硬边点击与按住后修改 softness 的 Cancel 计数由 `task_933f7cf1` 的主验证回放覆盖。
