# task_b5ce1109 LODGroup 参考球与同帧 HUD

## 实现

- `crates/me-render/src/overlay.rs`、`crates/me-render/src/overlay_lod_reference.rs` 将参考球三条实线和中心十字绘制为有深色描边的屏幕像素笔画。线段先按相机近远平面裁切，仍用视口投影和 scissor 约束画面。辅助 Draw 保留独立的 Frame Debugger 标签。
- `crates/me-editor/src/lod_viewport.rs`、`crates/me-editor/src/compositor.rs`、`crates/me-editor/src/frame_debugger_view.rs` 使用同一视口计划显示 HUD。优先换角避开中心，四角均冲突时收窄面板，空间再受限时优先保留首行。Scene HUD 保留一定透光度供边缘相交处显示球线。
- `crates/me-editor/src/headless_frame_debugger/static_mesh_lod.rs` 及同名目录在现有计划中加入 `presentation` 定向采样。每个样本用同一仿真帧、视口 ID 和工作区矩形串联合成 PNG、目标 PNG、HUD 实画行和实际 Draw。LD-07 继续用真实编辑器输入，附上 200 px 阈值条、强制回退、手动 Cull、裁剪边缘、HUD 叠区和滚轮透传证据。

## 复跑

在当前工作树复用主工作区共享 `target/`。同一 Debug Editor 仅执行 LD-01、LD-04、LD-05 与既有 LD-07 作者回放。计划直接从项目跟踪的相机脚本及原双端驱动生成。

```powershell
$proof = 'tmp/docs-artifacts/static-mesh-lod/task_b5ce1109'
New-Item -ItemType Directory -Force $proof | Out-Null
@'
import json, runpy, sys
from pathlib import Path
driver = runpy.run_path('scripts/verify-static-mesh-lod.py')
fixture = driver['read_json'](Path('assets/static-mesh-lod-group/camera-script.json'))
rows = [row for row in driver['build_plan'](fixture)['frames']
        if row['case'] in ('LD-01', 'LD-04', 'LD-05') and row['archive'] == 'counting']
Path(sys.argv[1]).write_text(json.dumps({'schema_version': 1, 'presentation': True, 'samples': rows}, indent=2) + '\n', encoding='utf-8')
'@ | python -X utf8 -B - "$proof/plan.json"
cargo build --offline -q -p me-editor --bin me-editor --message-format=short
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-static-mesh-lod "$proof/editor-final" --static-mesh-lod-plan "$proof/plan.json" --no-gpu-timestamps
python -X utf8 -B scripts/test-verify-static-mesh-lod.py -q
```

## 验证记录

- 计划生成退出 `0`，含 14 个目标样本。`plan.json` SHA-256 为 `a7c1648e0c60bd4d861f7f573bd6f409e9ca5fe807ebec5da6a49d684cb037d8`。
- 上游双端驱动的 13 项正反例均通过，退出 `0`。`git diff --check` 退出 `0`。
- `377c584` 单包 Debug 构建退出 `0`。首次离屏回放生成 14 个计划样本，全部有效目标的末步冻结回放与原目标纹理相同，最大通道差 `0`。LD-01 双顺序保持 Scene `12`、Game `48` 三角。LD-04 Forward `48 → 0 → 48 → 0`、CSM `48 → 48 → 48 → 0`。LD-05 Forward `48 → 12 → 120 → 0 → 48 → 0`。
- 首次原生回放退出 `1`。LD-07 的 5 组作者回放中 4 组通过，强制缺失级的原目标纹理可辨识球线和十字，较高的 HUD 覆盖了合成帧的球心。已补正 HUD 的收窄和垂直避让，按同一计划复跑。首次原始证据在 `first-pass/`，`editor-frames.json` SHA-256 为 `520cc71d91cc9074e579ff79e3606f371ac588ec3fa284d64233864668295c7b`，`ld-07-editor-report.json` SHA-256 为 `883eb778a1a734fd0f3925a595058af27e23e9f8b29a525803591efc59f26950`。
- `ada3e4e` 单包 Debug 构建退出 `0`。强制缺失回退和手动 Cull 均实测 41 个工作区球线像素，十字两臂各 6 个可见像素，HUD 叠区各保留 5 个可辨识球线像素，四个滚轮探针均路由到 `scene_view`。边缘取样测得 8 个裁剪边缘像素、界外 0，HUD 叠区为 0。该步原同时要求叠区与边缘相交，导致进程退出 `1`。已按两类取样分别判定叠区与裁剪，复跑仍使用同一计划。原始证据在 `retest/`，`ld-07-editor-report.json` SHA-256 为 `7c8a43eabde7c6aa52f8e138e7fe6fb54453486a7a8ac7ea86325abc7a1b90fd`。
- 最终候选 `9112626d983870ba57b807d7ae817f3aeb30759f` 单包 Debug 构建、原生离屏回放和独立对账均退出 `0`。14 个目标样本、5 组 LD-07 作者回放通过，13 个有效目标的原纹理与末步冻结回放最大通道差均为 `0`。LD-01 正序和逆序各自共享同一组的仿真帧与工作区图像，两个视图的 Draw 一致。LD-04 与 LD-05 的实际索引三角数与首次 Draw 对账一致，窄目标 HUD 标注 `Outside frustum`。
- `880×640` 工作区中的 Inspector 正文宽 `200 px`，阈值轨道宽 `184 px` 且完整可见。默认分界偏移实测 `92 / 138 / 173 px`，首级改为 `60%` 后是 `74 / 138 / 173 px`。强制回退和手动 Cull 的工作区各检出 41 个未遮挡球线像素及 5 个 HUD 叠区球线像素，十字两臂各 6 个像素。额外边缘样本检出 8 个裁剪边缘像素，界外 0，十字两臂仍可辨。两态的 HUD 和十字共四个滚轮取样均命中 `scene_view`，相机距离从 `17.7778` 变为 `15.6444`。
- 原始证据在主工作区 `tmp/docs-artifacts/static-mesh-lod/task_b5ce1109/editor-final/`，包括 `editor-frames.json`、`ld-07-editor-report.json`、`editor-captures/`、阈值条 PNG 及 `presentation-receipt.json`。本次进程参数与退出码保存在任务根目录的 `editor-final-native.json`，可用 `python -X utf8 -B $proof/reconcile.py $proof/editor-final` 对账。最终回执 SHA-256 为 `347eec6fd1b6a553cb32b77205130d02102648367425ce2f8333d864c65da902`，Editor 二进制 SHA-256 为 `750a56321d6dedc59b9d11b59f8f0334ebbd9cea78228ade3095953df43b408f`。
- 正式同提交 Release 双端矩阵和视觉复核继续沿用上游批次安排。

## Inspector 首帧摘要返工

`editor-final/ld-ue-01-03-forced-missing.png` 和 `ld-ue-01-04-preview-cull.png` 保留作为错位复现。专项探针原先在 `render_frame_with_debugger` 发布本帧计划之前收集了 Inspector 的绘制数据。正式窗口与普通离屏抓图已有发布后刷新步骤。`crates/me-editor/src/compositor.rs`、`main.rs`、`headless.rs` 与 `headless_frame_debugger.rs` 统一复用该步骤，专项探针记录实际提交绘制的 UI 树，视口继续使用同一份已求解计划。

`crates/me-editor/src/headless_frame_debugger/static_mesh_lod/{input,lifecycle,presentation}.rs` 对 `Auto → 强制缺失级 → Cull → Auto` 的首个合成帧核对可见 Inspector 摘要、HUD 和实际 Draw。在 200 px Inspector 内预先布置可见的摘要区，真实作者输入的过程中记录呈现帧计数，排除中间补画。Game 每帧校验请求／生效 LOD1 且无预览覆盖。参考球、裁剪、透传、阈值条和 14 个原计划样本继续复跑，既有证据保留在 `editor-final/`。

沿用前节生成的 `plan.json`，构建和回放使用独立的 `editor-summary-rework/` 输出目录。

```powershell
$proof = 'tmp/docs-artifacts/static-mesh-lod/task_b5ce1109'
cargo build --offline --config 'profile.dev.package.me-script.debug=1' -q -p me-editor --bin me-editor --message-format=short
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-static-mesh-lod "$proof/editor-summary-rework" --static-mesh-lod-plan "$proof/plan.json" --no-gpu-timestamps
```

首轮普通 Debug 构建退出 `101`，共享依赖记录中的 `ScriptSlot` 缺少当前源码已有的 `execution_priority`，导致 `me-scene` 的 `E0560`／`E0609`。受管重试刷新该源码时间戳并使用上述局部 Debug 配置，保留共享 `target/`、依赖版本及源码内容。重试构建、原生离屏回放、原有 14 样本对账和四步首帧独立对账均退出 `0`，5 组作者用例全部通过。

| 切换后首次呈现 | 呈现帧 | Inspector／Scene HUD | Scene Forward／CSM | Game 请求／生效及 Forward／CSM |
| --- | --- | --- | --- | --- |
| Auto | `6` | `Requested LOD2`／`Effective LOD2` | `12／12` | `LOD1／LOD1`，`48／48` |
| 强制缺失 LOD0 | `9` | `Requested LOD0 · Forced`／`Effective LOD1` | `48／48` | `LOD1／LOD1`，`48／48` |
| Cull | `12` | `Preview: Cull`、`Requested —`／`Effective —` | `0／0` | `LOD1／LOD1`，`48／48` |
| 回到 Auto | `16` | `Requested LOD2`／`Effective LOD2` | `12／12` | `LOD1／LOD1`，`48／48` |

返工保留原 `editor-final/` 的 Draw、参考球、裁剪、输入透传与阈值条证据。两张原帧的 SHA-256 依次为 `ed2dad10f5a61085a6c8dddedc114d94d786560ddca74bbffc50feb0784cd6cd`、`3b53b52799b03c296e8ba5ed2e41b54cc33e20e8e63c6c1a966aee45d2840388`。本次复跑的目标报告 SHA-256 仍为 `71c59d0441743635d80cc686e82b6d3cb814a6687f05c04443c3d76a16176c57`，原有裁剪界外 `0` 像素、四个滚轮透传和轨道宽 `184 px` 均通过。

`05c3804cc5c073b2c1c073d5dbc47c0889d66c37` 的原帧、提交绘制的 Inspector 行、HUD、原目标纹理和 Draw 均归档到主工作区 `tmp/docs-artifacts/static-mesh-lod/task_b5ce1109/editor-summary-rework/`。四帧索引在 `preview-summary-receipt.json`，SHA-256 为 `fcc50ba0d686dc11950b7dcf8a1fb97aff7d8701cd974a956a706f66e4e04ee3`。同目录的 `editor-summary-rework-native.json` 保存参数、退出码和二进制指纹，`retry-summary.ps1`、`summary-rework.py` 及两次构建日志保留完整复跑入口。

正式 Release 验证由 `task_23766bd4` 与 `task_2fbc22e6` 共用冻结候选。
