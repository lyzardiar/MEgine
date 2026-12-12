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

## 返工：包含 047eb3f 的共享候选复验

- 开始时主干为 `1bfe3e0efa5f2e0818b1a75de6b5d9dac823c094`，包含 `0fb0cc7`、`284a90f`、`047eb3f` 和 Animator 补验 `76ee087`，四次 `git merge-base --is-ancestor` 均退出 0。实际构建树 `809616c48d051932d6efb0d21cbdc33ae8da5545` 与该主干的非文档文件一致：`git diff --quiet 1bfe3e0 809616c -- . ':!docs' ':!*.md'` 退出 0。
- 共享目录没有包含 `047eb3f` 的冻结候选。复用共享缓存运行 `cargo build --locked --release -p me-editor --bin me-editor --message-format=short`，退出 0。Windows x64 MSVC Release 默认特性，Cargo.lock SHA-256 `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。
- Editor `G:/work/github/MEgine/tmp/shared-release-candidates/1bfe3e0/me-editor.exe`，SHA-256 `ef261ca4a804573bed5acd6849746b0667c06a1885f5606a02cf41845292ef8d`，132953600 字节；清单为同目录 `candidate.json`。构建期间主干推进到 `3d8999e`，包含粒子等非文档变更；本结果固定适用于 `1bfe3e0`，不声称覆盖新提交。

在当前工作树执行：

```powershell
$out = 'tmp/docs-artifacts/task_3031ecea/1bfe3e0'
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/1bfe3e0/me-editor.exe'
& $editor --nographics --verify-audio-mixer "$out/compressor" --audio-mixer-compressor-only --capture-audio-mixer-frames
python scripts/verify-animator-override-layer.py --prepare "$out/project"
& $editor --nographics --verify-animator-override-layer-authoring "$out/animator" --project "$out/project"
```

- 压缩器退出 0，报告 `compressor/audio-mixer-compressor-editor.json` 的 `passed` 为 true，CMP-U01～06 全部通过，包括要求的 U02、U03、U04、U06。报告 SHA-256 `e301a1b0dcb5312f52d8ff0a2c492d1ff1611c4d6bfd54c2c713ae1a636e398c`。Mixer 和 Settings 的 200 px 光标跟随断言通过；39 字符非零 Threshold 值为 `-1.0000000359391298e-36`，撤销和保存重开通过。关键帧 `compressor/cmp-u-frames/{mixer,settings}-200-long-threshold.png`。
- Animator 夹具准备和回放均退出 0；409、381、200 px 分别通过 70、70、72 帧，verdict 均无错误。包含正反 Tab、方向键切层、基础层 Delete 与菜单保护、200 px 侧栏滑条拖动及 Undo／Redo 断言。证据 `animator/{409,381,200}/verdict.json`，关键帧 `animator/{381,200}/weight-dragged.png`、`animator/{409,381,200}/base-protected.png`、`animator/{409,381,200}/tab-{forward,reverse}-*.png`。
- 以上路径相对 `$out`；日志为 `$out/{compressor,prepare,animator}.log`。保留本记录原有 `7cc9673` 构建和 Animator 证据。两项回放通过，供 `task_0f9cc4cc` 和 `task_c6aa7e3c` 使用。
