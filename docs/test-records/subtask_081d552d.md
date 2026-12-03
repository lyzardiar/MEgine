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

- 实现 `499f5a2bae2a7ba3eb47a3b647a17c53694ce1c8` 的 `me-editor` 定向输入回放 **2 通过、0 失败、退出 0**，273 项按过滤器跳过。实测值域宽 `184 px`、高至少 `24 px`，模式中心和箭头命中，边外点无编辑动作。五种模式均经键盘与指针确认。非法比例保持原作者值和历史，Play 内确认后 Stop 恢复组件、Rect 和撤销深度。主工作区同路径归档了日志，SHA-256 `37d5ab22a3c64277931fd80caf55775ab36a51a45f96104a1822dbc0942f7383`。
- Scene 子单 `b9d6d42` 集成同一实现并运行 `cargo check -p me-editor --tests --message-format=short`，退出 `0`。已核验的日志副本位于同一产物目录的 `scene-integrated-check.log`，SHA-256 `5d48ff6faa92627e9e830c0426b77bc2e4fc2725e6ed7888f0d7349fafd142fd`。Git 架构和资产完整性门禁均通过。
- 相对作者父分支 `230530b` 和基线 `9f9bfa4` 的试合入均退出 `0`。运行时父分支 `4d9cc9c` 与共享求解器各自新增了 `crates/me-ui-bridge/src/canvas_content_fit/aspect_math.rs`，`git merge-tree --write-tree 4d9cc9c 499f5a2` 退出 `1`。`task_296d0358` 合流时须统一该文件，双端 QA 使用统一后的运行时。

## 待批次验证

`task_75bf3361` 复用同帧反馈接入 Scene Rect Tool。`task_52e180ed` 使用同提交 Release Editor／Player 跑 AR-01～08。`task_54419eec` 复用冻结 Editor 候选完成 AR-UE-01～04 离屏画面与热区验收。
