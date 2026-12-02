# subtask_6cbd41c2 · AspectRatioFitter Scene Rect Tool

## 变更路径

- `crates/me-editor/src/rect_tool.rs` 和 `rect_tool_layout.rs` 读取当前 CanvasFrame 的作者权限与未滚动逻辑矩形，共用手柄投影、命中、布局降级和尺寸恢复逻辑。
- `crates/me-editor/src/rect_tool_layout/aspect.rs` 和 `strokes.rs` 绘制空心菱形、虚线父框与安全区提示，复用 Inspector 的来源名称、诊断及父框关系文案。
- `crates/me-editor/src/controls.rs`、`controls/window.rs` 和 `main.rs` 在预览、渲染提交前与释放时检查权限，失效时回退该次预览并刷新画面。释放有效拖拽时提交一笔 Rect Tool 事务。
- `crates/me-editor/src/rect_tool_layout/tests.rs`、`rect_tool_layout/aspect_tests.rs` 与 `canvas_image_mask_gizmos_tests.rs` 覆盖真实输入路由及 UI 节点断言，并更新现有 ImageMask 测试的调用方式。

## 验证记录

集成输入为共享求解器 `24895adfa346f8cb8410153570ea65b1e8e582ef`、Inspector `499f5a2bae2a7ba3eb47a3b647a17c53694ce1c8` 及滚动衔接 `07d31d9e38c00bb27fd731577b7351f4bd3d1320`。

| 命令或操作 | 实际结果 |
| --- | --- |
| 对 10 个变更 Rust 文件运行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，输出重定向 | 语法解析通过，退出码 0。 |
| `git diff --check` | 通过，退出码 0。 |
| Git 提交门禁 | 架构检查通过，25 个 crate，0 个错误。资产完整性检查报告 0 个错误。 |
| `cargo check -p me-editor --tests --message-format=short` | `b9d6d42` 通过，退出码 0，39.31 秒。既有 `polygon_vertices.rs` 有一条 dead-code 警告。 |
| `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- rect_tool:: --test-threads=1` | 集成提交 `cc987e1`，12 通过、0 失败、267 过滤，退出码 0，用例耗时 0.70 秒。 |
| `git merge-tree --write-tree HEAD agentcrew/task_75bf3361` 与 `git merge-tree --write-tree HEAD agentcrew/task_296d0358` | 父单及共享运行时合入预检均通过，退出码 0。 |

类型检查日志为 `tmp/docs-artifacts/subtask_6cbd41c2/cargo-check.log`，SHA-256 为 `5d48ff6faa92627e9e830c0426b77bc2e4fc2725e6ed7888f0d7349fafd142fd`。集成定向测试日志为同目录的 `rect-tool-tests-integrated.log`，SHA-256 为 `923cc022088570562c276ebbb6d2dc74bb899ccd7647c9351fdba96a18fbd4ff`。

## 合入后的验证范围

- 本次定向测试覆盖宽驱动高和高驱动宽的手柄、缩远时隐藏角点、Shift 与 Undo、Fit／Envelope 的虚线父框、拖拽与释放时失权、首帧恢复、零尺寸和非法比例降级。
- 冻结候选的 AR-UE-02～04 由下游复用同提交 Editor 与共享夹具离屏验收。关注旋转父框、非默认 Pivot、窄 Scene 视口与裁剪边缘。

本地验证产物目录为 `tmp/docs-artifacts/subtask_6cbd41c2/`。
