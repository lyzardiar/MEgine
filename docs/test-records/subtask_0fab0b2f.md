# subtask_0fab0b2f｜AspectRatioFitter 同帧滚动、投影与布局报告

## 变更范围

- `crates/me-ui-bridge/src/canvas.rs`、`canvas_nodes.rs` 在节点提取前消费求解结果。公开 `CanvasFrame::aspect_fit_status` 和 `aspect_fit_statuses`，以 `unscrolled_layout_rect`／`effective_layout_rect` 区分滚动前布局和滚动后的父空间位置。节点的 `target_rect` 仍是最终投影像素范围。
- `crates/me-ui-bridge/src/canvas_fit_scroll.rs`、`canvas_scroll.rs` 接入视口及内容的有效 Aspect 来源。切换前读取同一 ScrollRect 会话的逻辑偏移，Clamped 以新余量钳制，Unrestricted 保留。退出拟合后会话偏移继续与作者矩形分开，作者归档字段不被派生滚动覆盖。有关联 Scrollbar 时，Aspect 生效和退出的帧保持偏移，后续常规 Resize 恢复进度保持。
- `crates/me-ui-bridge/src/canvas_input.rs`、`lib.rs` 公开 `take_aspect_fit_diagnostics`，按视图、控件稳定 ID、模式和问题去重，问题解除后可重新报告。布局同步使用帧末几何，Scrollbar 镜像无需输入事件便可读到终值。
- `crates/me-editor/src/canvas_content_fit_ui.rs` 补齐来源枚举接线。作者入口由下游实现。

## 定向验证

单包命令沿用主工作区共享 `target/`。定向测试位于 `crates/me-ui-bridge/src/canvas_fit_scroll/tests.rs`，覆盖 AR-06 钳制、绘制／裁剪／命中、镜像静默刷新、视口拟合过渡、普通 Resize 和按视图诊断去重。验证原始日志位于 `tmp/docs-artifacts/subtask_0fab0b2f/`。

隔离工作树临时组合排宽、排高子单的求解源码。按 `canvas_content_fit.rs`、`canvas_content_fit/aspect.rs`、`canvas_content_fit/aspect_math.rs` 顺序拼接的初始快照 SHA-256 为 `71048a336cbe7dd5b3c4a1e273215925b373e10e4933540c99f7d46f06f9688b`。

复跑采用排宽／排高子单解决四模式算术冲突后的三份暂存求解文件，第四份文件为试合入树 `d939a81c61a843a16e14b10e5b9a93e218063002` 的 `canvas.rs`，含 WorldSpace 根节点准备接线。上述顺序拼接的复跑输入 SHA-256 为 `c3cf16570d3467eb094d071b86e79da87d70bd527808a945c36f4c2d65caac68`。

| 命令或操作 | 实际结果 |
| --- | --- |
| `git diff --cached --check` 与逐文件 `rustfmt --edition 2024 --emit stdout --config skip_children=true` | 退出 0，8 个本任务 Rust 文件通过语法解析。 |
| 提交门禁 `scripts/check-arch.py` | 退出 0，25 个 crate，25 条文件长度软警告。 |
| 首次 `cargo test -q -p me-ui-bridge --lib -- aspect_scroll scrollbar_same_frame_geometry_and_axis_sync fitted_scroll_` | 退出 101，滚动绑定的可变查询与文本排版的 World 借用冲突。已改为只读查询。 |
| 首次 `cargo check -p me-editor --message-format=short` | 退出 101，命令使用的共享 Bridge 元数据未包含新来源枚举。求解和只读查询接线已纳入复跑输入。 |
| 同一 Bridge 定向命令复跑 | 退出 0，7 通过、0 失败、112 过滤。AR-06 的最终偏移为 80，尾项在新位置绘制并命中，裁剪外不命中；镜像同帧刷新，无额外变更。 |
| `cargo check -p me-editor --message-format=short` 复跑 | 退出 0，Bridge 与 Editor 均完成类型检查。既有多边形模块保留一条未使用字段警告。 |
| `git merge-tree --write-tree e49c79c b3f7e79` | 退出 0。 |

原始 Bridge 复跑日志为 `tmp/docs-artifacts/subtask_0fab0b2f/bridge-scroll.log`，SHA-256 为 `65f93f5b52337ba917a5e05d9e41295008a14715476eec25acec2ce8f4902195`。Editor 复跑日志为同目录的 `editor-check.log`，SHA-256 为 `73d89ca20622972cbbcebb06b5de5fd48a52f65590fbd8e6eb1f310838f67f3d`。首跑日志为 `bridge-scroll-initial.log` 和 `editor-check-initial.log`。临时组合源码已清理。

## 待批次验证

冻结双端 Release 候选复测 AR-01～08，检查像素、投影模式、Editor 作者交互及旧档行为。合入后的父任务复用本单的单包回执。
