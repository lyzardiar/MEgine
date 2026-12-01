use super::{AUDIO_SEEK_CHUNK_FRAMES, AudioImportError, AudioSourceFormat, Layout, bytes, corrupt, sample, truncated};
use crate::AssetError;
use std::io::{Read, Seek, SeekFrom};

pub(super) struct Wav {
    pub layout: Layout,
    offset: u64,
    align: usize,
}

impl Wav {
    pub fn read(file: &mut (impl Read + Seek), file_len: u64) -> Result<Self, AssetError> {
        let mut riff = [0; 12];
        bytes(file, &mut riff, "RIFF/WAVE header")?;
        let end = 8 + u64::from(u32::from_le_bytes(riff[4..8].try_into().unwrap()));
        if end != file_len || end < 12 {
            return Err(truncated("RIFF size does not match file length"));
        }

        let mut format = None;
        let mut data = None;
        let mut offset = 12;
        while offset < end {
            if end - offset < 8 { return Err(truncated("RIFF chunk header")); }
            file.seek(SeekFrom::Start(offset))?;
            let mut header = [0; 8];
            bytes(file, &mut header, "RIFF chunk header")?;
            let len = u32::from_le_bytes(header[4..8].try_into().unwrap());
            let start = offset + 8;
            offset = start + u64::from(len) + u64::from(len & 1);
            if offset > end { return Err(truncated("RIFF chunk or its padding extends past EOF")); }
            match &header[..4] {
                b"fmt " => {
                    if format.is_some() { return Err(corrupt("multiple WAV fmt chunks")); }
                    format = Some(read_format(file, len)?);
                }
                b"data" => {
                    if format.is_none() || data.is_some() { return Err(corrupt("WAV requires a single data chunk after fmt")); }
                    data = Some((start, len));
                }
                _ => {}
            }
        }
        let (source_format, channels, rate, align) = format.ok_or_else(|| truncated("missing WAV fmt chunk"))?;
        let (offset, len) = data.ok_or_else(|| truncated("missing WAV data chunk"))?;
        if len as usize % align != 0 { return Err(truncated("WAV data length is not a multiple of block alignment")); }
        let frames = u64::from(len) / align as u64;
        if frames == 0 { return Err(AudioImportError::EmptyAudio.into()); }
        Ok(Self { layout: Layout { source_format, channels, rate, frames }, offset, align })
    }

    pub fn decode(&self, file: &mut (impl Read + Seek), mut chunk: impl FnMut(&[f32]) -> Result<(), AssetError>) -> Result<(), AssetError> {
        let channels = self.layout.channels as usize;
        let width = self.align / channels;
        let mut raw = [0; AUDIO_SEEK_CHUNK_FRAMES * 8];
        let mut samples = [0.0; AUDIO_SEEK_CHUNK_FRAMES * 2];
        file.seek(SeekFrom::Start(self.offset))?;
        let mut frame = 0;
        while frame < self.layout.frames {
            let frames = (self.layout.frames - frame).min(AUDIO_SEEK_CHUNK_FRAMES as u64) as usize;
            let raw = &mut raw[..frames * self.align];
            bytes(file, raw, "WAV sample data")?;
            for (i, src) in raw.chunks_exact(width).enumerate() {
                samples[i] = match self.layout.source_format {
                    AudioSourceFormat::WavPcmU8 => f32::from(src[0]) / 128.0 - 1.0,
                    AudioSourceFormat::WavPcmS16Le => f32::from(i16::from_le_bytes(src.try_into().unwrap())) / 32768.0,
                    AudioSourceFormat::WavPcmS24Le => (i32::from_le_bytes([0, src[0], src[1], src[2]]) >> 8) as f32 / 8388608.0,
                    AudioSourceFormat::WavFloatF32Le => sample(f32::from_le_bytes(src.try_into().unwrap()), frame + (i / channels) as u64)?,
                    AudioSourceFormat::OggVorbisI => unreachable!(),
                };
            }
            chunk(&samples[..frames * channels])?;
            frame += frames as u64;
        }
        Ok(())
    }
}

fn read_format(file: &mut impl Read, len: u32) -> Result<(AudioSourceFormat, u16, u32, usize), AssetError> {
    if len < 16 { return Err(truncated("WAV fmt chunk shorter than 16 bytes")); }
    let mut fmt = [0; 40];
    let read_len = (len as usize).min(fmt.len());
    bytes(file, &mut fmt[..read_len], "WAV fmt chunk")?;
    let word = |offset| u16::from_le_bytes(fmt[offset..offset + 2].try_into().unwrap());
    let dword = |offset| u32::from_le_bytes(fmt[offset..offset + 4].try_into().unwrap());
    let tag = word(0);
    let channels = word(2);
    let rate = dword(4);
    let bits = word(14);
    let unsupported = || AudioImportError::UnsupportedWavEncoding { format_tag: tag, bits_per_sample: bits };
    super::validate_layout(channels, rate)?;
    let encoding = if tag == 0xfffe {
        if len < 40 || word(16) < 22 || 18 + u32::from(word(16)) > len { return Err(truncated("WAVE_FORMAT_EXTENSIBLE fmt data")); }
        const GUID_SUFFIX: [u8; 12] = [0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113];
        if fmt[28..40] != GUID_SUFFIX { return Err(unsupported().into()); }
        match dword(24) {
            1 if word(18) == bits => 1,
            3 => 3,
            _ => return Err(unsupported().into()),
        }
    } else { tag };
    let source_format = match (encoding, bits) {
        (1, 8) => AudioSourceFormat::WavPcmU8,
        (1, 16) => AudioSourceFormat::WavPcmS16Le,
        (1, 24) => AudioSourceFormat::WavPcmS24Le,
        (3, 32) => AudioSourceFormat::WavFloatF32Le,
        _ => return Err(unsupported().into()),
    };
    let align = channels * (bits / 8);
    if word(12) != align || dword(8) != rate * u32::from(align) { return Err(corrupt("inconsistent WAV block alignment or byte rate")); }
    Ok((source_format, channels, rate, usize::from(align)))
}
