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

- `git diff --check` 通过，退出 `0`。
- 对三个新增 Rust 模块执行 `rustfmt --emit stdout --edition 2024 --config skip_children=true <文件>`，仅做语法解析，退出 `0`。
- `cargo check -p me-editor --message-format=short` 已进入受管构建队列，提交前未返回退出码。冒烟计划位于 `tmp/docs-artifacts/task_0eac6908/editor-smoke-plan.json`，面向 `assets/audio-mixer-snapshots`，捕获步数为 4，覆盖非整步时钟、Pause/Step/Resume 和 Stop/Play。
- 冻结候选 RV-01～RV-06 双端 PCM 独立判定、RV-07 的 Cook 与 Player 包内运行由 `task_fcd1777a` 汇总。RV-07 冻结画面走查由 `task_0d5ceadf` 执行。
