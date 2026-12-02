# subtask_6cbd41c2 · AspectRatioFitter Scene Rect Tool

## 变更路径

- `crates/me-editor/src/rect_tool.rs` 和 `rect_tool_layout.rs` 读取当前 CanvasFrame 的作者权限与未滚动逻辑矩形，共用手柄投影、命中、布局降级和尺寸恢复逻辑。
- `crates/me-editor/src/rect_tool_layout/aspect.rs` 和 `strokes.rs` 绘制空心菱形、虚线父框与安全区提示，复用 Inspector 的来源名称、诊断及父框关系文案。
- `crates/me-editor/src/controls.rs`、`controls/window.rs` 和 `main.rs` 在预览、渲染提交前与释放时检查权限，失效时回退该次预览并刷新画面。释放有效拖拽时提交一笔 Rect Tool 事务。
- `crates/me-editor/src/rect_tool_layout/tests.rs`、`rect_tool_layout/aspect_tests.rs` 与 `canvas_image_mask_gizmos_tests.rs` 覆盖真实输入路由及 UI 节点断言，并更新现有 ImageMask 测试的调用方式。

## 验证记录

集成输入为共享求解器 `b3f7e7954de6accb9227e129fce90a05f501ae49` 和 Inspector `499f5a2bae2a7ba3eb47a3b647a17c53694ce1c8`。

| 命令或操作 | 实际结果 |
| --- | --- |
| 对 10 个变更 Rust 文件运行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，输出重定向 | 语法解析通过，退出码 0。 |
| `git diff --check` | 通过，退出码 0。 |
| Git 提交门禁 | 架构检查通过，25 个 crate，0 个错误。资产完整性检查报告 0 个错误。 |
| `cargo check -p me-editor --tests --message-format=short` | `b9d6d42` 通过，退出码 0，39.31 秒。既有 `polygon_vertices.rs` 有一条 dead-code 警告。 |

类型检查日志为 `tmp/docs-artifacts/subtask_6cbd41c2/cargo-check.log`，SHA-256 为 `5d48ff6faa92627e9e830c0426b77bc2e4fc2725e6ed7888f0d7349fafd142fd`。

## 合入后的验证范围

- `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- rect_tool:: --test-threads=1` 执行 Scene Rect Tool 定向测试。新增用例覆盖双单轴正反向锁定、Scene 缩放、Shift 与 Undo、Fit／Envelope 的父框和手柄、拖拽中失权与释放时失权、首帧恢复、零尺寸和非法比例降级。
- 冻结候选的 AR-UE-02～04 由下游复用同提交 Editor 与共享夹具离屏验收。关注旋转父框、非默认 Pivot、窄 Scene 视口与裁剪边缘。

本地验证产物目录为 `tmp/docs-artifacts/subtask_6cbd41c2/`。
