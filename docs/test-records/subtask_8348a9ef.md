# subtask_8348a9ef · 2D 拖尾 Inspector 与作者事务

## 实现范围

- `crates/me-editor/src/inspector_panel.rs` 注册组件，`inspector_trail_2d.rs` 与 `inspector_trail_2d/ui.rs` 提供正式字段、焦点、草稿、拖动、选色和错误展示。窄栏改为标签在控件上方的纵向布局。
- `crates/me-editor/src/` 中的 `menus.rs`、`menu_engine.rs`、`controls.rs`、`controls/window.rs`、`keyboard.rs`、`control_actions.rs`、`workspace.rs`、`inspector_2d_actions.rs`、`color_picker.rs`、`state.rs`、`theme_ext.rs` 负责工作区接线。数字草稿复用现有编辑缓冲，参见 `inspector_graphic_effects.rs` 与 `inspector_graphic_effects/input.rs`。
- `crates/me-scene/src/transaction.rs`、`transaction/dry_run.rs`、`canvas_transaction.rs`、`trail_2d_transaction.rs` 提供原子校验、撤销、重做和实体复原后重绑定。运行期沿用同一校验并直接更新 Play 世界。禁用和移除时调用 `crates/me-render/src/trail_2d.rs` 现有清理系统，即时移除历史。

## TR-08 正式控件与动作

| 操作 | 控件和输入 |
| --- | --- |
| 搜索和添加 | 点击 `OpenAddCompBtn`，`AddComponentSearch` 已获搜索焦点。输入 `Trail Renderer 2D` 后点击 `InspAddTrail2D` 或 Enter 确认唯一可用结果。 |
| 组件顶栏 | `Fold_Trail2D` 折叠，`Trail2DEnabled` 启停，点击 `Menu_Trail2D` 后用 `RemoveTrail2D` 移除。 |
| Sampling | `Trail2DMinSampleDistance`、`Trail2DLifetime`、`Trail2DTeleportDistance`、`Trail2DMaxSamples`。失焦验证用点击其他字段复现，瞬移错误文本节点为 `Trail2DTeleportDistanceError`。 |
| Appearance | `Trail2DHeadWidth`、`Trail2DTailWidth`、`Trail2DHeadColor`、`Trail2DTailColor`。选色通道为 `Trail2DColorR/G/B/A`（分别展开），也可用共享 `Slider_ColorR/G/B/A` 和 `ColorSwatch_<index>`。用 `Trail2DColorApply`、Enter、`Trail2DColorCancel` 或 Esc 结束。 |
| Sorting | `Trail2DLayer` 打开世界层菜单，`Trail2DLayer_0..4` 对应 Background／Default／Gameplay／Foreground／Overlay2D。顺序输入为 `Trail2DOrderInLayer`。 |
| 数值与拖动 | 数值控件按下、释放后可输入文本，Enter 确认。五个浮点控件按下后水平移动至少 3 px，再释放提交。拖动中可用 Esc 取消。 |

## 检查与待测

- `cargo check -p me-editor --message-format=short` 最终退出 0，包含非法 RGBA 草稿失焦反馈的修正。保留一条既有 `polygon_vertices.rs` 未使用字段警告。首轮曾复用早于当前工作树的 SceneOp 构建产物并退出 1，刷新本工作树相关源文件时间戳后，使用同一受管共享缓存重试通过。
- `cargo test -q -p me-scene --lib --message-format=short --config profile.test.package.me-scene.debug=1 trail_2d_transaction::tests` 退出 0，2 通过、0 失败、312 筛除。覆盖原子拒绝、作者撤销与重做、实体复原后历史重绑定和运行态编辑与作者历史隔离。使用包级测试构建指纹并复用共享 `target/`。省略该配置的前两次重试命中旧测试二进制，均执行 0 条用例。
- `git diff --cached --check` 和暂存区文档清单检查通过，退出 0。静态核对 10 个正式字段 ID、三组顺序、窄栏分支、Inspector 注册和 TR-08 记录。
- 批次需执行 Editor `--verify-trail-renderer-2d <out>` 完成 TR-08 正式输入回放、窄栏布局和 Play／Pause／Stop 恢复验证。运行报告和帧由批次归档至 `tmp/docs-artifacts/trail-renderer-2d/`。
- 本任务无长期原始运行产物。风险集中在和其他 Inspector 组件共存时的焦点切换及弹窗裁剪，由 TR-08 复核。
