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

## 本机实测

- 实现提交 `8b19686cba5d9ce280dc40b281fab93a8c793293` 在 AMD Radeon RX 6800 XT／Vulkan 上完成 Debug 无头复跑，退出 `0`。QA 驱动 `5aa9d3d` 的 Editor 独立对账也退出 `0`，核验 64 样本、58 组计划帧、63 次末步回放和 1 次零面积暂停。63 次回放的最大通道差均为 `0`。
- LD-01 的 `Game → Scene` 与 `Scene → Game` 两组分别在同一仿真帧完成普通合成。普通帧和正式调试帧的 Game Forward／CSM 均为 `48/48`，Scene 均为 `12/12`。LD-04 的 `400×400` 目标普通／调试帧均为组内 Forward `0`、CSM `48`，独立接收体仍提交 Forward Draw。
- LD-06 冻结 Game 的 LOD1 后，Scene 实际切至 LOD0 并提交 `360` 个 Forward 索引。Game 冻结 Draw 序列保留 `144` 个索引，末步最大通道差 `0`。同一计划通过缺失级恢复、四种投影模式和局部阴影的实际 Draw 对账。
- LD-07 作者回放 5 组通过、0 失败，共 301 步。新 RON 和 BIN 各完成 13 个与计数源场景相同的 Draw／画面对照。原始 `MSCENE41` 与旧 RON 的 Draw 序列及 RGBA 一致，Forward 和 CSM 都提交稳定 ID `10`、`11` 的独立 Renderer，每条 Draw `36` 索引、`12` 三角。
- 使用同一 Debug 二进制加载 `missing-witness.json`，完成 LD-01 的四个有效样本后因缺少 LD-04 窄视口证据退出 `1`，报告同样记录 `exit_code: 1`。复现命令为 `& "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --nographics --no-gpu-timestamps --verify-static-mesh-lod "$proof/negative" --static-mesh-lod-plan "$proof/missing-witness.json"`。

原始回执、计划、抓帧及下游重开项目已逐文件校验 SHA-256 并同步到主工作区 `tmp/docs-artifacts/static-mesh-lod/subtask_2d060a98/`。其中 `run/editor-frames.json` 为 `2d6864a0a43b1fb1271e1713365b70cde4d1e82849e89afb654661df0bb9b3dd`，`run/project-manifest.json` 为 `31baa73b6c44843c185c682603e34abb9011a25e6ee4284ba16004753844a9e4`，`editor-qa-receipt.json` 为 `ed183c820e86b812c84015c2f7b9c2c14ea9a7443c225453b94107abe1b1edc3`。针对 QA 集成分支 `54ede54` 的 `git merge-tree` 试合并退出 `0`。

## 待批次验证

同提交 Release Editor／Player、旧 3D 与 Frame Debugger 跨包回归由 `task_8737babd` 汇总。
