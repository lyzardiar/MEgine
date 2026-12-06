# task_e1fa491f · 音频混音分组单级混响

- 变更路径为 `docs/designs/audio-mixer-group-reverb.md` 和本记录。覆盖工程配置、轨道插入、Mixer 作者操作、48 kHz 独立参考和共享候选验收。
- 核对 `docs/designs/audio-mixer-snapshots.md` §1～3。检查 `crates/me-project/src/audio_mixer.rs` 的版本探针及校验、`crates/me-audio/src/mixer_graph.rs` 的 Kira 轨道与预听路径、`crates/me-audio/src/mixer_session.rs` 的会话重置、`crates/me-editor/src/audio_mixer_actions.rs` 的保存与历史事务、`crates/me-editor/src/headless_audio_mixer.rs`、`crates/me-cli/src/audio_mixer_pack.rs` 和 `crates/me-player/src/audio_capture.rs` 的候选取证入口。
- 快速检查执行 `python -`（通过标准输入传入规格查验及独立参考求值），退出 `0`。核对基线链接、连续的 `RV-01`～`RV-07` 编号、21 个幅度和衰减数值以及 240 帧参数斜坡与 800 帧固定步长。尾音单点复算可执行 `python -c "print(0.125 * 10 ** (-3 * (25614 - 1423) / 24000))"`，结果约 `0.0001183136937`。暂存差异执行 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`，均退出 `0`，仅新增本任务两份 Markdown。
- 待批次验证 `RV-01`～`RV-07`。程序接通生产路径后按规格 §5 在同一冻结候选执行 Editor 无头探针、Cook 预检和 Cooked Player WAV 捕获，再使用独立参考核对。关注旧版探针与 Cook 的兼容、Solo 变化时的祖先历史、快照增益位置以及 Stop 清空时序。本轮为纯文档交付，未运行引擎或构建，无原始运行产物。后续运行证据写入 `tmp/docs-artifacts/<验收任务ID>/`。
