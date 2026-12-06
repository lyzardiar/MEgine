# subtask_f2289c93 空间音频 Release 定向验收

候选 `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e`，Release x86_64-pc-windows-msvc，Editor SHA-256 `fb5ee70bbca45d143bc2c8e0ea2cd2fc789049a3b10f75f43e270b4ee8363288`，与候选清单一致。当前工作树相对候选的 crates、Cargo.lock、Cargo.toml、.cargo、assets/spatial-audio-mvp 差异检查退出 0。未重新构建。

复现（在当前工作树执行，四项退出码均为 0）：

```powershell
$bin = 'G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/me-editor.exe'
$out = 'tmp/docs-artifacts/spatial-audio/task_f2289c93'
New-Item -ItemType Directory -Force $out | Out-Null
& $bin --nographics --verify-spatial-audio "$out/visual.json" --spatial-visual-fixes
foreach ($view in @('conflict','narrow','game')) { & $bin --nographics --capture-spatial-audio "$out/$view.png" --spatial-view $view }
```

- F02 / P04：通过。200 px 冲突胜出与被遮蔽标题包含 Tier 0 和 2 个活动监听器完整信息；conflict 抓帧验证 128 个字形。
- F03 / P12：通过。880×640、200 px Inspector，布局探针通过；恢复按钮 170×24 px，Loop 184×24 px，最小记录热区 24×24 px，输入焦点屏蔽快捷键；narrow 抓帧验证 28 个字形及胶囊完整性、避免与手柄和端点重叠。
- P07：通过。内外手柄与胶囊位置检查通过，外圈拖至 30，内圈拖至 25 时外圈联动 25.01；Esc 撤销栈增量 0，松手增量 1，一次撤销恢复 2／22；默认 Game 音频 Gizmo 节点 0。

原始 PNG、JSON、各命令日志及 SHA-256 清单位主工作区 `tmp/docs-artifacts/spatial-audio/task_ba3586e2/editor/`。日志中 Windows 字体 mstmc.ttf 解析告警未导致命令或字形校验失败。Game 抓帧本身不执行字形校验；零 Gizmo 来自 visual.json 的节点探针。未执行 Player 验收，属于其他分项。
