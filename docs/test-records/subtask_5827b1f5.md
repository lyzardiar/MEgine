# subtask_5827b1f5 · 3D CPU 粒子共享 HDR 广告牌

依据 [3D CPU 粒子首版规格 §3、§5](../designs/particles-3d-cpu-billboard.md)，基线 `028e1c1`。

## 变更与消费方式

- `crates/me-render/src/particle_3d_frame.rs` 从固定步快照解析 Sprite 并保存相机无关的绘制数据。每台相机用 Right／Up 展开正方形，共用齐次视锥判断。中心深度从远到近，同深度按层级先序、出生序号升序。
- `crates/me-render/src/particle_3d_frame/gpu.rs`、`shaders/particle_3d.wgsl` 和 `passes/geometry.rs` 在 Forward HDR 中提交连续状态批次。沿用 Sprite 原始纹理及 sRGB 格式，线性采样使用安全 UV 与原导数，最近邻使用区域内 mip 0 texel。粒子位于透明网格后、后处理前，使用 `Depth32Float`、`LessEqual` 且关闭写入。
- `crates/me-render/src/shaders/tonemap_agx.wgsl` 保留 Additive 在零覆盖背景上的辐射颜色，HDR 和最终背景 Alpha 保持各自约定。纯粒子正交场景也走 HDR 路径。2D Camera Stack 和 Pixel Perfect 复用既有 3D 内容回退。空快照沿用原有图和事件。
- Editor 每帧在场景提取后、绘制前调用 `ParticleDrawFrame3D::prepare(simulation, renderer, sprite_assets, ParticleSpritePolicy::Editor)`，将结果放入对应视口的 `ExtractedScene::particle_draws_3d`。Game 使用 `ParticleRuntime3D::simulation()`，Scene 独立预览传入自身模拟。失效引用继续用白色绘制，可从 `warnings()` 取诊断。Player 用同一入口，传入 `ParticleSpritePolicy::Player` 并传播资产错误。
- `submitted_quads(&ExtractedCamera)` 使用传入的矩阵。报告视口的实际提交数时，使用 `submitted_quads_for_frame` 配合 `renderer.frame_camera(&scene, target_size)`，使用 LOD 计划重放时取 `plan.frame_camera()`。它们与实际提交共用裁切，统计包含被深度遮挡的已提交实例。
- 其余接线位于 `crates/me-render/src/{extract.rs,lib.rs,pbr_pipeline.rs,pbr_pipeline/urp.rs,frame_2d.rs,frame_camera.rs,camera_stack_2d.rs,pixel_perfect.rs}`，Sprite 纹理句柄查询位于 `crates/me-gpu/src/resources.rs`。

## 定向检查

| 命令 | 范围 | 实际结果 |
| --- | --- | --- |
| `cargo check -p me-render --message-format=short` | 首轮类型检查 | 退出码 1。修正预览场景字段初始化及 wgpu 顶点布局类型后定向测试编译通过 |
| `cargo test -q -p me-render --lib particle_3d -- --nocapture` | 相机轴、裁切、排序、Sprite、HDR、深度和 Frame Debugger 事件 | 退出码 0。5 通过、0 失败、0 忽略，82 项按过滤条件未执行 |
| `git diff --cached --check` | 暂存补丁空白检查 | 退出码 0 |

定向用例位于 `crates/me-render/src/particle_3d_frame/{tests.rs,gpu/tests.rs}` 和 `crates/me-render/src/pbr_pipeline/{frame_debug_3d_tests.rs,particles_3d_gpu_tests.rs}`。模拟步长为 `1/60` 秒，夹具在 F1 取样。GPU 探针从 Forward 通道结束时读取颜色和深度，关闭 FXAA、Bloom 和 SSAO，使用单采样目标。PNG/Sprite 临时输入写入 `tmp/docs-artifacts/subtask_5827b1f5/`，用例结束自动清理。

AMD Radeon RX 6800 XT，Vulkan，AMD 专有驱动 26.11.2。`Rgba16Float` 经 `Rgba8UnormSrgb` 取样的最大通道误差为 `1/255`。透视、正交和 90° Roll 的非对称 Sprite 探针通过。近面相交、部分遮挡、等深、跨纹理和混合排序、Alpha 与 Additive 数值对账均通过。两种混合的深度图与对应基线完全一致。默认空与零尺寸／零 Alpha 快照的像素及帧事件一致。

定向测试控制台回执保存在 `tmp/docs-artifacts/subtask_5827b1f5/me-render-particle-3d.txt`，SHA-256 `bc3df95bae43cec09014d4288bf2dda1b98a90d45df5902a1233784e8f7adbeb`。

## 待批次验证

以集成后的 Editor／Player 运行入口完成作者与独立预览、生产 Cook、固定步对账与冻结候选验收。P3D-06 的跨候选像素基线对比仍待 QA 执行。本单的空绘制探针比较同一候选中的默认空与零尺寸／零 Alpha 快照。
