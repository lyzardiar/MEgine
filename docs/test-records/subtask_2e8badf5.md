# subtask_2e8badf5 Canvas EventTrigger Inspector

## 变更范围

- `crates/me-editor/src/inspector_event_trigger.rs` 与 `inspector_event_trigger/actions.rs` 实现 §1 的五组绑定、宽栏列布局、200 px 纵排、完整名称提示、缺失状态和作者事务。绑定直接使用场景分片导出的 `UiEventTrigger`、`CanvasTriggerKind` 与 `CanvasComponentEdit::EventTrigger`。
- `canvas_menus.rs`、`inspector_2d.rs`、`inspector_2d_actions.rs`、`controls.rs`、`keyboard.rs`、`workspace.rs`、`menu_engine.rs` 与 `inspector_canvas_controls/appearance.rs` 复用 Editor 的 Add Component、组件窗格、键盘顺序、菜单和提示。
- `headless_canvas_event_trigger_authoring.rs` 通过真实 Inspector 点击、键盘和脚本槽菜单执行 ET-06 作者验证。宿主可以调用 `crate::headless_canvas_event_trigger_authoring::verify(output)`，无需共享修改 `headless_canvas.rs`。该入口在输出目录生成独立的 ET-06 作者场景。

## 检查与产物

- `rustfmt --edition 2024 --emit stdout crates/me-editor/src/inspector_event_trigger.rs` 与作者回放文件的同类语法解析均退出 0。局部 `git diff --check` 退出 0。
- `cargo check -p me-editor --tests --message-format=short` 首次退出 1。基线 `inspector_ik2d/tests.rs:51` 无法访问 `press_slider`（E0425），补齐此已有测试的模块内可见性和导入后执行离屏命令。检查使用场景分片 `470cec2` 的同版本源码，正式集成由平台合入该依赖。
- `cargo test -q -p me-editor --bin me-editor canvas_event_trigger_inspector_offscreen -- --ignored --nocapture` 首次退出 1，完成宽栏可用态抓帧后发现测试驱动缺少原生鼠标事件的悬停状态更新。补齐后在 `eb17d3a` 上重跑，退出 0（1 通过、0 失败，运行 4.19 秒）。
- 640 px 与 200 px 内容宽度各生成可用、缺失四态抓帧。通过全部五组完整名称、横向列关系、窄栏纵向不重叠、行操作命中、完整名称的悬停和 Tab 提示，以及 Play 只读断言。
- 实际 Inspector 路径验证添加组件与监听、切换焦点、目标变更清理、删除行和组件、撤销／重做。移动撤销 `[1,3]`、重做 `[3,1]`。脚本槽 S3 删除后保留绑定，撤销后恢复可用，两个场景保存重开后仍为 `[3,1]`。重复选择和取消新增事务为 0，编辑回调为 0。
- 原始证据目录 `tmp/docs-artifacts/subtask_2e8badf5/`。`inspector-authoring.json` 的 SHA-256 为 `374c7e260f39021df773d4912fc682cf7aac9c1f5f8896e78ef906c2baf3600c`。同目录有 `inspector-{wide,200px}-{available,missing}.png`、`project/assets/ET-06.mscene.ron` 与 `project/assets/ET-06-missing.mscene.ron`。
- 独立作者场景采用规格的 320×180 Overlay 与 A 节点矩形，使用同资产的 S1/S3。宿主注册、完整 `et-scene` 上的生产 Cook、Player 回放、旧档读取及双端计数留给冻结候选的集成批次。
