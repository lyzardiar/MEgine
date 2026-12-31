use super::{AUDIO_SEEK_CHUNK_FRAMES, AudioImportError, AudioSourceFormat, AudioSourceKind, CheckedReader, Layout, bytes, check_cancelled, corrupt,
    decode_error, sample, truncated, validate_layout};
use crate::AssetError;
use std::{fs::File, io::{self, BufReader, Read, Seek, SeekFrom}, sync::atomic::AtomicBool};
use symphonia::{
    core::{
        codecs::{CodecParameters, audio::{AudioDecoder, AudioDecoderOptions, well_known::{CODEC_ID_AAC, CODEC_ID_FLAC, CODEC_ID_MP3}}},
        errors::Error as CodecError,
        formats::{FormatOptions, FormatReader, TrackType},
        io::{MediaSource, MediaSourceStream},
    },
    default::{codecs::{AacDecoder, FlacDecoder, MpaDecoder}, formats::{AdtsReader, FlacReader, MpaReader}},
};

const MAX_PACKET_FRAMES: usize = 65_535;

pub(super) struct Compressed {
    kind: AudioSourceKind,
    pub layout: Layout,
    pub linear_peak: f32,
}

impl Compressed {
    pub fn read(kind: AudioSourceKind, file: &mut File, file_len: u64, max_frames: u64, cancelled: &AtomicBool) -> Result<Self, AssetError> {
        let adts_frames = if kind == AudioSourceKind::Aac {
            let offset = stream_offset(kind, file, file_len)?;
            Some(read_adts_frames(file, offset, file_len, max_frames, cancelled)?)
        } else { None };
        let mut linear_peak = 0.0_f32;
        let layout = walk(kind, file, file_len, max_frames, cancelled, |samples| {
            linear_peak = samples.iter().fold(linear_peak, |peak, value| peak.max(value.abs()));
            Ok(())
        })?;
        if adts_frames.is_some_and(|frames| frames != layout.frames) { return Err(corrupt("ADTS sample count differs from decoded audio")); }
        Ok(Self { kind, layout, linear_peak })
    }

    pub fn decode(&self, file: &mut File, file_len: u64, cancelled: &AtomicBool, mut chunk: impl FnMut(&[f32]) -> Result<(), AssetError>) -> Result<(), AssetError> {
        // The cooked seek table uses fixed-size frame windows independent of the source packet sizes.
        let block_samples = AUDIO_SEEK_CHUNK_FRAMES * usize::from(self.layout.channels);
        let mut block = Vec::with_capacity(block_samples);
        let layout = walk(self.kind, file, file_len, self.layout.frames, cancelled, |mut samples| {
            while !samples.is_empty() {
                let take = samples.len().min(block_samples - block.len());
                block.extend_from_slice(&samples[..take]);
                samples = &samples[take..];
                if block.len() == block_samples {
                    chunk(&block)?;
                    block.clear();
                }
            }
            Ok(())
        })?;
        if (layout.channels, layout.rate, layout.frames) != (self.layout.channels, self.layout.rate, self.layout.frames) {
            return Err(corrupt("compressed source layout changed between scan and decode"));
        }
        if !block.is_empty() { chunk(&block)?; }
        Ok(())
    }
}

fn walk(kind: AudioSourceKind, file: &mut File, file_len: u64, max_frames: u64, cancelled: &AtomicBool,
    mut chunk: impl FnMut(&[f32]) -> Result<(), AssetError>,
) -> Result<Layout, AssetError> {
    check_cancelled(cancelled)?;
    let offset = stream_offset(kind, file, file_len)?;
    file.seek(SeekFrom::Start(offset))?;
    let input = Input { file, cancelled, offset, len: file_len - offset, position: 0 };
    let stream = MediaSourceStream::new(Box::new(input), Default::default());
    let options = FormatOptions::default();
    let (source_format, expected_codec, mut reader): (_, _, Box<dyn FormatReader + '_>) = match kind {
        AudioSourceKind::Mp3 => (AudioSourceFormat::Mp3, CODEC_ID_MP3, Box::new(MpaReader::try_new(stream, options).map_err(codec_error)?)),
        AudioSourceKind::Flac => (AudioSourceFormat::Flac, CODEC_ID_FLAC, Box::new(FlacReader::try_new(stream, options).map_err(codec_error)?)),
        AudioSourceKind::Aac => (AudioSourceFormat::AacAdtsLc, CODEC_ID_AAC, Box::new(AdtsReader::try_new(stream, options).map_err(codec_error)?)),
        _ => unreachable!("compressed source kind"),
    };
    let track = reader.default_track(TrackType::Audio).ok_or_else(|| corrupt("missing compressed audio track"))?;
    let Some(CodecParameters::Audio(params)) = track.codec_params.as_ref() else { return Err(corrupt("missing compressed codec parameters")); };
    if reader.tracks().len() != 1 || params.codec != expected_codec { return Err(corrupt("unexpected compressed audio codec or track count")); }
    let track_id = track.id;
    let expected_frames = if kind == AudioSourceKind::Flac { track.num_frames } else { None };
    let channels = params.channels.as_ref().map_or(0, |channels| channels.count());
    let channels = u16::try_from(channels).unwrap_or(u16::MAX);
    let rate = params.sample_rate.unwrap_or_default();
    validate_layout(channels, rate)?;
    let mut options = AudioDecoderOptions::default();
    options.verify = kind == AudioSourceKind::Flac;
    let mut decoder: Box<dyn AudioDecoder> = match kind {
        AudioSourceKind::Mp3 => Box::new(MpaDecoder::try_new(params, &options).map_err(codec_error)?),
        AudioSourceKind::Flac => Box::new(FlacDecoder::try_new(params, &options).map_err(codec_error)?),
        AudioSourceKind::Aac => Box::new(AacDecoder::try_new(params, &options).map_err(codec_error)?),
        _ => unreachable!("compressed source kind"),
    };
    let channels_usize = usize::from(channels);
    let mut samples = Vec::new();
    let mut frames = 0u64;
    loop {
        check_cancelled(cancelled)?;
        let Some(packet) = reader.next_packet().map_err(codec_error)? else { break; };
        if packet.track_id != track_id { return Err(corrupt("unexpected compressed audio packet track")); }
        let decoded = decoder.decode(&packet).map_err(codec_error)?;
        let count = decoded.frames();
        if count == 0 { continue; }
        if decoded.spec().channels().count() != channels_usize || decoded.spec().rate() != rate || count > MAX_PACKET_FRAMES {
            return Err(decode_error("unexpected compressed audio packet layout"));
        }
        let end = frames.checked_add(count as u64).filter(|end| *end <= max_frames)
            .ok_or_else(|| decode_error("audio exceeds the decoded frame budget"))?;
        samples.resize(count * channels_usize, 0.0);
        decoded.copy_to_slice_interleaved(samples.as_mut_slice());
        for (index, value) in samples.iter_mut().enumerate() { *value = sample(*value, frames + (index / channels_usize) as u64)?; }
        chunk(&samples)?;
        frames = end;
    }
    if frames == 0 { return Err(AudioImportError::EmptyAudio.into()); }
    if expected_frames.is_some_and(|expected| expected != 0 && expected != frames) {
        return Err(truncated("FLAC STREAMINFO sample count differs from decoded data"));
    }
    if decoder.finalize().verify_ok == Some(false) { return Err(corrupt("FLAC sample verification failed")); }
    Ok(Layout { source_format, channels, rate, frames })
}

fn stream_offset(kind: AudioSourceKind, file: &mut File, file_len: u64) -> Result<u64, AssetError> {
    let mut offset = 0;
    let mut header = [0; 10];
    file.rewind()?;
    let count = file_len.min(header.len() as u64) as usize;
    bytes(file, &mut header[..count], "compressed audio header")?;
    if matches!(kind, AudioSourceKind::Mp3 | AudioSourceKind::Aac) && header[..count].starts_with(b"ID3") {
        if count < header.len() { return Err(truncated("ID3 metadata header")); }
        if !(2..=4).contains(&header[3]) || header[6..10].iter().any(|byte| byte & 0x80 != 0) {
            return Err(corrupt("invalid ID3 metadata header"));
        }
        let footer = header[3] == 4 && header[5] & 0x10 != 0;
        let tag_len = header[6..10].iter().fold(0u64, |len, byte| len << 7 | u64::from(*byte));
        offset = tag_len + if footer { 20 } else { 10 };
        if file_len.saturating_sub(offset) < 4 { return Err(truncated("audio data after ID3 metadata")); }
        file.seek(SeekFrom::Start(offset))?;
        bytes(file, &mut header[..4], "audio data after ID3 metadata")?;
    }
    if !kind.matches_stream_header(&header[..count]) { return Err(corrupt("compressed audio header does not match its container")); }
    if kind == AudioSourceKind::Aac && header[2] >> 6 != 1 { return Err(decode_error("ADTS AAC requires the AAC-LC profile")); }
    Ok(offset)
}

fn read_adts_frames(file: &mut File, offset: u64, file_len: u64, max_frames: u64, cancelled: &AtomicBool) -> Result<u64, AssetError> {
    file.seek(SeekFrom::Start(offset))?;
    let mut input = BufReader::new(CheckedReader { reader: file, cancelled });
    let mut remaining = file_len - offset;
    let mut frames = 0u64;
    let mut stream_config = None;
    while remaining != 0 {
        check_cancelled(cancelled)?;
        let mut header = [0; 7];
        bytes(&mut input, &mut header, "ADTS frame header")?;
        if !AudioSourceKind::Aac.matches_stream_header(&header) { return Err(corrupt("invalid ADTS frame sync")); }
        if header[2] >> 6 != 1 { return Err(decode_error("ADTS AAC requires the AAC-LC profile")); }
        let config = (header[2] & 0x3d, header[3] & 0xc0);
        if *stream_config.get_or_insert(config) != config { return Err(corrupt("ADTS channel configuration or sample rate changed")); }
        if header[6] & 3 != 0 { return Err(decode_error("ADTS requires one AAC block per frame")); }
        let header_len = if header[1] & 1 == 0 { 9 } else { 7 };
        let frame_len = (usize::from(header[3] & 3) << 11) | (usize::from(header[4]) << 3) | usize::from(header[5] >> 5);
        if frame_len <= header_len { return Err(corrupt("ADTS frame has no AAC payload")); }
        remaining = remaining.checked_sub(frame_len as u64).ok_or_else(|| truncated("ADTS frame payload"))?;
        frames = frames.checked_add(1024).filter(|frames| *frames <= max_frames).ok_or_else(|| decode_error("audio exceeds the decoded frame budget"))?;
        input.seek_relative((frame_len - header.len()) as i64)?;
    }
    Ok(frames)
}

fn codec_error(error: CodecError) -> AssetError {
    match error {
        CodecError::IoError(ref error) if error.kind() == io::ErrorKind::UnexpectedEof => truncated(error.to_string()),
        CodecError::IoError(error) => error.into(),
        other => decode_error(other.to_string()),
    }
}

struct Input<'a> {
    file: &'a mut File,
    cancelled: &'a AtomicBool,
    offset: u64,
    len: u64,
    position: u64,
}

impl Read for Input<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        check_cancelled(self.cancelled)?;
        let size = (self.len - self.position).min(bytes.len() as u64) as usize;
        let size = self.file.read(&mut bytes[..size])?;
        self.position += size as u64;
        Ok(size)
    }
}

impl Seek for Input<'_> {
    fn seek(&mut self, seek: SeekFrom) -> io::Result<u64> {
        check_cancelled(self.cancelled)?;
        let position = match seek {
            SeekFrom::Start(position) => i128::from(position),
            SeekFrom::End(offset) => i128::from(self.len) + i128::from(offset),
            SeekFrom::Current(offset) => i128::from(self.position) + i128::from(offset),
        };
        let position = u64::try_from(position).ok().filter(|position| *position <= self.len)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "compressed audio seek outside source"))?;
        self.file.seek(SeekFrom::Start(self.offset + position))?;
        self.position = position;
        Ok(position)
    }
}

impl MediaSource for Input<'_> {
    fn is_seekable(&self) -> bool { true }
    fn byte_len(&self) -> Option<u64> { Some(self.len) }
}
