# WAV／Ogg 双端验收夹具

`Main` 的 Horizon 使用 Music 总线自动循环长流。Pulse 绑定短 WAV，运行时显式点 Play。场景还放置两个 AudioListener 和一个缺失 GUID 的音源。`Switch` 只有相机，用于核对切换时的同步停止。夹具保留原场景与 GUID。验证驱动在挂载前将副本的 RON 版本更新到集成候选的 `SCENE_SCHEMA_VERSION`，并分别准备只含 Horizon 和只含 Pulse 的副本。

## 生成与预检

```powershell
crew-build -- python -B scripts/generate_audio_streaming.py --encoder <FFmpeg.exe>
python -B scripts/verify-audio-streaming.py --fixture-only
python -B scripts/verify-audio-streaming.py --self-test
```

生成器用 Rust 实现 [音频规格 §5](../../docs/designs/audio-streaming.md) 公式，临时调用 FFmpeg 的 libvorbis（质量 4），并固定 Ogg serial、重算各页 CRC。引擎运行和验收驱动均无需编码器。预检核对 WAV 的六组整数样本和峰值、单逻辑流序号与 CRC、最终 granule、两套导入设置、场景引用及侧车 GUID。

## 固定候选

```powershell
$candidate = (git rev-parse HEAD).Trim()
crew-build -- python -B scripts/verify-audio-streaming.py --candidate $candidate --bin-dir target/release --legacy-bin-dir <历史归档目录>
```

固定候选用完整提交 SHA 设置 `MENGINE_BUILD_ID`。不同目录的候选可分别指定 `--editor`、`--player`、`--cli`。驱动记录候选、二进制 SHA-256、命令和退出码，输出到 `tmp/docs-artifacts/testing-batches/audio-streaming/`。Windows 发布包在该目录下临时构建，以包内 `me-player.exe` 验收，并在结束后回收。`--reconcile <report.json>` 可重跑已采集报告的判定。缺证和断言失败均退出非零。历史目录包含真实的 `v02.mscene.bin` 至音频升版前的最后一个版本（基线为 `v24.mscene.bin`）。缺省时 Editor 复用仓库 v8 二进制，AUD-11 保留历史覆盖失败。DESK-AUD-01～04 由同一候选的独立走查记录。

## 宿主接线

- 集成单在 Editor 桌面循环前注册 `mod headless_audio_ue` 并分发 `headless_audio_ue::run_if_requested(&args)`，按结果退出。`build_editor_app(true)` 注册真实 `AudioHost` 与 `AudioUeTap`。控件操作复用命令、拖拽、文本输入与快捷键路由。Tap 从实际 Kira Mock 后端取得 PCM，从文件读取与活跃流池取得读量、驻留峰值、实际句柄数量和故障偏移。无设备及设备丢失探针走共享运行时的失败与恢复路径。Editor 将报告写到 `<目录>/audio-ue.json`。
- Player 在 `--nographics --project ... --frames ... --out ...` 中读取 `ME_AUDIO_UE_REPORT`、`ME_AUDIO_UE_PROFILE` 和 `ME_AUDIO_UE_RUN_KIND`。报告用 schema 2。公共顶层含 `host`（`editor` 或 `player`）、`run_kind`（`project` 或 `windows-package`）、`scene`（`Main`）、`backend`（`MockBackend`）、`sample_rate`、`game_audio_widgets` 和 `checkpoints`。Player 另含 `profile`（`Horizon` 或 `Pulse`）。
- Horizon 两端执行同一轨迹。S0 自动播放，S1 走 600 个固定步，S2 暂停 5 秒，`Step` 走 1 步后重冻结，S3 恢复 120 步，S4 跳至第 2,976,000 音频帧后走 300 步，S5 同步 Stop。Player 用场景会话的真实生命周期推进这 1021 个固定步。Horizon 顶层另报 `mount_payload_read_bytes`、`stream_payload_bytes`、`stream_payload_offset` 和项目相对路径 `stream_backing`。
- Horizon 检查点字段为 `state`、`position_frames`、`loops`、`voice_id`、`fixed_steps`、`underruns`、`read_bytes`、`read_ranges`、`cached_bytes`、`active_voices`、`active_streams`、`reserved_bytes`、`peak_reserved_bytes`、`open_stream_files`、`pcm_source`（`KiraMockBackend`）、`pcm_frames` 和双声道 `rms`。`read_ranges` 从挂载起累计记录实际文件读取，每项为 `[payload 相对偏移, 字节数]`。S2 另报 300 个 `pause_probe_ticks`，S4 另报实际 PCM 的 `seam_delta`。S5 在调用返回当栈探测覆盖、删除及恢复，填 `backing_overwrite_remove_same_stack`、`source_overwrite_remove_same_stack`、`post_stop_open_stream_files`、`post_stop_read_bytes`。发布包省略源 Ogg 文件，`source_overwrite_remove_same_stack` 填 `null`。
- Pulse 在隔离项目显式启动音源并推进 96 步。报告记录 `pulse_cached_before_mount`、`decoded_wav`（`source` 为 `KiraStaticSoundData`，含六组 `samples`、`frames`、`sample_rate` 和 `peak`）及 `checkpoints.Wav96`。固定步、锁和预算判据见 [系统 §5.4](../../docs/designs/audio-streaming.md) 与 [UE §5](../../docs/designs/audio-streaming-ue.md)。
