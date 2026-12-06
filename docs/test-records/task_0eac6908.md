# task_0eac6908 · Mixer 混响作者事务与 Editor 离屏取证

## 变更与范围

- `crates/me-editor/src/audio_mixer_reverb.rs`、`audio_mixer_panel.rs`、`audio_mixer_actions.rs`、`audio_mixer_input.rs` 和 Editor 键鼠／Play 接线。支持按组添加、移除、旁路、键盘数值输入与拖动，复用 Mixer 事务和保存。Play 仅更新已有插入的会话值。
- `crates/me-editor/src/headless_audio_mixer_{reverb,sample}.rs` 与现有 Mixer 无头入口。RV-07 经生产控件、键盘与 Play 生命周期复现作者编辑。PCM 捕获使用项目启动场景／`--scene`、生产 AudioSource 与 Master 输出，复用 Player v2 计划中的五种 Mixer／音源动作。
- `crates/me-audio/src/{lib,scene}.rs`。外部无头时钟保留生产场景音源同步，允许捕获器按动作边界驱动同一个混音器。

## 复现

```powershell
cargo run -q -p me-editor -- --nographics --verify-audio-mixer tmp/docs-artifacts/task_0eac6908/author --capture-audio-mixer-frames
cargo run -q -p me-editor -- --nographics --verify-audio-mixer tmp/docs-artifacts/task_0eac6908/pcm --project <fixture> --frames 33 --audio-capture-actions <plan.json>
```

- 作者回执为 `author/audio-mixer-editor.json` 中的 `RV-07`，保存证据为 `author/rv-07.saved.AudioMixer.ron`，带抓帧参数时发布 `author/rv-07-frames/`。作者重放在临时工程副本执行。
- PCM 成功发布 `pcm/editor-pcm/master.wav` 和 `pcm/editor-pcm/report.json`。每步 800 帧，WAV 为 48 kHz 双声道交错 IEEE Float32。报告记录样本总数、两声道首个非零帧、计划传入的校准起点、每次动作的计划帧与音频时钟实测帧，以及输入 Mixer 文件是否存在且字节保持原样。干声校准和独立数值判定由共享验收批次执行。
- Editor 计划可附加 `pause`、`resume`、`step`、`stop`、`play` 和 `switch_scene`（`path` 字段）。生命周期动作须在 800 帧边界，并先于该帧的正常 Play 更新。暂停和停止期间可在同一采样位置继续下一动作，Step 单独渲染 800 帧。计划示例为 `{"version":2,"calibration_origin_frame":0,"actions":[{"frame":3200,"action":{"op":"pause"}},{"frame":3200,"action":{"op":"step"}},{"frame":4000,"action":{"op":"resume"}}]}`。每次使用新证据目录，捕获成功退出 `0`，参数、动作或捕获失败退出 `1`。

## 快速检查与批次

- 初版实现提交 `40971f8a8af8b7dfd7aaba29b54d7a49c6775a8d`。初版暂存差异、架构门禁和资产门禁通过。
- `git diff --check` 通过，退出 `0`。
- 对三个新增 Rust 模块执行 `rustfmt --emit stdout --edition 2024 --config skip_children=true <文件>`，仅做语法解析，退出 `0`。
- 初版受管检查会话已不可回收。对同步提交 `738fba1` 补跑 `cargo check -p me-editor --message-format=short`，退出 `101`。`ExternalHeadlessAudioClock` 的 `Resource` 派生缺少 `bevy_ecs` 导入，已在 `crates/me-audio/src/scene.rs` 补齐。首次补跑原件为 `tmp/docs-artifacts/task_0eac6908/debug-smoke/cargo-check.log` 和 `cargo-check.exit.txt`。
- 同命令复验退出 `101`，诊断为 PCM 动作迭代器的 `E0502`。已修正 `crates/me-editor/src/headless_audio_mixer_sample.rs` 的引用借用范围，日志与退出码为 `cargo-check-retry.log` 和 `cargo-check-retry.exit.txt`。
- 首次作者和 PCM 冒烟均在编译阶段退出 `101`，分别报告 `me-script` 的 Canvas EventTrigger 导出和 `me-audio` 的混响接口缺失。当前源码包含这些接口，重跑前刷新相关源码时间戳，保留共享 target。首次原件为 `author.log`、`author.exit.txt`、`pcm.log` 和 `pcm.exit.txt`。
- 冒烟计划位于 `tmp/docs-artifacts/task_0eac6908/editor-smoke-plan.json`，面向 `assets/audio-mixer-snapshots`，捕获步数为 4，覆盖非整步时钟、Pause/Step/Resume 和 Stop/Play。

## Debug 冒烟回执

以下命令从任务工作树根目录运行。日志、退出码和校验脚本位于 `tmp/docs-artifacts/task_0eac6908/debug-smoke/`。

```powershell
$proof = 'tmp/docs-artifacts/task_0eac6908/debug-smoke'
cargo check -p me-editor --message-format=short
cargo run -q -p me-editor -- --nographics --verify-audio-mixer "$proof/author"
cargo run -q -p me-editor -- --nographics --verify-audio-mixer "$proof/pcm" --project assets/audio-mixer-snapshots --frames 4 --audio-capture-actions tmp/docs-artifacts/task_0eac6908/editor-smoke-plan.json
python "$proof/verify.py" author
python "$proof/verify.py" pcm
```

复用已链接的 Debug Editor 可执行同一采样计划。

```powershell
& (Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe') --nographics --verify-audio-mixer "$proof/pcm-direct" --project assets/audio-mixer-snapshots --frames 4 --audio-capture-actions tmp/docs-artifacts/task_0eac6908/editor-smoke-plan.json
python "$proof/verify.py" pcm pcm-direct
```

- 作者冒烟退出 `0`，12 项通过，包含 RV-07。保存重开后，`Sfx`（`178d5335-087e-5da5-a61f-587c81a45185`）保留旁路、Wet 75% 和 Decay 2.4 s，`Weapons`（`2bb7b695-b097-5d58-8562-07217bcb925a`）保留启用、Wet 25% 和 Decay 1.2 s。Play 临时将 Sfx 改为启用、Wet 90%。Stop 恢复作者侧旁路、Wet 35%、Decay 2.4 s、未保存状态和撤销／重做深度 `[1, 1]`，重做与撤销可继续使用，已存盘 RON 字节一致。
- 作者运行原件为 `author-retry.log`、`author-retry.exit.txt`、`author/audio-mixer-editor.json` 和 `author/rv-07.saved.AudioMixer.ron`。Python 核对稳定 ID、v2 RON、配置及 UI 状态，退出 `0`，原件为 `author-validator.log` 和 `author-validator.exit.txt`。作者报告 SHA-256 为 `676d98f4317d3ae4822d2004d47a3b3bf3d88d7bb535a97cb0ca5715b50554e8`，保存 RON 为 `6fdbb3bbdf156995d0aafda1ec8d325f65e52d219a82c9e9cf2b92d45071cd90`。
- 最终 `cargo check -p me-editor --message-format=short` 退出 `0`，Cargo 报告用时 44.31 s。日志及退出码为 `cargo-check-final.log` 和 `cargo-check-final.exit.txt`。
- 直接运行 Debug Editor 捕获退出 `0`。Python 读出有效的 48 kHz 双声道 IEEE Float32 WAV，计 3,200 帧、6,400 个有限值样本，两声道首个非零帧均为 0。6 条动作的实测帧依次为 `427, 800, 800, 1600, 2400, 2400`，逐条匹配计划，夹具 Mixer 文件保持原样。校验退出 `0`，运行及校验回执分别为 `pcm-direct.log`、`pcm-direct.exit.txt`、`pcm-direct-validator.log` 和 `pcm-direct-validator.exit.txt`。产物 `pcm-direct/editor-pcm/master.wav` 的 SHA-256 为 `2c255a11ae0e6f5fe8bfca3cd9862d6c6146c8bc8ef7af842940780bff8c9308`，同目录 `report.json` 为 `51aa10b2c3ce0bf38e01a3a6f026cb6f1e9f95ff265d80c95fb23af5423ab788`。运行前后 Debug Editor 二进制指纹一致，见 `pcm-direct-binary.sha256.txt`。
- 受管 `cargo run` 的 PCM 复验及 Python 校验均退出 `0`，`pcm/editor-pcm/` 中的 WAV 和 JSON 与直接运行的 SHA-256 完全一致。回执为 `pcm-retry.log`、`pcm-retry.exit.txt`、`pcm-validator.log` 和 `pcm-validator.exit.txt`。

## 冻结候选验证

- 冻结候选 RV-01～RV-06 双端 PCM 独立判定、RV-07 的 Cook 与 Player 包内运行由 `task_fcd1777a` 汇总。RV-07 冻结画面走查由 `task_0d5ceadf` 执行。
