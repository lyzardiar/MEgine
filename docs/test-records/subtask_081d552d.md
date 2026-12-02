# subtask_081d552d · AspectRatioFitter Inspector、组件菜单与作者事务

- `crates/me-editor/src/canvas_layout_actions/aspect.rs`、`canvas_menus.rs`、`inspector_2d_actions.rs` 接入 Add Component、折叠与移除、模式确认和比例输入。`CanvasComponentEdit` 处理补齐 RectTransform 和一笔事务。三个探针节点为 `Add2D_AspectRatioFitter`、`CanvasPick_AspectMode`、`CanvasEdit_AspectRatio`。
- `crates/me-editor/src/canvas_layout_ui/aspect.rs` 和 `canvas_layout_ui/driven_rect.rs` 从同一 `CanvasAspectFitStatus` 显示有效尺寸、实际来源、位置权限和降级说明。Scene 可复用 `canvas_layout_ui::aspect::{source_name, diagnostic_lines, parent_relationship}`。`canvas_layout_actions/commands.rs` 同步拦截受控 Rect 字段的命令写入。
- `controls.rs`、`controls/window.rs`、`keyboard.rs`、`workspace.rs`、`physics_2d/focus.rs`、`menus.rs` 及会话入口处理模式菜单、值域焦点及草稿取消。比例确认无效时保留草稿和焦点。模式移动高亮不提交事务。`crates/me-scene/src/canvas_transaction.rs` 允许模式改动原样保留已载入的非法比例，比例编辑仍要求有限且大于零。

## 定向检查

```powershell
cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- aspect_authoring --test-threads=1
```

用例位于 `crates/me-editor/src/canvas_layout_actions/tests/aspect.rs`。覆盖 880×640 窗口下 200 px 栏宽、模式中心与箭头、边外点、Tab、五种模式、非法比例、失焦与 Escape、添加及移除、坏档降级和 Play／Stop。

集成输入为共享求解器 `b3f7e7954de6accb9227e129fce90a05f501ae49`。模式选项命令为 `AspectModeOption_0` 至 `AspectModeOption_4`，组件移除命令为 `AspectFitterMenu_Remove`。

差异检查和 20 个变更 Rust 文件的语法解析均退出 `0`。定向测试使用共享 `target/`，原始输出写入 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_081d552d/run.log`。

## 待批次验证

`task_75bf3361` 复用同帧反馈接入 Scene Rect Tool。`task_52e180ed` 使用同提交 Release Editor／Player 跑 AR-01～08。`task_54419eec` 复用冻结 Editor 候选完成 AR-UE-01～04 离屏画面与热区验收。
