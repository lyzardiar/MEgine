# subtask_079d7914 静态网格 LODGroup 正式 DrawIndexed 溯源与冻结回放

## 变更与证据

- `crates/me-render/src/passes/geometry.rs` 在 Forward 三条几何循环消费 `color_visible`。主光和局部阴影使用同组选级的网格，按其既有投影与材质条件提交。在共享编码点传递 `LodDrawSource` 和实际索引、实例范围。
- `crates/me-render/src/pbr_pipeline/frame_debug_3d.rs`、`crates/me-render/src/frame_debugger.rs` 及 `crates/me-render/src/frame_2d.rs` 将同一份目标计划交给捕获与截断回放。主屏单相机回退使用实际呈现的相机选级。捕获 RON 用 `target_viewport` 和 `lod_view` 表示视图及实际相机。`events[].lod_source` 提供稳定组／成员 ID、网格指纹、请求级、生效级和覆盖率。`lod_view.selections` 即使没有 Draw 也保留结果、可见性和不可用原因。
- `lod_view.pass_triangles` 以 `pass_index` 对应实际 Forward、主光、各局部阴影 Pass，包含零三角的 Pass。各 Draw 以 `((index_end-index_start)/3)*(instance_end-instance_start)` 计入，索引范围随事件保留。线框和后处理计零。
- `crates/me-render/src/frame_debugger/lod_tests.rs` 使用正式网格上传、ECS 提取、离屏 Frame Debugger 和回放入口。既有 Frame Debugger 测试构造器补齐可选报告字段。

## 定向复跑

在含 `subtask_b5592874` 计划提交 `5d6153b` 的候选版本使用主工作区共享 `target/`。提交前已核对计划源码与本次测试输入的 Git blob 一致。

```powershell
cargo test -q -p me-render frame_debug_lod_ld -- --test-threads=1
```

以 `frame_debug_lod_ld01` 至 `frame_debug_lod_ld06` 代替过滤词可单独运行对应编号。测试使用实际 `120/48/12` 三角索引列表，分别覆盖目标隔离和顺序互换、透视阈值、正交阈值与镜像、Resize 与阴影保留、不可用级恢复、主光及局部光投影模式与冻结。LD-06 同时校验 RON 反序列化、索引与实例范围算式、Shadow／Forward 截断附件、末步逐像素误差、预先准备的 Scene 强制选择和资源代际失效。

## 执行结果

- `git diff --check` 退出码 `0`。
- 定向命令退出码 `0`，`6` 通过、`0` 失败，测试执行 `7.62s`。LD-04 窄目标 Forward／主光为 `0/48`，LD-06 另一视图切到 LOD0 后，冻结目标 LOD1 的 Forward 索引仍为 `144`，末步对实时帧最大通道差 `0`。
- 本地测试摘要 `tmp/docs-artifacts/subtask_079d7914/directed-test.txt` 的 SHA-256 为 `06736C4624E4E1A538988196343C60598F38B645834ABF6867BCA7C7C0F856D1`。验证使用的同批计划源码 Git blob 指纹在 `tmp/docs-artifacts/subtask_079d7914/plan-inputs.txt`。

## 批次验收

- 同提交原生 Release Editor／Player 的固定夹具、普通帧和调试帧对照、旧档等值及双端逐像素验收由 QA 执行。本任务的离屏渲染测试在 `me-render` 中运行。
- Editor 已准备的 Scene 强制计划可以通过 `SceneRenderer::capture_frame_debug_with_lod_plan` 传入，复用当前目标尺寸、相机和资源代际。Editor 作者入口和双端固定场景的宿主接线由对应子单合入。
