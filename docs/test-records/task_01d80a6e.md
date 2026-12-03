# task_01d80a6e 静态网格 LODGroup 冻结 Editor 离屏走查

## 返工复审

修复后的 **Debug 离屏走查通过，Windows x64 Release 复验未执行**。本工作树含 `d924e221e6da1c5a388b91d1df7e7bc0e4521b4e`，参考球、同帧 HUD 和 Inspector 首帧摘要修复均已合入。LOD 专项 QA 清单 `ac50294`、`c9ed044` 均早于修复。复审时共享候选目录中含修复的 `16b8845` 只有构建日志，未生成冻结清单与双端产物。请 `task_23766bd4`／`task_2fbc22e6` 交接包含上述合入提交的 Windows x64 Release `ld-candidate`，附源码提交、实际构建退出码、冻结二进制和 SHA-256、夹具指纹。交接后直接执行下方离屏复跑。

| 范围 | 修复后 Debug 复审结果 |
| --- | --- |
| LD-01 同帧双视口 | 正序和逆序分别共享同一仿真帧与合成图。Scene `12.50%`、LOD2，Forward／CSM 各 `12`。Game `33.33%`、LOD1，各 `48`。 |
| LD-04 等阈值、Resize 与视锥 | `25% = LOD1 threshold` 可在合成 HUD 对账。窄目标标为 `Outside frustum`，恢复宽目标首帧回到 `In frustum`。实际 Forward `48 → 0 → 48 → 0`、CSM `48 → 48 → 48 → 0`，末项是零面积暂停。 |
| LD-05 缺失、恢复、自动剔除 | 合成 HUD 表明 LOD1 资源缺失、粗／细级回退、全不可用与阈值剔除。普通和冻结实际索引对账，Forward／CSM 各 `48 → 12 → 120 → 0 → 48 → 0`，恢复首帧有效 LOD1，末帧 `Culled by threshold`。 |
| LD-07 同帧画面 | 抽检 `ld-ue-01-03-forced-missing.png` 和 `ld-ue-01-04-preview-cull.png` 原图。两帧的蓝色描边参考球与中心十字在 Scene 底色上可辨，强制 LOD0 回退 LOD1 及 Missing ID 11 可读，Cull 帧可读且无生效级。帧 `6/9/12/16` 的 Inspector 与 Scene HUD 同步，Scene Forward／CSM 各 `12/48/0/12`，Game 四帧各 `48`。边缘裁剪界外 `0` 像素，HUD 与十字处四个滚轮样本均命中 Scene。 |
| LD-07 200 px 实际输入 | `880×640` 工作区，正文剪裁 `[680,69,200,547]`。阈值、成员选择、中心 XYZ、直径、重算和预览的 8 个实际命中区均为 `184×24 px`。阈值条宽 `184 px`，首级确认从 50% 改为 60% 后第一边界从距左 `92 px` 移至 `74 px`，其余两界保持 `138/173 px`。原生作者探针 5 组通过。 |

Debug 原件在主工作区 `tmp/docs-artifacts/static-mesh-lod/task_b5ce1109/editor-summary-rework/`。来源修复 `05c3804cc5c073b2c1c073d5dbc47c0889d66c37`，原生回放退出 `0`，Editor SHA-256 `75a5617687c8f5fb28c6cd4ee6fc32874ac2eac67867703f995d72cebe690712`。本次从任务工作树复跑该任务的 `reconcile.py`、`summary-rework.py`，以及本任务 `rework/audit-presentation.py` 的 Draw、RGBA 和命中检查，三项退出均为 `0`。14 个合成样本、13 对普通／冻结目标图逐像素一致。`editor-frames.json` SHA-256 `71c59d0441743635d80cc686e82b6d3cb814a6687f05c04443c3d76a16176c57`，`ld-07-editor-report.json` SHA-256 `baea5db0b0c61ce2dce95516619a53f199c812a9fa23d5427b9d97b06389b33a`，`preview-summary-receipt.json` SHA-256 `fcc50ba0d686dc11950b7dcf8a1fb97aff7d8701cd974a956a706f66e4e04ee3`。

### Release 复跑

以下命令在本任务工作树执行。`$candidatePath` 取共享验证单实际交接的 `ld-candidate` 清单，示例使用 LD 专项 QA 清单结构。计划 SHA-256 为 `a7c1648e0c60bd4d861f7f573bd6f409e9ca5fe807ebec5da6a49d684cb037d8`，夹具 `assets/static-mesh-lod-group/camera-script.json` SHA-256 为 `59def619474fa17526ecc19cd77b68fa6aaf6196a20b5e767cdf0590821f75a4`。

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/static-mesh-lod/task_b5ce1109'
$candidatePath = '<ld-candidate 清单路径>'
$candidate = Get-Content $candidatePath -Raw | ConvertFrom-Json
$plan = "$proof/plan.json"
$out = 'tmp/docs-artifacts/static-mesh-lod/task_01d80a6e/release-presentation'
git merge-base --is-ancestor d924e221e6da1c5a388b91d1df7e7bc0e4521b4e $candidate.source.commit
if ($LASTEXITCODE -ne 0 -or $candidate.configuration.profile -ne 'release' -or $candidate.configuration.target -ne 'x86_64-pc-windows-msvc' -or $candidate.build_exit -ne 0) { throw '候选来源或构建配置不符' }
foreach ($role in 'me-editor','me-player') {
    $entry = $candidate.artifacts.$role
    if ((Get-FileHash -LiteralPath $entry.path).Hash -ne $entry.sha256) { throw "候选指纹不符 $role" }
}
Get-FileHash -LiteralPath $candidatePath,$plan,'assets/static-mesh-lod-group/camera-script.json'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$editor = $candidate.artifacts.'me-editor'.path
$run = Start-Process -FilePath $editor -ArgumentList '--nographics','--verify-static-mesh-lod',$out,'--static-mesh-lod-plan',$plan,'--no-gpu-timestamps' -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput "$out/editor.log" -RedirectStandardError "$out/editor-error.log"
$run.ExitCode
if ($run.ExitCode -ne 0) { throw "Editor 回放退出 $($run.ExitCode)" }
python -X utf8 -B "$proof/reconcile.py" $out
if ($LASTEXITCODE -ne 0) { throw "画面、参考球或 Draw 对账失败 $LASTEXITCODE" }
python -X utf8 -B "$proof/editor-summary-rework/summary-rework.py" $out
if ($LASTEXITCODE -ne 0) { throw "首帧摘要对账失败 $LASTEXITCODE" }
```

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
