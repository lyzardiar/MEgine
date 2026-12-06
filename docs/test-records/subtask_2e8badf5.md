# subtask_2e8badf5 Canvas EventTrigger Inspector

## 变更范围

- `crates/me-editor/src/inspector_event_trigger.rs` 与 `inspector_event_trigger/actions.rs` 实现 §1 的五组绑定、宽栏列布局、200 px 纵排、完整名称提示、缺失状态和作者事务。绑定直接使用场景分片导出的 `UiEventTrigger`、`CanvasTriggerKind` 与 `CanvasComponentEdit::EventTrigger`。
- `canvas_menus.rs`、`inspector_2d.rs`、`inspector_2d_actions.rs`、`controls.rs`、`keyboard.rs`、`workspace.rs`、`menu_engine.rs` 与 `inspector_canvas_controls/appearance.rs` 复用 Editor 的 Add Component、组件窗格、键盘顺序、菜单和提示。
- `headless_canvas_event_trigger_authoring.rs` 通过真实 Inspector 点击、键盘和脚本槽菜单执行 ET-06 作者验证。宿主可以调用 `crate::headless_canvas_event_trigger_authoring::verify(output)`，无需共享修改 `headless_canvas.rs`。该入口在输出目录生成独立的 ET-06 作者场景。

## 检查与产物

- `rustfmt --edition 2024 --emit stdout crates/me-editor/src/inspector_event_trigger.rs` 与作者回放文件的同类语法解析均退出 0。局部 `git diff --check` 退出 0。
- `cargo check -p me-editor --tests --message-format=short` 首次退出 1。基线 `inspector_ik2d/tests.rs:51` 无法访问 `press_slider`（E0425），补齐此已有测试的模块内可见性和导入后执行离屏命令。检查使用场景分片 `470cec2` 的同版本源码，正式集成由平台合入该依赖。
- 离屏命令 `cargo test -q -p me-editor --bin me-editor canvas_event_trigger_inspector_offscreen -- --ignored --nocapture`。产物目录 `tmp/docs-artifacts/subtask_2e8badf5/`。走查成功时包含 `inspector-authoring.json`、宽栏与 200 px 的可用／缺失截图，以及 `project/assets/ET-06.mscene.ron` 和 `ET-06-missing.mscene.ron`。
- 首次离屏执行退出 1，成功编译并完成宽栏可用态布局及抓帧，随后测试驱动缺少原生鼠标事件的悬停状态更新。补齐后已排队重跑。独立作者场景采用 320×180 Overlay 及规格中 A 的矩形，使用同资产的 S1/S3；整合宿主持有完整 `et-scene` 数据。
- 集成批次从同一冻结候选执行生产 Cook、Player 回放、旧档读取及双端计数对账。
