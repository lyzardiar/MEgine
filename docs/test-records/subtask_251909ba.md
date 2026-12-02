# subtask_251909ba｜Canvas Scrollbar 创建菜单与组件挂载

- 变更范围为 `crates/me-editor/src/canvas_ops.rs`、`canvas_ops/standard_controls.rs`、`canvas_ops/scrollbar.rs`、`canvas_menus.rs` 与 `canvas_ops/standard_controls/tests.rs`。
- `Menu_CreateUiScrollbar` 复用标准控件创建路径。轨道使用 `#262A31`、Handle 使用 `#B8C2D0`，圆角 3 px。根是命中目标，Handle 图像关闭 raycast。单个 `SpawnCanvas` 批次包含补建 Canvas、轨道、Handle 及其绑定，手柄尺寸为轨道长度的 25%。
- `AddComp_UiScrollbar` 只添加组件及缺少的 `RectTransform`，保留已有矩形。菜单和命令按同一规则拒绝 Scrollbar 与 Button、Input Field、Slider、Toggle、Dropdown 共根。轴预设供作者事务调用 `canvas_ops::scrollbar::scrollbar_template_rects(axis) -> (RectTransform, RectTransform)`，按顺序返回轨道和 Handle。
- 静态检查 `git diff --check` 和定向 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 解析通过，均退出 0。受管快检为 `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- canvas_ops::standard_controls::tests --test-threads=1`，原始日志目录 `tmp/docs-artifacts/subtask_251909ba/`。
- 下游按 SB-07 复用正式 Editor 验证 200 px Inspector、模板转轴与双端轨道热区。运行态焦点、裁剪与绘制饰线由运行态单和同提交双端验收覆盖。
