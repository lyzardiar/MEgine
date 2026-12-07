# Canvas Image 渐变 Inspector 与离屏探针

- 任务 `subtask_0ac1c68e`。依据 `docs/designs/canvas-image-linear-gradient-round3.md`（`eb8d1f8`）§3–4、CIG-05 的作者编辑部分以及 CIG-UE-01～02。
- 实现位于 `crates/me-editor/src/inspector_image_fill/gradient.rs`、`crates/me-editor/src/inspector_image_fill/gradient/ui.rs`。Image 和 Prefab Inspector 接线位于 `inspector_2d.rs`、`inspector_image_fill.rs`、`inspector_prefab.rs`、`inspector_prefab_fields.rs`。颜色弹层、焦点、取消和 Scene 独立绘制接线位于同一 `src/` 下的 `color_picker.rs`、`menus.rs`、`keyboard.rs`、`controls.rs`、`controls/window.rs`、`control_actions.rs`、`workspace.rs`、`inspector_2d_actions.rs`、`state.rs`、`theme_ext.rs`、`scene_document.rs`、`scene_ops.rs`、`canvas_preview.rs`。既有 Image Fill 组装测试随新参数更新。
- 启用、方向、反向和颜色确认复用 Image 编辑事务，以 `ui_image.linear_gradient` 为覆盖键。Reset 写入启用的默认值，Revert 走现有 Prefab 字段还原事务。色盘草稿保留在编辑器状态中，只有色带和 Scene 绘制读取。

## 探针交接

- `crates/me-editor/src/inspector_image_fill/gradient_probe.rs` 暴露 `crate::inspector_image_fill::gradient::probe::verify(output: &Path, capture: bool)` 和 `FLAG`。由回放子单在 Editor 启动路由注册，参数约定为 `me-editor --nographics --verify-canvas-image-gradient-authoring <输出目录> --capture`。成功返回 0，断言或执行错误返回 1。
- 以 `880×640` 逻辑窗口回放 `320 px` 和 `200 px` Inspector，记录布局矩形、中心命中、溢出以及 Tab、Shift+Tab 和 Esc 的焦点。事务事件记录保存值、Prefab 键、Undo／Redo 历史、草稿取消、异常值、Reset、Revert 和 Play 只读。传入 `--capture` 时对比色带、Scene 和 Game 像素。
- 报告写入输出目录的 `editor-gradient-authoring-report.json`。单包用例的默认目录为 `tmp/docs-artifacts/subtask_0ac1c68e/`，报告写入时输出 BLAKE3。离屏帧留在该目录供视觉复核。

## 验证

- `git diff --check -- crates/me-editor` 退出 0。
- 三个新增 Rust 源文件经 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` 解析，均退出 0。
- 提交钩子 `check-arch` 通过，检查 26 个包，46 条软限制警告。资产完整性检查无缺失、无未跟踪资产、无错误。
- `cargo check -p me-editor --tests --message-format=short` 退出 1。既有 `crates/me-editor/src/inspector_ik2d/tests.rs:51` 报 E0425，测试无法访问 `input.rs` 的 `press_slider`。检查输入使用共享 `target/`，依赖源文件逐一匹配数据提交 `9e8527e` 与渲染提交 `d0ff9d0`。本地文件清单位于 `tmp/docs-artifacts/subtask_0ac1c68e/validation-overlay.json`，SHA-256 `099e348d34f35ad1e08c89b9450b2dbd59cced1ea9ea14190f4479b9d2bd8977`。
- 定向探针命令为 `cargo test -q -p me-editor canvas_image_gradient_authoring_offscreen -- --nocapture`。验证工作区临时将 `press_slider` 设为 `pub(super)`，并让 IK 测试通过 `super::input::press_slider` 调用。该调整仅用于验证工作区。
- 首次离屏回放退出 1（0 通过、1 失败）。320 px 与 200 px 的布局、命中、焦点顺序和溢出检查通过。Alpha 草稿对保存值、历史和 Prefab 键的隔离检查通过，色带／Scene／Game 变化像素分别为 768／0／0，触发 Scene 像素断言。初次报告保存在 `tmp/docs-artifacts/subtask_0ac1c68e/editor-gradient-authoring-initial-failure.json`，BLAKE3 为 `2d53d54a93b6483842c7f96c39667dc088fb68a65efcac0b5a182f6c03c1ca60`。
- 探针加入 Scene 聚焦和投影坐标后，以同一命令复测退出 1。编译阶段在 `audio_mixer_actions.rs:173` 和 `headless_audio_mixer_ui.rs:158` 报 E0063，两个 `MixerGroupDef` 初始化器缺少 `reverb`。隔离树的 `me-project` 声明无该字段，共享主工作区声明含该字段。该次未启动探针，未生成新报告。
- 待批次验证包括在集成版本复跑 CIG-UE-02 的 Scene 像素断言及后续 Confirm、Undo／Redo、异常值、Reset／Revert、Play 事件，两档离屏视觉复核，以及 CIG-05 的源传播、旧档和 Cook／Player 往返。
