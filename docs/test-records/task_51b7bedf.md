# task_51b7bedf 渲染纹理双端生产消费与 Frame Debugger

## 变更范围

- `crates/me-render/src/render_texture/pool.rs`、`crates/me-gpu/src/resources.rs` 管理独立写附件、可采样副本及稳定槽位。预算按生产者顺序分配，并按可见消费者、生产者和预览引用管理驻留。
- `crates/me-ui-bridge/src/render_texture.rs` 共享相机排序、帧内生产、Canvas 分流、反馈截断及脚本尺寸状态。辅助视口使用独立缓存和纯绘制布局。
- `crates/me-script/src/render_texture.rs`、`crates/me-script/src/host_api/` 和 SDK 声明接入 Play Resize。Windows Player、Android、Web 的 `presentation.rs` 或 `runner/frame.rs` 接入共享流程。
- `crates/me-editor/src/canvas_preview/render_texture.rs`、`crates/me-editor/src/compositor.rs` 负责向视口槽 `10` 提供类型化预览。`crates/me-render/src/frame_debugger/render_texture.rs` 记录辅助 Pass、RT 附件和槽位读写并支持逐步回放。
- `crates/me-editor/src/headless_render_texture/` 提供运行探针，覆盖 CRTU-03～09 的运行路径、CRTU-10 的 Play／Stop 隔离、CRTU-11 的附件与回放、Android 共用资源生命周期。

## 单任务检查

| 命令或操作 | 实际结果 |
| --- | --- |
| `git diff --check` | 退出 0。 |
| `git merge-tree --write-tree HEAD rewrite/v2` | 候选提交 `8c1ff72` 对 `rewrite/v2@090f747` 预检退出 0。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout` 逐文件解析变更的 Rust 文件 | 35/35 解析通过，未修改文件排版，退出 0。 |
| `python scripts/check-arch.py` | 26 个包检查通过，45 条既有文件长度软告警，退出 0。 |
| `node --check crates/me-script/src/host_api.js` | 退出 0。另用 Node VM 执行实际 Host API 工厂，验证 `ctx` 和 `ME` 的 Resize 与 Size 转发，共 4 条断言通过。 |
| `python scripts/generate-camera-render-texture-fixtures.py --check` | 20 个夹具文件匹配，9 个变体可复现，退出 0。 |
| `npm run check:asset-meta` | 检查 118 项，缺失 0 项、错误 0 项，退出 0。 |
| 对 `runner.rs`、`presentation.rs`、`pool.rs` 和运行探针做 Android 生命周期调用顺序断言 | 5 条通过，退出 0。涵盖排空队列、停放后释放纹理、清除帧锁、先生产再呈现及恢复尺寸与槽位的探针断言。 |
| `cargo check -q -p me-editor --message-format=short` | 修正部分移动、内部文档注释位置、Canvas ghost 枚举分支及探针查询可变绑定后复检退出 0。 |
| `cargo check -q -p me-player --message-format=short` | Windows Player 退出 0。 |
| `cargo check -q -p me-android-player --target aarch64-linux-android --message-format=short` | 绑定 NDK r27c、libclang，修正 bindgen 的 Windows sysroot 路径和内建头文件目录后，arm64 复检退出 0。 |
| `cargo check -q -p me-web-player --target wasm32-unknown-unknown --message-format=short` | 补齐 me-script 的 WASM 资产依赖、限定原生 Sprite 预热模块后，复检退出 0。 |

## 运行复现与批次验证

```powershell
python scripts/generate-camera-render-texture-fixtures.py --project tmp/docs-artifacts/testing-batches/camera-render-texture/task_51b7bedf-s1-b --state S1-B
cargo run -q -p me-editor --config profile.dev.package.me-script.codegen-units=113 --config profile.dev.package.me-gpu.codegen-units=113 -- --nographics --verify-camera-render-texture-runtime tmp/docs-artifacts/testing-batches/camera-render-texture/task_51b7bedf-s1-b S1-B 1280 720 tmp/docs-artifacts/task_51b7bedf/S1-B-1280x720
python scripts/generate-camera-render-texture-fixtures.py --project tmp/docs-artifacts/testing-batches/camera-render-texture/task_51b7bedf-s2-1 --state S2-1
cargo run -q -p me-editor --config profile.dev.package.me-script.codegen-units=113 --config profile.dev.package.me-gpu.codegen-units=113 -- --nographics --verify-camera-render-texture-runtime tmp/docs-artifacts/testing-batches/camera-render-texture/task_51b7bedf-s2-1 S2-1 1280 720 tmp/docs-artifacts/task_51b7bedf/S2-1-1280x720
```

缺失目标与 Sprite 恢复复现使用同一组 Debug 参数。若夹具目录已存在，直接复用。

```powershell
$rtBuildArgs = @('--config', 'profile.dev.package.me-script.codegen-units=113', '--config', 'profile.dev.package.me-gpu.codegen-units=113')
$fixtures = 'tmp/docs-artifacts/testing-batches/camera-render-texture'
$out = 'tmp/docs-artifacts/task_51b7bedf'
python scripts/generate-camera-render-texture-fixtures.py --project "$fixtures/task_51b7bedf-s2-5" --state S2-5
python scripts/generate-camera-render-texture-fixtures.py --project "$fixtures/task_51b7bedf-sprite" --state Sprite-Restore
cargo run -q -p me-editor @rtBuildArgs -- --nographics --verify-camera-render-texture-runtime "$fixtures/task_51b7bedf-s2-5" S2-5 1280 720 "$out/S2-5-1280x720"
cargo run -q -p me-player @rtBuildArgs -- --project "$fixtures/task_51b7bedf-s2-5" --scene assets/camera-render-texture/FeedbackLoopAndRecovery.mscene.ron --width 1280 --height 720 --frames 0 --headless-capture "$out/player-S2-5-unexpected.png"
cargo run -q -p me-editor @rtBuildArgs -- --nographics --verify-camera-render-texture-runtime "$fixtures/task_51b7bedf-sprite" Sprite-Restore 1280 720 "$out/Sprite-Restore-1280x720"
```

S1-B 在 RX 6800 XT / Vulkan 离屏复跑退出 0，WGPU 验证错误 0。覆盖 40,000 像素污染扫描、同帧保槽 Resize、冻结附件顺序与回放尺寸、共享资源停放恢复、Stop 后作者尺寸与历史隔离，以及两类相机落选告警各一次。报告 `tmp/docs-artifacts/task_51b7bedf/S1-B-1280x720/report.ron` 的 SHA-256 为 `D89928992A3C6091B5413382B18626A7BA380BED7AE943C2CF94DBAD58D4F987`。

S2-1 在同一设备上离屏退出 0。初始 5 帧断言纯黑反馈、告警恰好 1 次与每帧单次生产，随后断言解环、停用清屏、同帧恢复和告警重武装。WGPU 验证错误 0，冻结报告含辅助深度附件及主 Canvas 读取边。报告 `tmp/docs-artifacts/task_51b7bedf/S2-1-1280x720/report.ron` 的 SHA-256 为 `7809E7806A073A700B3395EF55C0847B0B21DCC9DC2AA156CCD50892CEA3D248`。

S2-5 的 Editor 离屏探针退出 0，棋盘格像素符合真值并报告一次缺失目标，`game.png` 位于 `tmp/docs-artifacts/task_51b7bedf/S2-5-1280x720/`。Windows Player 同一夹具退出 1，输出 `CaptureFailed: MissingRenderTexture`，无 PNG。Player 日志为 `tmp/docs-artifacts/task_51b7bedf/player-S2-5.log`。

Sprite-Restore 离屏探针退出 0。三帧依次展示原 Sprite、绑定 RT 和清除绑定，四个原 Sprite 字段保持原值，清除后 Sprite 区域像素逐字节一致。`game.png` 位于 `tmp/docs-artifacts/task_51b7bedf/Sprite-Restore-1280x720/`。

首轮 S1-B 的相机竞争探针因基准相机缺少显式排序退出 1，现已在竞争探针中设置顺序。普通 Debug 复跑曾因共享缓存错误复用其他工作树的 me-script、缺少三个渲染纹理导出而退出 101，以上包级 codegen 参数保留共享 target 并使该回执独立于那份产物。

Android 定向检查沿用动画事件批次的 `android-production.json` 所记录的 `ANDROID_NDK_ROOT` 和 `LIBCLANG_PATH`。目标 CC、CXX、AR 与 linker 使用 NDK LLVM 目录中的 API 26 工具，`BINDGEN_EXTRA_CLANG_ARGS` 使用 `--target=aarch64-linux-android26 --sysroot=<NDK LLVM>/sysroot -resource-dir=<NDK LLVM>/lib/clang/18`，路径统一用正斜线。

探针支持 `S1-A`、`S1-B`、`S1-Stop`、`S2-1`～`S2-5`、`Sprite-Restore` 与两档正式分辨率。原始图像和 RON 证据写入命令指定的 `tmp/docs-artifacts/` 子目录。Android 资源探针在共享 GPU 生命周期上检查停放后不可采样、保槽和首帧恢复。APK 实际挂起恢复、WebGPU、双端完整像素矩阵和 200 px 窄栏走查由冻结候选批次验收。

## 合入拖放及作者界面后的定向复验

在原分支合入 `rewrite/v2@2fc3cef1f0c7173ab7e5b4e6d06fe23bd944274c`。预检退出 `1`，唯一冲突为 `crates/me-ui-bridge/src/canvas_draw.rs` 的图像着色和采样分支。主干的接收区 tint 用于普通图像与有效 RT 图像。缺失 RT 保持棋盘格，成环 RT 保持纯黑且仅在通过裁剪后报告。主屏继续在 Canvas 节点之后追加幽灵。历史 `2a1124f` 的平台编译、离屏结果和原始报告保留在上文及原目录。此次报告与日志在 `tmp/docs-artifacts/task_51b7bedf/merge-2fc3cef/`。

使用上文命令，加 `--locked` 并将输出目录改为本轮目录，由 `cargo run` 构建 Debug Editor 并执行 S1-B。S2-1、S2-5 和 Sprite-Restore 直接运行同一共享 `target/debug/me-editor.exe`，夹具、参数和分辨率与上文一致。Editor SHA-256 为 `753D6849B1D0D6A8510E05ECECF95305AECD94A58C9A959ECFCD41570EEBB77B`。

| 检查 | 退出码 | 实际结果 |
| --- | --- | --- |
| RT S1-B | 0 | Resize 同帧保槽，40,000 像素隔离，冻结附件顺序与回放尺寸，资源停放恢复及 Play／Stop 隔离通过，WGPU 验证错误 0。`S1-B-1280x720/report.ron` SHA-256 `5678A36966F0AA36578EAFB662F7191F9770045393828B82F796B756B301AA2F`。 |
| RT S2-1 | 0 | 5 帧纯黑反馈、一次去重告警、每帧单次生产、断环、透明清屏与恢复通过，WGPU 验证错误 0。`S2-1-1280x720/report.ron` SHA-256 `06548D4D757164503A838E5A8F03BE9C312379C66745B948526D6781C80B0812`。 |
| RT S2-5 | 0 | Editor 棋盘格与一次缺失告警通过，探针内的 Player 缺失目标预检按预期拒绝。 |
| Sprite-Restore | 0 | 三帧覆盖 RT 绑定再解绑，四个 Sprite 字段保留，恢复区域与初始像素逐字节一致。 |
| RT 作者入口 `--authoring-only` | 0 | 7 组检查通过，报告 SHA-256 `C20C59D70A3B94B722C6F9E54D20786343F8462AF1BA5F577F878E399CDE9F7B`。 |
| 拖放离屏 Worker（16 MiB 栈） | 0 | DD-05 在 1280×720 与 960×540 均通过第 7 步 `RectMask2D` 遮罩外幽灵像素断言。`drag-drop-worker.log` SHA-256 `E919FE369B205FFE4DB34531CA5BEC010227F8F0FFCFA2BCC37E1C08E515429C`。 |
| 完整拖放包装器 | 1 | 默认 Debug 栈下子进程退出 `0xc00000fd`。扩大栈后 Worker 正常结束，包装器的 DD-01 事件日志断言仍失败。`Source_Potion` 的 `drag-begin` 实得 `count=0`，期望 `count=1`。断言位于 `crates/me-editor/src/headless_canvas/drag_drop/truth.rs`，原始输出在 `drag-drop-stack16/dd01-720p.log`。此次未在主干实跑对照归因。 |
| `git diff --cached --check` | 0 | 无空白错误或冲突标记。 |

离屏拖放和作者入口增加栈的实测方式是复制同一个 Debug exe，仅把 PE32+ `SizeOfStackReserve` 从 `1048576` 改为 `16777216`，临时副本已清理。也可用以下链接参数构建同样的栈配置来复现。三个进程使用不同输出目录。

```powershell
$rtBuildArgs = @('--config', 'profile.dev.package.me-script.codegen-units=113', '--config', 'profile.dev.package.me-gpu.codegen-units=113')
$out = 'tmp/docs-artifacts/task_51b7bedf/merge-2fc3cef'
cargo rustc --locked -q -p me-editor --bin me-editor @rtBuildArgs -- -C link-arg=/STACK:16777216
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-canvas-drag-drop-worker "$out/drag-drop-worker-repro"
& $editor --nographics --verify-canvas-drag-drop "$out/drag-drop-stack16-repro"
& $editor --nographics --verify-camera-render-texture "$out/authoring-repro" --authoring-only
```

完整 CRTU 双端矩阵、WebGPU、Android 真机运行仍由 `task_d77c1f64` 使用冻结候选完成。DD-01 完整对账失败随回执转制作人分派定位。

定向实测提交 `fc7e5ba2cbc0cfa6db2b2873bd66ebd4247412e3` 已推送至 `origin/agentcrew/task_51b7bedf`。平台同步提交 `f57e03afe954b5f45aea7e5c5cbe2ddaf7e3f9aa` 纳入 `rewrite/v2@7767f7678111ee15c03009ded35a37651293f66a`，只新增或更新上游文档和 Animator 对账脚本，复用同一组 Editor 定向结果。同步后执行 `git merge-tree --write-tree HEAD origin/rewrite/v2`、`git diff --check origin/rewrite/v2...HEAD` 和 `git merge-base --is-ancestor 2a1124f HEAD`，均退出 `0`。已核对原 S1-B、S2-1 和本轮 S1-B、S2-1、DD-05 的报告与日志 SHA-256，均匹配回执。
