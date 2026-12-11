# subtask_cc33a2fd · Mixer 低通双端样本回放

## 变更与范围

- `crates/me-editor/src/headless_audio_mixer_sample.rs` 将 v2 `set_low_pass` 转入生产混音器。Pause 后的 Step 使用与连续播放相同的块内调度，按计划顺序提交动作。`--audio-capture-restart-scene` 指定 Stop 后下一次 Play 打开的场景，`play` 动作格式沿用 v2。采集结束执行真实 Stop，再检查 Mixer 资料的完整字节或缺失状态。
- `crates/me-player/src/audio_capture.rs` 和 `crates/me-player/src/audio_capture/sample.rs` 将低通转入生产混音器，将 `switch_scene` 转入生产场景队列。在换场的固定步边界按计划顺序处理到该换场动作，再执行新场景的更新。回执同时记录动作后的场景和快照，以及进程 PID、起止状态和包根 Mixer 文件保真。
- `crates/me-player/src/audio_capture/tests.rs` 的定向用例检查同帧低通、快照和混响顺序，以及两种换场策略在清除脉冲历史后的 4800 帧静默。Editor 的定向用例比较单步与连续回放的 PCM 和动作帧。
- 两端用生产音频计数核验绝对动作帧，校验总帧数。计划越界、动作拒绝或渲染长度不足使采集返回错误。

## 检查结果

- `python scripts/verify-audio-mixer-low-pass.py plan --case <用例> --out <计划>` 对 `LP-04-snapshot-cutoff`、`LP-05-enable-wet`、`LP-06-step`、`LP-06-scene-keep`、`LP-06-scene-reset`、`LP-06-stop-play` 均退出 `0`。两个同帧组合分别位于 `3200`、`801`。Step 位于 `1600`，块内低通命令位于 `1671`、`2051` 和 `2171`，Resume 位于 `2400`。
- `python scripts/check-arch.py` 退出 `0`，26 个 crate，58 项软门限警告。
- `git diff --check` 退出 `0`。
- `cargo check -p me-player --tests --message-format=short` 退出 `1`。`cargo check -q -p me-editor --tests --message-format=short` 退出 `101`。当前分支缺少 `task_62e00be3` 提供的 `MixerLowPassDef`、`AudioEngine::set_mixer_group_low_pass` 和 `MixerGroupDef::low_pass`，两端错误为 `E0432`、`E0599` 和 `E0609`。
- 原始计划位于 `tmp/docs-artifacts/subtask_cc33a2fd/`。`LP-06-step.json` SHA-256 为 `0376886264612e1808ba5e24659c7187e51988db3d9af4cb1d8d89d57ac4526e`。

## 定向 Rust 复验

定向用例执行与生产 PCM 留待接入 `task_62e00be3` 后复验。

```powershell
cargo test -q -p me-editor step_replays_mixer_actions_inside_the_paused_block
cargo test -q -p me-player sample_audio_capture
```

## QA 待批次验证

使用同一冻结候选的 Editor、Player 和 Cook 工具。为每个用例准备规格中的生产场景和路由，夹具配置见 `docs/designs/audio-mixer-group-low-pass-round3.md` §4 与生成的 `manifest.json`。校准工程只播放直通校准音，业务用例工程播放对应的 A/B 音源。两个工程的源起点一致。`LP-06-scene-*` 将根级 `silent.mscene.ron` 加入启用的场景列表，并按用例设置 `scene_load_policy`。`LP-06-stop-play` 同样准备静默场景，并为用例捕获追加 `--audio-capture-restart-scene silent.mscene.ron`。校准捕获的场景播放 5 帧标记和前导静音。

以下 PowerShell 命令以 `LP-05-enable-wet` 为例。先设置 `$sha` 为候选短 SHA，`$qaTask` 为 QA 任务 ID，`$takeProject` 和 `$calProject` 为用例与校准工程路径。从仓库根路径启动，保持共享 `target/`。对各用例替换 `$case` 和两个工程路径，按清单 `hosts` 运行相应主机。

```powershell
$ErrorActionPreference = 'Stop'
function Assert-MixerExit { if ($LASTEXITCODE -ne 0) { throw "上一命令退出 $LASTEXITCODE" } }
$release = "tmp/shared-release-candidates/$sha"
$case = 'LP-05-enable-wet'
$qa = "tmp/docs-artifacts/$qaTask"
$fixtures = "$qa/fixtures"
$out = "$qa/$case"
$editorOut = "$out/editor"
$playerOut = "$out/player"
$takePackage = "$out/take-package"
$calPackage = "$out/calibration-package"
New-Item -ItemType Directory -Force $out,$editorOut,$playerOut | Out-Null
python scripts/verify-audio-mixer-low-pass.py generate --out $fixtures
Assert-MixerExit
$manifest = Get-Content -Raw "$fixtures/manifest.json" | ConvertFrom-Json
$entry = $manifest.cases.$case
$origin = $entry.origin_default
$steps = [int][Math]::Ceiling(($origin + $entry.frames) / 800.0)
$calSteps = [int][Math]::Ceiling(($origin + 5) / 800.0)
python scripts/verify-audio-mixer-low-pass.py plan --case $case --origin $origin --out "$out/take.json"
Assert-MixerExit
python scripts/verify-audio-mixer-low-pass.py plan --case $case --origin $origin --calibration --out "$out/calibration.json"
Assert-MixerExit
```

```powershell
& "$release/me-editor.exe" --nographics --project $calProject --verify-audio-mixer "$editorOut/calibration" --frames $calSteps --audio-capture-actions "$out/calibration.json"
Assert-MixerExit
Copy-Item "$editorOut/calibration/editor-pcm/master.wav" "$editorOut/calibration.wav"
Copy-Item "$editorOut/calibration/editor-pcm/report.json" "$editorOut/calibration.json"
$restart = @()
if ($case -eq 'LP-06-stop-play') { $restart = @('--audio-capture-restart-scene', 'silent.mscene.ron') }
& "$release/me-editor.exe" --nographics --project $takeProject --verify-audio-mixer $editorOut --frames $steps --audio-capture-actions "$out/take.json" @restart
Assert-MixerExit
Copy-Item "$editorOut/editor-pcm/master.wav","$editorOut/editor-pcm/report.json" $editorOut
python scripts/verify-audio-mixer-low-pass.py verify --host editor --case $case --origin $origin --fixtures $fixtures --capture $editorOut
Assert-MixerExit
```

```powershell
crew-build -- "$release/me-cli.exe" build $calProject --target windows --out $calPackage
Assert-MixerExit
crew-build -- "$release/me-cli.exe" build $takeProject --target windows --out $takePackage
Assert-MixerExit
& "$calPackage/me-player.exe" --nographics --project $calPackage --headless-audio-capture "$playerOut/calibration.wav" --frames $calSteps --audio-capture-actions "$out/calibration.json" --audio-capture-report "$playerOut/calibration.json"
Assert-MixerExit
& "$takePackage/me-player.exe" --nographics --project $takePackage --headless-audio-capture "$playerOut/master.wav" --frames $steps --audio-capture-actions "$out/take.json" --audio-capture-report "$playerOut/report.json"
Assert-MixerExit
python scripts/verify-audio-mixer-low-pass.py verify --host player --case $case --origin $origin --fixtures $fixtures --capture $playerOut
Assert-MixerExit
```

`LP-01` 检查双端用例回执中的 `mixer_file_present` 和 `mixer_file_unchanged`，对源与包根另外记录 `Get-FileHash -Algorithm SHA256` 或文件缺失。依次独立启动并退出 `LP-06-player-before`、`LP-06-player-after`，记录两次进程的 PID、退出码、`start_state.scene` 与 `start_state.mock_frames`。真值脚本分别校验首个进程的末帧脉冲与新进程前 4800 帧静默。拒绝路径在新输出目录中以 `cutoff_hz: 19.9` 重跑指定计划，核对非零退出、动作帧诊断和报告缺失。
