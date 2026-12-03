# task_8caa8107 · P3D-04 播控与告警离屏补证

S2／S3 补证门禁两次退出 `1`，3 组通过 2 组。播控和 Texture 通过。点击预算告警能展开 Renderer、滚入 Max Alive 并画出粉色边框，实际键盘焦点未到该字段。该项需程序修复后复跑。

## 变更与指纹

- `crates/me-editor/src/headless_particles_3d.rs` 增加 `--workspace-replay`，在原 `--verify-particles-3d` 无头入口中生成独立报告。Git blob `058cde849d993926f6b4c715dc2290c63063533e`。
- `crates/me-editor/src/headless_particles_3d/ui.rs` 注册回放模块。Git blob `40daec48b3590afe973ef40c51f5e1bd73d0eed3`。
- `crates/me-editor/src/headless_particles_3d/ui/workspace_replay.rs` 复用 Editor 鼠标、键盘和固定步输入，使用完整工作区合成路径。Git blob `fd597b8bc052a09fcf4de948450504076c7b8471`。
- 冻结源码 `9f338fea88f18520c13092c9d43c9f2fcd86aa80`，源码树 `1c624f9b267fdf7d5f8326bdc653203febb7132e`，冻结 Editor SHA-256 `b48a4f7457bc9a772b0b2bdd2a69ad620c255c834a17d4dc9e789bb9686c0529`。
- 本单 Debug 在 `0177834b52aae41f63b5f046424c65e930d79533`（树 `4779a53785091b365e7629ffbfe02fa2a3ba0666`）叠加上述三个探针文件构建，Editor SHA-256 `8f35f1b7a9cef9382eb21c732ef697ac5bd0be251fb1cc93606a99bddf7afccb`。相关生产播控、Inspector、粒子模拟与夹具对冻结版相同。
- 复用 `assets/particles-3d/assets/scenes/FixedStep.mscene.ron` 中的 `MainCount`（稳定 ID 1010，Seed 7，固定步 1/60 秒）。原夹具树 `09aff9cfe8274dcd7a53c5f8a365744cd0076ed3`。冻结版与两次补证的输入 BLAKE3 逐项一致。双告警用原布局探针同一失效引用 `assets/textures/MissingQuadrants.png`，在内存中注入。

## 复现命令与退出码

在任务工作树根目录运行。Cargo 使用继承的共享 `target/`。以下两次补证的退出码均为 `1`，两次原门禁均为 `0`，Debug 构建退出 `0`。

```powershell
$proof = 'tmp/docs-artifacts/task_8caa8107'
& 'G:/work/github/MEgine/tmp/shared-release-candidates/9f338fe/me-editor.exe' --nographics --verify-particles-3d "$proof/frozen-9f338fe"
cargo build -q -p me-editor
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-particles-3d "$proof/debug-first" --workspace-replay
& $editor --nographics --verify-particles-3d "$proof/debug-replay" --workspace-replay
& $editor --nographics --verify-particles-3d "$proof/debug-original"
```

原门禁在冻结 Release 和本单 Debug 上均为 Editor 5/5、Game 6/6。补证使用 AMD Radeon RX 6800 XT、Vulkan、驱动 26.11.2。五张 PNG 均为 1120×1000 RGBA8，DPI 1，Scene 与 Inspector 各为 200 逻辑像素。全帧包含 Scene、Game、Hierarchy、Project、Inspector 和工具栏。两次补证五对解码后 RGBA8 帧逐像素一致。

| 实测用例 | 结果 | `debug-first/` 原始画面 |
| --- | --- | --- |
| 非循环自然结束 | 点击 Play 后正常固定步推进到 `Finished · F7 · 116.7 ms`，存量 0，累计丢弃 2。 | `finished-f7.png` |
| 停用 | 点击 Inspector 的 Enabled 开关后显示 `Unavailable · F0` 和停用原因，逐个点击播控与时间轴仍未发布模拟。 | `unavailable-f0.png` |
| 纹理定位 | F2 Alive 2/2、Dropped 1。双告警同步显示，点击 Texture 定位入口矩形 `[8,642,95,23]` 中心 `[55.5,653.5]`，展开 Renderer 并聚焦 Texture，Enter 打开其 Sprite 选择器。 | `dual-warning-texture.png` |
| 清空 Sprite | 点击选择器的 None，产生一笔事务，复位到 Ready F0。再次步进到 F2，预算告警重新出现，Scene 与 Inspector 的纹理告警均消失，Inspector 显示 `None (White Texture)`。 | `sprite-cleared-f2.png` |
| 预算定位 | 点击 Max Alive 定位入口矩形 `[8,616,108,23]` 中心 `[62,627.5]`，Renderer 展开，Max Alive 矩形 `[1012,893,100,24]` 可见且有粉色边框。Enter 后报告 `focused_input=None`、`numeric_field=null`，键盘激活失败。 | `dual-warning-max-alive.png` |

预算告警的生产入口在 `crates/me-editor/src/particle_preview_3d.rs:73`，通用定位路径设置滚动和边框。`crates/me-editor/src/inspector_particle_3d.rs:355` 的键盘路由读取 3D Inspector 的字段焦点。修复后使用同一回放复验，要求 Enter 激活 `Particle3DField_max_particles` 且门禁退出 `0`。

## 原始证据

共享目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_8caa8107/` 保存五张 PNG、JSON 和执行日志。`debug-first/p3d-04-workspace.json` 含点击矩形、字段矩形、状态、键盘结果和输入指纹，SHA-256 `b71c3e642a28c42cf1406a5563bc182f626c23e698415001ddf3dd82a5c8aead`。复跑报告为 `debug-replay/p3d-04-workspace.json`，SHA-256 `0186b488431d8f59c6e4620fcd73c66c977f47dc1995c548135bbfc97c8f3c2b`。`capture-integrity.json` 记录五张 PNG 指纹和逐像素对账，SHA-256 `6909b36d63364c10ec9e341d88bfb91fce27796d582c0385af5fa08e07acd1b6`。`debug-exits.json` 记录复跑进程退出码及复跑前后 Editor 指纹。

## 制作人签收与补验交接

制作人签收 `de82f88291f8b558c5a957b802dd20f2dbbb849a` 的 Finished／Unavailable、Texture 定位及清空引用。上节两份退出 `1` 的报告已复算 SHA-256，均与登记值一致。保留 `debug-first/` 和 `debug-replay/` 供修复前后对照。

本轮核对远端任务分支 `de82f88`、`rewrite/v2` 的 `0177834`、视觉复审分支 `42687be`，以及共享冻结候选目录。`p3d04-max-alive-focus` 的修复提交及修正候选尚未交付。当前生产代码仍走原 Max Alive 定位路径，最新视觉规格变更涉及 S2 的 Seeking 步号显示。修复后的 Debug 与共享 Release 门禁本轮均未执行。

修复合入后，在包含修复提交和 `de82f88` 探针的工作树复用原夹具。QA 在定向通过后冻结同源共享 Release Editor，再运行同一门禁。使用新的证据子目录，保留修复前报告。

```powershell
$proof = 'tmp/docs-artifacts/task_8caa8107'
cargo build -q -p me-editor
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-particles-3d "$proof/focus-fixed-debug" --workspace-replay
$LASTEXITCODE
# QA 将 $releaseEditor 指向已冻结的共享 Release Editor。
& $releaseEditor --nographics --verify-particles-3d "$proof/focus-fixed-release" --workspace-replay
$LASTEXITCODE
```

Debug 与 Release 均须退出 `0`、回放 3/3。重点核对 `groups.budget` 的 Enter 结果为 `focused_input=InspectorCanvas`、`numeric_field=Particle3DField_max_particles`，以及 `groups.texture` 的 Enter 仍打开 `Particle3DTexture` 选择器，清空后仍仅保留预算告警。QA 在放行 `task_7d98b273` 复审前，登记修复提交、冻结源码提交及树、Editor SHA-256、夹具输入指纹、完整命令、实际进程退出码和共享报告及五张 PNG 的路径。
