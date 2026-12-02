# subtask_251909ba｜Canvas Scrollbar 创建菜单与组件挂载

- 变更范围为 `crates/me-editor/src/canvas_ops.rs`、`canvas_ops/standard_controls.rs`、`canvas_ops/scrollbar.rs`、`canvas_menus.rs` 与 `canvas_ops/standard_controls/tests.rs`。
- `Menu_CreateUiScrollbar` 复用标准控件创建路径。轨道使用 `#262A31`、Handle 使用 `#B8C2D0`，圆角 3 px。根是命中目标，Handle 图像关闭 raycast。单个 `SpawnCanvas` 批次包含补建 Canvas、轨道、Handle 及其绑定，手柄尺寸为轨道长度的 25%。
- `AddComp_UiScrollbar` 只添加组件及缺少的 `RectTransform`，保留已有矩形。菜单和命令按同一规则拒绝 Scrollbar 与 Button、Input Field、Slider、Toggle、Dropdown 共根。轴预设供作者事务调用 `canvas_ops::scrollbar::scrollbar_template_rects(axis) -> (RectTransform, RectTransform)`，按顺序返回轨道和 Handle。
- 静态检查 `git diff --check` 和定向 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 解析通过，均退出 0。受管快检为 `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- canvas_ops::standard_controls::tests --test-threads=1`，原始日志目录 `tmp/docs-artifacts/subtask_251909ba/`。
- 组合候选 `0731624` 包含本单 `79b914c`、作者事务 `7ffb10e` 和布局 `0d31a31` 及其编译修正。比对确认本单创建、菜单和测试路径 Git 差异为空。定向用例 **6 通过、0 失败、退出 0**，覆盖真实菜单控件点击、创建与补建 Canvas 的单笔 Undo／Redo、Handle 重绑定、RectTransform 依赖、保留自定义尺寸和双向冲突挂载。
- 首轮共享缓存缺少依赖中间文件，退出 101。创建分支单独联编及较早 Inspector 草稿均在并行枚举或布局接线处退出 101。最终验证于本工作树临时使用已发布 Inspector 源码并在结束后还原。主工作区原始命令、日志和快照清单在 `tmp/docs-artifacts/testing-batches/subtask_251909ba/`，`editor.log` 的 SHA-256 为 `26244e2787315e1c3ef209de27bac507f9cfa521a684f8d0ebbb32746b4819dd`，`peer.json` 为 `af977f57aa49abefe89e4873fd8226af598aadbe14601ff071aacd8ed69fb256`。
- 下游按 SB-07 复用正式 Editor 验证 200 px Inspector、模板转轴与双端轨道热区。运行态焦点、裁剪与绘制饰线由运行态单和同提交双端验收覆盖。
