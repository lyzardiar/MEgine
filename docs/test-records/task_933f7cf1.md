# task_933f7cf1 · RectMask2D Softness 生产链与双端取证

## 变更范围

- 四个子单的回执 `1a8a07e`、`b2d8b73`、`58ec8e3`、`1da522a` 均为任务分支祖先。裁剪链在 `crates/me-ui/src/canvas_clip.rs`、`crates/me-ui-bridge/src/{canvas_nodes,canvas_projection,canvas_draw}.rs` 传递实际硬边与有效柔化。祖先覆盖率由 GPU 按 Canvas 平面逻辑像素相乘，零值保留原提交入口。指针与模板仍使用硬几何和原模板 Alpha。
- Editor Game 的无头采证位于 `crates/me-editor/src/headless_frame_debugger/camera_stack_probe/rect_mask_softness.rs`，Player 复用 `crates/me-player/src/headless_capture/rect_mask_softness.rs`。共用观测在 `crates/me-ui-bridge/src/canvas_rect_mask_softness_probe/`。在标准输入回放中加了按下、只改柔化、松手三步，确认捕获后不额外取消。
- `scripts/verify-canvas-rect-mask-softness.py` 默认读取实际提交的 `assets/canvas-rect-mask-softness/manifest.json`。按用例及帧号对账 RGBA、三种投影、裁剪、模板、滚轮、点击、取消与旧档作者值，缺证返回非零。生成器与宿主复用同一夹具，作者事务复用 `task_b65fc31b` 的 61 条观测。

## 定向验证

- `python -B scripts/check-canvas-rect-mask-softness-fixtures.py` 退出 0。34 个用例、156 帧、458 个 RGBA 取样、47 个 sidecar、两份 MSCENE44 指纹通过。manifest SHA-256 `7a8845899412af413643f95b3af9d5ad4990dea1e5c94992a60cad3cf5e1a913`。
- `python -B scripts/test-verify-canvas-rect-mask-softness.py -q` 退出 0，14 项通过。子单已通过的生产桥接层 Vulkan／输入探针为 7 项，历史场景加载 1 项，日志指纹见子单记录。
- 使用实现前冻结候选 `4e0b94ba5498ae9989ae8f7fb844c3d146deb871` 的同角色宿主，各采集 17 帧 MS-01 基准，双端各 65 个硬色取样精确命中。Editor 使用当时的 AspectRatioProbe 生产 Game 离屏与同序输入，Player 使用当时的生产离屏和对应 Canvas 输入前缀。采集命令和文件指纹在 `tmp/docs-artifacts/canvas-rect-mask-softness/softness-baseline/baseline.json`，SHA-256 `f39991d4f806ba2b54694aa34ea6f9e0fe663197632426788fcd5192b5590024`。
- 初次 Debug 双端定向构建 `cargo build --locked --offline -p me-editor -p me-player --bins --message-format=short` 退出 101。构建读取到缺少新模块的 `me-ui-bridge` 依赖元数据，以及已不存在的 `me-ui`、`me-anim` 等 rlib 路径。模块声明已在相同源码树中核对。初次日志 `native-build-cache-error.log` SHA-256 `2125a749d39ead8c2dd67d3dda230d87df903f22fb9083bf989630c343be223b`。
- 集成代码 `976ab169df92eafe0e1102f2ce11bf67cedd1441` 使用 `cargo build --locked --offline --config profile.dev.debug=1 -p me-editor -p me-player --bins --message-format=short` 复跑，退出 0，复用共享 `target/`。日志 `native-build.log` SHA-256 `2af987b9ec96126ed3fb1fce7d4482683c434e31a2dc10773d18908a9af753ae`。
- 使用该批 Debug 二进制运行下方的正式驱动，退出 0，35 次宿主调用全部退出 0。Editor／Player 各通过 156 帧、458 处 RGBA 取样。同角色 17 个历史帧的最大 RGBA 通道差均为 0，模板前后 GPU stencil 与 CPU 二值图最大差为 0。两端旋转角点值为 137，Overlay 2× 为 183，透视 WorldSpace 为 184。柔化期间捕获释放为一次点击、零次取消。滚轮偏移 24、归一化 Y 为 0.5、零次点击。旧非零 RON／MSCENE44 读得 `[9,0]`，半衰减值均为 188。
- 原始产物已同步到主工作区 `tmp/docs-artifacts/canvas-rect-mask-softness/task_933f7cf1/`。完整驱动报告为 `softness-hosts/run-29zyfftp/report.json`，SHA-256 `b9e7c835e886c5492be40c7be9ec1b4405a0a85cd3245164fbe9388d0f7a7b31`。报告内含双端二进制、输入文件、采样和命令。复制用于运行 Debug 验收的临时可执行文件已清理。
- 子单发现的 WorldSpace 正交右边界精度问题已在实现前冻结 Player 和本次 Debug Player 上复现。对 `world-x.mscene.ron` 在 `(104.0,56.0)` 按下并松手，两个进程均退出 0，各派发一次 `Child` 点击。规格内的标准左边界与右侧半像素外检查均通过。输入、日志及离屏帧见 `world-right-baseline/`。

```powershell
$proof = "tmp/docs-artifacts/canvas-rect-mask-softness/task_933f7cf1"
$editor = Join-Path $env:CARGO_TARGET_DIR "debug/me-editor.exe"
$player = Join-Path $env:CARGO_TARGET_DIR "debug/me-player.exe"
crew-build -- python -B scripts/verify-canvas-rect-mask-softness.py --editor $editor --player $player --candidate 976ab169df92eafe0e1102f2ce11bf67cedd1441 --output $proof
```

## 候选交接

- `task_eb98f1f1` 用同提交 Release Editor／Player 和已采集的实现前基准运行 `crew-build -- python scripts/verify-canvas-rect-mask-softness.py --editor <Editor.exe> --player <Player.exe> --output tmp/docs-artifacts/canvas-rect-mask-softness`。主工作区默认基准目录已有同角色原始数据。
- 正式同提交双端、MS-06 完整作者图像及原 Mask／Scroll／Input 回归随候选验收。视觉走查使用同一候选的冻结 Editor 和离屏证据。
