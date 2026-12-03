# subtask_d70ed7c7｜LODGroup 普通帧与冻结帧实际 Draw

## 双宿主调用

统一输出类型为 `me_render::lod_draw_evidence::LodFrameDrawEvidence`，可用 Serde 序列化。Editor Scene 使用已准备的视口计划，Editor Game 和 Player 可传入各自的单相机栈计划。

```rust
SceneRenderer::render_frame_with_draw_evidence(
    &mut self, scene: &ExtractedScene, target: FrameTarget<'_>, canvas: CanvasDraw<'_>,
    viewport: FrameDebugTarget, preview: Lighting2DPreview, plan: Option<&LodViewPlan>,
) -> (Frame2dStats, LodFrameDrawEvidence)

SceneRenderer::render_camera_stack_2d_with_draw_evidence(
    &mut self, input: CameraStackDrawInput2D<'_>, target: FrameTarget<'_>, plan: Option<&LodViewPlan>,
) -> Result<(CameraStackFrameStats2D, LodFrameDrawEvidence), CameraStackRenderError2D>

LodFrameDrawEvidence::from_frozen(report: &FrameCaptureReport) -> LodFrameDrawEvidence
```

普通路径在调用者提供的离屏 `FrameTarget` 上正常渲染，从 `FrameDebug3d` 的实际编码回调收集 3D 提交。冻结路径读正式冻结报告中保存的快照。两者均输出：

- 目标视图、目标尺寸、实际 3D 相机实体及列主序 View／ViewProjection 矩阵，另附每组选择状态、请求／生效级、覆盖率、投影像素高度与颜色视锥判定。
- Pass 和 Submit 序号、实际 Pass 标签、主光级联或局部阴影槽。当前主光编码一个深度 Pass，级联记 `0`。编码了但没有提交三角网格的 Pass 仍可核对零计数。
- Draw 事件序号、阶段、管线、剔除模式、base vertex、索引与实例的半开区间、索引缓冲字节偏移。按组计数使用 `GeometryPassEvidence::lod_triangles_for(group_stable_id)`，取实际索引数除以三再乘实例数。线框和全屏后处理从该输出排除。
- `source` 持有独立 Renderer 或成员的 `SceneRecordId`、稳定网格身份、实际上传三角索引流的 SHA-256、颜色裁决和投影模式。SHA-256 输出为 32 字节，按顺序转小写十六进制即可与相机脚本的 `index_sha256` 对账。无持久 ID 的对象仍有运行时 `entity_bits`。分组 Draw 另有 `lod`，记录组和成员的稳定 ID、请求／生效级及覆盖率。旧冻结报告允许新增字段缺省。

## 变更与验证范围

- `crates/me-render/src/lod_draw_evidence.rs` 提供双宿主接口与共同输出结构。 `extract.rs` 保留独立 Renderer 身份，`frame_2d.rs` 接入普通合成流程。
- `crates/me-render/src/pbr_pipeline.rs`、`pbr_pipeline/urp.rs`、`pbr_pipeline/frame_debug_3d.rs`、`passes.rs` 与 `passes/geometry.rs` 在上传和正式 Draw 编码处连接网格、相机与命令信息。 `frame_debugger.rs` 保存正式快照。
- `crates/me-render/src/frame_debugger/lod_tests.rs` 使用正式 GLB 导入入口。 `crates/me-render/src/frame_debugger/graph_tests.rs` 和 `crates/me-editor/src/frame_debugger_graph_panel_tests.rs` 更新报告构造夹具。

| 命令 | 结果 | 退出码 |
| --- | --- | --- |
| `python scripts/generate-static-mesh-lod.py` | 三档 GLB、索引指纹与 LD-01～04 的 23 帧／25 视图输入通过 | 0 |
| `cargo check -p me-render --message-format=short` | 单包 Debug 类型检查通过 | 0 |
| `cargo test -q -p me-render --lib frame_debug_lod -- --test-threads=1` | 离屏 GPU 定向用例 LD-01～06，6 通过、0 失败、75 项过滤，8.22 s | 0 |
| `git diff --cached --check` | 暂存区差异检查通过 | 0 |

- LD-01 在 Scene／Game 两种视口序列和 Game 单相机栈上逐字段对账普通帧与冻结报告。
- LD-04 依次实测 `800×400 → 400×400 → 800×400`。组内 Forward 为 `48 → 0 → 48` 三角，主光级联 `0` 每帧均为 48 三角。窄目标仍为 LOD1、覆盖率 0.25，阴影 Draw 标记 `OutsideFrustum`。独立接收体稳定 ID 20 保有一条 36 索引的 Forward Draw，零面积普通目标无 Draw。
- LD-06 局部光槽 `0` 实际提交 `0..144` 索引、单实例及 48 三角。TwoSided 使用 `me-render-shadow-2s-pipe` 且 Cull 为 None。索引 SHA-256 为 `a1d5762fb818bc296b7e2c5eac684fc5e50e7d62e7d2db0de21a31dfad94e9e5`。普通帧与冻结报告的记录一致，末步回放与普通抓帧最大通道差为 0。验证了线框排除、旧报告字段缺省及冻结序列化往返。

本地校验输出位于 `tmp/docs-artifacts/static-mesh-lod-group/subtask_d70ed7c7/` 中的 `cargo-check.txt`、`fixture-check.txt` 和 `cargo-test.txt`。

## 待批次验证

同提交的原生 Editor／Player Release 二进制、正式双端验收 CLI、LD-07 作者及旧档对照交由 `task_8737babd` 按规格 §5 汇总。此处定向验证覆盖共享渲染入口。
