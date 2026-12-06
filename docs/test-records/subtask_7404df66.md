# subtask_7404df66 · Player 混响逐样本无头采样

## 变更与范围

- `crates/me-player/src/main.rs` 与 `crates/me-player/src/audio_capture.rs` 接入采样时钟。Player 启动仍解析 Cooked 场景并从工程／包根加载 `ProjectSettings/AudioMixer.ron`。版本 2 每步运行一次场景、脚本和音源同步，按动作边界分段读取生产 Headless 主输出，每步精确写 800 帧 48 kHz 双声道交错 IEEE Float32 WAV。版本 1 仍运行原空间音频回放和报告。
- `crates/me-player/src/audio_capture/sample.rs` 定义动作和回执，`crates/me-player/src/audio_capture/trace.rs` 复用既有报告暂存与发布。`crates/me-player/src/audio_capture/tests.rs` 保留 Cooked 启动和空间回放检查，并覆盖样本偏移、实时混响调参、实际提交帧和输出长度。

## 版本 2 动作格式

`frame` 从 WAV 数据区第一帧 `0` 开始计数，按非递减顺序排列，且必须小于 `--frames × 800`。先渲染动作帧之前的区间，再按 JSON 顺序提交同帧动作，随后渲染该帧。`group_id` 使用包内 Mixer 稳定 GUID 字符串。`record_id` 使用当前场景的 AudioSource 记录 ID。快照 `key` 可以是快照 GUID 或名字，`duration_frames` 是 48 kHz 线性幅度过渡帧数，省略为 `0`。`set_reverb` 向已有插入提交完整参数。`stop_source` 使用生产音源 Stop 的行为。

```json
{
  "version": 2,
  "calibration_origin_frame": 0,
  "actions": [
    {"frame": 3200, "action": {"op": "stop_source", "record_id": 100}},
    {"frame": 3201, "action": {"op": "set_reverb", "group_id": "178d5335-087e-5da5-a61f-587c81a45185", "bypass": false, "wet": 1.0, "decay_seconds": 0.5}},
    {"frame": 3400, "action": {"op": "set_mute", "group_id": "178d5335-087e-5da5-a61f-587c81a45185", "muted": true}},
    {"frame": 4800, "action": {"op": "set_solo", "group_id": "178d5335-087e-5da5-a61f-587c81a45185", "solo": true}},
    {"frame": 4800, "action": {"op": "snapshot", "key": "Default", "duration_frames": 1600}}
  ]
}
```

验收时按独立子用例编排动作。干声校准以 `{"version":2,"actions":[]}` 捕获，报告的 `first_nonzero_frame_by_channel` 给出每个声道实际首次非零的 WAV 帧，全静默声道为 `null`。用独立干声对账确认 A 脉冲的绝对帧 `N`，将相对动作换算为 `N + n`，并把 `N` 填入湿声计划的可选字段 `calibration_origin_frame`。该字段原样回显，湿声输出的首个非零点仍单独记录。报告同时给出 `frame_count`、含全部声道的 `sample_count`、`first_capture_frame` 和每个动作实际提交的 `actual_frame`。

```powershell
crew-build -- <冻结候选的me-player.exe> --project <Cook包根> --nographics --headless-audio-capture tmp/docs-artifacts/subtask_7404df66/take.wav --frames 33 --audio-capture-actions tmp/docs-artifacts/subtask_7404df66/actions.json --audio-capture-report tmp/docs-artifacts/subtask_7404df66/report.json
cargo check -p me-player --tests --message-format=short
cargo test -q -p me-player audio_capture::tests::
```

使用 `--frames 33` 可得到 26400 帧。夹具越过 800 帧或延长尾音时按所需绝对末帧向上取整固定步数。原始 WAV 和 JSON 保存于 `tmp/docs-artifacts/subtask_7404df66/`。候选配置、Cook 产物和 RV-01～RV-06 的完整独立 PCM 对账由 QA 在共享候选验证中登记。

## 定向检查

- 五个变更的 Rust 文件逐一执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，解析退出 `0`。PowerShell `ConvertFrom-Json` 校验上方示例的五条有序动作与 Mixer GUID，退出 `0`。
- `cargo check -p me-player --tests --message-format=short` 首轮退出 `1`。修正 `ExternalAudioClock` 的 Bevy 导入后复跑，退出 `1`，四条诊断全部来自提交基线 `d765226` 缺少上游接口。包括两处 `MixerReverbDef` 导入、`MixerGroupDef.reverb` 字段和 `AudioEngine::set_mixer_group_reverb` 方法。Mixer v2 模型提交 `127bf55` 已进音频父任务。已与并行音频子单 `subtask_e3f19520` 的实现核对三个参数字段、方法签名和渲染段开始时的命令提交边界。
- 待批次验证项为 Player 定向测试、Cooked v2 启动与 RV-01～RV-06 独立 PCM 对账。合入 Mixer v2 模型和 me-audio 生产混响后复跑上述检查与采样命令。本轮未生成运行 WAV 或报告原件。
