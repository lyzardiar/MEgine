# WAV／Ogg 双端验收夹具

`Main` 的 Horizon 使用 Music 总线自动循环长流。Pulse 绑定短 WAV，运行时显式点 Play。场景还放置两个 AudioListener 和一个缺失 GUID 的音源。`Switch` 只有相机，用于核对切换时的同步停止。场景以固定基线的下一版 `MSCENE19` 作者字段编写，资产 GUID 固定。

## 生成与预检

```powershell
python scripts/generate_audio_streaming.py --encoder <FFmpeg.exe>
python scripts/verify-audio-streaming.py --fixture-only
```

生成器用 Rust 实现 [音频规格 §5](../../docs/designs/audio-streaming.md) 公式，临时调用 FFmpeg 的 libvorbis（质量 4），并固定 Ogg serial、重算各页 CRC。引擎运行和验收驱动均无需编码器。预检核对 WAV 的六组整数样本和峰值、单逻辑流序号与 CRC、最终 granule、两套导入设置、场景引用及侧车 GUID。

## 固定候选

```powershell
$candidate = (git rev-parse HEAD).Trim()
$env:MENGINE_BUILD_ID = $candidate
cargo build --locked --offline --release -p me-editor -p me-player -p me-cli --message-format=short
python scripts/verify-audio-streaming.py --candidate $candidate --bin-dir target/release
```

不同目录的候选可分别指定 `--editor`、`--player`、`--cli`。驱动记录候选、三份二进制 SHA256、命令和退出码，输出到 `tmp/docs-artifacts/testing-batches/audio-streaming/`。Windows 发布构建在该目录下临时运行，结束后自动回收发布包。驱动遇到缺证或断言失败会退出非零。旧版矩阵可用 `--legacy-bin-dir` 提供真实的 `v02.mscene.bin` 至 `v18.mscene.bin`。默认复用仓库 v8 二进制并记录其他历史二进制缺证。DESK-AUD-01～04 由独立桌面走查记录。

## 宿主接线

- Editor 在桌面循环前分发 `headless_audio_ue::run_if_requested(&args)`，将返回值映射为进程退出码。由真实运行时适配器在 `build_editor_app(true)` 期间注册 `AudioUeTap`，提供 Kira MockBackend 的逐步立体声 PCM、Kira 静态 WAV 样本、活跃流实际文件与 Vorbis payload 范围、实际读量／驻留／语音计数和故障衰减观测。无设备探针向实际自动后端启动路径注入设备打开失败，验证 48 kHz Mock 回退和单次告警。报告固定写为 `<目录>/audio-ue.json`。缺失探针会产生用例失败。
- Player 用正常的 `--nographics --project ... --scene ... --frames 600 --out ...` 入口。当 `ME_AUDIO_UE_REPORT` 指定绝对路径时，由宿主输出 schema 1 JSON。顶层字段包括 `scene`、`backend`（MockBackend）、`sample_rate`、`stream_payload_bytes`、`stream_backing`（相对项目的实际打开路径）和 `game_audio_widgets`。在 `checkpoints` 写入开始 Play 的 S0 和 600 次固定步后的 S1。
- 双端检查点共用字段 `state`、`position_frames`、`loops`、`voice_id`、`underruns`、`read_bytes`、`cached_bytes`、`active_voices`、`active_streams`、`reserved_bytes`、`pcm_source`（KiraMockBackend）、`pcm_frames`、`rms`（左右双声道）。S1 的 RMS 汇总这 600 步 Kira 实际输出的 480,000 帧。计数基于播放流的真实读取与保留量。
- Editor 的完整轨迹包含 5 秒 Pause、单步 800 帧、恢复后累计至 576,800 帧、跨 64 秒尾界回到 144,000 帧及同栈释放。读量、PCM、内存和游标阈值见驱动与 [UE 规格 §5.2](../../docs/designs/audio-streaming-ue.md)。
