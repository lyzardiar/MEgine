# task_e032f2f4 · Canvas 像素对齐 Inspector UE

## 变更与验证范围

- `docs/designs/canvas-pixel-snap-ue.md` 定义 360／200 px 布局、模式反馈、键盘顺序、Game 对照及 CPS-UE-01～07。
- 对照 `docs/designs/canvas-pixel-snap.md` §2–§4 和 `docs/designs/canvas-render-modes-and-input-ue.md` §3。核对 `crates/me-editor/src/inspector_2d.rs`、`inspector_2d_actions.rs`、`canvas_binding_ui.rs`、`inspector_prefab_fields.rs` 与 `viewport_tabs.rs` 的现有入口。

## 本次快速检查

- `python -`（通过 PowerShell here-string 传入文档校验脚本），退出码 `0`。CPS-UE-01～07 连续，两个相对文档链接可解析，两档 Game 区别点击坐标均能在上游真值表定位。校验同时覆盖宽度、目标尺寸和键盘用词。
- `git hash-object docs/designs/canvas-pixel-snap.md docs/designs/canvas-pixel-snap-ue.md`，退出码 `0`。上游规格 Git blob `0861361d163ab5d0daaf3c6b7424ecd66be80556`，UE 文档 Git blob `fa714064afce93bd0c1fbee42be047cf2cbee717`。
- `git diff --cached --check`、`git diff --cached --name-status -- docs`，退出码均为 `0`。暂存区只有 UE 规范和本任务记录。

## 待同候选验证

- 未执行 CPS-UE-01～07 的运行验收。本任务为 UE 规格，新增的 World Space 只读说明、窄栏排布和键盘焦点行为需使用实现候选验证。
- 共享验证单提供同一 Editor 候选提交及产物指纹、360／200 px Inspector、`640×360 @ 2×` 与 `480×270 @ 1.5×` Game，及对应模式基线与旧档夹具。按 UE §3–§4 运行无头夹具，记录实际命令与退出码。风险项为 200 px 标签／控件裁切、模式变化后的焦点落点、绘制和 Click 更新不同步。
- 本次未生成运行产物。后续验证证据路径为 `tmp/docs-artifacts/<执行任务ID>/`。
