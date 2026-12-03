# subtask_1afd9584 · Overflow Inspector 与实际作者输入探针

## 变更范围

- `crates/me-editor/src/inspector_2d.rs`、`inspector_2d/text_overflow.rs` 新增 UI Text 的 Overflow 选择器。在 200 px Inspector 使用既有分行属性布局，缺组件显示 Legacy，Play／Pause 显示当前模式与只读提示。
- `inspector_2d_actions.rs`、`controls.rs`、`keyboard.rs`、`menus.rs`、`scene_document.rs`、`state.rs`、`workspace.rs` 接入 Inspector 焦点、键盘、菜单生命周期与单笔 `CanvasComponentEdit::TextOverflow` 作者事务。
- `crates/me-editor/src/headless_canvas.rs`、`headless_canvas/text_overflow_authoring.rs` 接入生产工作区的 TO-08 无头输入。探针读取 880×640 工作区内实际 200 px 停靠栏的几何，走指针、滚轮、Tab／Shift+Tab、方向键、Enter、Esc、Ctrl+Z／Y／S，并核对保存重开及 Play／Pause／Stop。

## 快速检查与执行入口

- 变更 Rust 文件通过 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 语法解析，`git diff --check` 退出 `0`。
- 初次 `cargo check --locked -p me-editor --message-format=short` 在 `52ca4e9` 退出 `101`。4 项错误均指向当时尚未合流的 `UiTextOverflow`、`CanvasComponentEdit::TextOverflow`、`EntityRecord::ui_text_overflow`。原始日志 `tmp/docs-artifacts/subtask_1afd9584/editor-check.log`，SHA-256 `c476331eb8f608381d4937e9e65ef2b7ba06ad29db5d53bd4d775203321fbe38`。父分支通过 `4dab6f4` 合入归档接口后，本分支已快进到该基线。
- 基线同步后的首跑完成 Debug 编译并启动离屏 Editor，退出 `1`。实际值域在 y=304，初版夹具的滚动行程不足。增补夹具行后，按实测位置反馈滚轮输入，达到了 6 px 裁剪交集。上裁边外点命中停靠标签并切换了停靠页，因此最终探针使用下裁边。中间报告保存在 `tmp/docs-artifacts/subtask_1afd9584/` 的 `probe-initial-report.json`、`probe-top-initial-report.json` 和 `probe-wheel-report.json`。
- 下裁边复跑两次在启动 Editor 前退出 `101`。第一次缺 `proc-macro2/bee045fad47bb0e9/fingerprint/invoked.timestamp`（Windows 错误 `3`）。受管重试在编译 `zstd-sys` 时缺 `cc/14141788665bf911/out/libcc-14141788665bf911.rlib`。日志为 `tmp/docs-artifacts/subtask_1afd9584/probe-cache-retry.log` 和 `probe.log`，后者 SHA-256 为 `4425d3baa788ae21675be5bb42cd5d39be9bff5cfa1a1d0f8e50e32f41bf4c08`。
- 已实测 `InspectorBody` 为 200 px，Overflow 值域为 184×24 px。上裁边探针取得 6 px 相交范围，裁剪外点解析到 `DockTab_r1_2`，未命中 Overflow。报告 `tmp/docs-artifacts/subtask_1afd9584/probe-wheel-report.json`，SHA-256 `d20e630bb8604833baeaa8b242935f7cf41d166a95f4d6446b1201b8c2a3a079`。提交门禁 `check-arch` 及资产配对检查均通过。
- 合流后使用 `cargo run --locked -p me-editor -- --nographics --verify-canvas-text-overflow-authoring tmp/docs-artifacts/canvas-text-overflow/editor-authoring`。冻结候选可直接以相同参数运行 Editor 可执行文件。
- 探针输出 `editor-authoring-report.json`、菜单及 Play／Pause／Stop 离屏帧、保存重开前后的 Game 帧。报告记录实际命中、焦点顺序、事务深度、源文本、字体与绑定、帧指纹和失败原因。

## 待批次验证

- 共享 Cargo 缓存依赖恢复后，按上方命令复跑最终下裁边探针。菜单、键盘、事务、保存重开及 Play 快照断言仍待完整运行。
- 双端像素、链接及视觉走查由冻结候选批次覆盖。命令日志位于 `tmp/docs-artifacts/subtask_1afd9584/`。
