# task_7e452a3e｜RectMask2D Softness 规格交付记录

- 基线 `38e48d6`。新增 `docs/designs/canvas-rect-mask-softness.md` 与本记录，更新 `docs/designs/canvas-mask-scroll-input.md` §2.1 和 `docs/designs/canvas-mask-scroll-input-ue.md` §2.1 的入口。核对 `crates/me-ui-bridge/src/canvas_nodes.rs` 中 RectMask2D 的现行 AABB、硬裁剪与 `UiImage` 的有向裁剪差异。
- PowerShell 将 Python 断言送入 `python -`，退出码 `0`。验证 MS-01～06 编号和文档引用，以及双轴覆盖、半边宽钳制、padding、旋转包围框、四层乘积、透视反算和 sRGB 取整。半衰减为 `188`、双半衰减为 `137`、四层各半为 `71`，透视探针为 `184`。
- `git diff --check` 退出码 `0`。提交前核对 `git diff --cached --name-status -- docs` 和暂存差异格式。
- 本轮为纯规格交付。待候选验证 MS-01～06 的真实 GPU 像素、几何命中、模板、滚动、旧档及真实作者事务。主要风险为透视下的坐标插值、stencil 与颜色路径的解耦，以及零值原路径等值。复跑入口见规格 §5，原始产物路径为 `tmp/docs-artifacts/canvas-rect-mask-softness/`。
