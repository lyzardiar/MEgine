#![cfg_attr(not(feature = "audio-decode"), allow(dead_code, unused_imports))]
use super::{COOKER_VERSION, CookCache, CookKey};
use crate::{AssetError, AssetMeta, AudioImportSettings, AudioLoadType, ImporterKind};
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use std::{fs::{self, File, OpenOptions}, io::{self, Read, Seek, Write}, path::{Path, PathBuf}};

use std::sync::atomic::{AtomicBool, Ordering};

mod envelope;
mod source_kind;
pub use source_kind::AudioSourceKind;
#[cfg(feature = "audio-decode")]
mod compressed;
#[cfg(feature = "audio-decode")]
mod ogg;
#[cfg(feature = "audio-decode")]
mod vorbis_guard;
#[cfg(feature = "audio-decode")]
mod wav;
#[cfg(all(test, feature = "audio-decode"))]
mod tests;

pub const AUDIO_SEEK_CHUNK_FRAMES: usize = 4096;
const MAX_DECOMPRESSED_BYTES: u64 = 256 << 20;
const MAX_SEEK_POINTS: usize = 500_000;

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum AudioImportError {
    #[error("unsupported audio extension '.{ext}' (expected .wav, .ogg, .mp3, .flac, or .aac)")]
    UnsupportedExtension { ext: String },
    #[error("container magic '{detected}' does not match file extension '.{ext}'")]
    ContainerExtensionMismatch { ext: String, detected: String },
    #[error("RF64/BW64 64-bit WAV containers are not supported")]
    Rf64Unsupported,
    #[error("unsupported WAV encoding (format_tag=0x{format_tag:04x}, bits_per_sample={bits_per_sample})")]
    UnsupportedWavEncoding { format_tag: u16, bits_per_sample: u16 },
    #[error("unsupported Ogg codec '{codec}' (only single-stream Vorbis I is supported)")]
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum AudioSourceFormat { WavPcmU8, WavPcmS16Le, WavPcmS24Le, WavFloatF32Le, OggVorbisI, Mp3, Flac, AacAdtsLc }

#[derive(Clone, Copy, Debug, Eq, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum AudioPayloadEncoding { PcmF32Le, PcmI16Le, ZstdChunkedPcmI16Le, OggVorbis }

#[derive(Clone, Copy, Debug, Eq, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum AudioPayloadCompression { None, Zstd }

#[derive(Clone, Copy, Debug, Eq, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct AudioSeekPoint {
    pub sample_frame: u64,
    pub byte_offset: u64,
    pub byte_len: u32,
    pub frame_count: u32,
}

#[derive(Clone, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct AudioClipHeader {
    pub header_version: u32,
    pub guid: AssetGuid,
    pub source_format: AudioSourceFormat,
    pub load_type: AudioLoadType,
    pub encoding: AudioPayloadEncoding,
    pub payload_compression: AudioPayloadCompression,
    pub source_channels: u16,
    pub effective_channels: u16,
    pub force_to_mono: bool,
    pub preload_audio_data: bool,
    pub sample_rate_hz: u32,
    pub total_frames: u64,
    pub duration_sec: f64,
    pub linear_peak: f32,
    pub peak_dbfs: f32,
    pub payload_byte_len: u64,
    pub ogg_setup_byte_len: u32,
    pub seek_table: Vec<AudioSeekPoint>,
}

/// File-backed clip. Only its metadata is loaded, regardless of residency mode.
#[derive(Clone, Debug, PartialEq)]
pub struct CookedAudioClip {
    pub header: AudioClipHeader,
    pub path: PathBuf,
    pub payload_offset: u64,
}

/// Opens a cooked artifact with exactly one envelope and header read.
pub fn load_cooked_audio_header(path: &Path) -> Result<CookedAudioClip, AssetError> {
    envelope::load(path)
}

/// Read a portable audio archive header from an already verified, bounded APK entry.
pub fn read_portable_audio_header(input: &mut impl Read, len: u64) -> Result<(AudioClipHeader, u64), AssetError> {
    envelope::read_mobile_header(input, len)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioProbe {
    pub source_format: AudioSourceFormat,
    pub source_channels: u16,
    pub sample_rate_hz: u32,
    pub total_frames: u64,
    pub linear_peak: f32,
}

#[derive(Clone, Copy)]
struct Layout { source_format: AudioSourceFormat, channels: u16, rate: u32, frames: u64 }

#[cfg(feature = "audio-decode")]
enum Format { Wav(wav::Wav), Ogg(ogg::Ogg), Compressed(compressed::Compressed) }

#[cfg(feature = "audio-decode")]
struct Source { file: File, metadata: fs::Metadata, format: Format }

fn check_cancelled(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Ordering::Relaxed) { Err(io::Error::other("Audio import cancelled")) } else { Ok(()) }
}

struct CheckedReader<'a, R> { reader: &'a mut R, cancelled: &'a AtomicBool }

impl<R: Read> Read for CheckedReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        check_cancelled(self.cancelled)?;
        self.reader.read(buf)
    }
}
impl<R: Seek> Seek for CheckedReader<'_, R> {
    fn seek(&mut self, position: io::SeekFrom) -> io::Result<u64> {
        check_cancelled(self.cancelled)?;
        self.reader.seek(position)
    }
}

#[cfg(feature = "audio-decode")]
impl Source {
    fn open(path: &Path) -> Result<Self, AssetError> {
        Self::open_bounded(path, u64::MAX, u64::MAX, &AtomicBool::new(false))
    }

    fn open_bounded(path: &Path, max_bytes: u64, max_frames: u64, cancelled: &AtomicBool) -> Result<Self, AssetError> {
        check_cancelled(cancelled)?;
        let extension = || path.extension().and_then(|ext| ext.to_str()).unwrap_or_default().to_ascii_lowercase();
        let kind = AudioSourceKind::from_path(path).ok_or_else(|| AudioImportError::UnsupportedExtension { ext: extension() })?;
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || crate::file::is_link(&metadata) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "audio source must be a regular file").into());
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Allow readers and atomic replacement while excluding in-place edits during import.
            options.share_mode(0x5);
        }
        let mut file = options.open(path)?;
        let metadata = file.metadata()?;
        if metadata.len() > max_bytes { return Err(decode_error("audio exceeds the source byte budget")); }
        let mut prefix = [0; 12];
        let prefix_len = usize::try_from(metadata.len().min(prefix.len() as u64)).unwrap();
        bytes(&mut file, &mut prefix[..prefix_len], "audio container magic")?;
        if prefix_len < 4 { return Err(truncated("audio container magic")); }
        let head = &prefix[..4];
        if kind == AudioSourceKind::Wav && matches!(head, b"RF64" | b"BW64") { return Err(AudioImportError::Rf64Unsupported.into()); }
        if kind == AudioSourceKind::Wav && head == b"RIFF" && prefix_len < 12 { return Err(truncated("RIFF/WAVE header")); }
        if !kind.matches_header(&prefix[..prefix_len]) {
            return Err(AudioImportError::ContainerExtensionMismatch { ext: extension(), detected: String::from_utf8_lossy(head).escape_default().to_string() }.into());
        }
        file.rewind()?;
        let mut input = CheckedReader { reader: &mut file, cancelled };
        let format = match kind {
            AudioSourceKind::Wav => Format::Wav(wav::Wav::read(&mut input, metadata.len())?),
            AudioSourceKind::Ogg => Format::Ogg(ogg::Ogg::read(&mut input, metadata.len())?),
            _ => Format::Compressed(compressed::Compressed::read(kind, &mut file, metadata.len(), max_frames, cancelled)?),
        };
        Ok(Self { file, metadata, format })
    }

    fn layout(&self) -> Layout {
        match &self.format { Format::Wav(wav) => wav.layout, Format::Ogg(ogg) => ogg.layout, Format::Compressed(compressed) => compressed.layout }
    }

    fn decode(&mut self, cancelled: &AtomicBool, chunk: impl FnMut(&[f32]) -> Result<(), AssetError>) -> Result<(), AssetError> {
        match &self.format {
            Format::Wav(wav) => wav.decode(&mut self.file, chunk),
            Format::Ogg(ogg) => ogg.decode(&mut self.file, chunk),
            Format::Compressed(compressed) => compressed.decode(&mut self.file, self.metadata.len(), cancelled, chunk),
        }
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    fn key(&mut self, meta: &AssetMeta, portable: bool, cancelled: &AtomicBool) -> Result<CookKey, AssetError> {
        let mut tag = [0; 27];
        tag[..8].copy_from_slice(if portable { b"audio_r1" } else { b"audio_v1" });
        tag[8..24].copy_from_slice(meta.guid.as_bytes());
        tag[24] = match meta.audio.load_type { AudioLoadType::DecompressOnLoad => 0, AudioLoadType::CompressedInMemory => 1, AudioLoadType::Streaming => 2 };
        tag[25] = u8::from(meta.audio.force_to_mono);
        tag[26] = u8::from(meta.audio.preload_audio_data);
        let mut hash = blake3::Hasher::new();
        hash.update(&COOKER_VERSION.to_le_bytes());
        hash.update(&tag);
        self.file.rewind()?;
        hash.update_reader(CheckedReader { reader: &mut self.file, cancelled })?;
        self.check_unchanged()?;
        Ok(CookKey(*hash.finalize().as_bytes()))
    }

    fn check_unchanged(&self) -> Result<(), AssetError> {
        let current = self.file.metadata()?;
        if current.len() != self.metadata.len() || current.modified()? != self.metadata.modified()? {
            return Err(decode_error("audio source changed during import"));
        }
        Ok(())
    }
}

/// Visit validated, interleaved source samples without cooking or publishing any files.
/// The callback receives channel count, total sample frames and the next complete frames.
/// Discard partial results on error. The byte limit applies before container parsing.
#[cfg(feature = "audio-decode")]
pub fn visit_audio_samples(
    path: &Path, max_bytes: u64, max_frames: u64, visit: impl FnMut(u16, u64, &[f32]),
) -> Result<(), AssetError> {
    visit_audio_samples_cancellable(path, max_bytes, max_frames, &AtomicBool::new(false), visit)
}

/// Interruptible container scan and sample decode for selection-scoped previews.
#[cfg(feature = "audio-decode")]
pub fn visit_audio_samples_cancellable(
    path: &Path, max_bytes: u64, max_frames: u64, cancelled: &AtomicBool,
    mut visit: impl FnMut(u16, u64, &[f32]),
) -> Result<(), AssetError> {
    let mut source = Source::open_bounded(path, max_bytes, max_frames, cancelled)?;
    let layout = source.layout();
    if layout.frames > max_frames { return Err(decode_error("audio exceeds the decoded frame budget")); }
    let mut remaining = layout.frames;
    source.decode(cancelled, |samples| {
        let channels = usize::from(layout.channels);
        if samples.len() % channels != 0 { return Err(corrupt("incomplete decoded sample frame")); }
        let frames = samples.len() / channels;
        remaining = remaining.checked_sub(frames as u64).ok_or_else(|| corrupt("decoded past the declared frame count"))?;
        check_cancelled(cancelled)?;
        visit(layout.channels, layout.frames, samples);
        Ok(())
    })?;
    if remaining != 0 { return Err(truncated("incomplete decoded audio")); }
    source.check_unchanged()
}

#[cfg(feature = "audio-decode")]
pub fn probe_audio_file(path: &Path) -> Result<AudioProbe, AssetError> {
    let mut source = Source::open(path)?;
    let layout = source.layout();
    let mut peak = 0f32;
    if let Format::Compressed(compressed) = &source.format { peak = compressed.linear_peak; }
    else { source.decode(&AtomicBool::new(false), |chunk| { peak = chunk.iter().fold(peak, |peak, value| peak.max(value.abs())); Ok(()) })?; }
    source.check_unchanged()?;
    Ok(AudioProbe { source_format: layout.source_format, source_channels: layout.channels, sample_rate_hz: layout.rate, total_frames: layout.frames, linear_peak: peak })
}

/// Validate, cook, and publish a first-time sidecar. Authored sidecar bytes are preserved on reimport.
#[cfg(all(not(any(target_arch = "wasm32", target_os = "android")), feature = "audio-decode"))]
pub fn import_audio(cache: &CookCache, path: &Path, relative: &str) -> Result<(AssetMeta, CookedAudioClip), AssetError> {
    import_audio_cancellable(cache, path, relative, &AtomicBool::new(false), || Ok(()))
}

/// Import on behalf of a selection-scoped worker. Cancellation discards staged output.
/// Recheck the caller's source revision immediately before publication. Once a new
/// sidecar is published, finish publishing its matching locator.
#[cfg(all(not(any(target_arch = "wasm32", target_os = "android")), feature = "audio-decode"))]
pub fn import_audio_cancellable(
    cache: &CookCache, path: &Path, relative: &str, cancelled: &AtomicBool,
    validate_revision: impl Fn() -> io::Result<()>,
) -> Result<(AssetMeta, CookedAudioClip), AssetError> {
    let mut source = Source::open_bounded(path, u64::MAX, u64::MAX, cancelled)?;
    let sidecar = AssetMeta::sidecar_path(path);
    let existing = read_sidecar(path, relative)?;
    let meta = existing.clone().unwrap_or_else(|| {
        let layout = source.layout();
        let mut meta = AssetMeta::for_path(relative, ImporterKind::Audio);
        meta.audio = AudioImportSettings::for_source(layout.frames, layout.rate);
        meta
    });
    let (key, clip) = cook_source(cache, &mut source, &meta, false, cancelled)?;
    check_cancelled(cancelled)?;
    validate_revision()?;
    if existing.is_none() && let Err(err) = me_project::atomic_ron(&sidecar, &meta, false) {
        if let Some(saved) = read_sidecar(path, relative)? {
            let (key, clip) = cook_source(cache, &mut Source::open_bounded(path, u64::MAX, u64::MAX, cancelled)?, &saved, false, cancelled)?;
            check_cancelled(cancelled)?;
            validate_revision()?;
            crate::audio_index::publish_locator(cache.root(), saved.guid, key)?;
            return Ok((saved, clip));
        }
        return Err(io::Error::other(err.to_string()).into());
    }
    crate::audio_index::publish_locator(cache.root(), meta.guid, key)?;
    Ok((meta, clip))
}

/// Cook with supplied settings. Callers that author settings own the sidecar write.
#[cfg(all(not(any(target_arch = "wasm32", target_os = "android")), feature = "audio-decode"))]
pub fn cook_audio(cache: &CookCache, path: &Path, meta: &AssetMeta) -> Result<CookedAudioClip, AssetError> {
    let (key, clip) = cook_source(cache, &mut Source::open(path)?, meta, false, &AtomicBool::new(false))?;
    crate::audio_index::publish_locator(cache.root(), meta.guid, key)?;
    Ok(clip)
}

/// Cook MECOOK2R audio for packages whose runtime uses bounded raw PCM and Vorbis readers.
#[cfg(all(not(any(target_arch = "wasm32", target_os = "android")), feature = "audio-decode"))]
pub fn cook_audio_portable(cache: &CookCache, path: &Path, meta: &AssetMeta) -> Result<CookedAudioClip, AssetError> {
    let (key, clip) = cook_source(cache, &mut Source::open(path)?, meta, true, &AtomicBool::new(false))?;
    crate::audio_index::publish_locator(cache.root(), meta.guid, key)?;
    Ok(clip)
}

pub(crate) fn read_sidecar(path: &Path, relative: &str) -> Result<Option<AssetMeta>, AssetError> {
    let sidecar = AssetMeta::sidecar_path(path);
    match fs::symlink_metadata(sidecar) {
        Ok(meta) if meta.is_file() && !crate::file::is_link(&meta) => Ok(Some(AssetMeta::read(path, relative, ImporterKind::Audio)?)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, "audio sidecar must be a regular file").into()),
    }
}

#[cfg(all(not(any(target_arch = "wasm32", target_os = "android")), feature = "audio-decode"))]
fn cook_source(cache: &CookCache, source: &mut Source, meta: &AssetMeta, portable: bool, cancelled: &AtomicBool) -> Result<(CookKey, CookedAudioClip), AssetError> {
    if meta.guid.is_zero() || !matches!(meta.importer, ImporterKind::Audio | ImporterKind::Raw) {
        return Err(decode_error("invalid audio sidecar GUID or importer"));
    }
    let layout = source.layout();
    let (encoding, compression) = payload_format(layout.source_format, meta.audio.load_type, portable);
    let channels = if meta.audio.force_to_mono { 1 } else { layout.channels };
    let frame_bytes = u64::from(channels) * 4;
    let raw_bytes = layout.frames.checked_mul(frame_bytes).ok_or_else(|| decode_error("audio frame count overflow"))?;
    if meta.audio.load_type == AudioLoadType::DecompressOnLoad && raw_bytes > MAX_DECOMPRESSED_BYTES {
        return Err(decode_error("DecompressOnLoad PCM exceeds 256 MiB"));
    }
    if let Format::Ogg(ogg) = &source.format { ogg.check_backing_limits(meta.audio.load_type)?; }
    let key = source.key(meta, portable, cancelled)?;
    let target = cache.path_for(key);
    if let Ok(clip) = envelope::load_with_format(&target, portable)
        && clip.header.guid == meta.guid && clip.header.load_type == meta.audio.load_type
        && clip.header.force_to_mono == meta.audio.force_to_mono && clip.header.preload_audio_data == meta.audio.preload_audio_data
    {
        return Ok((key, clip));
    }

    let (_temporary, mut payload) = envelope::stage(cache.root())?;
    let mut writer = PcmWriter::new(layout.channels, channels, encoding, meta.audio.load_type != AudioLoadType::DecompressOnLoad);
    let (setup_len, seek_table) = if encoding == AudioPayloadEncoding::OggVorbis {
        source.decode(cancelled, |samples| { check_cancelled(cancelled)?; writer.consume(samples, &mut io::sink()) })?;
        source.file.rewind()?;
        io::copy(&mut CheckedReader { reader: &mut source.file, cancelled }, &mut payload)?;
        let Format::Ogg(ogg) = &mut source.format else { unreachable!() };
        (ogg.setup_len, std::mem::take(&mut ogg.seek_table))
    } else if compression == AudioPayloadCompression::Zstd {
        let mut encoder = zstd::stream::write::Encoder::new(&mut payload, 3)?;
        encoder.set_pledged_src_size(Some(raw_bytes))?;
        source.decode(cancelled, |samples| { check_cancelled(cancelled)?; writer.consume(samples, &mut encoder) })?;
        encoder.finish()?;
        (0, Vec::new())
    } else {
        source.decode(cancelled, |samples| { check_cancelled(cancelled)?; writer.consume(samples, &mut payload) })?;
        (0, std::mem::take(&mut writer.seek_table))
    };
    source.check_unchanged()?;
    let linear_peak = writer.peak;
    let header = AudioClipHeader {
        header_version: 1, guid: meta.guid, source_format: layout.source_format, load_type: meta.audio.load_type, encoding,
        payload_compression: compression, source_channels: layout.channels, effective_channels: channels, force_to_mono: meta.audio.force_to_mono,
        preload_audio_data: meta.audio.preload_audio_data, sample_rate_hz: layout.rate, total_frames: layout.frames,
        duration_sec: layout.frames as f64 / f64::from(layout.rate), linear_peak, peak_dbfs: peak_dbfs(linear_peak),
        payload_byte_len: payload.stream_position()?, ogg_setup_byte_len: setup_len, seek_table,
    };
    payload.rewind()?;
    Ok((key, envelope::publish(&target, header, &mut CheckedReader { reader: &mut payload, cancelled }, portable)?))
}

fn peak_dbfs(peak: f32) -> f32 { if peak <= 1.0e-6 { -120.0 } else { 20.0 * peak.log10() } }

fn payload_format(source: AudioSourceFormat, load: AudioLoadType, portable: bool) -> (AudioPayloadEncoding, AudioPayloadCompression) {
    use AudioPayloadEncoding::*;
    let encoding = match (source, load) {
        (_, AudioLoadType::DecompressOnLoad) => return (PcmF32Le, if portable { AudioPayloadCompression::None } else { AudioPayloadCompression::Zstd }),
        (AudioSourceFormat::OggVorbisI, _) => OggVorbis,
        (_, AudioLoadType::CompressedInMemory) => if portable { PcmI16Le } else { ZstdChunkedPcmI16Le },
        (AudioSourceFormat::WavPcmU8 | AudioSourceFormat::WavPcmS16Le, AudioLoadType::Streaming) => PcmI16Le,
        (_, AudioLoadType::Streaming) => PcmF32Le,
    };
    (encoding, AudioPayloadCompression::None)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
struct PcmWriter {
    source_channels: usize,
    channels: usize,
    encoding: AudioPayloadEncoding,
    indexed: bool,
    peak: f32,
    frame: u64,
    offset: u64,
    seek_table: Vec<AudioSeekPoint>,
    raw: Vec<u8>,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
impl PcmWriter {
    fn new(source: u16, effective: u16, encoding: AudioPayloadEncoding, indexed: bool) -> Self {
        Self { source_channels: usize::from(source), channels: usize::from(effective), encoding, indexed, peak: 0., frame: 0,
            offset: 0, seek_table: Vec::new(), raw: Vec::with_capacity(AUDIO_SEEK_CHUNK_FRAMES * usize::from(effective) * 4) }
    }

    fn consume(&mut self, samples: &[f32], dest: &mut impl Write) -> Result<(), AssetError> {
        self.raw.clear();
        let is_float = self.encoding == AudioPayloadEncoding::PcmF32Le;
        let store_pcm = self.encoding != AudioPayloadEncoding::OggVorbis;
        for frame in samples.chunks_exact(self.source_channels) {
            let mono = [0.5 * (frame[0] + frame[self.source_channels - 1])];
            let frame = if self.channels == 1 { &mono[..] } else { frame };
            for &value in frame {
                self.peak = self.peak.max(value.abs());
                if store_pcm && is_float { self.raw.extend_from_slice(&value.to_le_bytes()); }
                else if store_pcm {
                    let q = if value.is_finite() { (value * 32768.).round().clamp(-32768., 32767.) as i16 } else { 0 };
                    self.raw.extend_from_slice(&q.to_le_bytes());
                }
            }
        }
        if !store_pcm { return Ok(()); }
        let compressed;
        let encoded = if self.encoding == AudioPayloadEncoding::ZstdChunkedPcmI16Le {
            compressed = zstd::bulk::compress(&self.raw, 3)?;
            &compressed
        } else { &self.raw };
        dest.write_all(encoded)?;
        let frames = (samples.len() / self.source_channels) as u32;
        if self.indexed {
            if self.seek_table.len() == MAX_SEEK_POINTS { return Err(decode_error("PCM seek index exceeds header limit")); }
            self.seek_table.push(AudioSeekPoint { sample_frame: self.frame, byte_offset: self.offset, byte_len: encoded.len() as u32, frame_count: frames });
        }
        self.frame += u64::from(frames);
        self.offset += encoded.len() as u64;
        Ok(())
    }
}

fn validate_layout(channels: u16, sample_rate_hz: u32) -> Result<(), AssetError> {
    if !(1..=2).contains(&channels) { return Err(AudioImportError::UnsupportedChannelCount { channels }.into()); }
    if !(8_000..=96_000).contains(&sample_rate_hz) { return Err(AudioImportError::UnsupportedSampleRate { sample_rate_hz }.into()); }
    Ok(())
}

fn sample(value: f32, frame_index: u64) -> Result<f32, AssetError> {
    if !value.is_finite() { return Err(AudioImportError::NonFiniteSample { frame_index }.into()); }
    Ok(value.clamp(-1., 1.))
}

fn bytes(reader: &mut impl Read, buffer: &mut [u8], what: &str) -> Result<(), AssetError> {
    reader.read_exact(buffer).map_err(|err| if err.kind() == io::ErrorKind::UnexpectedEof { truncated(what) } else { err.into() })
}

fn truncated(reason: impl Into<String>) -> AssetError { AudioImportError::TruncatedData { reason: reason.into() }.into() }
fn corrupt(reason: impl Into<String>) -> AssetError { AudioImportError::CorruptHeader { reason: reason.into() }.into() }
fn decode_error(reason: impl Into<String>) -> AssetError { AudioImportError::DecodeFailed { reason: reason.into() }.into() }
