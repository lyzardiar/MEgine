# task_3031ecea 共享 Release 候选

- 候选提交：`7cc96732a2a47477e6d4530cc3984bfdb8f4550b`。`git merge-base --is-ancestor` 对 `0fb0cc7` 和 `284a90f` 均退出 0。
- 配置：Windows x64 MSVC，Release，默认特性。Cargo.lock SHA-256：`99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。
- 候选：`G:/work/github/MEgine/tmp/shared-release-candidates/7cc9673/candidate.json` 和同目录 `me-editor.exe`。Editor SHA-256：`da8a5b1ffcddbf9b3831aa5e08aaf59f956670d817ca6fd3c71ae4d8d84d7f44`，132466688 字节。
- 旧候选 `d7b2d47` 与本提交的 Editor 源码不同，不能复用。共享缓存构建命令 `cargo build --locked --release -p me-editor --bin me-editor --message-format=short`，退出码 0。

## 回放检查

以冻结 Editor 运行以下命令，路径相对本任务工作树：

```powershell
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/7cc9673/me-editor.exe'
& $editor --nographics --verify-audio-mixer tmp/docs-artifacts/task_3031ecea/compressor --audio-mixer-compressor-only --capture-audio-mixer-frames
python scripts/verify-animator-override-layer.py --prepare tmp/docs-artifacts/task_3031ecea/project
& $editor --nographics --verify-animator-override-layer-authoring tmp/docs-artifacts/task_3031ecea/animator --project tmp/docs-artifacts/task_3031ecea/project
```

- 压缩器入口可启动，退出码 1。报告 `tmp/docs-artifacts/task_3031ecea/compressor/audio-mixer-compressor-editor.json` 为 `passed: false`，错误 `MixerCompressorThreshold clips label "▏" at 0 px`。断言位于 `crates/me-editor/src/headless_audio_mixer_ui.rs:347`，目标字段位于 `crates/me-editor/src/headless_audio_mixer_compressor.rs:15`。CMP-U02、U03、U04、U06 未取得通过结论，需修复后复跑。
- Animator 夹具准备退出 0，回放退出 0；409、381、200 px 的 verdict 均无错误，证据在 `tmp/docs-artifacts/task_3031ecea/animator/{409,381,200}/verdict.json`。此检查确认入口及当前内置断言可运行；独立任务仍需完成其完整验收。
- 未修改业务源码；未执行其他模块测试。
