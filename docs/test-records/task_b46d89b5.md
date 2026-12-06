# task_b46d89b5 空间音频窄栏与 Scene 读数

覆盖 `spatial-audio-authoring-ue.md` §5.3 的 SAAU-04、07、12。工作树中的 `assets/spatial-audio-mvp/` 与 `98757a0` 的对应目录逐文件无差异（`git diff --exit-code 98757a0 -- assets/spatial-audio-mvp` 退出 0）。

## 变更范围

- `crates/me-editor/src/inspector_audio_spatial.rs`、`crates/me-editor/src/audio_importer_ui.rs`：冲突标题按实际绘制的 11 px 半粗体折行。
- `crates/me-editor/src/inspector_audio.rs`：窄栏独立显示 Loop 与 Custom Loop Region，宽栏为 Loop 按字宽分配空间。
- `crates/me-editor/src/audio_scene_gizmos.rs`：连线胶囊以中点为锚，保留完整读数宽度，避开手柄命中区和连线两端图标。
- `crates/me-editor/src/headless_spatial_audio.rs`、`crates/me-editor/src/headless_spatial_audio/{ui,visual,capture}.rs`：增加定向探针和离屏字形校验。

## 执行命令

```powershell
$out = 'tmp/docs-artifacts/spatial-audio/task_b46d89b5'
cargo check --locked --offline -p me-editor --message-format=short
cargo run -q --locked --offline -p me-editor --bin me-editor -- --nographics --verify-spatial-audio "$out/visual.json" --spatial-visual-fixes
$bin = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
foreach ($view in @('conflict','narrow')) {
    & $bin --nographics --capture-spatial-audio "$out/$view.png" --spatial-view $view
}
python scripts/check-arch.py
git diff --check
```

## 对照输入

原图位于主工作区 `tmp/docs-artifacts/spatial-audio/task_084039e8/`，均为 880×640。

| 文件 | SHA-256 |
| --- | --- |
| `conflict.png` | `140364aed83def619b9e1d992fac9417743fcfa90642c03c8d318074341f7649` |
| `narrow.png` | `96d6809f390b1377e9e853d9fac0b1834755c09ad5af4bac67a3363ee5a7bfb6` |

## 快速检查结果

- `cargo check --locked --offline -p me-editor --message-format=short` 退出 0，使用主工作区共享 Debug 缓存。保留既有依赖、导入和死代码告警。
- `python scripts/check-arch.py` 和 `git diff --check` 均退出 0。架构检查有 45 条既有软上限告警，涉及 0 个本次变更文件。
- 定向探针退出 0，SAAU-04、07、12 均通过。200 px Inspector 中四个恢复按钮均为 170×24 px，Loop 为 184×24 px。冲突胜出和被遮蔽标题均保留 Tier 0 和 2 个活动监听器的完整信息。四个恢复动作均通过事件入口实际点击，选择动作新增 0 笔事务，其余动作各提交 1 笔且可单步撤销。
- Scene 胶囊与手柄热区无重叠，拖动外圈至 30.0 u，拖动内圈至 25.0 u 时外圈耦合到 25.01 u。Esc 新增 0 笔事务，鼠标释放新增 1 笔，单次撤销恢复 2.0／22.0 u。Game 的空间音频辅助图形节点数为 0，探针临时场景目录已清理。
- 两个抓帧命令均退出 0。冲突帧 128 个目标字形，窄栏帧 28 个目标字形，与完整字形的图集区域逐个相符，绘制矩形均在裁切框内。原尺寸对照中，冲突帧变化 850 像素，窄栏帧变化 13,188 像素。

## 离屏证据

以下文件及 `editor.log`、`conflict.log`、`narrow.log` 位于主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/spatial-audio/task_b46d89b5/`。与任务工作树产物逐文件核对 SHA-256，检查退出 0。

| 文件 | SHA-256 |
| --- | --- |
| `visual.json` | `69b3d0f1ce9727bb37755696a38c1041a552e32509268bab0606a85aa84b89ad` |
| `conflict.png` | `f78b0e056929c4e16971bc4848a7701efe4c0254996ad700b47dcc62ab5a2e0c` |
| `narrow.png` | `d6774d80496b49691f05c2f289c7e1f55a9bd321f1992019b1024bdfb3b20396` |

## 待批次验证

视觉节点核对两张原尺寸帧。QA 在合入后的共享 Release 复跑定向探针，验收 Scene／Game 与 Player 的集成行为。风险集中在其他相机角度导致多个手柄与图标聚集，以及不同 DPI 下 Inspector 的屏幕像素映射。
