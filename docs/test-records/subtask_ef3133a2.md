# Canvas 像素对齐 Inspector 与场景兼容

任务 `subtask_ef3133a2`。实现依据为 [Canvas 像素对齐 Inspector UE](../designs/canvas-pixel-snap-ue.md) §1–§2 和 [Canvas 像素对齐](../designs/canvas-pixel-snap.md) §2.6。

## 变更路径

- `crates/me-editor/src/canvas_binding_ui.rs`、`canvas_binding_ui/input.rs`、`inspector_2d.rs`、`inspector_2d_actions.rs`。实现屏幕模式复选框、World Space 说明、窄栏模式和相机选择器，以及单笔 Canvas 作者事务。
- `crates/me-editor/src/controls.rs`、`keyboard.rs`、`workspace.rs`、`scene_document.rs`。接入鼠标、键盘、焦点环、滚动和场景选择变化。
- `crates/me-editor/src/canvas_binding_ui/tests.rs`。在无窗口编辑器中重放键盘和鼠标，读取实际 UI 布局与历史栈，并用场景保存入口重载归档。
- 核查 `crates/me-scene/src/canvas.rs`、`crates/me-scene/src/prefab_diff/fields.rs` 和 `crates/me-editor/src/inspector_prefab_fields.rs`。复用场景布尔默认值、Prefab 字段键和现有场景格式版本。

## 验证

- 定向命令 `cargo test -q -p me-editor --bin me-editor canvas_pixel_snap_inspector -- --nocapture`。
- 首次执行退出码 `1`。编译 `quote` 时，共享目标目录缺少 `debug/build/quote/8585562d340683c7/out`，测试尚未启动。补齐该目录后用原命令重试。
- 重试退出码 `0`。`canvas_pixel_snap_inspector_layout_and_keyboard` 和 `canvas_pixel_snap_inspector_authoring_and_archives` 均通过，2 通过、0 失败、0 忽略，测试执行耗时 1.80 秒。
- 暂存区通过 `git diff --cached --check`。使用 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 对暂存的 Rust 文件做语法解析，退出码 `0`。
- 覆盖 CPS-UE-01～04、06、07 的 Inspector 与作者部分，以及 CPS-06 的场景兼容。夹具使用冻结的 `image_alpha_hit_v44.bin`、同版本 RON 及其缺省和显式开启变体，以及无 Canvas 的 `audio_legacy_v51.ron`。
- 原始场景产物写入 `tmp/docs-artifacts/subtask_ef3133a2/`。

## 待批次验证

同一候选的 Editor Game 与 Player 离屏画面、两档实际目标像素和 Click 对照，以及视觉焦点环走查。相机绑定状态由无窗口 Inspector 检查，像素和 Click 结果由运行验收记录。
