//! Decodes only the currently requested source-frame window.
use crate::{AudioError, residency::{AudioFileClip, SharedBytesCursor, StreamReadTrace, pcm_frame}, streaming::STREAM_CHUNK_FRAMES};
use kira::{Frame, sound::static_sound::{StaticSoundData, StaticSoundSettings}};
use me_asset::{AudioClipHeader, AudioLoadType, AudioPayloadEncoding, AudioPayloadCompression};
use std::io::{Cursor, Read, SeekFrom};
use std::sync::{Arc, atomic::AtomicU64};
use symphonia::core::{
    codecs::{CodecParameters, audio::{AudioDecoder, AudioDecoderOptions, well_known::CODEC_ID_VORBIS}},
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType},
    io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions},
    units::Timestamp,
};

const PCM_BLOCK_BYTES: usize = STREAM_CHUNK_FRAMES * 2 * 4;
const VORBIS_PACKET_FRAMES: usize = 4096;

pub(crate) enum Decoder {
    Pcm(Pcm),
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    Chunked(Chunked),
    Vorbis(Box<Vorbis>),
}

impl Decoder {
    pub fn open(file: &AudioFileClip, bytes: Option<Arc<[u8]>>, reads: Arc<AtomicU64>, files: Arc<AtomicU64>, voice_reads: Arc<AtomicU64>, trace: Option<StreamReadTrace>) -> Result<Self, AudioError> {
        let header = &file.header;
        let input: Box<dyn MediaSource> = if let Some(bytes) = bytes {
            Box::new(SharedBytesCursor(Cursor::new(bytes)))
        } else {
            Box::new(file.open(reads, files, header.encoding != AudioPayloadEncoding::OggVorbis, Some(voice_reads), trace)?)
        };
        let error = |reason: String| AudioError::StreamOpenFailed { clip_id: header.guid.to_string(), reason };
        if header.payload_compression != AudioPayloadCompression::None { return Err(error("unexpected streaming payload compression".into())); }
        let channels = usize::from(header.effective_channels);
        let decoder = match header.encoding {
            AudioPayloadEncoding::PcmI16Le | AudioPayloadEncoding::PcmF32Le => Self::Pcm(Pcm {
                input, channels, float: header.encoding == AudioPayloadEncoding::PcmF32Le,
                raw: vec![0; STREAM_CHUNK_FRAMES * channels * if header.encoding == AudioPayloadEncoding::PcmF32Le { 4 } else { 2 }].into_boxed_slice(),
                cursor: 0,
            }),
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            AudioPayloadEncoding::ZstdChunkedPcmI16Le if header.load_type == AudioLoadType::CompressedInMemory => Self::Chunked(Chunked {
                input, header: header.clone(), raw: vec![0; STREAM_CHUNK_FRAMES * channels * 2].into_boxed_slice(),
                compressed: Vec::new(), cached: None,
            }),
            AudioPayloadEncoding::OggVorbis => Self::Vorbis(Box::new(Vorbis::new(input, header.clone()).map_err(error)?)),
            _ => return Err(error("unsupported streaming encoding".into())),
        };
        Ok(decoder)
    }

    pub fn reserved_codec_bytes(&self) -> usize {
        match self {
            Self::Pcm(pcm) => pcm.raw.len(),
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Self::Chunked(pcm) => pcm.raw.len() + pcm.compressed.capacity(),
            Self::Vorbis(vorbis) => vorbis.codec.resident_bytes() + size_of_val(&*vorbis.leftover),
        }
    }

    pub fn read(&mut self, index: u64, frames: &mut [Frame]) -> Result<(), String> {
        match self {
            Self::Pcm(decoder) => decoder.read(index, frames),
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Self::Chunked(decoder) => decoder.read(index, frames),
            Self::Vorbis(decoder) => decoder.read(index, frames),
        }
    }

    pub fn load_static(file: &AudioFileClip, reads: Arc<AtomicU64>, files: Arc<AtomicU64>) -> Result<StaticSoundData, AudioError> {
        let header = &file.header;
        let mut input = file.open(reads, files, false, None, None)?;
        let error = |reason| AudioError::StreamDecodeFailed { clip_id: header.guid.to_string(), frame_offset: 0, reason };
        if header.encoding != AudioPayloadEncoding::PcmF32Le { return Err(error("static audio must contain float PCM".into())); }
        let channels = usize::from(header.effective_channels);
        let frame_size = channels * 4;
        let count = usize::try_from(header.total_frames).ok().filter(|n| *n <= (256 << 20) / frame_size)
            .ok_or_else(|| error("static audio exceeds the 256 MiB decoded payload limit".into()))?;
        let mut read: Box<dyn Read> = match header.payload_compression {
            AudioPayloadCompression::None => Box::new(&mut input),
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            AudioPayloadCompression::Zstd => {
                let mut decoder = zstd::stream::read::Decoder::new(&mut input).map_err(|e| error(e.to_string()))?;
                decoder.window_log_max(23).map_err(|e| error(e.to_string()))?;
                Box::new(decoder)
            }
            #[cfg(any(target_arch = "wasm32", target_os = "android"))]
            AudioPayloadCompression::Zstd => return Err(error("Android and Web audio require uncompressed PCM".into())),
        };
        let mut frames = Vec::with_capacity(count);
        let mut raw = [0; PCM_BLOCK_BYTES];
        for offset in (0..count).step_by(STREAM_CHUNK_FRAMES) {
            let len = (count - offset).min(STREAM_CHUNK_FRAMES) * frame_size;
            read.read_exact(&mut raw[..len]).map_err(|e| error(e.to_string()))?;
            for sample in raw[..len].chunks_exact(frame_size) {
                frames.push(pcm_frame(sample, channels, true).map_err(error)?);
            }
        }
        if read.read(&mut raw[..1]).map_err(|e| error(e.to_string()))? != 0 { return Err(error("static audio has trailing PCM".into())); }
        Ok(StaticSoundData {
            frames: frames.into(), sample_rate: header.sample_rate_hz,
            settings: StaticSoundSettings::default(), slice: None,
        })
    }
}

pub(crate) struct Pcm {
    input: Box<dyn MediaSource>,
    channels: usize,
    float: bool,
    raw: Box<[u8]>,
    cursor: u64,
}

impl Pcm {
    fn read(&mut self, index: u64, frames: &mut [Frame]) -> Result<(), String> {
        let width = self.channels * if self.float { 4 } else { 2 };
        if index != self.cursor {
            self.input.seek(SeekFrom::Start(index.checked_mul(width as u64).ok_or("PCM offset overflow")?)).map_err(|e| e.to_string())?;
        }
        let raw = &mut self.raw[..frames.len() * width];
        self.input.read_exact(raw).map_err(|e| e.to_string())?;
        for (frame, sample) in frames.iter_mut().zip(raw.chunks_exact(width)) { *frame = pcm_frame(sample, self.channels, self.float)?; }
        self.cursor = index + frames.len() as u64;
        Ok(())
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) struct Chunked {
    input: Box<dyn MediaSource>,
    header: Arc<AudioClipHeader>,
    raw: Box<[u8]>,
    compressed: Vec<u8>,
    cached: Option<usize>,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
impl Chunked {
    fn read(&mut self, mut frame: u64, mut out: &mut [Frame]) -> Result<(), String> {
        let channels = self.header.effective_channels as usize;
        let width = channels * 2;
        while !out.is_empty() {
            let table = &self.header.seek_table;
            let block = table.partition_point(|point| point.sample_frame <= frame).checked_sub(1).ok_or("missing PCM seek point")?;
            let point = &table[block];
            let offset = (frame - point.sample_frame) as usize;
            let len = (point.frame_count as usize).checked_sub(offset).filter(|n| *n > 0).ok_or("PCM seek table gap")?;
            let count = len.min(out.len());
            if self.cached != Some(block) {
                let bytes = point.byte_len as usize;
                if bytes > self.raw.len() + 1024 || point.frame_count as usize * width > self.raw.len() {
                    return Err("compressed PCM block exceeds chunk limit".into());
                }
                self.compressed.resize(bytes, 0);
                self.input.seek(SeekFrom::Start(point.byte_offset)).map_err(|e| e.to_string())?;
                self.input.read_exact(&mut self.compressed).map_err(|e| e.to_string())?;
                let expected = point.frame_count as usize * width;
                let actual = zstd::bulk::decompress_to_buffer(&self.compressed, &mut self.raw[..expected]).map_err(|e| e.to_string())?;
                if actual != expected { return Err("compressed PCM block has incorrect size".into()); }
                self.cached = Some(block);
            }
            let (next, rest) = out.split_at_mut(count);
            for (sample, raw) in next.iter_mut().zip(self.raw[offset * width..(offset + count) * width].chunks_exact(width)) {
                *sample = pcm_frame(raw, channels, false)?;
            }
            frame += count as u64;
            out = rest;
        }
        Ok(())
    }
}

pub(crate) struct Vorbis {
    format: Box<dyn FormatReader>,
    codec: Box<crate::vorbis::VorbisDecoder>,
    header: Arc<AudioClipHeader>,
    track: u32,
    next: u64,
    leftover_start: u64,
    leftover_len: usize,
    leftover: Box<[Frame]>,
}

impl Vorbis {
    fn new(input: Box<dyn MediaSource>, header: Arc<AudioClipHeader>) -> Result<Self, String> {
        let input = crate::ogg_input::OggInput::new(input, header.clone()).map_err(|e| e.to_string())?;
        let stream = MediaSourceStream::new(Box::new(input), MediaSourceStreamOptions::default());
        let format = Box::new(symphonia::default::formats::OggReader::try_new(stream, FormatOptions::default()).map_err(|e| e.to_string())?);
        let track = format.default_track(TrackType::Audio).ok_or("Vorbis audio track missing")?;
        let Some(CodecParameters::Audio(params)) = track.codec_params.as_ref() else { return Err("Vorbis audio codec missing".into()); };
        if params.codec != CODEC_ID_VORBIS || params.sample_rate != Some(header.sample_rate_hz) || format.tracks().len() != 1 {
            return Err("unexpected Ogg codec, rate or track count".into());
        }
        let codec_budget = if header.load_type == AudioLoadType::Streaming { 128 << 10 } else { 116 << 10 };
        let codec = Box::new(crate::vorbis::VorbisDecoder::try_new(params, &AudioDecoderOptions::default(), codec_budget).map_err(|e| e.to_string())?);
        let track = track.id;
        let leftover = vec![Frame::ZERO; codec.max_packet_frames()].into_boxed_slice();
        Ok(Self { format, codec, header, track, next: 0, leftover_start: 0, leftover_len: 0, leftover })
    }

    fn seek(&mut self, target: u64) -> Result<(), String> {
        let table = &self.header.seek_table;
        let point = table.partition_point(|point| point.sample_frame <= target).saturating_sub(2);
        let preroll = table.get(point).map_or(target.saturating_sub(STREAM_CHUNK_FRAMES as u64), |p| p.sample_frame).min(target);
        // The Ogg demuxer locates the preceding page and adds the codec's random-access period.
        // Decode the discarded window, then copy only samples at/after the requested frame.
        self.format.seek(SeekMode::Accurate, SeekTo::Timestamp { ts: Timestamp::new(preroll as i64), track_id: self.track }).map_err(|e| e.to_string())?;
        self.codec.reset();
        self.leftover_len = 0;
        Ok(())
    }

    fn read(&mut self, mut target: u64, mut frames: &mut [Frame]) -> Result<(), String> {
        let already_decoded = target >= self.leftover_start && target.saturating_add(frames.len() as u64) <= self.leftover_start + self.leftover_len as u64;
        if target != self.next && !already_decoded { self.seek(target)?; }
        while !frames.is_empty() {
            if self.leftover_len != 0 && target >= self.leftover_start && target < self.leftover_start + self.leftover_len as u64 {
                let offset = (target - self.leftover_start) as usize;
                let count = (self.leftover_len - offset).min(frames.len());
                let (part, rest) = frames.split_at_mut(count);
                part.copy_from_slice(&self.leftover[offset..offset + count]);
                target += count as u64;
                frames = rest;
                continue;
            }
            let packet = self.format.next_packet().map_err(|e| e.to_string())?.ok_or("truncated Vorbis stream")?;
            if packet.track_id != self.track || packet.data.len() > 32768 { return Err("unexpected Vorbis packet".into()); }
            let buffer = self.codec.decode(&packet).map_err(|e| e.to_string())?;
            if buffer.frames() == 0 { continue; }
            let start = u64::try_from(packet.pts.get()).map_err(|_| "negative Vorbis packet timestamp")?;
            if start > target { return Err("non-contiguous Vorbis samples".into()); }
            if start + buffer.frames() as u64 <= target { continue; }
            let count = buffer.frames();
            let channels = buffer.spec().channels().count();
            if channels != self.header.source_channels as usize || !(1..=2).contains(&channels) || count > VORBIS_PACKET_FRAMES {
                return Err("unexpected Vorbis sample layout".into());
            }
            let mut unpacked = [0.0f32; VORBIS_PACKET_FRAMES * 2];
            buffer.copy_to_slice_interleaved(&mut unpacked[..count * channels]);
            for (sample, frame) in unpacked[..count * channels].chunks_exact(channels).zip(&mut self.leftover[..count]) {
                let [l, r] = [sample[0], sample[channels - 1]];
                if !l.is_finite() || !r.is_finite() { return Err("non-finite Vorbis sample".into()); }
                *frame = Frame::new(l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0));
                if self.header.force_to_mono { *frame = frame.as_mono(); }
            }
            self.leftover_start = start;
            self.leftover_len = count;
        }
        self.next = target;
        Ok(())
    }
}
