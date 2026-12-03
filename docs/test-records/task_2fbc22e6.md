# task_2fbc22e6 静态网格 LODGroup Release 补验

依据 `docs/designs/static-mesh-lod-group.md` §4～5 和 `docs/designs/static-mesh-lod-group-ue.md` §2～3，复验 LD-01／04／05 及受影响的作者首帧。验证使用既有 `scripts/verify-static-mesh-lod.py` 和 `assets/static-mesh-lod-group/`，提交范围为本任务记录。

## 固定候选

复用 `task_23766bd4` 的 Windows x64 Release，源码 `fff4dcbf4d6e621c54eaeca7e8b457111eb9f5b0`，树 `2be1793080f05f842a5e998e8917bc8212e48a24`。冻结清单的构建命令为 `cargo build --locked --offline --release --message-format=short -p me-editor -p me-player -p me-cli`，退出 `0`。构建前后源码状态和树一致，当前任务工作树与冻结树相同。本任务未发起 Release 编译。

| 主工作区相对路径 | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/fff4dcb/candidate.json` | `2d20526a24926c08fe65f5b41f7296ec32fed148f843fbc134de358358e19da2` |
| `tmp/shared-release-candidates/fff4dcb/me-editor.exe` | `101cf4189a78aac6e0d71e84186276e6dad1ae4974376e38622b4aaa14f12b74` |
| `tmp/shared-release-candidates/fff4dcb/me-player.exe` | `56a6db26dbaa8a2f5f9dbdac7852f11e3194464a1afb332209a6e044f68fb7dd` |
| `Cargo.toml` | `a4f7a6d79dbdc1f113e97ebab29dcfe0402ba95816ac249619cb5ce9cfeab574` |
| `Cargo.lock` | `f1fb6359d1d5cb4cdab41ee90ee44503d601c63fbef9291640d0a1a03de49801` |
| `assets/static-mesh-lod-group/camera-script.json` | `59def619474fa17526ecc19cd77b68fa6aaf6196a20b5e767cdf0590821f75a4` |
| `assets/static-mesh-lod-group/assets/meshes/CubeLOD0.glb` | `e2745d19a6c0398927b582b0f3dda5ff6657b5cc8d9aa6c43619a98c9d4b95d0` |
| `assets/static-mesh-lod-group/assets/meshes/CubeLOD1.glb` | `2f4bc2ecb228496f357a14c3126ca89e4b5459eb0e3385c24522f151782c635` |
| `assets/static-mesh-lod-group/assets/meshes/CubeLOD2.glb` | `fef9e15a5535ad6bb38bf6610490fb1896f3beee7d01d6eee77ba403f1c73247` |

`git -c 'http.https://github.com/.proxy=' ls-remote origin refs/heads/rewrite/v2` 确认集成分支为 `5651798143d9ef62e83795e64fdd50f03a7d99d6`，与主工作区一致。Git 原代理访问在 TLS 握手失败，通过单次命令覆盖代理后查询成功。两提交间 LOD 规格、验证驱动、夹具和锁文件差异检查退出 `0`。签收只适用于指定冻结提交。后来合入的粒子、归档格式及 Canvas 文本改动未纳入本单。

## 命令

在任务工作树执行。驱动以主工作区为原生进程工作目录，符合抓帧入口的输出目录约束。

```powershell
$root = 'G:/work/github/MEgine'
$proof = "$root/tmp/docs-artifacts/static-mesh-lod/task_2fbc22e6"
$candidate = "$root/tmp/shared-release-candidates/fff4dcb/candidate.json"
crew-build -- python -X utf8 -B "$proof/run-release-lod.py" $candidate $root
python -X utf8 -B scripts/test-verify-static-mesh-lod.py -q
$run = "$proof/fff4dcb/run-izjm1z58"
crew-build -- python -X utf8 -B "$proof/resume-release-lod.py" $root $run
python -X utf8 -B "$proof/audit-release-hud.py" $run
```

驱动自检 13 项通过，退出 `0`。预跑 `6794fa9` 的 Editor 因输出路径不在原生进程工作目录下，退出 `1`，未启动 Player。已在任务驱动校正原生进程工作目录，保留首次回执于 `tmp/docs-artifacts/static-mesh-lod/task_2fbc22e6/6794fa9/run-djgvkxo6/receipt.json`。

指定候选的 Editor 退出 `0`，保留同一捕获目录供后续核对。首轮 Python 驱动退出 `1`，原因是驱动还用任务工作树的旧夹具绝对路径，与原生清单使用的主工作区路径不一致。已统一驱动与原生入口的夹具根目录，复用已经生成的 Editor 回执和计划。首轮失败保留在 `fff4dcb/run-izjm1z58/receipt.json`。

续跑驱动、Player 和独立 HUD 审计均退出 `0`。上述 `run-release-lod.py` 现可在新目录完整复跑，续跑脚本仅用于复用首次 Editor 证据。`release-receipt.json` 的 `commands` 记录双端工作目录、完整参数、退出码和日志。Editor 使用 `--nographics --verify-static-mesh-lod`，Player 使用 `--headless-capture --frame-debug-capture` 并按正式入口默认回放至每个样本的末步。两端使用同一 `--static-mesh-lod-plan`。

## Editor 实测

| 验收项 | 实际提交和界面 |
| --- | --- |
| LD-01 | 同仿真帧正序 Game → Scene 和反序 Scene → Game，Game 请求及生效均为 LOD1、Forward／CSM 各 48 三角，Scene 请求及生效均为 LOD2、各 12 三角。同组两个视图绑定同一张工作区原帧。 |
| LD-04 | `800×400 → 400×400 → 800×400 → 零面积`，Forward `48 → 0 → 48 → 0`，CSM `48 → 48 → 48 → 0`。有效目标覆盖率 25%，请求／生效 LOD1。窄帧 HUD 显示 `Outside frustum`，恢复首帧恢复颜色 Draw，零面积无组 Draw 或冻结会话。 |
| LD-05 | 请求 LOD1 时，正常、粗级回退、细级回退、全不可用和恢复首帧的生效级依次为 `LOD1 → LOD2 → LOD0 → — → LOD1`。Forward／CSM 各为 `48 → 12 → 120 → 0 → 48`。深度 `16.01` 阈值剔除帧的请求及生效均为空，HUD 显示 `Culled by threshold`，Forward／CSM 均为 0。 |
| 作者对照 | 5 组原生操作通过。200 px Inspector 阈值轨道宽 184 px。参考球裁剪界外 0 像素，4 个滚轮探针均命中 Scene。 |

| 操作后的首次呈现 | 帧 | Inspector 和 Scene HUD 请求 → 生效 | Scene Forward／CSM | Game 请求／生效，Forward／CSM |
| --- | --- | --- | --- | --- |
| Auto | 6 | LOD2 → LOD2 | 12／12 | LOD1／LOD1，48／48 |
| 强制缺失 LOD0 | 9 | Forced LOD0 → LOD1 | 48／48 | LOD1／LOD1，48／48 |
| Cull | 12 | Preview Cull，— → — | 0／0 | LOD1／LOD1，48／48 |
| 回到 Auto | 16 | LOD2 → LOD2 | 12／12 | LOD1／LOD1，48／48 |

证据根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/static-mesh-lod/task_2fbc22e6/fff4dcb/run-izjm1z58/`。`plan.json` SHA-256 `12e7e6b8a44a0d55c57c63ae1b9d85af42f70420088d87d242202d2705729f3c`，`project-manifest.json` SHA-256 `eb1270d66133af1ec62a9adcfa273d5cca308a3bafdcaf6f1afd08e36daf1b45`。

- `editor-frames.json` SHA-256 `53115a310d1eaa4f9f432089c8ba902954fdd4144e6bcb0f36f891d6534558b0`。
- `ld-07-editor-report.json` SHA-256 `5abb9dc4dff4981e99c67b5a19988f779030157d294ef0bc6b233096d6f927c8`。
- 原 `task_b5ce1109` 的 `reconcile.py` 与 `editor-summary-rework/summary-rework.py` 对本次 Release 输出复跑均退出 `0`。`presentation-receipt.json` SHA-256 `4dbe4c1c5918d391af291f5e0e521c9d5ab2e5e69d52fcbd3934f8fb5cc18162`。`preview-summary-receipt.json` SHA-256 `00478b03224284b3603ecbca6d9e6763440b4ef8b84c7fa44c81f77bba0e672e`，逐帧索引内含 4 张 `editor-captures/ld-ue-01-*-workspace.png` 的 SHA-256。

## 双端结论与视觉交接

LD-01／04／05 双端各 14 个样本通过。Player 分别回放 LD-01 两种相机与两种顺序，逐目标选级及 Forward／CSM 与 Editor 一致。LD-04 与 LD-05 在 Player 复现上表全部三角数，包含宽目标与网格恢复首帧。两个宿主各 13 张有效帧的普通帧和冻结重放逐像素最大通道差均为 `0`，另各 1 个零面积样本确认无 Draw。每帧的正式编码索引和原因见两端原始报告及 Frame Debugger 样本。5 组原生作者回放共 314 步通过。此前两次驱动失败均保留，指定候选本单用例最终无失败。

| 证据根目录内路径 | SHA-256 |
| --- | --- |
| `release-receipt.json` | `cf34f3d96c1d989ddec99e9ccd92375bdf7bd42abebaafedf0b7c3a9beef4af` |
| `player/player-frames.json` | `2ec55952185dc778ca4678c9e70e5b49822182c0224b2b8f8d39e5956730c433` |
| `lod-hud-release-receipt.json` | `96270f26f73f8de536ebaa453ef1383a28d5434154de9a45973ca75c0b616335` |

交 `task_01d80a6e` 的 Editor 为 `G:/work/github/MEgine/tmp/shared-release-candidates/fff4dcb/me-editor.exe`。原帧目录为上述证据根目录下的 `editor-captures/`，按 `lod-hud-release-receipt.json` 的 `workspace_checks` 和 `first_preview_frames` 定位原帧和指纹。`ld-07-editor-report.json` 与 `ld-ue-01-*.png` 提供作者操作对照。视觉签收由该下游任务执行。本单覆盖 LD-01／04／05 和受影响的作者操作，完整 LD-01～07 与旧 3D 批次沿原验收任务记录。

已在主工作区写入下游交接清单 `tmp/docs-artifacts/static-mesh-lod/task_01d80a6e/handoff-task_2fbc22e6-fff4dcb.json`，SHA-256 `dd0df5897da25fc6178fa76c968993a65694475efb202542e971fa2d5c7095a9`。
