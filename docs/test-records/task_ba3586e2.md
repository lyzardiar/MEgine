# task_ba3586e2 空间音频共享 Release 补验

候选 `9c71bae4687ca0954293a705434e6231301cb437`，tree `e5dddc4ddc38fa258d5a4509ebd53e1fc694be3c`，含修复 `f190fef8045c64fc15e8909f3b6b727aff2d31c3`；旧候选 `a00cbf1` 虽含该修复，但与当前集成源码不同。`assets/spatial-audio-mvp` 与 `98757a0` 无差异（git diff 退出 0）。Windows x86_64 MSVC，复用共享 target；`cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short` 退出 0。构建日志 `G:/work/github/MEgine/tmp/ba3586e2-build.log`。清单 `G:/work/github/MEgine/tmp/shared-release-candidates/9c71bae/candidate.json`，SHA-256 `5768ee5640d989787b02f12b5e96796c7d0eb65e26b774142d827d38f8f3f20d`。

| 文件 | SHA-256 |
| --- | --- |
| me-editor.exe | b5a53381706622d8612c79db6a94a489e2c000604dacf237bd0b626f72fc1526 |
| me-player.exe | 714d87ba9aef383c4c48e5290ae1b13490ff7b903604872116cc9f25be91fdc0 |
| me-cli.exe | 6a11b2e03e45eb9e3ea576f834cc319222376ffb5a59b08ab6e0c2a1caf838db |

定向探针、conflict/narrow/scene/game 四次离屏抓帧均退出 0。F02/P04 冲突标题及 200 px 栏布局通过，conflict 验证 128 个字形；F03/P12 窄栏文字、热区及几何布局通过，narrow 验证 28 个字形。P07 手柄事务通过：拖动撤销增量 1、Escape 增量 0、恢复初值；Game 音频 Gizmo 节点为 0。完整 Editor 探针 12 通过、0 失败。SP-01～05 与 standby 共 24 步，Player 与 WAV、独立真值和监听器／语音轨迹一致，最大误差 4.510307e-7（阈值 1.5e-3），各进程退出 0。视觉主观复审交 task_61c5d63f，使用本候选和同目录图片。

Player 图像抓帧退出 0，但该场景报告 draws=0，因此不足以证明非空 Player 场景无 Gizmo；此项未充分验证，需用有实际绘制的夹具补测。无声称该项通过。Player 抓帧使用 `--headless-capture`，不可同时传 `--nographics`（首次尝试退出 1，提示 `--nographics requires --out DIR`）。

复现（仓库根目录，PowerShell；所有下述最终命令退出 0）：

```powershell
$c='G:/work/github/MEgine/tmp/shared-release-candidates/9c71bae'
$out='tmp/docs-artifacts/spatial-audio/task_ba3586e2'
$project='assets/spatial-audio-mvp'
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item G:/work/github/MEgine/tmp/docs-artifacts/spatial-audio/task_084039e8/standby-actions.json $out
& "$c/me-editor.exe" --nographics --verify-spatial-audio "$out/visual.json" --spatial-visual-fixes
foreach ($view in @('conflict','narrow','scene','game')) { & "$c/me-editor.exe" --nographics --capture-spatial-audio "$out/$view.png" --spatial-view $view }
foreach ($id in 1..5) {
  $case='SP-{0:d2}' -f $id; $frames=@(6,4,7,3,3)[$id-1]
  & "$c/me-player.exe" --nographics --project $project --scene scenes/SpatialArena.mscene.ron --frames $frames --headless-audio-capture "$out/$case.wav" --audio-capture-actions "$project/replays/$case.json" --audio-capture-report "$out/$case.json"
}
& "$c/me-player.exe" --nographics --project $project --scene scenes/SpatialArena.mscene.ron --frames 1 --headless-audio-capture "$out/standby.wav" --audio-capture-actions "$out/standby-actions.json" --audio-capture-report "$out/standby.json"
python G:/work/github/MEgine/tmp/docs-artifacts/spatial-audio/task_e407d15c/validate-player.py $out
& "$c/me-editor.exe" --nographics --verify-spatial-audio "$out/editor.json" --spatial-player-reports $out
& "$c/me-player.exe" --project $project --scene scenes/SpatialArena.mscene.ron --frames 1 --headless-capture "$out/player.png"
```

原始证据 `G:/work/github/MEgine/tmp/docs-artifacts/spatial-audio/task_ba3586e2/`；visual.json SHA-256 `69b3d0f1ce9727bb37755696a38c1041a552e32509268bab0606a85aa84b89ad`，editor.json `fa5d7c506e03fa51d3659461af92df0178709160ad7827061df42e11bc53695e`。首次以绝对输出路径运行 Editor 探针与抓帧均退出 1（要求 `tmp/docs-artifacts/spatial-audio` 内相对路径），改用上述相对路径后通过。
