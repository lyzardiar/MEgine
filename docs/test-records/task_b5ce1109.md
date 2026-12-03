# task_b5ce1109 LODGroup 参考球与同帧 HUD

## 实现

- `crates/me-render/src/overlay.rs`、`crates/me-render/src/overlay_lod_reference.rs` 将参考球三条实线和中心十字绘制为有深色描边的屏幕像素笔画。线段先按相机近远平面裁切，仍用视口投影和 scissor 约束画面。辅助 Draw 保留独立的 Frame Debugger 标签。
- `crates/me-editor/src/lod_viewport.rs`、`crates/me-editor/src/compositor.rs`、`crates/me-editor/src/frame_debugger_view.rs` 使用同一视口计划显示 HUD 并避开投影中心。Scene HUD 保留一定透光度，球线经过面板边缘时仍可辨识。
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
cargo build --offline --locked -q -p me-editor --bin me-editor --message-format=short
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-static-mesh-lod "$proof/editor" --static-mesh-lod-plan "$proof/plan.json" --no-gpu-timestamps
python -X utf8 -B scripts/test-verify-static-mesh-lod.py -q
```

## 验证记录

- 计划生成退出 `0`，含 14 个目标样本。`plan.json` SHA-256 为 `a7c1648e0c60bd4d861f7f573bd6f409e9ca5fe807ebec5da6a49d684cb037d8`。
- 上游双端驱动的 13 项正反例均通过，退出 `0`。`git diff --check` 退出 `0`。
- 本次原生 Debug 定向运行的证据归档到主工作区 `tmp/docs-artifacts/static-mesh-lod/task_b5ce1109/`。正式同提交 Release 双端矩阵和视觉复核继续沿用上游批次安排。
