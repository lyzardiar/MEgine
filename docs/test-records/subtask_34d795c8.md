# subtask_34d795c8：735f657 Mixer 离屏回归

- 候选基线 `735f657157d098d1c9f01802586832e2d3abbc73`，Windows x86_64 MSVC Release，Editor SHA-256 `447a25bed983aa652d3ecd8acefff6ab368878110a3bb2ac6104ec9221805608`，与 `tmp/shared-release-candidates/735f657/candidate.json` 一致。
- 从 `G:/work/github/MEgine` 执行 `tmp/shared-release-candidates/735f657/me-editor.exe --nographics --verify-audio-mixer tmp/docs-artifacts/task_f1ad6e6e/735f657/mixer --capture-audio-mixer-frames`：退出码 0；20 通过，0 失败。首次使用绝对输出路径被验证器拒绝，退出码 1；改用相对路径后成功。
- AMX-11、ECHO-U01～06、CMP-U01～06、LP-07、RV-07 均由报告判定通过；CMP 六项合并为一个 `CMP-U` 检查。旧档回执记录 Echo v3 字节保留、Compressor v3 和 v4 保留。测试范围与证据以报告各检查字段为准。
- 报告 `tmp/docs-artifacts/task_f1ad6e6e/735f657/mixer/audio-mixer-editor.json` SHA-256 `ae155696daee048f92074c3d3bdb1d5c871032ef28afb7579409d2774f898ddc`。
- Echo 200 px 面板帧 `tmp/docs-artifacts/task_f1ad6e6e/735f657/mixer/echo-u06-frames/mixer-200.png` SHA-256 `f5bbc2e51da28f5bba2a8477a024a43577945ebbc7eb1f51a274ca42e9570e04`。
- Compressor 200 px 面板帧 `tmp/docs-artifacts/task_f1ad6e6e/735f657/mixer/cmp-u-frames/compressor-mixer-200.png` SHA-256 `0ff38164f912d9422b585cf24a520f3cb663e985951c69c81e0e032d3d0f4f8d`。
- 指派的压缩器规格路径不存在，实际核对 `docs/designs/audio-mixer-compressor-ue.md`。以上为自动回执判定；未另做人工视觉检查。无代码变更。
