# task_b71eeaab · Canvas SpriteSwap Inspector 图例

- 变更路径为 `docs/designs/canvas-standard-controls-ue.md` §7 和本记录。核对输入为 `docs/designs/canvas-standard-controls.md` §7.1–7.4，以及 `crates/me-editor/src/inspector_2d.rs`、`crates/me-editor/src/inspector_2d_actions.rs`、`crates/me-editor/src/inspector_standard_controls.rs` 的现有组件行与 Sprite 选择器。
- `git diff --check` 退出 0。使用 `python -` 执行只读文档校验，退出 0。检查功能规格章节链接，将 Button／Toggle Off／Toggle On 共 15 个图例槽位与上游状态表逐组比对，检查 200 px 窄栏示例以及空槽、失效切片、无目标、同图显隐、实际回退、撤销及 RON／BIN 场景。
- 本次为 UE 设计图例。待实现后使用共享 Release 候选执行 §7.4 的 SS-04 无头 Inspector 回放。重点核对无目标与作者图回退的视觉区别、同一图兼作 Toggle Graphic 时 Off 的抑制，以及失效引用恢复后的实际预览。
- 本次未生成抓帧或运行报告。后续回放证据沿用 `tmp/docs-artifacts/canvas-sprite-swap/`。
