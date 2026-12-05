# subtask_f4f58505 · Editor 空间音频离屏探针

## 变更范围

- `crates/me-editor/src/main.rs`、`crates/me-editor/src/headless_spatial_audio.rs` 提供无窗口验证、独立临时工程、逐项 SAAU-01～12 JSON 和失败退出码。
- `crates/me-editor/src/headless_spatial_audio/ui.rs` 通过生产工作区和固定控件 ID 验证作者操作、AudioSource 投放、监听器恢复、Scene 拖拽及漫游、Game 隔离、880×640 下 200 px Inspector 盒模型与输入焦点。
- `crates/me-editor/src/headless_spatial_audio/runtime.rs` 验证 SP-01～05 的 23 个固定步并支持与 Player 逐步对账。SP-06 分别记录试听、进入 Play、Pause、Step、Stop 和当前／旧归档往返，断言 Pause 推进 0 帧、Step 推进 800 帧和 Stop 恢复场景及撤销状态。
- `crates/me-editor/src/headless_spatial_audio/capture.rs` 提供宽栏、窄栏、冲突、Scene 和 Game 五种离屏 PNG。
- `crates/me-scene/src/{lib.rs,spatial_audio_replay.rs}` 与 `crates/me-player/src/audio_capture/trace.rs` 共用夹具操作解析、监听器及语音回执、双声道窗口统计。Player 保留已有 JSON 结构和流式暂存发布。

## 本单快速检查

| 执行项 | 实际结果 |
| --- | --- |
| `python scripts/check-arch.py` | 退出 0，26 个 crate，45 条既有软上限告警 |
| `npm.cmd run check:asset-meta` | 退出 0，检查 119 个资产，0 缺失、0 错误 |
| `python scripts/check-spatial-audio-tone.py` | 退出 0，48 kHz、9,600 帧、750 Hz，SHA-256 `30fc455f663582fff391ace0abea93cf4c2f665b2424a9fccc418c33d7c359bd` |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <变更模块>` | 退出 0，6 个 Rust 模块完成语法解析 |
| 对照 `task_e407d15c` 已生成的 Player JSON 与 `runtime.rs` 的参考值 | 退出 0，23 个监听器 ID 吻合，双声道峰值和 RMS 最大绝对误差 `1.75874016e-6`，阈值 `1.5e-3` |
| `cargo check --locked -p me-editor --message-format=short` | 共享缓存复检退出 0。首次退出 1 的三处模块路径均已更正为 `crate::state::audio`。 |
| `git diff --cached --check`、`git diff --cached --name-status -- docs` | 均退出 0，文档只包含本单记录 |
| `git merge-tree --write-tree HEAD <同批分支>` | 代码候选 `1eae65b` 分别与 Scene 子单 `origin/agentcrew/subtask_4189802a` 和 Inspector 子单 `agentcrew/subtask_a9b01378` 预检，均退出 0 |

## 待批次验证

集成 Inspector、Scene 手柄实现及正式夹具后，由 `task_084039e8` 对冻结的候选运行下述命令。当前任务分支尚未集成同批生产 UI 和 Scene 改动。本单未运行 Editor 逐项离屏探针、GPU 抓帧、Player 构建或双端 Release 矩阵。实际通过数以冻结候选的 JSON 为准。

在仓库根目录运行，`$editor` 指向冻结的 `me-editor.exe`，`$playerReports` 指向同一候选生成的 `SP-01.json` 至 `SP-05.json` 所在目录。已有历史对照文件位于主工作区的 `tmp/docs-artifacts/spatial-audio/task_e407d15c/`。

```powershell
$out = 'tmp/docs-artifacts/spatial-audio'
& $editor --nographics --verify-spatial-audio "$out/editor.json" --spatial-player-reports $playerReports
$verifyExit = $LASTEXITCODE
foreach ($view in 'wide', 'narrow', 'conflict', 'scene', 'game') {
    & $editor --nographics --capture-spatial-audio "$out/$view.png" --spatial-view $view
    if ($LASTEXITCODE -ne 0) { throw "Spatial audio capture failed for $view (exit $LASTEXITCODE)" }
}
if ($verifyExit -ne 0) { throw "SAAU failed (exit $verifyExit), see $out/editor.json" }
```

记录验证退出码、`editor.json` 的通过数及失败项、报告和 PNG 的 SHA-256。原始产物仅写入上述本地目录，视觉走查引用同批抓帧。
