# subtask_9c105bb6 RectMask2D Softness 字段布局与作者事务

## 变更

- `crates/me-editor/src/inspector_canvas_controls.rs` 和 `inspector_canvas_controls/appearance.rs` 调整柔化字段布局。小于 260 px 时 X／Y 纵排，值域高 24 px，净间距 4 px。Play 内显示实时值和可折行的只读提示。
- `crates/me-editor/src/inspector_canvas_control_actions.rs` 和 `inspector_canvas_control_actions/{command,drag}.rs` 复用标量拖动和 `RectMask2D` SceneOp。确认时按整值钳制，拖动暂存预览，松手提交整组字段。按原类型保留作者值及存档。
- `crates/me-editor/src/controls.rs`、`controls/window.rs`、`keyboard.rs`、`inspector_2d_actions.rs`、`physics_2d/focus.rs` 和 `scene_document.rs` 接通指针捕获、失焦取消、Tab 导航及保存前预览回滚。Play 快照与作者历史沿用现有入口。

## 本次检查

- `cargo check -p me-editor --message-format=short` 通过，退出码 `0`。使用受管 Cargo 与共享 `target/`。现有 `polygon_vertices.rs` 的 `rejected` 和 `locked` 字段有未读取警告。
- `crates/me-editor/src/inspector_canvas_control_actions/tests/softness.rs` 使用生产 UI 树和输入控制器，回放 880×640 客户区内的 200 px Inspector。`cargo test -q -p me-editor --bin me-editor mask_softness_authoring` 首轮测试编译退出码 `1`，现有 CanvasGroup／标准控件测试调用触发 `E0308`。恢复共享拖动方法的原引用签名后，回放通过 2 项、失败 0 项，退出码 `0`。测得值域宽 184 px、高 24 px、净间距 4 px，验证了命中、滚动裁剪、双向 Tab、确认与拖动的 Undo、取消、钳制、旧值保留及 Play／Stop 快照与 Undo／Redo。
- `python scripts/check-arch.py` 首轮因 `controls.rs` 达到 1016 行退出 `1`。将柔化指针处理放入现有拖动模块后，文件为 997 行，复检退出码 `0`。`python scripts/check-frost-asset-meta.py` 退出码 `0`，无资产缺失和错误。

## 待集成批次

- 整合覆盖率、双端接线及视觉叠层后，按 `docs/designs/canvas-rect-mask-softness.md` 的 MS-06 与 §5 验证 Game 像素、几何点击及 Cancel 计数、保存重开和旧 RON／二进制档。冻结 Editor 的离屏视觉回执跟随同提交 Editor／Player 候选。集成产物目录为 `tmp/docs-artifacts/canvas-rect-mask-softness/`。本次检查未生成截帧或导出包。
