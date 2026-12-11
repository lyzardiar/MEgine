# subtask_cd333d00 空间音频 Player 回归

候选 `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e`，Windows x86_64 Release，复用 `G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/`，未重编。candidate.json SHA-256 `b883ce7841e8b6d5b77d4809b3c2ab0b7b2da5cf6e5ecd4d421afb80d0fe33b4`；Editor `fb5ee70bbca45d143bc2c8e0ea2cd2fc789049a3b10f75f43e270b4ee8363288`，Player `49e7710bb0c830f13fa9401a0706f8f526ea59bf0000b86f43e8dadeebe464ca`，CLI `e3e8a38a49093295f3e3930aa6bbc7fe6bd147ff5d3e900a6f48eade7a7e526d`，实测与清单一致。`git diff 98757a0 -- assets/spatial-audio-mvp` 无差异。

证据目录 `G:/work/github/MEgine/tmp/docs-artifacts/spatial-audio/task_ba3586e2/player/`，全部原始文件 SHA-256 见该目录 `sha256.txt`，其 SHA-256 为 `eeb0d2ab3720c875c73a10ff9b6c495a176779a4b606a0f717c0692224b308c0`。独立脚本 `G:/work/github/MEgine/tmp/docs-artifacts/spatial-audio/task_e407d15c/validate-player.py` SHA-256 `506a1f65abdbd66ab0c3e5e9ae4c873030af09417ff512c76b683f75ef898857`。standby 输入复制自 task_084039e8 原始回执。

SP-01～05 分别 6、4、7、3、3 步，standby 1 步，全部退出 0；独立脚本退出 0，24 步 WAV、真值、监听器和语音轨迹一致，最大绝对误差 `4.510307e-7`（限值 `1.5e-3`），60 Hz，采样窗口 `[512,768)`。Editor 对账退出 0，12 通过、0 失败，回执 `editor.json`。原始日志、WAV、JSON 均在证据目录。

复现（仓库根，PowerShell；`$out` 为上述证据目录，`$local='tmp/docs-artifacts/spatial-audio/subtask_cd333d00'`，先创建目录并复制 standby-actions.json）：

```powershell
$c='G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1'; $p='assets/spatial-audio-mvp'
foreach ($id in 1..5) { $case='SP-{0:d2}' -f $id; $frames=@(6,4,7,3,3)[$id-1]; & "$c/me-player.exe" --nographics --project $p --scene scenes/SpatialArena.mscene.ron --frames $frames --headless-audio-capture "$out/$case.wav" --audio-capture-actions "$p/replays/$case.json" --audio-capture-report "$out/$case.json" }
& "$c/me-player.exe" --nographics --project $p --scene scenes/SpatialArena.mscene.ron --frames 1 --headless-audio-capture "$out/standby.wav" --audio-capture-actions "$out/standby-actions.json" --audio-capture-report "$out/standby.json"
python G:/work/github/MEgine/tmp/docs-artifacts/spatial-audio/task_e407d15c/validate-player.py $out
Copy-Item "$out/*.json" $local
& "$c/me-editor.exe" --nographics --verify-spatial-audio "$local/editor.json" --spatial-player-reports $local
```

SAAU-07 Player 无 Gizmo：原始夹具与仅移除全部 audio_listener 和 audio_source 组件的同场景对照，分别使用 `me-player.exe --project <项目路径> --scene scenes/SpatialArena.mscene.ron --frames 1 --width 640 --height 360 --headless-capture <PNG>` 离屏抓帧，均退出 0。Pillow RGBA 逐像素差异 0/230400，两个 PNG SHA-256 均为 `664e8f47106021076bc0b360b823cd6abb0f225fcfe6402e3d39f26121b35551`，当前夹具画面无空间音频辅助图形；`no-audio-scene.ron` 保存对照场景。画面只有单色背景、draws=0，本结论限于该夹具，不能证明其他可见几何场景无污染。

首次 Editor 使用绝对输出路径退出 1（限制输出在工作树 tmp 下）；改本地路径后通过。首次抓帧同时传 `--nographics` 和 `--headless-capture` 退出 1（要求 --out），改用离屏抓帧选项通过；第一次生成对照场景的替换表达式损坏 RON，退出 1，修正后通过。失败日志保留在证据目录；以上为测试调用问题，非产品缺陷。未发现本次范围内产品缺陷；无待执行批次项。
