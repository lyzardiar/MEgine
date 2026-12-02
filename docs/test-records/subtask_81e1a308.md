# subtask_81e1a308 — LODGroup 未分组旧档

在 `assets/static-mesh-lod-group-history/` 交付等价 RON／MSCENE41、各自 Scene sidecar 和独立项目；`crates/me-scene/tests/lod_legacy41.rs` 校验旧档实体、存档一致性和内建网格，显式生成受实现前提交保护。变更前源码提交 `cf3a4ca902a9881d3e0381d671e3e6c7791ff267`。两者均含相机、主光及独立未分组 Renderer ID 10／11，原生静态网格槽均为 0，ID 11 是独立对照。

该版本没有外部静态网格资源路径：`crates/me-render/src/pbr_pipeline.rs` 通过 `crates/me-render/src/primitives.rs::create_cube_mesh(0.5)` 和原生 MegaBuffer 路径装载 Cube 槽 0，不将它伪装成导入资产。真实 Cube 为 24 顶点、36 个 u32 索引、12 三角；按每顶点 position／normal／UV／tangent 的 LE f32 再接 LE u32 索引生成 1296 字节规范流，SHA-256 `8e910f3d1398f5dfb1dd36260795cf0e6695cd2a031cb4e2919b2d566474432b`，原始流为 `G:/work/github/MEgine/tmp/docs-artifacts/static-mesh-lod-group/subtask_81e1a308/cube-v48-i32-le.bin`。生成器源码 `primitives.rs` SHA-256 `07a6f76e9bebbb605502b5319190ca954505311292f5a8f3f992ab47a983a082`，装载源码 `pbr_pipeline.rs` SHA-256 `c16269b690cf03c5da46fb130ee1103049c9ff0424cefd7ad9556db0ae9276ed`。

场景 RON SHA-256 `6999390271ae26b47411e4f188acad5c5e718bbce9229cc74a8032be5554a22c`，BIN `403d65c0641466009228d5ba506b6d33d89dd3f61b8254159bd760657164aa69`，实际前 8 字节 ASCII `MSCENE41`。实现前正式归档 `me_scene::save_scene_bin` 编码命令在仓库根执行：`$env:ME_LOD_GENERATE_LEGACY41='1'; $env:ME_LOD_MESH_FINGERPRINT_OUTPUT='G:/work/github/MEgine/tmp/docs-artifacts/static-mesh-lod-group/subtask_81e1a308/cube-v48-i32-le.bin'; cargo test --locked --offline -q -p me-scene --test lod_legacy41 --message-format=short -- --exact legacy41_ungrouped_scene_and_builtin_cube --nocapture`；首次编码退出 0，1 通过、0 失败。生成模式要求测试源码位于上述历史提交的隔离源码上；无该环境变量时仅检查现存档案，不重写历史 BIN。

实现前 Player `3e7508a9bcbc7b14d8e3747add2a7e09e01ba6b4`（是 `cf3a4ca` 祖先，网格生成／装载、归档代码与该提交无差）SHA-256 `02731f57a6d07c7e7549e0f4ea9129fe935529d2dbb5a03fcaa1ae18cd8e33d2`，AMD Radeon RX 6800 XT／Vulkan，分别运行 `me-player.exe --project assets/static-mesh-lod-group-history --scene assets/scenes/Legacy41.mscene.<ron|bin> --width 640 --height 360 --frames 0 --headless-capture <证据目录>/legacy-<ron|bin>.png --frame-debug-capture <证据目录>/debug-<ron|bin> --no-gpu-timestamps`，两次退出 0；各自显示 `draws=2`，Frame Debugger 各 Renderer 为 24 顶点／12 三角，RON／BIN 画面逐通道最大差 0。离屏日志、帧和调试报告保存在上述 `tmp/docs-artifacts` 目录。

`npm run check:asset-meta` 退出 0；变更检查 `git diff --cached --check` 退出 0。待集成版本按 LD-07 对比同宿主双端 Draw 序列、三角数、画面与独立 Renderer 行为；当前不是集成候选验收，也未执行整库批次测试。

带提交号保护的相同编码命令复测退出 0，1 通过、0 失败；再次输出的 BIN 与网格流 SHA-256 均与上文一致，日志为 `G:/work/github/MEgine/tmp/docs-artifacts/static-mesh-lod-group/subtask_81e1a308/encode-guarded.log`。
