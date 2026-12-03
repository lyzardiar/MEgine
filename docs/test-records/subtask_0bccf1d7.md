# subtask_0bccf1d7 · RectMask2D Scene 硬边与渐变引导

## 变更路径与范围

- `crates/me-editor/src/canvas_clip_gizmos.rs` 和 `canvas_clip_gizmos/softness.rs` 绘制遮罩级别的宿主框、硬边、渐变终点和实体图例，沿用 Alt Padding 手柄的命中与事务。
- `crates/me-editor/src/canvas_preview.rs` 在 Scene 的生产 Canvas 绘制流追加渐变带。每侧带用 12 段同平面透明度递减的投影四边形组成。
- `crates/me-editor/src/rect_tool.rs`、`rect_tool_layout.rs` 和 `rect_tool_layout/strokes.rs` 接入引导，消除同一级通用裁剪框的重复描线，保留直角、亚像素线条和指针透传。
- `crates/me-editor/src/canvas_clip_gizmos/softness/tests.rs` 覆盖零轴、半宽、运行上限、同节点 Image 求交、旋转 AABB、嵌套各级边界、透视带与引导命中。

## 本次快速检查

- 逐文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，7 个暂存 Rust 文件通过语法解析，退出码 `0`。`git diff --cached --check` 通过，退出码 `0`。
- 首轮 `cargo test -p me-editor -q canvas_clip_gizmos::softness::tests` 在依赖 `cc` 编译时读取 `find_msvc_tools.rmeta` 失败，退出码 `1`。日志见 `tmp/docs-artifacts/subtask_0bccf1d7/me-editor-first.log`。
- 共用缓存重试 `cargo test -p me-editor -q -- canvas_clip_gizmos::softness::tests canvas_control_editor_alt_handle_and_single_undo` 通过 4 项，退出码 `0`。日志见 `tmp/docs-artifacts/subtask_0bccf1d7/me-editor-retry.log`。
- 透视测试改用生产相机构造后，同一命令最终复跑通过 4 项，失败 0 项，退出码 `0`。包括本单 3 项 Scene 几何与命中断言，以及原 Alt Padding 拖动与单笔 Undo 回归。日志见 `tmp/docs-artifacts/subtask_0bccf1d7/me-editor-final.log`。

## 待批次验证与风险

同提交双端 Release 候选与 Editor 离屏视觉走查覆盖 MS-02、MS-03 和 MS-04。重点检查两轴交叠、极小投影线型、各级实体图例与透视带在实际画面中的叠放。Game 覆盖率与双端像素对账由集成批次验证。
