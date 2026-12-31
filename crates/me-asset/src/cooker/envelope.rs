use crate::AssetError;
use rkyv::util::AlignedVec;
use std::{borrow::Cow, path::Path};

pub(super) const NATIVE_MAGIC: &[u8; 8] = b"MECOOK02";
const RAW_MAGIC: &[u8; 8] = b"MECOOK2R";
const PREFIX_LEN: usize = 44;

pub(crate) struct Parts<'a> {
    pub header: &'a [u8],
    pub payload: Cow<'a, [u8]>,
    pub raw: bool,
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Parts<'_>, AssetError> {
    let (header, payload, raw) = verified_parts(bytes)?;
    let payload = if raw { Cow::Borrowed(payload) } else {
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        { Cow::Owned(zstd::stream::decode_all(payload)?) }
        #[cfg(any(target_arch = "wasm32", target_os = "android"))]
        { return Err(corrupt("Android and Web assets require MECOOK2R")); }
    };
    Ok(Parts { header, payload, raw })
}

#[cfg(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub(crate) fn decode_bounded(bytes: &[u8], max_payload: usize) -> Result<Parts<'_>, AssetError> {
    if bytes.len() > max_payload + PREFIX_LEN + 32 { return Err(corrupt("cooked file exceeds preload limit")); }
    let (header, payload, raw) = verified_parts(bytes)?;
    let payload = if raw {
        if payload.len() > max_payload { return Err(corrupt("cooked payload exceeds preload limit")); }
        Cow::Borrowed(payload)
    } else {
        Cow::Owned(zstd::bulk::decompress(payload, max_payload)?)
    };
    Ok(Parts { header, payload, raw })
}

fn verified_parts(bytes: &[u8]) -> Result<(&[u8], &[u8], bool), AssetError> {
    let prefix = bytes.get(..PREFIX_LEN).ok_or_else(|| corrupt("truncated cooked header"))?;
    let (raw, header_len) = header_extent(prefix)?;
    let (header, payload) = bytes[PREFIX_LEN..].split_at_checked(header_len).ok_or_else(|| corrupt("cooked header extends past artifact"))?;
    if blake3::hash(&bytes[40..]).as_bytes() != &prefix[8..40] { return Err(corrupt("BLAKE3 checksum mismatch")); }
    Ok((header, payload, raw))
}

fn header_extent(prefix: &[u8]) -> Result<(bool, usize), AssetError> {
    let raw = match &prefix[..8] {
        magic if magic == RAW_MAGIC => true,
        magic if magic == NATIVE_MAGIC => false,
        _ => return Err(corrupt("invalid cooked magic")),
    };
    let header_len = u32::from_le_bytes(prefix[40..44].try_into().unwrap()) as usize;
    Ok((raw, header_len))
}

/// Read only the envelope header for cache inventory. Loading still verifies the full checksum.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(super) fn read_header_for_classification(path: &Path, max_header: usize) -> Result<AlignedVec, AssetError> {
    use std::io::Read;

    let mut file = std::fs::File::open(path)?;
    let mut prefix = [0; PREFIX_LEN];
    file.read_exact(&mut prefix)?;
    let (_, header_len) = header_extent(&prefix)?;
    if header_len > max_header || file.metadata()?.len() <= (PREFIX_LEN + header_len) as u64 {
        return Err(corrupt("invalid cooked header length"));
    }
    let mut header = AlignedVec::with_capacity(header_len);
    header.resize(header_len, 0);
    file.read_exact(&mut header)?;
    Ok(header)
}

pub(crate) fn aligned_header(bytes: &[u8]) -> AlignedVec {
    let mut aligned = AlignedVec::with_capacity(bytes.len());
    aligned.extend_from_slice(bytes);
    aligned
}

pub(super) fn encode_raw(header: &[u8], payload: &[u8]) -> Result<Vec<u8>, AssetError> {
    encode(RAW_MAGIC, header, payload)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn encode_native(header: &[u8], payload: &[u8]) -> Result<Vec<u8>, AssetError> {
    encode(NATIVE_MAGIC, header, &zstd::stream::encode_all(payload, 3)?)
}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn encode_native(_header: &[u8], _payload: &[u8]) -> Result<Vec<u8>, AssetError> {
    unsupported("desktop Cook is unavailable on this target")
}

fn encode(magic: &[u8; 8], header: &[u8], payload: &[u8]) -> Result<Vec<u8>, AssetError> {
    let header_len = u32::try_from(header.len()).map_err(|_| corrupt("cooked header exceeds u32 length"))?;
    let size = PREFIX_LEN.checked_add(header.len()).and_then(|len| len.checked_add(payload.len())).ok_or_else(|| corrupt("cooked artifact size overflow"))?;
    let mut bytes = Vec::with_capacity(size);
    bytes.extend_from_slice(magic);
    bytes.extend_from_slice(&[0; 32]);
    bytes.extend_from_slice(&header_len.to_le_bytes());
    bytes.extend_from_slice(header);
    bytes.extend_from_slice(payload);
    let hash = blake3::hash(&bytes[40..]);
    bytes[8..40].copy_from_slice(hash.as_bytes());
    Ok(bytes)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(super) fn read_file<T>(path: &Path, read: impl FnOnce(&[u8]) -> Result<T, AssetError>) -> Result<T, AssetError> {
    read_mapped(std::fs::File::open(path)?, read)
}

#[cfg(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub(crate) fn read_file_bounded<T>(path: &Path, max_payload: usize, read: impl FnOnce(Parts<'_>) -> Result<T, AssetError>) -> Result<T, AssetError> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > (max_payload + PREFIX_LEN + 32) as u64 { return Err(corrupt("cooked file exceeds preload limit")); }
    read_mapped(file, |bytes| read(decode_bounded(bytes, max_payload)?))
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn read_mapped<T>(file: std::fs::File, read: impl FnOnce(&[u8]) -> Result<T, AssetError>) -> Result<T, AssetError> {
    // Cooked artifacts are immutable after publication by atomic rename.
    let mmap = unsafe { memmap2::Mmap::map(&file)? };
    read(&mmap)
}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(super) fn read_file<T>(_path: &Path, _read: impl FnOnce(&[u8]) -> Result<T, AssetError>) -> Result<T, AssetError> {
    unsupported("load cooked assets from VFS bytes on this target")
}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn unsupported<T>(message: &str) -> Result<T, AssetError> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, message).into())
}

pub(crate) fn corrupt(reason: impl ToString) -> AssetError { AssetError::CorruptCooked(reason.to_string()) }
