# task_1fccc290 · AspectRatioFitter 双端逐帧取证

## 实现与合入

- `crates/me-ui-bridge/src/canvas_aspect_ratio_probe/` 与 `canvas_aspect_ratio_probe.rs` 为双端提供相同的受限编辑、输入解析和已完成帧采样。报告包含稳定节点身份、轴来源、降级原因、滚动前后矩形、投影、裁剪和实际命中。
- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe/` 与 `camera_stack_probe.rs` 接入离屏 Editor Game 动态帧，并为旧相机堆叠探针补上 Game Wheel 路由。`crates/me-player/src/canvas_events/aspect.rs` 与 `headless_capture.rs` 复用 Player 原生输入和 Presentation 的同帧状态。
- `scripts/verify-canvas-aspect-ratio-fitter.py` 与 `scripts/canvas_aspect_ratio_fitter_fixtures.py` 生成 22 个隔离场景，逐帧判定并对失败返回非零。父框夹具使用规格的左下原点，并保留初始居中投影。既有旧 RON／MSCENE40 夹具沿用原指纹。
- `crates/me-editor/src/headless_canvas/aspect_ratio_fitter_authoring.rs` 与其 `input.rs`、`scene.rs` 补录 200 px Inspector 的 Tab 滚动揭示、Esc 返焦及折行诊断，记录 Scene 实际 Rect Tool 命中、缩放、冲突首帧与恢复首帧、归档边界和 Undo／Redo，并生成逐帧离屏图。

四个子单提交 `99453c9`、`e2d31d0`、`8e13a44`、`3f94472` 均已合入。集成源码 `1af416b2f9622175177dc792086ea3f2b86d6883` 合入 `rewrite/v2`，在 `crates/me-player/src/canvas.rs` 同时接入 AspectRatioFitter 与 Scrollbar 的原生指针观测。`crates/me-editor/src/headless_frame_debugger/camera_stack_probe/aspect_ratio.rs` 与 Player 使用相同的适配器标识格式，以便历史像素对账。

## 定向验证

产物目录为 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_1fccc290/`。运行使用主工作区共享 Cargo 缓存，Editor 与 Player 全程离屏。

| 命令或操作 | 实际结果 |
| --- | --- |
| `cargo build --locked --offline -q -p me-player` | 退出 0，`player-build.log`。 |
| Player 预跑 | 首轮暴露隔离夹具的中心枢轴与规格左下原点不一致。修正后 16 个受影响场景复跑通过，旧档与滚动用例在首轮已通过。 |
| `cargo build --locked --offline -q -p me-editor -p me-player` | 最终集成源码 Debug 构建退出 0，`merged-debug-build.log`。源码与双端 SHA-256 登记于 `debug-candidate.json`。 |
| `crew-build -- python -B scripts/verify-canvas-aspect-ratio-fitter.py --editor <Editor.exe> --player <Player.exe> --candidate <debug-candidate.json> --output <产物目录>` | 双端 44 次进程、156 帧全部通过，退出 0。报告 `final-matrix/cbacf06bed284f4ebf9af3dc2ea97118/report.json`，SHA-256 `8aef74f448beef1f4ccf75fce06e8474763d326230c19805bdfe96c32b4b899d`。 |
| `<Editor.exe> --nographics --verify-canvas-aspect-ratio-fitter-authoring <产物目录>` | 退出 0，172 条检查、28 个 Scene 状态帧、35 张离屏图。`final-authoring/editor-authoring-report.json` SHA-256 `02385f1f5a53f993b38af000bf2827afb4ae686100ed407ded26646cb0669407`。 |
| 原 `--nographics --canvas-stack-probe` 旧档 Wheel 调用 | RON 与 MSCENE40 均退出 0，Game 命中并消费滚轮，纵向偏移为 48。实际命令在 `original-editor-wheel/receipt.json`，SHA-256 `e6699215a3b9035fcdf0a9dccee00fff98cf9ad39a2056f47558a64ae323375b`。 |

动态矩阵核对了折行与高度依赖、0.5 倍投影、ScreenSpaceCamera／WorldSpace 的旋转缩放裁剪、冲突首帧与恢复、Clamped 80／Unrestricted 180。当前候选内同一宿主的旧 RON 和 MSCENE40 对照均为 0 LSB，滚轮前后最大通道变化为 159。作者探针实测 Tab 将比例框滚入可见区，Esc 回到模式值域，并记录了单轴、父框、组／内容拟合冲突、零尺寸恢复柄和 Undo／Redo 的 Scene 命中。

`visual-handoff.json` 登记源码、二进制清单、作者报告、离屏图、双端回执与旧档滚轮指纹。SHA-256 `6a00e8e99f1c2c4b11e2d60fed8a9d9a7eb7f0e826205468ce321a0632b580bf`。

## 待批次验证

历史等价门禁仍失败。用同一双端驱动追加 `--case ar08-legacy-ron --case ar08-legacy-bin --legacy-reference <release-0888a74/legacy/receipt.json>`，当前四组宿主回放通过，历史对照退出 1。六组可比帧仍为 `196 LSB`，历史 Editor 的两条 Wheel 参考自身退出 1。报告 `history-gate/e42a51881b734dcfa4149e70f00d0394/report.json`，SHA-256 `1d2a29b5919b1f9cca76cbe5dbb33add9a6f2e53b5bbea77a26a73d58ac2701b`。

冻结 Release 的同提交双端复跑与视觉验收由候选验证批次接手。视觉走查使用该冻结 Editor 同次生成的作者报告、PNG 与实际命中记录。
