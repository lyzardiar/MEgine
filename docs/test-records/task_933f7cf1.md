# task_933f7cf1 · RectMask2D Softness 生产链与双端取证

## 变更范围

- 四个子单的回执 `1a8a07e`、`b2d8b73`、`58ec8e3`、`1da522a` 均为任务分支祖先。裁剪链在 `crates/me-ui/src/canvas_clip.rs`、`crates/me-ui-bridge/src/{canvas_nodes,canvas_projection,canvas_draw}.rs` 传递实际硬边与有效柔化。祖先覆盖率由 GPU 按 Canvas 平面逻辑像素相乘，零值保留原提交入口。指针与模板仍使用硬几何和原模板 Alpha。
- Editor Game 的无头采证位于 `crates/me-editor/src/headless_frame_debugger/camera_stack_probe/rect_mask_softness.rs`，Player 复用 `crates/me-player/src/headless_capture/rect_mask_softness.rs`。共用观测在 `crates/me-ui-bridge/src/canvas_rect_mask_softness_probe/`。在标准输入回放中加了按下、只改柔化、松手三步，确认捕获后不额外取消。
- `scripts/verify-canvas-rect-mask-softness.py` 默认读取实际提交的 `assets/canvas-rect-mask-softness/manifest.json`。按用例及帧号对账 RGBA、三种投影、裁剪、模板、滚轮、点击、取消与旧档作者值，缺证返回非零。生成器与宿主复用同一夹具，作者事务复用 `task_b65fc31b` 的 61 条观测。

## 定向验证

- `python -B scripts/check-canvas-rect-mask-softness-fixtures.py` 退出 0。34 个用例、156 帧、458 个 RGBA 取样、47 个 sidecar、两份 MSCENE44 指纹通过。manifest SHA-256 `7a8845899412af413643f95b3af9d5ad4990dea1e5c94992a60cad3cf5e1a913`。
- `python -B scripts/test-verify-canvas-rect-mask-softness.py -q` 退出 0，14 项通过。子单已通过的生产桥接层 Vulkan／输入探针为 7 项，历史场景加载 1 项，日志指纹见子单记录。
- 使用实现前冻结候选 `4e0b94ba5498ae9989ae8f7fb844c3d146deb871` 的同角色宿主，各采集 17 帧 MS-01 基准，双端各 65 个硬色取样精确命中。Editor 使用当时的 AspectRatioProbe 生产 Game 离屏与同序输入，Player 使用当时的生产离屏和对应 Canvas 输入前缀。采集命令和文件指纹在 `tmp/docs-artifacts/canvas-rect-mask-softness/softness-baseline/baseline.json`，SHA-256 `f39991d4f806ba2b54694aa34ea6f9e0fe663197632426788fcd5192b5590024`。
- 当前集成分支 Debug 双端定向构建使用 `cargo build --locked --offline -p me-editor -p me-player --bins --message-format=short`。本轮证据目录为 `tmp/docs-artifacts/canvas-rect-mask-softness/task_933f7cf1/`。

## 候选交接

- `task_eb98f1f1` 用同提交 Release Editor／Player 和已采集的实现前基准运行 `crew-build -- python scripts/verify-canvas-rect-mask-softness.py --editor <Editor.exe> --player <Player.exe> --output tmp/docs-artifacts/canvas-rect-mask-softness`。主工作区默认基准目录已有同角色原始数据。
- 正式同提交双端、MS-06 完整作者图像及原 Mask／Scroll／Input 回归随候选验收。视觉走查使用同一候选的冻结 Editor 和离屏证据。
