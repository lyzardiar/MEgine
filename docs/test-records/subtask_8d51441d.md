# subtask_8d51441d｜AspectRatioFitter 四模式矩形与数值边界

- `crates/me-ui-bridge/src/canvas_content_fit/aspect_math.rs` 提供 `driven_size`、`parent_size`、`pivot_interval` 和 `centered_interval`。`canvas_content_fit.rs` 在单测配置加载该模块。求解接线时启用常规模块入口，从 `AspectRatioFitter::validated_ratio()` 取得比例，按本帧已求出的父框尺寸和轴区间调用。
- 定向验证 AR-01～04 的矩形、宽度拉伸后的派生高度、父轴换边、合法零尺寸、无效输入、正尺寸收窄归零、尺寸及端点溢出、端点舍入重合，以及跨度很大时仍可表示的小区间。
- 实测 `cargo test --locked -q -p me-ui-bridge --lib aspect_math`，后台复用主工作区 `target/`。8 项通过、0 项失败、108 项过滤，退出码 `0`。`git diff --cached --check` 通过。
- 主工作区产物为 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_8d51441d/me-ui-bridge-aspect-math.log`，SHA-256 `bf6c551e637c0c7adf4e03a9a6acf5aa03b750974188a834ec07702ee03d499e`。同目录 `exit-code.txt` 记录退出码。
- 待批次验证帧内接线、布局控制权、父框来源与求解失败诊断，以及滚动和投影。调用方须等所需尺寸和区间均有效后，再按规格提交拟合结果。
