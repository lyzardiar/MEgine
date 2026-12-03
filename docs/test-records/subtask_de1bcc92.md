# subtask_de1bcc92 · LODGroup Player 连续离屏回放

## 实现与调用

- `crates/me-player/src/{args,headless_capture,presentation}.rs` 接入 `--static-mesh-lod-plan`，沿用普通 Player 离屏入口、正式 Frame Debugger 和 `--replay-step`。普通帧通过 `lod_draw_evidence` 的实际编码观察器取证，调试帧从 `FrozenFrameSession` 的正式报告取证。
- `crates/me-player/src/headless_capture/static_mesh_lod.rs` 及同名子目录读取展开计划和 `lod-editor/project-manifest.json`，按 case、归档、Scene／Game 和 sequence 持有连续 Player 会话。Resize 通过 Player Canvas，网格卸载通过清理资源代际及重绑其余驻留资产。相机改变对照在同一 Presentation 上先编码 LOD0，再回放已冻结的 LOD1。
- `player-frames.json` 位于 `--headless-capture` 的父目录，单独使用 `--frame-debug-capture` 时位于该目录。每样本含普通／调试索引范围、网格与 Renderer 身份、各 Pass 三角数、离屏图、正式 `report.ron` 和回放像素差。零面积报告保留空提交且跳过 GPU 捕获。已请求的样本、归档或断言缺失会返回错误。旧 BIN 读取 `MSCENE41`，新旧档按相同输入核对实际序列和画面。

```powershell
me-player --project <lod-editor/project> --static-mesh-lod-plan <plan.json> --headless-capture <lod-player/player.png> --frame-debug-capture <lod-player/debug> --no-gpu-timestamps
```

如需指定调试预览，公共命令可追加 `--replay-step N`。`last.png` 和报告中的末步像素核对仍保留完整冻结证据。依赖 `fc67360` 的共享实际 Draw API。

## 本次快速检查

本地产物目录为 `tmp/docs-artifacts/subtask_de1bcc92/`。

- 在隔离工程叠加共享取证提交 `fc67360`。使用统筹驱动 `5aa9d3d` 展开的 64 个样本、原三档 GLB、新 RON／新 BIN、历史 RON／`MSCENE41` BIN。原生单包 Debug 定向测试退出 `0`，3 通过、0 失败、44 过滤。`player-probe.log` 的 SHA-256 为 `3a06be8bf112b6d4ce7ab275f989172a035fe28eb5dc17971dcbd69221031b72`。`--replay-step 0` 断言保留了末步像素结果。故意将 Forward 真值改为 999 的子探针记录退出 `1`。
- AMD Radeon RX 6800 XT／Vulkan 实测 LD-04 宽／窄／复原的 Forward 为 `48／0／48`，CSM 为 `48／48／48`，零面积两个捕获路径均为零提交。LD-06 改变相机后，实时 LOD0 为 360 索引、冻结 LOD1 保持 144 索引，末步最大通道差为 0。27 个档案重开样本的有序提交及像素全部等值。
- 候选源码使用共享的 Windows 显示路径转换，并保留计划深度和半高的双精度值。最终源码复跑退出 `0`，3 通过、0 失败、44 过滤，测试执行耗时 15.56 s。统筹驱动的 `validate_host` 直接读取原始 `player-frames.json`，64 样本和 27 重开通过，退出 `0`。`player-final.log` 的 SHA-256 为 `75a2b20250781a53fba7c4ac53a99a6c13786bfa27424e17c78ca821e1f0bd96`，`smoke-output/player-frames.json` 为 `69616a414d1ef8d711fab2578e6eb1240154daf60a7be3a2794d31149acb0a35`，`player-reconciliation.json` 为 `be107189a4f83985a416a119aeed157a6c5c022487529345a89f88b7829f18f5`。
- 对统筹分支 `54ede54` 执行 `git merge-tree --write-tree --name-only --no-messages agentcrew/task_53d55103 HEAD`，退出 `0`，代码候选试合并树为 `e7e365c41db7ef294c2a7e810c7741c6069de902`。

隔离复现使用 `prepare-smoke.py` 准备项目，将驱动展开计划存入 `smoke-plan.json`，`offscreen-smoke.rs` 加入隔离工程的 Player 测试入口。共享 `target/`，命令如下。

```powershell
$env:LOD_SMOKE_ROOT = (Resolve-Path tmp/docs-artifacts/subtask_de1bcc92).Path
cargo test -q --manifest-path tmp/docs-artifacts/subtask_de1bcc92/integration-probe/Cargo.toml --config 'profile.dev.package.me-asset.debug=1' --config 'profile.dev.package.me-render.debug=1' --config 'profile.dev.package.me-scene.debug=1' -p me-player --bin me-player -- static_mesh_lod player_lod_offscreen_smoke --nocapture
```

## 待批次验证

按规格 §5 在同一 Release 候选做 Editor／Player LD-01～07 合并门禁以及既有 3D 和 Frame Debugger 回归。Player 验收使用共享 Editor 项目清单的场景和指纹。
