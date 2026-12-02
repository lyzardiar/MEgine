use super::{AUDIO_SEEK_CHUNK_FRAMES, AudioClipHeader, AudioLoadType, AudioPayloadCompression, AudioPayloadEncoding, CookedAudioClip,
    MAX_DECOMPRESSED_BYTES, MAX_SEEK_POINTS, peak_dbfs, payload_format};
use crate::{AssetError, cooker::envelope::NATIVE_MAGIC as MCOOK_MAGIC};
use std::{fs::{self, File, OpenOptions}, io::{self, Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}};

const PREFIX_BYTES: usize = 44;
const MAX_HEADER_BYTES: usize = 16 << 20;

pub(super) fn load(path: &Path) -> Result<CookedAudioClip, AssetError> {
    load_with_format(path, false)
}

pub(super) fn load_with_format(path: &Path, portable: bool) -> Result<CookedAudioClip, AssetError> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || crate::file::is_link(&meta) { return Err(invalid("audio backing must be a regular file")); }
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let (header, payload_offset) = if portable { read_mobile_header(&mut file, len)? } else { read_header(&mut file, len)? };
    Ok(CookedAudioClip { header, path: path.to_owned(), payload_offset })
}

pub(super) fn read_mobile_header(input: &mut impl Read, file_len: u64) -> Result<(AudioClipHeader, u64), AssetError> {
    read_header_with_magic(input, file_len, format_magic(true))
}

pub(super) fn read_header(input: &mut impl Read, file_len: u64) -> Result<(AudioClipHeader, u64), AssetError> {
    read_header_with_magic(input, file_len, MCOOK_MAGIC)
}

fn format_magic(portable: bool) -> &'static [u8; 8] { if portable { b"MECOOK2R" } else { MCOOK_MAGIC } }

fn read_header_with_magic(input: &mut impl Read, file_len: u64, magic: &[u8; 8]) -> Result<(AudioClipHeader, u64), AssetError> {
    let mut prefix = [0; PREFIX_BYTES];
    read_exact(input, &mut prefix)?;
    if &prefix[..8] != magic { return Err(invalid("invalid cooked audio magic")); }
    let header_len = u32::from_le_bytes(prefix[40..44].try_into().unwrap()) as usize;
    let payload_offset = (PREFIX_BYTES + header_len) as u64;
    if header_len == 0 || header_len > MAX_HEADER_BYTES || payload_offset > file_len {
        return Err(invalid("invalid cooked audio header size"));
    }
    // The archive begins at offset 44 on disk. Its u64 fields require an aligned buffer.
    let mut aligned = rkyv::util::AlignedVec::<16>::with_capacity(header_len);
    aligned.resize(header_len, 0);
    read_exact(input, &mut aligned)?;
    let archived = rkyv::access::<super::ArchivedAudioClipHeader, rkyv::rancor::Error>(&aligned)
        .map_err(|err| invalid(format!("invalid archived audio header: {err}")))?;
    let header = rkyv::deserialize::<AudioClipHeader, rkyv::rancor::Error>(archived).map_err(|err| invalid(err.to_string()))?;
    if header.payload_byte_len != file_len - payload_offset { return Err(invalid("cooked audio payload length does not match file")); }
    validate(&header, magic != MCOOK_MAGIC)?;
    Ok((header, payload_offset))
}

fn read_exact(input: &mut impl Read, buffer: &mut [u8]) -> Result<(), AssetError> {
    input.read_exact(buffer).map_err(|err| if err.kind() == io::ErrorKind::UnexpectedEof { invalid("truncated cooked audio header") } else { err.into() })
}

fn validate(header: &AudioClipHeader, mobile: bool) -> Result<(), AssetError> {
    use AudioPayloadEncoding::*;
    let h = header;
    let expected = payload_format(h.source_format, h.load_type, mobile);
    if h.header_version != 1 || h.guid.is_zero() || !(1..=2).contains(&h.source_channels)
        || h.effective_channels != if h.force_to_mono { 1 } else { h.source_channels }
        || !(8_000..=96_000).contains(&h.sample_rate_hz) || h.total_frames == 0 || h.total_frames > i64::MAX as u64
        || !h.duration_sec.is_finite() || (h.duration_sec - h.total_frames as f64 / f64::from(h.sample_rate_hz)).abs() > 1.0e-9
        || !(0.0..=1.0).contains(&h.linear_peak) || !h.peak_dbfs.is_finite() || (h.peak_dbfs - peak_dbfs(h.linear_peak)).abs() > 1.0e-4
        || h.payload_byte_len == 0 || h.seek_table.len() > MAX_SEEK_POINTS
        || (h.encoding, h.payload_compression) != expected
    {
        return Err(invalid("invalid cooked audio header fields"));
    }
    let sample_width = if h.encoding == PcmF32Le { 4 } else { 2 };
    let frame_bytes = u64::from(h.effective_channels) * sample_width;
    if h.ogg_setup_byte_len != 0 && h.encoding != OggVorbis { return Err(invalid("unexpected Ogg setup offset")); }
    if h.payload_compression == AudioPayloadCompression::Zstd {
        if !h.seek_table.is_empty() || h.total_frames > MAX_DECOMPRESSED_BYTES / frame_bytes {
            return Err(invalid("invalid compressed static PCM layout"));
        }
        return Ok(());
    }
    if matches!(h.encoding, PcmI16Le | PcmF32Le) && h.total_frames.checked_mul(frame_bytes) != Some(h.payload_byte_len) {
        return Err(invalid("invalid raw PCM payload size"));
    }
    if mobile && h.load_type == AudioLoadType::DecompressOnLoad {
        return if h.seek_table.is_empty() && h.payload_byte_len <= MAX_DECOMPRESSED_BYTES { Ok(()) }
        else { Err(invalid("invalid static portable PCM layout")) };
    }
    if h.encoding == OggVorbis {
        let setup_limit = if h.load_type == AudioLoadType::Streaming { 32 << 10 } else { 16 << 10 };
        if h.ogg_setup_byte_len == 0 || h.ogg_setup_byte_len > setup_limit || u64::from(h.ogg_setup_byte_len) >= h.payload_byte_len {
            return Err(invalid("invalid Vorbis setup range"));
        }
    }

    let (mut frame, mut end) = (0u64, 0u64);
    for point in &h.seek_table {
        if point.sample_frame != frame || point.frame_count == 0 || point.byte_len == 0
            || point.byte_offset < end || (h.encoding != OggVorbis && point.byte_offset != end)
        {
            return Err(invalid("discontinuous cooked audio seek table"));
        }
        if h.encoding != OggVorbis {
            let expected = (h.total_frames - frame).min(AUDIO_SEEK_CHUNK_FRAMES as u64);
            if u64::from(point.frame_count) != expected
                || (matches!(h.encoding, PcmI16Le | PcmF32Le) && u64::from(point.byte_len) != expected * frame_bytes)
            {
                return Err(invalid("invalid PCM seek block"));
            }
        }
        end = point.byte_offset.checked_add(u64::from(point.byte_len)).filter(|end| *end <= h.payload_byte_len)
            .ok_or_else(|| invalid("cooked audio seek block exceeds payload"))?;
        frame = frame.checked_add(u64::from(point.frame_count)).filter(|frame| *frame <= h.total_frames)
            .ok_or_else(|| invalid("cooked audio seek block exceeds frame count"))?;
    }
    if frame != h.total_frames || (h.encoding != OggVorbis && end != h.payload_byte_len) {
        return Err(invalid("incomplete cooked audio seek table"));
    }
    Ok(())
}

pub(super) struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) { let _ = fs::remove_file(&self.0); }
}

pub(super) fn stage(dir: &Path) -> Result<(Temporary, File), AssetError> {
    let path = dir.join(format!(".audio-{}.tmp", crate::file::unique_name()));
    let file = OpenOptions::new().read(true).write(true).create_new(true).open(&path)?;
    Ok((Temporary(path), file))
}

pub(super) fn publish(target: &Path, header: AudioClipHeader, payload: &mut impl Read, portable: bool) -> Result<CookedAudioClip, AssetError> {
    validate(&header, portable)?;
    let encoded = rkyv::to_bytes::<rkyv::rancor::Error>(&header).map_err(|err| invalid(err.to_string()))?;
    if encoded.len() > MAX_HEADER_BYTES { return Err(invalid("audio seek index exceeds header size")); }
    let header_len = (encoded.len() as u32).to_le_bytes();
    let parent = target.parent().expect("sharded audio target");
    fs::create_dir_all(parent)?;
    let (temporary, mut output) = stage(parent)?;
    output.write_all(format_magic(portable))?;
    output.write_all(&[0; 32])?;
    output.write_all(&header_len)?;
    output.write_all(&encoded)?;
    let mut hash = blake3::Hasher::new();
    hash.update(&header_len);
    hash.update(&encoded);
    let mut remaining = header.payload_byte_len;
    let mut buffer = [0; 64 * 1024];
    while remaining != 0 {
        let count = remaining.min(buffer.len() as u64) as usize;
        payload.read_exact(&mut buffer[..count])?;
        hash.update(&buffer[..count]);
        output.write_all(&buffer[..count])?;
        remaining -= count as u64;
    }
    output.seek(SeekFrom::Start(8))?;
    output.write_all(hash.finalize().as_bytes())?;
    output.sync_all()?;
    drop(output);
    fs::rename(&temporary.0, target)?;
    Ok(CookedAudioClip { header, path: target.to_owned(), payload_offset: (PREFIX_BYTES + encoded.len()) as u64 })
}

fn invalid(message: impl Into<String>) -> AssetError { AssetError::CorruptCooked(message.into()) }
