# WAV／OGG 流式音频与场景播放规格

- **任务编号**：`task_a5dfd3bd`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C（跨双端流式音频、混音总线与场景生命周期闭环）
- **前置规格**：[project-scene-list.md](project-scene-list.md) · [script-component-lifecycle.md](script-component-lifecycle.md)
- **核对源码基线**：`crates/me-audio/src/lib.rs`（`kira 0.12.6`）、`crates/me-asset/src/{meta.rs, cooker.rs, server.rs}`、`crates/me-scene/src/format.rs`（`SCENE_SCHEMA_VERSION = 12` / `MSCENE12`）、`crates/me-cli/src/{cook.rs, bench.rs}`、`crates/me-editor/src/{asset_db.rs, panels.rs, state.rs, viewport_tabs.rs, control_actions.rs, inspector_actions.rs, tool_state.rs}`、`crates/me-player/src/main.rs`、`scripts/check-arch.py`

---

## 1. 范围、架构边界与依赖选型契约

本规格在现有 `me-audio`（基于 `kira 0.12.6` 的 `CpalBackend`／`MockBackend` 与静态 LRU 缓存）和 `me-asset`（`.meta` 侧车与 `MECOOK02` 烘焙缓存）基础上，完整定义 `.wav`／`.ogg` 资产准入与拒绝边界、三种音频驻留与分块流式解码管线、内存预算硬上限、`Master -> { Music, Sfx, Ui }` 四总线混音树、播控与无缝循环状态机、稳定 `AssetGuid` 场景归档、Editor／Player 双端生命周期、场景切换同帧清理、无设备自动回退以及两套 100% 原创可测音频夹具。3D 多普勒频移、HRTF 双耳卷积、混响效果器链及非 `.wav`/`.ogg` 压缩容器（如 `.mp3`/`.aac`）不在本规格范围。

### 1.1 Crate 职责切分与架构门禁合规（`scripts/check-arch.py`）

实现必须通过 `python scripts/check-arch.py` 的全部六项结构不变量（无环依赖图、`ECS_FORBIDDEN_CRATES` 零 ECS 污染、单文件软上限 `<= 600` 行／硬上限 `<= 1000` 行、热路径零 `serde_json`）：

| Crate 与模块路径 | 行数预算 | 核心职责与依赖边界 |
| --- | --- | --- |
| `crates/me-asset/src/meta.rs` | `< 430` 行 | 在既有 `ImporterKind::Audio` 下定义 `AudioLoadType`、`AudioImportSettings`、`AssetMeta.audio` 及首次侧车默认生成策略；**严禁依赖 `me-ecs`、`me-app`、`me-audio` 或 `kira`**。 |
| `crates/me-asset/src/cooker/audio.rs` | `< 500` 行 | 新建独立烘焙子模块（避免向已达 `730` 行的 `cooker.rs` 继续塞入实现）：完成 WAV/OGG 准入校验、归一化、单声道混缩、峰值统计、Ogg 页级定位表构建、`.mcook` 流式原子写入与 `O(1)` 头部读取。 |
| `crates/me-asset/src/audio_index.rs` | `< 220` 行 | 实现 `AudioAssetIndex` 与 `AudioAssetSource`，按 `AssetGuid` 优先解析项目内 `.wav`/`.ogg` 路径并拦截符号链接越界。 |
| `crates/me-asset/src/server.rs` | `< 260` 行 | 新增 `LoadedAsset::Audio(Arc<CookedAudioClip>)` 与 `io_pool()` 异步加载入口。 |
| `crates/me-audio/src/lib.rs` | `< 260` 行 | 重导出 `me_asset::AudioLoadType`、公开 `AudioEngine`、`AudioPlugin`、`AudioSource`、`AudioListener`、`AudioClipRef`、`AudioBus`、`AudioError` 及空间衰减纯函数；单向依赖 `me-asset`。 |
| `crates/me-audio/src/residency.rs` | `< 360` 行 | 实现静态解码 LRU 缓存（默认 `64 MiB` / `256` 条）、压缩字节 LRU 缓存（默认 `16 MiB` / `128` 条）与受界偏移文件读取器 `RegionFileReader` + `StreamFileGuard`。 |
| `crates/me-audio/src/streaming.rs` | `< 460` 行 | 实现 `AudioChunkDecoder`（WAV PCM / Zstd 分块 / Ogg Vorbis 分块解码与定位跳转）、单后台线程 `StreamWorker` 及实现 `kira::sound::{SoundData, Sound}` 的 `StreamingSoundData` / `StreamingSound` / `StreamingSoundHandle`。 |
| `crates/me-audio/src/mixer.rs` | `< 260` 行 | 维护 `AudioBus` 四总线固定拓扑（`MainTrackHandle` + 3 条常驻 `TrackHandle`）与编辑器 `editor_mute_gate` 非破坏静音门控。 |
| `crates/me-audio/src/voice.rs` | `< 420` 行 | 维护 `VoiceId`、`PlaybackState`、`32` 路并发语音池、4 键确定性优先级抢占、`Stage::PostUpdate` 空间与播控同步系统及 `MockBackend` 零漂移定步推进。 |
| `crates/me-scene/src/{audio.rs, audio_transaction.rs, format.rs}` | 各 `< 350` 行 | 定义纯作者态 `SerializedAudioSource` / `SerializedAudioListener`、场景版本演进与历史解码器升级、音频组件编辑撤销事务；单向依赖 `me-audio`。 |
| `crates/me-cli/src/cook.rs` | `< 380` 行 | 扫描项目 `.wav`/`.ogg` 并行烘焙，输出 `CookSummary.audio_clips_cooked` 与 `Library/AudioStreams/` 发布产物。 |
| `crates/me-editor` & `crates/me-player` | 原位扩展 | 修正编辑器 `.mp3` 误过滤，接通 Inspector 独占预览槽、Play/Pause/Step/Stop 会话、`GameMuteBtn` 门控、Player `AudioPlugin` 与场景切换同帧清理。 |

### 1.2 离线锁表核查与纯 Rust 解码依赖契约

`Cargo.lock` 当前仅锁定 `kira 0.12.6` 的 `cpal` 混音后端，尚未锁定 WAV/OGG 解码库；本地离线 Cargo 缓存已完整具备 `kira 0.12.6` 同源依赖 `symphonia 0.6.0` 的最小纯 Rust 子包。实现阶段对根 `Cargo.toml` 的唯一允许依赖变更如下：

```toml
[workspace.dependencies]
kira      = { version = "0.12.6", default-features = false, features = ["cpal", "pcm", "wav", "ogg", "vorbis"] }
symphonia = { version = "0.6.0", default-features = false, features = ["pcm", "wav", "ogg", "vorbis"] }

[profile.dev.package.symphonia-core]
opt-level = 2
[profile.dev.package.symphonia-codec-vorbis]
opt-level = 2
[profile.dev.package.symphonia-codec-pcm]
opt-level = 2
[profile.dev.package.symphonia-format-ogg]
opt-level = 2
[profile.dev.package.symphonia-format-riff]
opt-level = 2
```

- **离线构建强制红线**：必须显式保留 `default-features = false`，**严禁**开启 `opt-simd`（会拉取离线未缓存的 `rustfft`）、`mp3`、`flac`、`aac`、`adpcm`、`isomp4`、`mkv` 等特性，**严禁**执行 `cargo update` 或引入任何 C/FFI `*-sys` 库。
- **子包授权**：仅 `crates/me-asset/Cargo.toml` 新增 `symphonia.workspace = true`；仅 `crates/me-audio/Cargo.toml` 新增 `me-asset.workspace = true` 与 `symphonia.workspace = true`。

---

## 2. AudioClip 资产导入、文件支持边界与烘焙契约

### 2.1 受支持容器／编码矩阵与样本归一化公式

导入器仅接受扩展名为 `.wav` 或 `.ogg`（ASCII 大小写不敏感）的普通文件，且文件首部容器魔数必须与扩展名严格匹配：

| 维度 | `.wav` 准入契约 | `.ogg` 准入契约 |
| --- | --- | --- |
| **容器与魔数** | 标准 32-bit RIFF/WAVE：`bytes[0..4] == b"RIFF"` 且 `bytes[8..12] == b"WAVE"`；允许跳过合法辅助块（`JUNK`、`PAD `、`LIST`、`bext`、`cue `、`smpl`、`fact`、`PEAK`），须含完整 `fmt ` 块及后续 `data` 块。 | 标准 RFC 3533 Ogg 流：每页满足 `bytes[0..4] == b"OggS"`、`version == 0` 且页级 Ogg CRC-32 校验通过；**整文件仅允许单一逻辑比特流（唯一 `bitstream_serial`）**。 |
| **音频编码与位深** | 1. 未压缩整数 PCM（`wFormatTag == 0x0001`，或 `0xFFFE` `WAVE_FORMAT_EXTENSIBLE` 且 `SubFormat == KSDATAFORMAT_SUBTYPE_PCM` 且 `wValidBitsPerSample == wBitsPerSample`）：`8-bit Unsigned`、`16-bit Signed LE`、`24-bit Signed LE`。<br/>2. 未压缩 IEEE 754 浮点（`wFormatTag == 0x0003`，或 `0xFFFE` 且 `SubFormat == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT`）：`32-bit Float LE`（全部样本须满足 `s.is_finite()`）。 | **Vorbis I**（首包识别头以 `b"\x01vorbis"` 起始、`vorbis_version == 0`），完整通过 Identification（`0x01`）、Comment（`0x03`）、Setup（`0x05`）三段头包解析。 |
| **声道数（`channels`）** | `1`（Mono）或 `2`（Stereo），且 `block_align == channels * (bits_per_sample / 8)`。 | `1`（Mono）或 `2`（Stereo）。 |
| **源采样率** | 闭区间 **`8_000..=96_000 Hz`**（烘焙保留源采样率；混音输出基准 **`48_000 Hz`**，播放期 4 点三次插值重采样）。 | 闭区间 **`8_000..=96_000 Hz`**（全流恒定采样率）。 |
| **有效采样帧数** | `total_frames = data_chunk_bytes / block_align >= 1`。 | 经首尾 `granule_position` 精确裁剪后的净采样帧数 `total_frames >= 1`。 |

**确定性样本归一化公式**：
1. **8-bit Unsigned（`u: u8`）**：$s = \text{f32}(u) / 128.0 - 1.0 \in [-1.0, +127.0/128.0]$（$u = 128 \mapsto 0.0$）。
2. **16-bit Signed LE（`x: i16`）**：$s = \text{f32}(x) / 32768.0 \in [-1.0, +32767.0/32768.0]$。
3. **24-bit Signed LE（`[b0, b1, b2]`）**：符号扩展 $x = \text{i32::from\_le\_bytes}([0, b_0, b_1, b_2]) \gg 8$，$s = \text{f32}(x) / 8388608.0$。
4. **32-bit Float LE 与 Vorbis 解码平面（`raw_f: f32`）**：任一样本 `!raw_f.is_finite()` 立即拒绝并返回 `AudioImportError::NonFiniteSample { frame_index }`；有限样本对称限幅至 $s = \operatorname{clamp}(\text{raw\_f}, -1.0, +1.0)$。

### 2.2 明确拒绝边界、`AudioImportError` 与编辑器过滤修正

以下非法或超界输入必须在导入／烘焙阶段确定性拒绝，且**严禁在磁盘生成孤立 `.meta` 或半成品 `.mcook`**：

1. **非受支持后缀**：`.mp3`、`.flac`、`.m4a`、`.aac`、`.opus`、`.wma`、`.aiff`、`.caf` 等一律返回 `UnsupportedExtension`。
2. **伪装扩展名**：魔数与扩展名不一致（如 `.ogg`／`.mp3` 改名为 `.wav`）返回 `ContainerExtensionMismatch`。
3. **超多声道与超界采样率**：`channels == 0 || channels > 2`（如 5.1/7.1）返回 `UnsupportedChannelCount`；采样率不在 `8_000..=96_000 Hz` 返回 `UnsupportedSampleRate`。
4. **压缩或非标 WAV 容器**：ADPCM（`0x0002`/`0x0011`）、A-law（`0x0006`）、μ-law（`0x0007`）、MP3-in-WAV（`0x0055`）、32-bit 整数 PCM、64-bit Float 返回 `UnsupportedWavEncoding`；`RF64`/`BW64` 头返回 `Rf64Unsupported`。
5. **非 Vorbis 或多流 Ogg**：Opus（`OpusHead`）、Ogg FLAC、Theora、Speex 返回 `UnsupportedOggCodec`；全文件页扫描发现第 0 页后再次出现 `BOS` 标志、多 `bitstream_serial` 或首个 `EOS` 页后仍有后续页（含变采样率或同采样率串接流 Chained Ogg），一律返回 `ChainedOrMultiplexedOgg`。
6. **截断、CRC 损坏与空音频**：块越界、末页缺 `EOS`、`data_ck_size % block_align != 0` 返回 `TruncatedData`；页头损坏、序号断号或 Ogg CRC-32 失败返回 `CorruptHeader`；`total_frames == 0` 返回 `EmptyAudio`。
7. **编辑器后缀过滤同步修正**：
   - `crates/me-editor/src/asset_db.rs`（`AssetTypeFilter::Audio`）与 `crates/me-editor/src/panels.rs`（`asset_icon`）移除误写的 `"mp3"` 分支，仅匹配 `"wav" | "ogg"`。

```rust
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum AudioImportError {
    #[error("unsupported audio extension `.{ext}` (only `.wav` and `.ogg` are supported)")]
    UnsupportedExtension { ext: String },
    #[error("container magic `{detected}` does not match file extension `.{ext}`")]
    ContainerExtensionMismatch { ext: String, detected: String },
    #[error("RF64/BW64 64-bit WAV containers are not supported")]
    Rf64Unsupported,
    #[error("unsupported WAV encoding (format_tag=0x{format_tag:04x}, bits_per_sample={bits_per_sample})")]
    UnsupportedWavEncoding { format_tag: u16, bits_per_sample: u16 },
    #[error("unsupported Ogg codec `{codec}` (only single-stream Vorbis I is supported)")]
    UnsupportedOggCodec { codec: String },
    #[error("chained or multiplexed Ogg streams are not supported (first_serial=0x{first_serial:08x}, second_serial=0x{second_serial:08x})")]
    ChainedOrMultiplexedOgg { first_serial: u32, second_serial: u32 },
    #[error("unsupported channel count {channels} (expected 1=Mono or 2=Stereo)")]
    UnsupportedChannelCount { channels: u16 },
    #[error("unsupported sample rate {sample_rate_hz} Hz (expected 8000..=96000 Hz)")]
    UnsupportedSampleRate { sample_rate_hz: u32 },
    #[error("truncated audio container or data chunk: {reason}")]
    TruncatedData { reason: String },
    #[error("corrupt audio header or page checksum: {reason}")]
    CorruptHeader { reason: String },
    #[error("audio decode failed: {reason}")]
    DecodeFailed { reason: String },
    #[error("non-finite floating-point sample (NaN/Inf) at frame {frame_index}")]
    NonFiniteSample { frame_index: u64 },
    #[error("audio asset contains 0 sample frames")]
    EmptyAudio,
}
```

### 2.3 `.meta` 侧车 `AudioImportSettings` 与首次默认规则

保持 `ASSET_META_SCHEMA_VERSION = 2` 与 `ImporterKind::Audio` 不变，在 `me-asset` 定义全局统一的 `AudioLoadType`（由 `me-audio` 直接重导出）与 `AudioImportSettings`，在 `AssetMeta` 新增 `#[serde(default, skip_serializing_if = "AudioImportSettings::is_default")] pub audio: AudioImportSettings`：

```rust
#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum AudioLoadType {
    #[default]
    DecompressOnLoad,
    CompressedInMemory,
    Streaming,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioImportSettings {
    pub load_type: AudioLoadType,
    pub force_to_mono: bool,      // 默认 false
    pub preload_audio_data: bool, // 默认 true
}
```

1. **首次生成 `.meta` 自动启发式（纯 `u64` 整数比较）**：
   当源文件无配对 `.meta` 且通过 `probe_audio_file` 校验时，按双声道 `kira::Frame`（`8 B/帧`）展开体积 `<= 1 MiB`（`1_048_576 B`）或时长 `<= 5.0 s` 判定初始加载类型：
   $$\text{load\_type}_{\text{initial}} = \begin{cases} \text{DecompressOnLoad}, & \text{if } (\text{total\_frames} \times 8 \le 1\,048\,576) \;\lor\; (\text{total\_frames} \le 5 \times \text{u64}(\text{sample\_rate\_hz})) \\ \text{Streaming}, & \text{otherwise} \end{cases}$$
2. **既有 `.meta` 永久保护**：一旦 `<file>.meta` 已存在，重导入、内容替换、配对移动或 `me-cli cook` 一律保留既有 `guid` 与 `audio` 设置，绝不覆盖用户手动配置。
3. **`force_to_mono` 混缩规则**：启用时输出 `effective_channels = 1`，双声道源按 $M[i] = 0.5 \times (L[i] + R[i])$ 等权平均混缩（PCM 系载荷在烘焙期直接混缩落盘；`OggVorbis` 保留原流避免二次有损编码，烘焙期按混缩后波形计算峰值并在运行时解码块内执行 $0.5 \times (L + R)$）。
4. **`preload_audio_data` 驻留真值**：
   - `DecompressOnLoad`：`true` 在加载期解压驻留 `DecompressedPcmF32(Arc<[f32]>)`；`false` 仅驻留 `AudioClipHeader`，首次播放或显式预加载时物化。
   - `CompressedInMemory`：`true` 在加载期驻留压缩字节 `CompressedBytes(Arc<[u8]>)`（不展开 PCM）；`false` 延迟至首次播放读入。
   - `Streaming`：无论 `preload_audio_data` 真假，加载期均仅读取并校验 `AudioClipHeader`（返回 `StreamedFile { mcook_path, payload_offset, payload_byte_len }`，常驻样本 `0 B`），严禁整段读入堆内存。

### 2.4 `MECOOK02` 烘焙布局、`AudioClipHeader` 与定位表

音频烘焙沿用 `CookCache` 的分片布局和 `MECOOK02` 外层信封。当前桌面 `me-cli cook` 的缓存根是 `Library/Cache`，发布包的长流载荷由 §4.2 按 GUID 放入 `Library/AudioStreams`。信封为 `[0..8] b"MECOOK02"`、`[8..40] body_blake3`、`[40..44] hdr_len: u32 LE`、`[44..44+hdr_len] rkyv_header`、`[44+hdr_len..EOF] payload_section`。

1. **对齐与 `O(1)` 流式打开契约**：
   - 因偏移 `44` 仅 4 字节对齐，读取 `rkyv_header` 时必须仅将该 `hdr_len` 字节（通常 `< 4 KiB`）拷入 `rkyv::util::AlignedVec` 后执行 `rkyv::access` 校验与反序列化。
   - `Streaming` 运行时调用 `load_cooked_audio_header` 仅执行 `File::read_exact` 读取前 `44 + hdr_len` 字节并校验 `file_len == 44 + u64::from(hdr_len) + header.payload_byte_len`，**严禁对大体积流文件执行全文件哈希扫描或整包解压**。
2. **`AudioClipHeader` 与 `AudioSeekPoint` 核心字段**：
   - `AudioClipHeader` 记录：`header_version = 1`、`guid: AssetGuid`、`source_format`（`WavPcmU8 | WavPcmS16Le | WavPcmS24Le | WavFloatF32Le | OggVorbisI`）、`load_type`、`encoding`（`PcmF32Le | PcmI16Le | ZstdChunkedPcmI16Le | OggVorbis`）、`payload_compression`（`None | Zstd`）、`source_channels`、`effective_channels`、`force_to_mono`、`preload_audio_data`、`sample_rate_hz`、`total_frames`、`duration_sec = total_frames as f64 / sample_rate_hz as f64`、`linear_peak ∈ [0.0, 1.0]`、`peak_dbfs`（`linear_peak <= 1e-6` 时固定 `-120.0`，否则 `20.0 * linear_peak.log10()`）、`payload_byte_len`、`ogg_setup_byte_len` 及 `seek_table: Vec<AudioSeekPoint>`。
   - `AudioSeekPoint { sample_frame: u64, byte_offset: u64, byte_len: u32, frame_count: u32 }` 按基准粒度 `AUDIO_SEEK_CHUNK_FRAMES = 4_096` 构建，各项 `frame_count` 累加恒等于 `total_frames`。
3. **载荷编码矩阵与恒定内存烘焙**：
   - `DecompressOnLoad`（WAV/OGG）：`PcmF32Le` + 外层 `Zstd(3)`，`seek_table` 为空，未压缩载荷硬上限 `<= 256 MiB`。
   - `CompressedInMemory`（WAV）：`ZstdChunkedPcmI16Le` + 外层 `None`，每 `4_096` 帧独立 Zstd 压缩块并写入 `seek_table`。
   - `CompressedInMemory` / `Streaming`（OGG）：`OggVorbis` + 外层 `None`，原样写入经两遍流式校验的单流 Ogg 字节，记录 `ogg_setup_byte_len` 与页级 `seek_table`；随机跳转 `target_frame` 时二分查找最大 `sample_frame <= target_frame` 下标 `idx` 并回退至 `seek_table[idx.saturating_sub(1)].byte_offset` 预卷 1 块恢复 Vorbis MDCT 重叠相加窗状态。
   - `Streaming`（WAV）：8/16-bit 采用 `PcmI16Le`、24/32-bit 采用 `PcmF32Le`，外层 `None`，以 `4_096` 帧窗口流式写出并回填 `body_blake3`。
4. **`CookKey` 27 字节确定性标签**：`[0..8] b"audio_v1"` + `[8..24] guid.as_bytes()` + `[24] load_type` + `[25] force_to_mono` + `[26] preload_audio_data`，保证配对移动资产时 `100%` 命中热缓存且不同 GUID 复制品身份隔离。

---

## 3. 长音频分块流式解码、内存预算、混音总线与播控契约

### 3.1 分块流式解码管线与内存预算硬指标

为避免 `kira::sound::streaming` 每流派生 1 个 OS 线程、固定占用 `256 KiB` 带时间戳缓冲且缺失欠载／循环计数遥测的问题，`me-audio` 直接实现 `kira::sound::{SoundData, Sound}` 构建受控流式管线：

```mermaid
flowchart LR
    subgraph Source["受界数据源"]
        S1["RegionFileReader + StreamFileGuard<br/>(.mcook / 源文件切片 + 64 KiB 预读)"]
        S2["SharedBytesCursor<br/>(CompressedInMemory Arc&lt;[u8]&gt;, 0 B 预读)"]
    end
    subgraph Worker["单后台线程 me-audio-stream (轮询最多 8 路活动流)"]
        D["AudioChunkDecoder<br/>STREAM_CHUNK_FRAMES = 4_096 (32 KiB 原地复用)"]
    end
    subgraph SPSC["无锁跨线程边界"]
        R["rtrb::RingBuffer&lt;Frame&gt;<br/>16_384 帧 = 128 KiB"]
        M["Arc&lt;StreamShared&gt;<br/>state / cursor / underrun_count / loop_count"]
    end
    subgraph Mixer["Kira 混音线程 (Cpal / Mock 48 kHz)"]
        P["StreamingSound::process<br/>4 点三次插值重采样 · 音量 · 声像 · 微斜坡"]
    end
    S1 --> D
    S2 --> D
    D -->|"push_chunk"| R
    R -->|"pop (零堆分配)"| P
    D <-->|"Atomic Acquire/Release"| M
    P <-->|"Atomic Acquire/Release"| M
```

1. **核心水位与池常量**：
   - 单步解码块：`STREAM_CHUNK_FRAMES = 4_096`（`32 KiB`，`48 kHz` 下约 `85.33 ms`）；起播 `into_sound()` 同步预热首块（`min(4_096, total_frames)` 帧）消除首帧欠载。
   - 无锁 PCM 环形缓冲：`STREAM_RING_CAPACITY_FRAMES = 16_384`（`16_384 × 8 B = 128 KiB`，`48 kHz` 下约 `341.33 ms`）；空闲槽 `>= 4_096` 时由唯一后台线程 `me-audio-stream` 补水，全部满载或暂停时 `park_timeout(2 ms)` 休眠。
   - 文件预读缓冲：`STREAM_READAHEAD_BYTES = 65_536`（`64 KiB`，仅 `Streaming` 分配，`CompressedInMemory` 为 `0 B`）。
2. **单流与全局内存预算硬上限**：

| 预算层级 / 内存池 | 容量上限 | 内存硬上限 | 超限与释放契约 |
| --- | --- | --- | --- |
| **单条活动 `Streaming` 语音常驻 RAM** | 1 路流槽 | **`<= 512 KiB` (`524_288 B`)** | 环形缓冲 `128 KiB` + 解码块 `32 KiB` + 预读 `64 KiB` + Vorbis 包余量 `32 KiB` + 解码器上下文 `<= 256 KiB`；`stop()` 或损坏当帧整槽归零释放，且**绝不写入 `cached_bytes()`**。 |
| **并发活动文件流池（`StreamingPool`）** | **`8` 路** | **`<= 4 MiB` (`4_194_304 B`)** | `stream_pool_reserved_bytes() <= 4 MiB`；满额触发优先级仲裁或返回 `VoiceLimitExceeded`。 |
| **静态解码 LRU 缓存（`DecompressOnLoad`）** | 默认 **`256` 条** | 默认 **`64 MiB` (`67_108_864 B`)** | 支持 `set_cache_limits`；LRU 淘汰仅移除字典键并扣减 `cached_bytes()`，在播 `Arc<[Frame]>` 强引用安全存活零中断。 |
| **压缩字节 LRU 缓存（`CompressedInMemory`）** | 默认 **`128` 条** | 默认 **`16 MiB` (`16_777_216 B`)** | 支持 `set_compressed_cache_limits`；并发解码槽上限 **`8` 路**（每槽无 `64 KiB` 文件预读，`<= 448 KiB`）。 |
| **全局并发发声句柄池（`GlobalVoices`）** | **`32` 路** | 句柄表 `< 16 KiB` | Kira 底层轨 `sound_capacity = 64`（预留 `5 ms` 微淡出退场槽），逻辑活跃语音严格卡在 `32` 路。 |

3. **`32` 路并发仲裁与 4 键确定性淘汰（`VoiceLimitPolicy`）**：
   - `AudioSource.priority: u8` 默认 `128`（`0` 最高，`255` 最低）。默认策略 `StealLowestPriority`（可切为 `RejectWhenFull`）。
   - 池满时按全序键 `(victim.priority 降序, !victim.looping 优先, quantized_effective_gain 升序, spawn_ordinal 升序)` 选出最弱在播语音；仅当新请求严格优于 `victim` 时下发 `5 ms` 微淡出抢占（`evicted_voice_count += 1`），否则保护既有高优语音并返回 `Err(AudioError::VoiceLimitExceeded)`（`rejected_voice_count += 1`）。
4. **缓冲欠载与中途流损坏保护**：
   - **Underrun**：混音回调遇环空时输出 `Frame::ZERO`、冻结游标并递增 `underrun_count`；恢复供数后施加 `64` 样本（`1.33 ms`）线性微斜坡防爆音。
   - **中途流损坏**：后台线程遇损坏页／CRC 错误／I/O 断开时，向单槽锁存器写入单次 `AudioError::StreamDecodeFailed`、置位 `corrupted = true` 并**当场释放解码器与文件句柄**；混音线程在 `32` 样本内衰减至零并干净卸载该语音，全程零 `panic`。

### 3.2 四总线混音树（`AudioBus`）与实时空间同步

```rust
#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Hash,
    Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum AudioBus {
    Master,
    #[serde(alias = "Bgm")]
    Music,
    #[default]
    Sfx,
    Ui,
}
```

1. **混音拓扑与非破坏编辑器静音门控**：
   - `Master` 绑定 Kira `MainTrackHandle`；`Music`、`Sfx`、`Ui` 分别绑定初始化常驻的 3 条 `TrackHandle` 子轨并汇入 `Master`。
   - 总线有效增益：$G_{\text{eff}}(b) = \text{bus}[b].\text{muted} \;?\; 0.0 : \text{bus}[b].\text{volume}$（$b \in \{\text{Music}, \text{Sfx}, \text{Ui}\}$）；$G_{\text{eff}}(\text{Master}) = (\text{bus}[\text{Master}].\text{muted} \lor \text{editor\_mute\_gate}) \;?\; 0.0 : \text{bus}[\text{Master}].\text{volume}$。
   - `me-editor` 每帧同步 `audio.set_editor_mute(state.game_mute_audio)`（接通 `GameMuteBtn`）；`editor_mute_gate` 独立生效，**严禁篡改任何 `BusState` 的作者音量或静音位**。
2. **`Stage::PostUpdate` 实时空间与参数同步**：
   - 系统显式声明 `.after(me_ecs::propagate_transforms_system)`。
   - 每帧按固定 6 步执行：(1) 回收已结束／损坏／宿主实体销毁或失活的句柄；(2) 提交脏总线增益（`5 ms` Tween）；(3) 仲裁唯一有效 `AudioListener`；(4) 按 `stop -> play -> pause -> resume -> seek` 优先级消费播控请求；(5) 对全部在播／暂停句柄重算逆距离线性衰减 `compute_spatial_gain_pan`、音量（钳制 `[0.0, 2.0]`）与速率 `sanitize_pitch`（非有限回退 `1.0`，硬钳制 `[0.05, 4.0]`），超死区时以 `10 ms` Tween 平滑更新活动句柄；(6) 无头 `MockBackend` 定步推进。

### 3.3 播控状态机（`PlaybackState`）、无缝循环与错误契约

对外状态枚举固定为 `PlaybackState { #[default] Stopped, Playing, Paused }`，五类播控原语严格幂等：

| 当前状态 | `play()` | `pause()` | `resume()` | `stop()` | `seek(frame)` |
| --- | --- | --- | --- | --- | --- |
| `Stopped` | 从帧 `0` 起播 -> `Playing`（`loop_count = 0`, `played_count += 1`） | No-op -> `Stopped` | No-op -> `Stopped` | No-op -> `Stopped` | No-op -> `Stopped` |
| `Playing` | `5 ms` 淡出销毁旧句柄，从帧 `0` 重播 -> `Playing`（零旧槽残留） | `5 ms` 暂停并冻结 `cursor`、停读新块 -> `Paused` | No-op -> `Playing` | `5 ms` 停止并立即释放语音槽／流槽／文件锁 -> `Stopped` | 非循环超界转 `Stopped`；否则跳转至规范化帧并施加 `32` 样本微交叉淡化 -> `Playing` |
| `Paused` | 立即销毁旧暂停句柄，从帧 `0` 重播 -> `Playing` | No-op -> `Paused` | 从冻结 `cursor` 精确续播并唤醒补水 -> `Playing` | `0 ms` 立即释放语音槽／流槽／文件锁 -> `Stopped` | 非循环超界转 `Stopped`；否则更新冻结 `cursor` 并静默预热目标首块 -> `Paused` |

**循环规范化与无缝回绕**：
- 区间规范化：`looping == true` 时，`loop_region: Option<[u64; 2]>` 解析为 `end = raw_end.min(total_frames)`；若 `raw_start >= end` 则告警并回退全片 `[0, total_frames)`，强制保证 `end - start >= 1`，杜绝零跨度死循环。
- `DecompressOnLoad` 直接映射 Kira `Region` 在原 `Arc<[Frame]>` 上零分配切片回绕。
- `Streaming` / `CompressedInMemory` 在 `StreamWorker` 填充 `4_096` 帧块到达 `loop_end` 时，在同一块内无缝定位至 `loop_start`（Ogg 利用预卷块恢复 MDCT 状态）继续填满剩余帧；若接缝阶跃 `|Δs| > 0.02` 自动施加 `32` 帧斜率微过渡消除咔哒声，过零连续波形（`|Δs| <= 0.02`）保持逐比特原样输出；`loop_count` 严格在混音线程实际消费跨过 `loop_end` 当帧递增。

**运行时统一错误枚举 `AudioError`**（保留 `ClipNotFound(String)` 兼容既有调用）：
- `ClipNotFound(String)`、`AssetNotLoaded { clip_id }`、`UnsupportedFormat { clip_id, detail }`、`StreamOpenFailed { clip_id, reason }`、`StreamDecodeFailed { clip_id, frame_offset, reason }`、`VoiceLimitExceeded { pool, active, limit }`、`BackendCommandOverflow { operation }`。

---

## 4. 场景引用、双端生命周期、场景切换与无设备行为

### 4.1 作者态与运行态隔离及场景归档演进

1. **稳定资产引用与向后兼容组件契约**：
   - 定义 `AudioClipRef { #[default] None, BuiltIn(String), Asset { guid: AssetGuid, path: String } }`（`BuiltIn` 仅支持 `"chime"` `523.25 Hz / 0.25 s` 与 `"beep"` `440.0 Hz / 0.15 s`；`Asset` 运行时以 `guid` 为唯一解析真值，保存场景时刷新 `path` 提示，资产暂缺时必须原样保留原 `guid` 与 `path`）。
   - 运行时 `me_audio::AudioSource` 同时保留 `pub clip: AudioClipRef` 与兼容回退字段 `pub clip_id: String`、`pub play_requested: bool`、`pub pitch: f64`（当 `clip == AudioClipRef::None && !clip_id.is_empty()` 时按运行期注册键查找；`AudioSource::default().play_on_awake` 保持 `false`；`AudioListener` 保持单元结构体 `pub struct AudioListener;`），确保 `crates/me-cli/src/bench.rs` 与既有单测**零代码改动兼容**。
   - 场景归档 `EntityRecord` 仅持久化纯作者态结构 `audio_source: Option<SerializedAudioSource>`（含 `clip`、`bus`、`volume: f32`、`pitch: f32`、`looping`、`loop_region`、`priority`、`play_on_awake` 默认 `true`、`spatial`、`min_distance`、`max_distance`，**严禁包含任何请求位、游标或句柄 ID**）与 `audio_listener: Option<SerializedAudioListener>`。
2. **多 `AudioListener` 确定性仲裁**：
   - 收集满足 `SceneHierarchy::is_active(e)` 的全部 `AudioListener` 实体：`0` 个时静默回退 `(Vec3::ZERO, Vec3::X)`；`> 1` 个时按 `(HierarchyOrder(e), record_id_or_bits(e))` 严格升序取首位生效，并以冲突实体集合去重打印 **1 次**告警。
3. **场景 Schema 顺序升版与旧档零差异兼容**：
   - 校准基线 `746624d` 写 `MSCENE24`，尚无音频作者字段。实现合入时以当时主线的 `N = SCENE_SCHEMA_VERSION` 为准，冻结实际二进制布局并递增到 `N + 1`。保留无前缀 v2 和历代解码，核对 `MSCENE22` Canvas、`MSCENE23` 粒子序列帧和 `MSCENE24` 相机字段。历史音频夹具 RON 的作者字段迁移到合入后的实际版本。
   - 旧版 `.mscene.ron`（`v2..=N`）与二进制 `.mscene.bin`（`v2` 及 `MSCENE03..MSCENE{N}`）加载时 `audio_source` 与 `audio_listener` 均无损升级为 `None`，未保存前磁盘字节零改动。

### 4.2 Editor／Player 会话生命周期与场景切换同帧清理

```mermaid
stateDiagram-v2
    [*] --> EditIdle : Editor 启动 (AudioSessionMode::Edit)
    EditIdle --> EditPreview : Inspector Preview Play (独占单槽, 零脏标)
    EditPreview --> EditPreviewPaused : Preview Pause (冻结游标)
    EditPreviewPaused --> EditPreview : Preview Resume
    EditPreview --> EditIdle : Stop / 切选中 / 重导入 / 换场景 (同帧 CloseHandle)
    EditIdle --> PlayActive : 顶栏 Play (快照作者态 + 首帧 play_on_awake)
    EditPreview --> PlayActive : 顶栏 Play (先关预览锁 -> 快照 -> play_on_awake)
    PlayActive --> PlayPaused : 顶栏 Pause (标记 paused_by_editor_session, 冻结游标)
    PlayPaused --> PlayPaused : 顶栏 Step (推进精确 1 个 fixed_dt = 800 帧后重冻结)
    PlayPaused --> PlayActive : 顶栏 Resume (仅恢复会话挂起语音)
    PlayActive --> EditIdle : 顶栏 Stop (全停 + 同帧释放文件锁 + 还原快照/脏标/撤销栈)
    PlayPaused --> EditIdle : 顶栏 Stop (全停 + 同帧释放文件锁 + 还原快照/脏标/撤销栈)
```

1. **Editor 编辑态隔离与独占预览**：
   - `AudioSessionMode::Edit` 下跳过场景 `play_on_awake`。Inspector 提供 `Play / Pause / Stop` 预览控制并占用唯一 `preview_slot`，**严禁置位 `state.scene_dirty` 或写入 `TransactionLog`**；切换选中实体、修改剪辑、重导入资产、切换场景或进入 Play 时同步销毁预览并释放文件锁。
   - 移除 `PlayModeRuntimeBackup` 中冗余的 `audio_sources`／`audio_listeners` 旁路列表，统一由 `capture_scene_document`／`restore_scene_snapshot` 备份与恢复。
2. **Windows 零文件锁残留契约（`StreamFileGuard`）**：
   - 流式文件打开时在 Windows 显式附加 `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE (0x7)`，并封装于 `StreamFileGuard(Arc<Mutex<Option<BufReader<File>>>>)`。
   - 调用 `stop_voice`、`stop_all_voices`、`end_play_session`、实体销毁／失活或切换场景时，**主线程在当前调用栈内同步 `take()` 并 `drop(File)` 完成内核 `CloseHandle`**，无需等待后台解码线程唤醒，保证函数返回同一时刻即可覆盖或 `std::fs::remove_file` 删除源 `.wav`/`.ogg` 文件，零 `os error 32` 冲突。
3. **Player 双态加载与场景切换清理**：
   - `me-player` 在 `build_app` 安装 `AudioPlugin { headless: options.is_headless() }`，预注册 `"chime"`／`"beep"`，接入开发目录与 `me-cli build` 发布包（短音效入 `Library/Cache/`，`Streaming` 长音频入 `Library/AudioStreams/` 按 `AssetGuid` 只读分块流式拉取），首场景恢复后调用 `begin_play_session` 触发有效实体的 `play_on_awake`。
   - **场景切换与重载清理红线**：在 `me_scene::try_restore_scene_snapshot` 入口及进程退出前强制调用 `stop_all_scene_voices(world)`，**同帧清零旧场景全部静态与流式句柄及文件描述符**，严禁跨场景残留幽灵 BGM。

### 4.3 无音频设备与 `--nographics` 确定性行为

1. **三级无设备容错**：
   - `--nographics`／`--verify-*`／`--headless-capture`／`--frame-debug-capture`：直接调用 `AudioEngine::new_headless()`（`48_000 Hz` `MockBackend`），不触碰物理声卡。
   - 桌面模式无声卡或驱动初始化失败：`AudioEngine::new_auto()` 记录 **1 次** `tracing::warn!` 并自动降级至 `48_000 Hz` `MockBackend`，严禁弹窗、崩溃或返回非零退出码。
   - 运行途中物理设备热拔出或流中断：错误回调置位故障标志，下一帧 `Stage::PostUpdate` 自动切至 `MockBackend` 并按原 `cursor` 与 `loop_count` 无缝续跑，记录 **1 次**去重告警。
2. **零浮点漂移时钟与同步流泵送**：
   - `MockBackend` 维护双精度余数累加器 `mock_frame_carry: f64`：每步 $\text{exact} = \text{dt\_sec} \times 48\,000.0 + \text{carry}$，推进 $\Delta F = \lfloor \text{exact} + 10^{-9} \rfloor$ 帧并保留余数（`60 Hz` 单步精确 `800` 帧，`60 × (1/60 s)` 与 `100 × 0.01 s` 均精确推进 `48_000` 帧，零累积漂移）。
   - 无头推进每步调用 `MockBackend::process()` 前，在当前线程同步泵送全部 `Playing` 流式解码器补足环形缓冲，彻底消除 CI 紧循环下的线程调度竞态。

---

## 5. 原创可测音频夹具与精确验收真值

所有夹具统一存放于 `assets/audio-streaming-mvp/`（配对提交 `schema_version: 2, importer: Audio` 的 `.meta` 侧车并通过 `npm run check:asset-meta`），由纯 Rust 确定性数学公式程序化生成，100% 原创。

### 5.1 夹具 1：原创短循环 WAV（`sfx_pulse_loop.wav`）

- **路径与导入配置**：`assets/audio-streaming-mvp/audio/sfx_pulse_loop.wav`（`load_type: DecompressOnLoad, force_to_mono: false, preload_audio_data: true`）。
- **容器与精确尺寸**：标准 RIFF `WAVE_FORMAT_PCM (0x0001)`，$F_s = 48\,000\text{ Hz}$，立体声 `2 ch`，`16-bit Signed LE`（`block_align = 4`），总帧数 **$N = 24\,000$ 帧**，精确时长 **$0.500\,000\text{ s}$**，文件总字节 **`96_044 B`**（`44 B` 头 + `96_000 B` 数据）。
- **合成公式**（$n \in [0, 23\,999]$，量化 `q = round(x * 32768.0).clamp(-32768, 32767) as i16`，解码 `q as f32 / 32768.0`）：
  $$\theta_L(n) = \frac{2\pi \cdot 121 n}{24\,000}, \quad x_L(n) = 0.45 \sin\theta_L(n) - 0.05 \sin\bigl(3\theta_L(n)\bigr)$$
  $$\theta_R(n) = \frac{2\pi \cdot 182 n}{24\,000}, \quad x_R(n) = -0.50 \sin^2\left(\frac{\pi n}{24\,000}\right)\Bigl(0.90 \cos\theta_R(n) + 0.10 \cos\bigl(3\theta_R(n)\bigr)\Bigr)$$

| 检验项 / 帧索引 $n$ | 时间点 $t$ | 左声道（`i16` / 解码 `f32`） | 右声道（`i16` / 解码 `f32`） | 确定性验收断言 |
| --- | --- | --- | --- | --- |
| 第 `0` 帧（起点） | `0.000000 s` | `0` / `+0.00000000` | `0` / `+0.00000000` | 双声道精确过零起点 |
| 第 `4_800` 帧 | `0.100000 s` | `+14987` / `+0.45736694` | `+3947` / `+0.12045288` | 循环 3 圈后 `1.600 s` 游标落点真值 |
| 第 `6_000` 帧 | `0.125000 s` | `+16384` / `+0.50000000` | `+8192` / `+0.25000000` | 左声道全局正峰值 `+0.50000000` |
| 第 `12_000` 帧 | `0.250000 s` | `0` / `+0.00000000` | `-16384` / `-0.50000000` | 右声道全局负峰值 `-0.50000000` |
| 第 `18_000` 帧 | `0.375000 s` | `-16384` / `-0.50000000` | `+8192` / `+0.25000000` | 左声道全局负峰值 `-0.50000000` |
| 第 `23_999` 帧（尾帧） | `0.499979 s` | `-312` / `-0.00952148` | `0` / `+0.00000000` | 尾帧非零守卫，下帧无缝跨回 `n = 0` |
| 全局峰值与静态内存 | 全片 `0.500 s` | `linear_peak = 0.5000` | `peak_dbfs = -6.0206 dBFS` | `cached_bytes()` 精确增加 **`192_000 B`**（`24_000 × 8 B = 187.50 KiB`） |
| 循环回绕断言 | 推进 `1.600 s`（`96 × 1/60 s = 76_800` 帧） | — | — | `state == Playing`、`voice_loop_count == 3`、`voice_position_frames == 4_800` |

### 5.2 夹具 2：原创长流式 OGG（`bgm_horizon_stream.ogg`）

- **路径与导入配置**：`assets/audio-streaming-mvp/audio/bgm_horizon_stream.ogg`（`load_type: Streaming, force_to_mono: false, preload_audio_data: true`）。
- **容器与精确尺寸**：单逻辑流 Ogg Vorbis I，$F_s = 48\,000\text{ Hz}$，立体声 `2 ch`（质量档 `q = 0.4`），净总帧数 **$N_{\text{bgm}} = 3\,072\,000$ 帧**，精确时长 **$64.000\,000\text{ s}$**（对比静态全量展开基准 `3_072_000 × 8 B = 24_576_000 B = 23.4375 MiB`）。
- **合成公式**（$n \in [0, 3\,071\,999],\; t = n / 48\,000.0$）：
  - 首尾 `24_000` 帧（`0.500 s`）平滑闭合窗 $W_{\text{edge}}(n)$（首段 $\sin^2(\pi n / 48\,000)$，中段 `1.0`，尾段 $\sin^2(\pi(3\,072\,000 - n)/48\,000)$）；
  - 独立慢呼吸包络 $B_L(n) = 0.80 + 0.10(1 - \cos(8\pi n / 3\,072\,000))$，$B_R(n) = 0.80 + 0.10(1 + \sin(12\pi n / 3\,072\,000))$；
  - 九和弦载波 $C_L(t) = 0.50\cos(220\pi t) + 0.30\cos(330\pi t) + 0.20\cos(660\pi t)$，$C_R(t) = 0.45\cos(220\pi t) + 0.35\cos(495\pi t) + 0.20\cos(660\pi t)$；
  - 输出 $y_{L,R}(n) = \sqrt{0.5} \cdot W_{\text{edge}}(n) \cdot B_{L,R}(n) \cdot C_{L,R}(t)$。源 PCM 精确线性峰值 **`0.70710678`**（**`-3.0103 dBFS`**，位于 $n = 384\,000$ 左声道及 $n = 1\,152\,000$ 双声道）；Vorbis 解码后断言 `total_frames == 3_072_000`、`peak_dbfs ∈ [-3.50, -2.50] dBFS`。

**长流式全生命周期与内存红线逐步真值表**（`looping = true, pitch = 1.0, bus = AudioBus::Music`，`48_000 Hz` `MockBackend`）：

| 步骤 | 执行动作 | 推进帧数 $\Delta F$ | `PlaybackState` | `loop_count` | `position_frames`（时间） | 内存、句柄与文件锁硬断言 |
| --- | --- | --- | --- | --- | --- | --- |
| **S0** | 进入 Play 首帧触发 `play_on_awake` | `0` | `Playing` | `0` | `0` (`0.000 s`) | `cached_bytes() == 0`；`active_stream_count() == 1`；`0 < stream_pool_reserved_bytes() <= 524_288`（`<= 512 KiB`） |
| **S1** | 推进 `10.000 s`（`600 × 1/60 s`） | `+480_000` | `Playing` | `0` | `480_000` (`10.000 s`) | `cached_bytes() == 0`；`stream_pool_reserved_bytes() <= 524_288`；`underrun_count() == 0`；双声道输出 RMS `> 0.10` 且 `rms_L != rms_R` |
| **S2** | 触发 `pause` 并维持暂停 `5.000 s` | `0`（本流冻结） | `Paused` | `0` | **`480_000` (`10.000 s`)** | 游标零漂移保持 `480_000`；暂停期间文件流新增读取字节数为 `0` |
| **S3** | 触发 `resume` 并推进 `2.000 s`（`120 × 1/60 s`） | `+96_000` | `Playing` | `0` | `576_000` (`12.000 s`) | 从 `480_000` 连续累加至 `576_000`，零爆音跳变 |
| **S4** | `seek(2_976_000)`（`62.000 s`）后推进 `5.000 s`（`+240_000` 帧） | `Seek + 240_000` | `Playing` | **`1`** | **`144_000` (`3.000 s`)** | `2_976_000 + 240_000 = 3_072_000 + 144_000`；跨 `64.000 s` 尾界无缝回绕，`stream_pool_reserved_bytes() <= 524_288` |
| **S5** | 执行切换场景或 Editor `Stop` | — | `Stopped` | — | `0` | `active_voice_count() == 0`；`active_stream_count() == 0`；`stream_pool_reserved_bytes() == 0`；**同帧在 Windows 对该 `.ogg` 副本执行覆盖写入与 `std::fs::remove_file` 立即返回 `Ok(())`** |

### 5.3 实现阶段定向验证清单

实现单须随代码提交以下定向测试（开发期执行 `cargo test --offline -p me-asset -p me-audio -p me-scene` 及 `python scripts/check-arch.py`，双端后台验证按批次规则登记 `docs/testing-batches.md`）：

1. **资产准入与烘焙（`me-asset`）**：覆盖 4 种合法 WAV 位深与单流 Vorbis OGG 往返（`AI-01/02`）、`.mp3`/`>2ch`/超采样率/ADPCM/`RF64`/Opus/Chained Ogg/截断/CRC 失败/`NaN`/空文件精确错误码与零残留侧车（`AI-03..07`）、首次默认 `load_type` 边界与既有 `.meta` 保留（`AI-08/09`）、`force_to_mono` 峰值计算与偏移 `44` 对齐读取（`AI-10/11`）。
2. **流式混音与状态机（`me-audio`）**：覆盖两套原创夹具采样／峰值／时长／`<= 512 KiB` 内存红线与 `S0..S5` 逐步真值、四总线独立增益与 `editor_mute_gate` 非破坏恢复、LRU 淘汰不断在播 `Arc`、`32` 路并发与 `8` 路流池 4 键抢占、中途损坏 Ogg 页安全停止不崩溃。
3. **场景兼容与双端会话（`me-scene` / `me-editor` / `me-player`）**：覆盖 §4.1 归档升版和历史读档见证、多 `AudioListener` 确定性仲裁、Inspector 预览零脏标、Play／Pause／Step／Stop、场景切换同帧释放 Windows 文件锁，以及 `--nographics` 双端零报错退出 `0`。

### 5.4 当前接线与固定候选判据（`task_d29aeba1`）

基线 `rewrite/v2@746624d`。现有 `crates/me-audio/src/lib.rs` 提供 Kira 静态语音、AudioSource／AudioListener、自动与 Mock 后端。Editor 通过 `AudioPlugin` 注册内置音效并在 `PlayModeRuntimeBackup` 旁路备份组件；Player 主会话尚无对应音频接线。以下提交均可读且尚未进入 HEAD。

| 范围 | 可复用产物与集成差额 |
| --- | --- |
| 导入与播放 | `cd22abe` 的有界解码、共享工作线程、混音、句柄和驻留统计可复用。先齐备 §2 所需 `me-asset` 导入、侧车、音频头及 Cook，再接运行时。历史补丁包含基于 Symphonia 的有界解码派生模块，移植时保留许可并用实际分块和驻留测量验收。保留现有内置音效、`clip_id` 和运行请求兼容。 |
| Editor 与场景 | `124c7ef` 的 Importer、波形、Inspector、混音与输入使用测试宿主。接通真实导入、共享引擎和场景事务，按 §4.1 顺延归档并以正式快照替换旁路备份。Player 复用同一场景音频会话，自然退出、Stop 或换场景均走共享同步清理。 |
| 夹具与验证 | `a7b97d2` 的两个音频、Main／Switch 场景、四对侧车和 `scripts/verify-audio-streaming.py` 可复用。拆分并迁移历史 Editor 驱动至实际实现及行数门禁。历史 Player 报告只覆盖 S0／S1，固定候选须用真实宿主补齐 S0～S5，并分别登记开发项目和 Windows 发布包的证据。 |

- **分块和内存。** S0～S5 的精确缓存断言使用只保留 Horizon 的隔离场景副本，避免带 Preload 的 Pulse 改变静态缓存基线。记录活跃槽的实际保留容量、峰值与 backing 文件的载荷字节数、实际读取区间及 PCM 来源。资源挂载只有头部，开始播放的有界预读量须小于完整长 OGG 载荷。单流 ≤512 KiB、八路流池 ≤4 MiB，长流从未记入静态 PCM 缓存。短 WAV 单独验证静态缓存净增 192,000 B、推进 76,800 帧后回绕 3 次且游标 4,800 帧。
- **固定步、暂停和清理。** 双端 Mock 以 48 kHz 推进同一脚本化步骤。无额外 Step 的 S3 为 576,000 帧；采用 AUD-07 的一次 Step 时，从 S2 的 480,000 到 480,800，接着 Resume 两秒到 576,800。Seek 独立定位，S4 均回到 144,000 帧、回绕计数 1。暂停稳定后新增读量为零。Stop、销毁和切场景返回时，旧语音、旧流槽及实际 backing 句柄归零，旧工作请求不得重开句柄。用无音源的 Switch 验证零残留。Windows 在隔离副本上对实际 backing 和源文件验证即时覆盖／删除，并对账已归零的打开句柄数。
- **无设备与原生听测。** 强制 Mock 路径核对双端固定步、真实 PCM 与无图形／无设备退出。另向实际自动后端初始化注入设备打开失败，验证一次告警及 48 kHz 降级，运行期模拟设备丢失再独立验证游标与循环次数连续。Mock PCM 只支持量化接缝／声像核对。物理声卡听感、热拔插和窗口交互分别按 UE §5.3 的 DESK-AUD-01～04 现场登记。
- **共同候选。** 实现完成后一次构建固定 Release Editor／Player／CLI。按 §2～5、[UE §5](audio-streaming-ue.md) 与 `scripts/verify-audio-streaming.py --candidate <SHA> --bin-dir <候选目录>` 跑 AUD-01～12、相关跨包回归和 Windows 发布包流式加载。台账登记候选、三程序 SHA-256、命令、逐项通过／失败／未执行及回执路径。原生听测复用同一候选与夹具。
