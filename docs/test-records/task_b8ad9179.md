# task_b8ad9179 · 3D 粒子告警焦点 Release 复验

P3D-04 工作区离屏回放 3/3 通过，进程和报告均为退出码 `0`。本回执交 `task_8caa8107` 沿现有依赖使用同一候选，供 `task_7d98b273` 视觉复审。

## 候选与文件范围

- 远端工程主干 `rewrite/v2`、主工作区和构建工作树均为 `b7a4f1a5c0b026ea4beb08c5a6b8b1423c698267`，源码树 `6ea884b81a092d633442341ae6c4294de8c1d43b`，`Cargo.lock` SHA-256 为 `c71a8f58819b61df03a353ab898a53b3e68bd6253bb62f9e27e40866d8d34fb1`。
- 核对 `160160abccf08bb73dfc8a4ccdd648904cc7baf2` 已合入。对 `de82f88` 执行定向差异检查，`crates/me-editor/src/headless_particles_3d.rs`、`crates/me-editor/src/headless_particles_3d/ui.rs` 和 `crates/me-editor/src/headless_particles_3d/ui/workspace_replay.rs` 内容完全一致，差异检查退出 `0`。
- 共享清单未命中对应提交或源码树。复用 `G:/work/github/MEgine/target`，通过受管 Cargo 增量构建一次 Windows x64 MSVC Release Editor，退出 `0`，耗时 6 分 32 秒。编译含 `polygon_vertices.rs` 的既有字段未读告警。PE x64 架构及冻结前后文件 SHA-256 核对一致。此次构建沿用默认内嵌 Build ID `dev-2.0.0-alpha.0-x86_64-pc-windows-msvc`，候选源码身份以清单的提交、源码树和二进制 SHA-256 绑定，回放报告的 Build ID 与清单一致。
- 仅提交本回执。以下共享证据路径均相对于 `G:/work/github/MEgine`。

| 共享产物 | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/b7a4f1a/candidate.json` | `3a8028cbf103d6d92870b32b2cddf639e571470ccbbcbc0f15d152aa8c112527` |
| `tmp/shared-release-candidates/b7a4f1a/me-editor.exe`（90,121,728 字节） | `a76aa38933cd33ebb24298dd040ca96d501ea5e9199079cd7d722a5b4a580619` |
| `tmp/docs-artifacts/task_b8ad9179/b7a4f1a/build-release.log` | `182dfb26f5a3a30c1ebd82da203cd3effb112e1f36bb9c537bce27ad43b5942a` |
| `tmp/docs-artifacts/task_b8ad9179/p3d04-release/p3d-04-workspace.json` | `779fa5cffb2c64562b463b6cee009850109a3b6e7cce40b33042eeff805b5c51` |
| `tmp/docs-artifacts/task_b8ad9179/p3d04-release/handoff.json` | `840ca8bf0d26b87dcfa5e73f32769289944b931ced02e9bb6c2870f9d986f801` |

## 命令与实际结果

在候选源码工作树执行。按 `docs/test-records/task_9cd42e47.md` 和 `docs/designs/particles-3d-cpu-billboard-ue.md` I2／S2／S4，使用 `assets/particles-3d/assets/scenes/FixedStep.mscene.ron` 的 `MainCount`。回放使用 Vulkan、AMD Radeon RX 6800 XT，22 项输入 BLAKE3 与修复后的 Debug 报告逐项一致。五份离屏帧均为 1120×1000，Scene 和 Inspector 各 200 逻辑像素。

```powershell
cargo build --locked --offline --release --message-format=short -p me-editor
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/b7a4f1a/me-editor.exe'
& $editor --nographics --verify-particles-3d tmp/docs-artifacts/task_b8ad9179/p3d04-release --workspace-replay
```

| 用例 | 实测 | 离屏帧 |
| --- | --- | --- |
| 预算定位 | F2 双告警下点击预算入口，Renderer 展开，Max Alive 完整可见，字段矩形为 `[1012, 877, 100, 24]`。Enter 激活 `Particle3DField_max_particles`，输入焦点为 `InspectorCanvas`。 | `dual-warning-max-alive.png` |
| 纹理定位及清空 | Texture 完整可见，Enter 打开 `Particle3DTexture` 选择器。选 None 以一笔作者事务清空引用，复位并步进至 F2 后仍显示预算告警，两处纹理告警均消失，Inspector 显示 `None (White Texture)`。 | `dual-warning-texture.png`、`sprite-cleared-f2.png` |
| 播控 | 非循环预览到达 Finished F7，停用后回 F0 并阻止继续发布模拟。 | `finished-f7.png`、`unavailable-f0.png` |

原始报告、`p3d04-release.log`、`p3d04-release.exit` 和五帧均已发布至 `tmp/docs-artifacts/task_b8ad9179/p3d04-release/`。共享帧与工作树输出逐份核对 SHA-256。`handoff.json` 记录五帧各自的路径和 SHA-256。运行日志含系统字体解析告警和夹具主动触发的缺失 Sprite 告警，三个用例均通过。

## 前序证据与待测

对比 `9f338fe..b7a4f1a`，Player、CLI、项目格式、粒子模拟、夹具及锁文件的受查路径无差异。3D 渲染差异涉及测试和绘制事件取证，共享图形变更还包括 2D 逐粒子事件记录及 Android gfxstream SwiftShader／EGL 修复。沿用 `docs/test-records/task_7f6f6a1a.md` 的渲染、Player、Cook 和 P3D-06 原候选结论，复核 `editor/p3d-04.json`、`editor/p3d-04-cook.json`、`player/runs.json` 及 `p3d06-frozen/summary.json` SHA-256 均与前序回执一致。旧证据保留原候选归属，本次矩阵实测范围为 Release Editor 焦点回放。无失败用例，视觉复审由下游进行。
