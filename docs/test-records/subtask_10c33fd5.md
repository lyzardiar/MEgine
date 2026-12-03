# subtask_10c33fd5 · Editor Scene 与 Game 共享 HDR 渲染接线

## 变更

- `crates/me-editor/src/canvas_preview.rs` 在 Edit Scene 读取 `particle_preview::scene_simulation_3d` 的最近完成快照。全局 Play 从 `ParticleRuntime3D` 准备一份共享绘制帧。Sprite 使用现有资源缓存，引用失效时回退白纹理并保留诊断。
- `crates/me-editor/src/compositor.rs`、`game_input.rs`、`viewport_tabs.rs` 在 Game 相机及 Pixel Perfect 规划前挂载本帧数据。含 3D 粒子的相机栈沿用共享单相机回退。实时、离屏和 Frame Debugger 共用此规划以及 `ExtractedScene::particle_draws_3d`，进入共享 HDR 深度通道。`scene_ops.rs` 在 Stop 清除 Game 绘制帧资源，沿用正式作者快照恢复。
- `crates/me-editor/src/headless.rs`、`headless_frame_debugger.rs`、`lighting_2d_tests.rs` 复用视口准备入口。`crates/me-editor/src/compositor/particles_3d_tests.rs` 覆盖 Game F0／F1／Stop 的离屏图像、3D 提交数和 Frame Debugger 粒子事件。
- `crates/me-render/src/particle_3d_frame.rs` 复用 Sprite 解析策略并保留 Editor 白纹理回退。`crates/me-render/src/pbr_pipeline/capture.rs` 给相机栈离屏深度声明采样用途，供 3D HDR 回退时的 SSAO 使用。

## 验收入口

- `EditorCompositor::capture_game_with_particles_3d(app, state, slot)` 返回 Game RGBA8 图和各有效相机的实体及 `submitted_quads`。相机栈报告用已规划的 `FrameCamera`，普通 Game 用捕获目标大小生成的 `FrameCamera`。报告跳过无实体的 Game 占位相机。后续 `--nographics --verify-particles-3d <out>` 可直接调用此入口。
- 集成需纳入 Scene 播控子单 `subtask_b9e3b7a8` 的 `scene_simulation_3d` 和 `texture_reference` 接口及 `sprite_warning` 状态。
- 批次验证覆盖 P3D-04 Scene 播控、Scrub 原子发布和 Game 池隔离，P3D-06 2D 与空帧基线，以及共享 Release 上 Editor／Player 的像素对账。统一将原始证据写入 `tmp/docs-artifacts/`。

## 本次检查

- 在纳入 Scene 播控接口的组合源码上运行 `cargo check -p me-editor --message-format=short`，退出码 `0`。诊断为 `polygon_vertices.rs` 既有未读字段告警。
- `git diff --cached --check` 退出码 `0`。暂存的 `docs/` 路径仅包含本任务记录。
- 定向离屏用例命令为 `cargo test -q -p me-editor --bin me-editor compositor::particles_3d_tests::game_particle_3d_capture_and_debugger_share_the_play_frame -- --exact --nocapture`。首次执行退出码 `101`，`nu-ansi-term` 写入共享缓存中的 `.d` 文件时遇到 Windows 路径不存在错误（os error 3），用例未执行。
- 用 `subtask_b9e3b7a8` 的 `dfe35cc` 重试，越过依赖编译并运行 1 个用例，结果 0 通过、1 失败，退出码 `101`。Game 相机栈进入 3D HDR 回退时，`me-render-ssao-bg` 拒绝绑定缺少 `TEXTURE_BINDING` 用途的离屏深度。
- 修复提交 `90efb9c` 与 `dfe35cc` 组合后，同一命令复测退出码 `0`，1 通过、0 失败、332 已筛除，测试用时 1.52 秒。Edit 与 Play F0 的图像一致且提交数为 0，F1 提交 1 个四边形并改变中心像素，Frame Debugger 记录 1 个粒子事件。Stop 清除运行池、恢复作者场景和原相机栈，离屏图像与 Edit 逐像素一致。图像在内存中比对，无磁盘产物。
