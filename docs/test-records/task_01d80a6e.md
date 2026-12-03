# task_01d80a6e 静态网格 LODGroup 冻结 Editor 离屏走查

## 冻结 Release 视觉签收

Windows x64 Release **LD-01、LD-04、LD-05、LD-07 的 Editor 离屏视觉走查通过**。按功能规格 §3～5 和配套 UE 规格，用 QA 交接的同一冻结 Editor、夹具和 14 样本 `presentation` 计划重新抓帧。本次签收限于指定 Release Editor 和下表范围。Player 与双端 Draw 对照复用 `task_2fbc22e6` 已签收的同候选回执。

| 范围 | Release 实测结果 |
| --- | --- |
| LD-01 同帧双视口 | Game → Scene 和 Scene → Game 各自共享仿真帧 1 与一张工作区图。Game 33.33%、请求／生效 LOD1，Forward／CSM 各 48 三角。Scene 12.50%、请求／生效 LOD2，各 12 三角。合成图为 `000-LD-01-0-workspace.png`、`002-LD-01-1-workspace.png`。 |
| LD-04 等阈值、Resize 与颜色视锥 | `800×400 → 400×400 → 800×400 → 零面积`。前三帧 HUD 显示 `Coverage 25% = LOD1 threshold`，均请求并生效 LOD1。窄帧标明 `Forward: Outside frustum`，恢复宽度首帧标明 `In frustum`。Forward 为 `48 → 0 → 48 → 0`，CSM 为 `48 → 48 → 48 → 0`。零面积暂停且无冻结会话。合成图编号 `004–007`。 |
| LD-05 回退、恢复与自动剔除 | 请求 LOD1 时，HUD 可区分粗级 LOD2 回退、细级 LOD0 回退、全不可用及恢复首帧。深度 16.01 的合成原图明确显示 `Coverage 6.25% < LOD2 threshold`、`Requested —`、`Effective —` 和 `Culled by threshold`。Forward／CSM 各为 `48 → 12 → 120 → 0 → 48 → 0`。阈值剔除帧仍保留独立网格的 36 个 Forward 索引。合成图编号 `008–013`。 |
| LD-07 作者预览首帧 | `Auto → 强制缺失 LOD0 → Cull → Auto` 的首次呈现帧 `6/9/12/16`，Inspector 和 Scene HUD 逐行一致，Scene Forward／CSM 各为 `12/48/0/12`，Game 均为请求／生效 LOD1、各 48 三角。四张合成图的 SHA-256 与 QA 交接逐一相同。强制回退原图可直接辨认描边参考球、中心十字、`Fallback` 和缺失 ID 11。强制回退与手动 Cull 样本中，十字两臂各 6 个可辨像素，HUD 叠区各保留 5 个可辨球线像素。边缘样本界外 0 像素，HUD／十字处 4 个滚轮样本均进入 Scene。 |
| LD-07 200 px 输入与阈值条 | `880×640` 工作区，Inspector 正文裁剪 `[680,69,200,547]`。阈值、选成员、中心 XYZ、直径、重算、预览、新增和移除的中心输入均命中 `184×24 px` 操作区。阈值和新增按钮的边外点落到容器。184 px 阈值条从 `92/138/173 px` 更新为 `74/138/173 px`，对应首级从 50% 提交到 60%。5 组作者操作共 314 步通过，包含滚动、确认与 Undo、稳定缺失／重连、Play／Stop 及 Editor 重开。 |

### 候选与原件

冻结提交 `fff4dcbf4d6e621c54eaeca7e8b457111eb9f5b0`，树 `2be1793080f05f842a5e998e8917bc8212e48a24`，共享构建退出 `0`。Git 祖先检查确认候选同时包含 LOD 修复合入 `d924e22` 与 `task_99f8ad95` 合入 `4bb9aa8`。清单的构建前后源码一致，三份二进制文件大小及 SHA-256 均符合清单。当前工作树与候选的 LOD 验证驱动、夹具及 Cargo 清单／锁文件无差异。原生工作目录内的 LOD 夹具逐文件与任务工作树核验一致。

| 主工作区相对路径或文件 | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/fff4dcb/candidate.json` | `2d20526a24926c08fe65f5b41f7296ec32fed148f843fbc134de358358e19da2` |
| `tmp/shared-release-candidates/fff4dcb/me-editor.exe` | `101cf4189a78aac6e0d71e84186276e6dad1ae4974376e38622b4aaa14f12b74` |
| `tmp/shared-release-candidates/fff4dcb/me-player.exe` | `56a6db26dbaa8a2f5f9dbdac7852f11e3194464a1afb332209a6e044f68fb7dd` |
| `assets/static-mesh-lod-group/camera-script.json` | `59def619474fa17526ecc19cd77b68fa6aaf6196a20b5e767cdf0590821f75a4` |
| QA `plan.json` | `12e7e6b8a44a0d55c57c63ae1b9d85af42f70420088d87d242202d2705729f3c` |
| 本轮 `editor-run.json` | `1ae1cd53c4024c506827230ce33112787f88db24c5ed5f8e0fc1fcbf8421c0a0` |
| 本轮 `editor-frames.json` | `53115a310d1eaa4f9f432089c8ba902954fdd4144e6bcb0f36f891d6534558b0` |
| 本轮 `ld-07-editor-report.json` | `f3d6959a38bd0b4b8a34c30a518777950a5bbc85f19d51a6a67fc2f5f5da70ed` |
| 本轮 `presentation-receipt.json` | `7e9a35a759a4e6e954faead7cd0d257102a3f2baa13381775195701c9433ed78` |
| 本轮 `preview-summary-receipt.json` | `b9e5ea31bca5d84585d8bd014e69c71d9f3b950f75f4b23347e20ebd14cb83af` |
| 本轮 `visual-review-audit.json` | `3347999c29ae9531ca712f02424ebe5875417f7dd6d2483d4ea7c585dab2cde4` |

本轮原件在 `tmp/docs-artifacts/static-mesh-lod/task_01d80a6e/release-fff4dcb/`。在 `editor-captures/` 查阅同帧合成 PNG、普通目标图与冻结回放图。人工抽检 `ld-ue-01-forced-missing-workspace.png` 与 `013-LD-05-5-workspace.png`。阈值条编辑前后原帧为目录根下的 `ld-ue-01-00-threshold-bar.png` 和 `ld-ue-01-00-threshold-bar-edited.png`。QA 来源见 `tmp/docs-artifacts/static-mesh-lod/task_01d80a6e/handoff-task_2fbc22e6-fff4dcb.json`。本轮逐帧 Draw 报告与 QA 原报告 SHA-256 一致，13 对普通／冻结目标图的最大通道差均为 0。

### 离屏复跑

命令从任务工作树执行。原生进程的工作目录按 QA 交接指向主工作区，用新输出目录保留已签收原件。冻结 Editor、画面与参考球对账、首帧摘要对账、实际索引与命中区审计分别退出 `0`。

```powershell
$root = 'G:/work/github/MEgine'
$lod = "$root/tmp/docs-artifacts/static-mesh-lod"
$proof = "$lod/task_b5ce1109"
$handoff = Get-Content "$lod/task_01d80a6e/handoff-task_2fbc22e6-fff4dcb.json" -Raw | ConvertFrom-Json
$plan = Join-Path (Split-Path $handoff.report) 'plan.json'
$out = 'tmp/docs-artifacts/static-mesh-lod/task_01d80a6e/release-fff4dcb-replay'
if (Test-Path "$root/$out") { throw '请使用新输出目录' }
foreach ($item in @(@{path=$handoff.candidate; sha256=$handoff.candidate_sha256}, $handoff.editor)) {
    if ((Get-FileHash -LiteralPath $item.path).Hash -ne $item.sha256) { throw "指纹不符 $($item.path)" }
}
if ((Get-FileHash -LiteralPath $plan).Hash -ne '12e7e6b8a44a0d55c57c63ae1b9d85af42f70420088d87d242202d2705729f3c') { throw '计划指纹不符' }
New-Item -ItemType Directory -Path "$root/$out" -Force | Out-Null
$run = Start-Process -FilePath $handoff.editor.path -WorkingDirectory $root -ArgumentList '--nographics','--verify-static-mesh-lod',$out,'--static-mesh-lod-plan',$plan,'--no-gpu-timestamps' -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput "$root/$out/editor.log" -RedirectStandardError "$root/$out/editor-error.log"
if ($run.ExitCode -ne 0) { throw "Editor 回放退出 $($run.ExitCode)" }
python -X utf8 -B "$proof/reconcile.py" "$root/$out"
if ($LASTEXITCODE) { throw "画面与 Draw 对账失败 $LASTEXITCODE" }
python -X utf8 -B "$proof/editor-summary-rework/summary-rework.py" "$root/$out"
if ($LASTEXITCODE) { throw "首帧摘要对账失败 $LASTEXITCODE" }
python -X utf8 -B "$lod/task_01d80a6e/audit-presentation.py" "$root/$out" "$root/$out/visual-review-audit.json"
if ($LASTEXITCODE) { throw "实际索引与命中区审计失败 $LASTEXITCODE" }
```

## 修复后的 Debug 复审

Debug 用于定位场景。原件在主工作区 `tmp/docs-artifacts/static-mesh-lod/task_b5ce1109/editor-summary-rework/`，源码 `05c3804cc5c073b2c1c073d5dbc47c0889d66c37`，原生回放和三项对账均退出 `0`。首帧回执 `preview-summary-receipt.json` SHA-256 为 `fcc50ba0d686dc11950b7dcf8a1fb97aff7d8701cd974a956a706f66e4e04ee3`。

## 首轮判定（修复前）

200 px 作者操作、同帧双视图反馈、强制缺失级回退与手动 Cull 通过。参考球及中心十字已绘制，识别度需整改。LD-04 与 LD-05 的 Draw 数值由取证补单的 Debug 原件复核通过。两项的 Release 合成 HUD 和实际 Draw 同帧证据缺失，整体 Release 视觉门禁未通过。

| 规格 | 实测与证据 |
| --- | --- |
| §3、LD-07 · 200 px Inspector | `880×640` 工作区，Inspector 正文裁剪为 `[680,69,200,547]`。阈值、选成员、球心 XYZ、直径、重算、新增及预览记录到 `184×24` 原生点击区，滚动后的命中仍正确。通过实际输入覆盖增删级、Tab／Shift+Tab、边外点、1／8 级禁用、极小阈值不可追加和 Play／Pause 只读。有效确认各一笔 Undo，取消、非法、同值、查看及预览零笔。作者报告 5 组、301 步，退出 0。 |
| §3 · 阈值 | 184 px 阈值轨道按 `100% → 0%` 排列。默认三条边界距左 `92/138/173 px`，提交 LOD0 为 60% 后为 `74/138/173 px`，增删级撤销恢复 `92/138/173 px`。点击轨道中心命中展示容器且作者状态无变化。此项取自冻结候选的布局矩形和实际输入报告。正好 25% 的 LOD1 选级由 Debug LD-04 数据复核，Release 的等阈值 HUD 缺帧。 |
| LD-01 · 同帧双视图 | Release 作者报告 `ld-ue-01-auto` 的同一合成样本 5 记录 Scene 12.50%、LOD2，Game 33.33%、LOD1。对应冻结 RON 的 Forward 与主光分别各 12／48 三角。Debug 普通和冻结报告 `000–003` 同样留有各 36／144 索引、同帧 ID 及反转视图顺序。Release 尚缺正式逐帧普通 Draw 和逆序对照。 |
| LD-07 · Scene Preview、引用与恢复 | 合成样本 5／17／25／32 的 Scene 为 `Auto → Forced LOD0 → Cull → Auto`，生效为 `LOD2 → LOD1 → — → LOD2`。样本 17 的 Scene HUD 显示 `Fallback` 与 `LOD0 member missing · ID 11`，样本 25 显示 `Preview: Cull` 与 `Forward: No selected level`。两张原图中 Game 均显示 `Requested LOD1 / Effective LOD1`。冻结 RON 的 Scene Forward／主光各为 `12 → 48 → 0 → 12`，Game 各为 48。稳定 ID 同名复建仍缺失，Undo 重连。作者探针的 RON／新 BIN 重开与 Stop 恢复通过。 |
| LD-04 · Resize 与视锥 | Debug 报告 `021–023` 中 `800×400 → 400×400 → 800×400` 都为 25%、请求／生效 LOD1。普通与冻结的 Forward 为 `48 → 0 → 48`，CSM 始终 48；零面积暂停、无 Draw。Release 缺 `Outside frustum`、等阈值提示、球界裁剪及恢复首帧的合成图和同帧计数。 |
| LD-05 · 资源回退与阈值剔除 | Debug 报告 `025–030` 中，深度 3 请求保持 LOD1，生效为 `LOD1 → LOD2 → LOD0 → — → LOD1`，普通与冻结 Forward／CSM 各为 `48 → 12 → 120 → 0 → 48`。深度 16.01 时覆盖率约 6.2461%，状态为 `CulledByThreshold`，Forward 与 CSM 均为 0。Release 作者图可辨手动回退和手动 Cull。资源回退、恢复与自动阈值剔除尚缺对应的 Release 合成图和同帧计数。 |

## 整改与复跑

1. **参考球识别度**。在 `crates/me-render/src/overlay.rs` 的 `emit_lod_reference` 检查球线与中心十字经过线稿混合后的颜色。两张候选图都可在 Scene 中心定位到圈和十字，但正常浏览时细线容易混入灰底。原始 Cull PNG 的 `(414,233)` 线像素为 RGB `(37,76,90)`，同一行的空白 `(407,233)` 为 `(52,50,51)`。提高球线与中心标记对场景底色的辨识度，保留投影视锥裁剪、圈与十字的细线形态及指针透传。用下方命令复抓强制缺失和 Cull，确认两态都易于定位球与中心。
2. **冻结候选缺少逐帧入口**。QA 共享的 `c9ed044` 与早期 `ac50294` 均早于集成提交 `191ef35`。在 `c9ed044` 传入 `--static-mesh-lod-plan`，进程退出 0，生成作者报告及七张作者 PNG，缺 `editor-frames.json` 和 `project-manifest.json`。该提交的 `crates/me-editor/src/headless_frame_debugger/static_mesh_lod.rs::run_if_requested` 只解析作者入口。共享验证单需冻结包含 `191ef35` 和视觉整改的同源 Windows x64 Release Editor／Player，使用完整驱动复验。
3. **逐帧样本缺少合成 HUD 画面**。取证补单的 `crates/me-editor/src/headless_frame_debugger/static_mesh_lod/frames.rs::capture_frame` 通过 `viewport_color` 保存目标纹理。HUD 在 `crates/me-editor/src/compositor.rs` 的最终合成阶段绘制。保留目标纹理及其冻结像素对账，另存同一合成样本的工作区画面或裁剪 HUD，并关联模拟帧、目标和实际 Draw。补齐 LD-01 的常规和逆序同帧，LD-04 的窄目标和宽目标恢复，LD-05 的缺失、全不可用、恢复首帧及自动剔除。补一张正文滚至阈值条的 200 px 合成图，可和既有命中矩形直接对账。

复现旧候选的作者通过与逐帧缺件。以下命令在任务工作树运行，复用冻结程序及 QA 的同一计划。

```powershell
$shared = 'G:/work/github/MEgine/tmp/docs-artifacts'
$candidate = Get-Content "$shared/static-mesh-lod-group/task_8737babd/release-c9ed044/candidate.json" -Raw | ConvertFrom-Json
$plan = "$shared/static-mesh-lod/task_53d55103/replay/qa-plan.json"
$out = 'tmp/docs-artifacts/static-mesh-lod/task_01d80a6e/repro'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$run = Start-Process -FilePath $candidate.artifacts.'me-editor'.path -ArgumentList '--nographics','--verify-static-mesh-lod',$out,'--static-mesh-lod-plan',$plan,'--no-gpu-timestamps' -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput "$out/editor.log" -RedirectStandardError "$out/editor-error.log"
$run.ExitCode
Test-Path "$out/ld-07-editor-report.json","$out/editor-frames.json","$out/project-manifest.json"
```

更新候选与抓帧入口后，从同一集成工作树复跑。

```powershell
crew-build -- python -B scripts/verify-static-mesh-lod.py --editor <Editor.exe> --player <Player.exe> --candidate <candidate.json> --output tmp/docs-artifacts/static-mesh-lod/task_01d80a6e/release
```

## 指纹与检查范围

- 实测候选为 `c9ed04447f2ac1ee03748e9bb09f2f407241d268`，Windows x64 Release。QA 清单路径 `tmp/docs-artifacts/static-mesh-lod-group/task_8737babd/release-c9ed044/candidate.json`，SHA-256 `b2fc5685e45deb1562b0f605a8e0650db4c2de76eb91349e9d0b57b93d854b41`。Editor SHA-256 `81bb818b4b8c55eb07909079c0abacbeb972cc8c390750b3e3d9b01d1e2da3be`，本轮只执行 Editor。清单内双端文件与 16 项夹具指纹均核验一致。夹具 `assets/static-mesh-lod-group/camera-script.json` 的 SHA-256 为 `59def619474fa17526ecc19cd77b68fa6aaf6196a20b5e767cdf0590821f75a4`。
- Release 原件归档在主工作区 `tmp/docs-artifacts/static-mesh-lod/task_01d80a6e/plan-probe-c9ed044/`，复制的 23 个文件逐一核对 SHA-256。两张抽检图原件均为 `880×640`，分别 129640 和 124577 字节。

| 原件 | SHA-256 |
| --- | --- |
| `run.json` | `d09181f70c7692f75887a432f7fb973de778afd954c61d324cbde7886f197756` |
| `ld-07-editor-report.json` | `8ca8d32de3aafa2aa3be6a81b0524b8ae38bce0fecf28bc1bfef6b4338b74f71` |
| `ld-ue-01-03-forced-missing.png` | `fa1656d26664d03a8e246683a387f4ea27b2357cedcfc555e2a8b226e75cf719` |
| `ld-ue-01-04-preview-cull.png` | `28880807e8166d0b7db7df9be2807d32e9cca3cca17314cfd74a957f5f6eae50` |
| `review-validation.log` | `bbeaa28ce2ea9c2f6fe57eccfc8526941014d98377ef6ec28177471816e3aebbc` |

- 使用 `scripts/verify-static-mesh-lod.py` 的作者、夹具和 Editor Draw 校验函数复核，退出 0。为读取归档 Debug 原件，仅在内存把项目清单的旧档根映射到本工作树同指纹的夹具。复核的 Debug 报告为主工作区 `tmp/docs-artifacts/static-mesh-lod/task_53d55103/replay/editor-frames.json`，SHA-256 `2d6864a0a43b1fb1271e1713365b70cde4d1e82849e89afb654661df0bb9b3dd`。64 目标样本、1 次零面积暂停、27 次等值重开均通过逐帧核验。
- 查阅 `docs/designs/static-mesh-lod-group.md`、`docs/designs/static-mesh-lod-group-ue.md`，核对 `crates/me-editor/src/inspector_lod_group.rs`、`lod_viewport.rs`、`compositor.rs`、作者与逐帧探针，以及 `crates/me-render/src/overlay.rs`。本单提交走查记录。新 Release 双端验证与上述视觉整改由共享验证单及程序补齐。
