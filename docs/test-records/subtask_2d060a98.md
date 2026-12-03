# subtask_2d060a98 LODGroup Editor 同帧离屏与档案重开

## 变更范围

- `crates/me-editor/src/compositor.rs` 在离屏探针请求证据时，从正式 Scene 和 Game 合成路径调用 `lod_draw_evidence`。普通编辑会话继续使用已有渲染入口。
- `crates/me-editor/src/headless_frame_debugger/static_mesh_lod.rs` 和同名目录保留 LD-07 作者输入回放，并接入 `--static-mesh-lod-plan <JSON>`。同一帧的一组视口先完成普通合成，再沿相同提取数据与 LOD 计划逐目标冻结和重放。无头验证使用与相邻探针一致的专用线程栈。
- `editor-frames.json` 记录普通与调试 Draw 序列、逐 Pass 三角数、目标尺寸、相机、选级、索引 SHA-256、离屏图指纹及末步像素差。零面积目标记录实际暂停。LD-06 在另一视口提交 LOD0 后切换冻结步进，验证原报告和末步画面。
- `project-manifest.json` 提供计数源、计数 RON／BIN 重开档、LD-07 作者 RON／BIN 和 GLB 路径。旧档直接打开 `assets/static-mesh-lod-group-history/` 的原始 RON 和 `MSCENE41`。新档与源场景、旧 BIN 与旧 RON 分别核对 Draw 顺序和 RGBA 指纹。

## 复现与候选验证

本单依赖共享 Draw 证据提交 `fc67360`。计划使用 QA 驱动展开 `assets/static-mesh-lod-group/camera-script.json` 和 LD-05～07，按 `case`、`frame`、`archive`、`sequence` 连续分帧，帧内样本顺序决定合成提交顺序。`changes` 支持组变换、成员资源可用性、启用状态、投影模式及局部光。`replay_camera` 指定冻结期间切换至 LOD0 的另一视口。

```powershell
cargo check -q -p me-editor --message-format=short
$proof = 'tmp/docs-artifacts/static-mesh-lod/subtask_2d060a98'
cargo run --config 'profile.dev.package.me-asset.debug=1' --config 'profile.dev.package.me-render.debug=1' --config 'profile.dev.package.me-scene.debug=1' -q -p me-editor --bin me-editor --message-format=short -- --nographics --no-gpu-timestamps --verify-static-mesh-lod "$proof/run" --static-mesh-lod-plan "$proof/run/qa-plan.json"
crew-build -- python scripts/verify-static-mesh-lod.py --editor <Editor.exe> --player <Player.exe> --output tmp/docs-artifacts/static-mesh-lod/task_8737babd
```

`cargo check` 退出 `0`，复用主工作区 `target/`，使用 `fc67360` 的共享渲染接口。编译器仅报告既有的 `polygon_vertices.rs` 字段未读警告。QA 驱动展开的本地计划包含 64 个样本。

首轮 Debug 运行在生成报告前触发 Windows 主线程栈溢出，退出 `0xC00000FD`，原始输出为 `editor-run.log`。使用临时扩大栈的 Debug 副本诊断时，LD-07 作者回放 5 组通过，LD-01 首组的普通帧在同一仿真帧提交 Game `48/48`、Scene `12/12` 个 Forward／CSM 三角。诊断因引擎默认 1.25 渲染比例把 `800×400` 变为 `1000×500` 而退出 `1`，输出为 `editor-stack-diagnostic.log` 和 `diagnostic/editor-frames.json`。探针将渲染比例固定为 1.0，使计划尺寸对应实际目标像素。修正后的复跑输出在 `editor-run-retry.log`。

同提交 Release Editor／Player、旧 3D 与 Frame Debugger 跨包回归由 `task_8737babd` 汇总。
