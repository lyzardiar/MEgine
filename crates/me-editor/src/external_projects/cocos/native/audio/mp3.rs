//! Decode short Creator MP3 effects at import. Only the resulting PCM asset
//! participates in native audio cooking, playback, and packaging.
use std::io::Cursor;
use symphonia_bundle_mp3::{MpaDecoder, MpaReader};
use symphonia_core::{
    codecs::{
        CodecParameters,
        audio::{AudioDecoder, AudioDecoderOptions, well_known::CODEC_ID_MP3},
    },
    formats::{FormatOptions, FormatReader, TrackType},
    io::MediaSourceStream,
};

const MAX_PCM: usize = 16 * 1024 * 1024;
const HEADER: usize = 44;

fn stream_start(bytes: &[u8]) -> Result<usize, String> {
    if !bytes.starts_with(b"ID3") {
        return Ok(0);
    }
    if bytes.len() < 10 || !(2..=4).contains(&bytes[3]) || bytes[6..10].iter().any(|b| b & 128 != 0)
    {
        return Err("Invalid MP3 metadata header".into());
    }
    let size = bytes[6..10]
        .iter()
        .fold(0_usize, |s, b| (s << 7) | usize::from(*b));
    let footer = bytes[3] == 4 && bytes[5] & 0x10 != 0;
    let start = size + if footer { 20 } else { 10 };
    if start >= bytes.len() {
        return Err("Truncated MP3 metadata".into());
    }
    Ok(start)
}

pub(super) fn decode(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let start = stream_start(&bytes)?;
    let mut source = Cursor::new(bytes);
    source.set_position(start as u64);
    let stream = MediaSourceStream::new(Box::new(source), Default::default());
    let err = |e: symphonia_core::errors::Error| format!("Cannot decode MP3 effect: {e}");
    let mut reader = MpaReader::try_new(stream, FormatOptions::default()).map_err(err)?;
    let track = reader
        .default_track(TrackType::Audio)
        .ok_or("Missing MP3 audio track")?;
    let Some(CodecParameters::Audio(params)) = track.codec_params.as_ref() else {
        return Err("Missing MP3 parameters".into());
    };
    if params.codec != CODEC_ID_MP3 {
        return Err("Expected a Layer III audio track".into());
    }
    let mut decoder = MpaDecoder::try_new(params, &AudioDecoderOptions::default()).map_err(err)?;
    let track_id = track.id;
    let mut wav = vec![0; HEADER];
    let mut layout = None;
    let mut pcm = [0_f32; 1152 * 2];
    while let Some(packet) = reader.next_packet().map_err(err)? {
        if packet.track_id != track_id {
            return Err("Unexpected MP3 track change".into());
        }
        let decoded = decoder.decode(&packet).map_err(err)?;
        let count = decoded.frames();
        if count == 0 {
            continue;
        }
        let spec = decoded.spec();
        let channels = spec.channels().count();
        let rate = spec.rate();
        if !(1..=2).contains(&channels)
            || count > 1152
            || !(8000..=48000).contains(&rate)
            || *layout.get_or_insert((channels, rate)) != (channels, rate)
        {
            return Err("Unsupported or changing MP3 format".into());
        }
        let samples = &mut pcm[..count * channels];
        if wav.len() - HEADER + samples.len() * 2 > MAX_PCM {
            return Err("Decoded MP3 effect exceeds 16 MiB".into());
        }
        decoded.copy_to_slice_interleaved(&mut *samples);
        for &value in samples.iter() {
            if !value.is_finite() {
                return Err("Non-finite MP3 sample".into());
            }
            wav.extend_from_slice(&((value * 32768.).round() as i16).to_le_bytes());
        }
    }
    let (channels, rate) = layout.ok_or("No MP3 samples decoded")?;
    let size = (wav.len() - HEADER) as u32;
    let align = 2 * channels as u16;
    wav[..4].copy_from_slice(b"RIFF");
    wav[4..8].copy_from_slice(&(size + 36).to_le_bytes());
    wav[8..16].copy_from_slice(b"WAVEfmt ");
    wav[16..20].copy_from_slice(&16_u32.to_le_bytes());
    wav[20..22].copy_from_slice(&1_u16.to_le_bytes());
    wav[22..24].copy_from_slice(&(channels as u16).to_le_bytes());
    wav[24..28].copy_from_slice(&rate.to_le_bytes());
    wav[28..32].copy_from_slice(&(rate * u32::from(align)).to_le_bytes());
    wav[32..34].copy_from_slice(&align.to_le_bytes());
    wav[34..36].copy_from_slice(&16_u16.to_le_bytes());
    wav[36..40].copy_from_slice(b"data");
    wav[40..44].copy_from_slice(&size.to_le_bytes());
    Ok(wav)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_truncated_id3_headers_and_non_audio() {
        for data in [
            b"ID3".as_slice(),
            b"ID3\x03\0\0\0\0\0\x7f",
            b"ID3\x04\0\0\0\0\0\x80",
            b"not an audio track",
            b"",
        ] {
            assert!(decode(data.to_vec()).is_err());
        }
        assert_eq!(stream_start(b"ID3\x03\0\0\0\0\0\x01x!").unwrap(), 11);
    }
}
