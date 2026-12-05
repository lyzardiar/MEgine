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
| `rustfmt --edition 2024 --config skip_children=true --emit stdout` 逐文件解析变更的 Rust 文件 | 35/35 解析通过，未修改文件排版，退出 0。 |
| `python scripts/check-arch.py` | 26 个包检查通过，45 条既有文件长度软告警，退出 0。 |
| `node --check crates/me-script/src/host_api.js` | 退出 0。另用 Node VM 执行实际 Host API 工厂，验证 `ctx` 和 `ME` 的 Resize 与 Size 转发，共 4 条断言通过。 |
| `python scripts/generate-camera-render-texture-fixtures.py --check` | 20 个夹具文件匹配，9 个变体可复现，退出 0。 |
| `npm run check:asset-meta` | 检查 118 项，缺失 0 项、错误 0 项，退出 0。 |
| 对 `runner.rs`、`presentation.rs`、`pool.rs` 和运行探针做 Android 生命周期调用顺序断言 | 5 条通过，退出 0。涵盖排空队列、停放后释放纹理、清除帧锁、先生产再呈现及恢复尺寸与槽位的探针断言。 |
| `cargo check -q -p me-editor --message-format=short` | 修正部分移动、内部文档注释位置、Canvas ghost 枚举分支及探针查询可变绑定后复检退出 0。 |
| `cargo check -q -p me-player --message-format=short` | Windows Player 退出 0。 |
| `cargo check -q -p me-android-player --target aarch64-linux-android --message-format=short` | 首轮无 Android Clang，退出 101。绑定 NDK r27c 后已越过 blake3，QuickJS bindgen 因缺少 libclang 退出 101。补上既有 libclang 与 NDK sysroot 后的复检已入队。 |
| `cargo check -q -p me-web-player --target wasm32-unknown-unknown --message-format=short` | 首轮退出 101，me-script 的 me-asset 声明仅覆盖原生端。改共享依赖后，复检在原生场景预热模块引用 WASM 缺少的 scene_switch 处退出 101。已为预热模块限定原生目标，复检已入队。 |

## 运行复现与批次验证

```powershell
python scripts/generate-camera-render-texture-fixtures.py --project tmp/docs-artifacts/testing-batches/camera-render-texture/task_51b7bedf-s1-b --state S1-B
cargo run -q -p me-editor -- --nographics --verify-camera-render-texture-runtime tmp/docs-artifacts/testing-batches/camera-render-texture/task_51b7bedf-s1-b S1-B 1280 720 tmp/docs-artifacts/task_51b7bedf/S1-B-1280x720
python scripts/generate-camera-render-texture-fixtures.py --project tmp/docs-artifacts/testing-batches/camera-render-texture/task_51b7bedf-s2-1 --state S2-1
cargo run -q -p me-editor -- --nographics --verify-camera-render-texture-runtime tmp/docs-artifacts/testing-batches/camera-render-texture/task_51b7bedf-s2-1 S2-1 1280 720 tmp/docs-artifacts/task_51b7bedf/S2-1-1280x720
```

首次 S1-B 实测使用 RX 6800 XT / Vulkan，退出 1。像素隔离、同帧保槽 Resize、冻结附件顺序与回放尺寸、共享资源停放恢复及 Stop 后的作者尺寸和历史断言均已执行通过。末尾辅助相机竞争探针失败，已显式设置基准相机顺序以覆盖两类落选。首次冻结报告 `tmp/docs-artifacts/task_51b7bedf/S1-B-1280x720/report-first.ron` 的 SHA-256 为 `02A2E77DFF3FF0B2612E1317BFEE140F65C6B4DCEA3CA35B998E60CBD8CA59A3`。

探针支持 `S1-A`、`S1-B`、`S1-Stop`、`S2-1`～`S2-5`、`Sprite-Restore` 与两档正式分辨率。原始图像和 RON 证据写入命令指定的 `tmp/docs-artifacts/` 子目录。Android 资源探针在共享 GPU 生命周期上检查停放后不可采样、保槽和首帧恢复。APK 实际挂起恢复、WebGPU、双端完整像素矩阵和 200 px 窄栏走查由冻结候选批次验收。
