//! Deterministic `MEPAK001` archive format and read-only BLAKE3-verified VFS mount.

use crate::vfs::{FileStamp, VfsError, VfsMount, is_link, normalize_virtual_path, normalize_virtual_path_cow};
use std::collections::{BTreeMap, HashMap};
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

pub const MEPAK_MAGIC: [u8; 8] = *b"MEPAK001";
pub const MEPAK_VERSION: u32 = 1;
pub const MAX_PAK_ENTRIES: usize = 65_536;
pub const MAX_PAK_PATH_LEN: usize = 512;
pub const MAX_PAK_BYTES: u64 = 512 * 1024 * 1024;
const HEADER_LEN: usize = 8 + 4 + 4;
const MIN_ENTRY_HEADER_LEN: usize = 4 + 1 + 8 + 8 + 32;
static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, thiserror::Error)]
pub enum PakError {
    #[error("pak io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid virtual path in pak: {0}")]
    InvalidPath(#[from] VfsError),
    #[error("pak archive is truncated")]
    Truncated,
    #[error("invalid pak magic header")]
    BadMagic,
    #[error("unsupported pak version: {0}")]
    UnsupportedVersion(u32),
    #[error("pak entry count {count} exceeds limit {max}")]
    TooManyEntries { count: usize, max: usize },
    #[error("pak entry path length {0} is outside 1..=512")]
    InvalidPathLength(usize),
    #[error("pak entry path is not valid UTF-8")]
    InvalidUtf8Path,
    #[error("duplicate pak entry path: `{0}`")]
    DuplicatePath(String),
    #[error("pak archive size {size} exceeds limit {max}")]
    ArchiveTooLarge { size: u64, max: u64 },
    #[error("pak entry `{path}` bounds ({offset}+{size}) exceed valid data range for archive length {archive_len}")]
    InvalidEntryBounds { path: String, offset: u64, size: u64, archive_len: usize },
    #[error("pak entry `{path}` overlaps an earlier entry range")]
    OverlappingEntries { path: String },
    #[error("pak archive BLAKE3 digest mismatch")]
    ArchiveHashMismatch,
    #[error("pak entry `{path}` BLAKE3 digest mismatch")]
    EntryHashMismatch { path: String },
}

struct PakEntry {
    offset: usize,
    len: usize,
}

/// Read-only in-memory `MEPAK001` archive mount verified by BLAKE3 on load.
pub struct PakArchiveMount {
    bytes: Arc<[u8]>,
    entries: HashMap<String, PakEntry>,
    sorted_paths: Vec<String>,
    archive_blake3: OnceLock<[u8; 32]>,
    stamp_modified_ns: u128,
}

impl PakArchiveMount {
    /// Parses and verifies a `MEPAK001` archive from owned bytes.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, PakError> {
        let size = bytes.len() as u64;
        if size > MAX_PAK_BYTES {
            return Err(PakError::ArchiveTooLarge { size, max: MAX_PAK_BYTES });
        }
        Self::parse_and_verify(Arc::from(bytes), None, 0, false)
    }

    /// Parses and verifies a `MEPAK001` archive from a bounded reader.
    pub fn from_reader_bounded(reader: impl Read, expected_blake3: Option<[u8; 32]>) -> Result<Self, PakError> {
        Self::from_reader_with_limit(reader, expected_blake3, MAX_PAK_BYTES, 0, 0)
    }

    fn from_reader_with_limit(
        reader: impl Read,
        expected_blake3: Option<[u8; 32]>,
        max_bytes: u64,
        stamp_modified_ns: u128,
        initial_capacity: usize,
    ) -> Result<Self, PakError> {
        let mut buf = Vec::with_capacity(initial_capacity);
        reader.take(max_bytes.saturating_add(1)).read_to_end(&mut buf)?;
        let size = buf.len() as u64;
        if size > max_bytes {
            return Err(PakError::ArchiveTooLarge { size, max: max_bytes });
        }
        Self::parse_and_verify(Arc::from(buf), expected_blake3, stamp_modified_ns, false)
    }

    /// Loads and verifies a `MEPAK001` archive file from disk without following symlinks or reparse points.
    /// When `expected_blake3` is `Some`, verifies the whole-archive digest in a single pass.
    pub fn from_file(path: &Path, expected_blake3: Option<[u8; 32]>) -> Result<Self, PakError> {
        Self::from_file_inner(path, expected_blake3, false)
    }

    /// Loads and verifies a `MEPAK001` archive file, strictly verifying every entry digest even
    /// when `expected_blake3` is provided (used by offline archive verification tooling).
    pub fn from_file_verified(path: &Path, expected_blake3: Option<[u8; 32]>) -> Result<Self, PakError> {
        Self::from_file_inner(path, expected_blake3, true)
    }

    fn from_file_inner(path: &Path, expected_blake3: Option<[u8; 32]>, force_entry_hashes: bool) -> Result<Self, PakError> {
        reject_symlink_or_reparse(path, false)?;
        let mut opts = OpenOptions::new();
        opts.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.custom_flags(0x0020_0000);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            if let Some(flag) = crate::vfs::unix_o_nofollow() { opts.custom_flags(flag); }
        }
        let file = opts.open(path)?;
        let meta = file.metadata()?;
        if is_link(&meta) || !meta.is_file() {
            return Err(PakError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("pak path is not a regular file: `{}`", path.display()),
            )));
        }
        let file_len = meta.len();
        if file_len > MAX_PAK_BYTES {
            return Err(PakError::ArchiveTooLarge { size: file_len, max: MAX_PAK_BYTES });
        }
        let modified_ns = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
        let cap = usize::try_from(file_len).unwrap_or(0);
        let mut buf = Vec::with_capacity(cap);
        file.take(MAX_PAK_BYTES.saturating_add(1)).read_to_end(&mut buf)?;
        let size = buf.len() as u64;
        if size > MAX_PAK_BYTES {
            return Err(PakError::ArchiveTooLarge { size, max: MAX_PAK_BYTES });
        }
        Self::parse_and_verify(Arc::from(buf), expected_blake3, modified_ns, force_entry_hashes)
    }

    fn parse_and_verify(bytes: Arc<[u8]>, expected_blake3: Option<[u8; 32]>, stamp_modified_ns: u128, force_entry_hashes: bool) -> Result<Self, PakError> {
        let archive_blake3 = OnceLock::new();
        let archive_verified = if let Some(expected) = expected_blake3 {
            // Cryptographically binds header, entry table, and every payload byte in a single pass.
            let digest = *blake3::hash(&bytes).as_bytes();
            if !ct_eq_32(&digest, &expected) {
                return Err(PakError::ArchiveHashMismatch);
            }
            let _ = archive_blake3.set(digest);
            true
        } else {
            false
        };
        let buf = bytes.as_ref();
        if buf.len() < HEADER_LEN { return Err(PakError::Truncated); }
        if buf[0..8] != MEPAK_MAGIC { return Err(PakError::BadMagic); }
        let version = read_u32(buf, 8)?;
        if version != MEPAK_VERSION { return Err(PakError::UnsupportedVersion(version)); }
        let entry_count = read_u32(buf, 12)? as usize;
        if entry_count > MAX_PAK_ENTRIES {
            return Err(PakError::TooManyEntries { count: entry_count, max: MAX_PAK_ENTRIES });
        }
        if entry_count.saturating_mul(MIN_ENTRY_HEADER_LEN) > buf.len().saturating_sub(HEADER_LEN) {
            return Err(PakError::Truncated);
        }

        struct RawEntry { path: String, offset: u64, size: u64, hash: [u8; 32] }

        let mut cursor = HEADER_LEN;
        let mut raw_entries = Vec::with_capacity(entry_count);
        for _ in 0..entry_count {
            let path_len = read_u32(buf, cursor)? as usize;
            cursor = cursor.checked_add(4).ok_or(PakError::Truncated)?;
            if path_len == 0 || path_len > MAX_PAK_PATH_LEN { return Err(PakError::InvalidPathLength(path_len)); }
            let path_end = cursor.checked_add(path_len).ok_or(PakError::Truncated)?;
            if path_end > buf.len() { return Err(PakError::Truncated); }
            let path_str = std::str::from_utf8(&buf[cursor..path_end]).map_err(|_| PakError::InvalidUtf8Path)?;
            let path = normalize_virtual_path(path_str)?;
            cursor = path_end;

            let meta_end = cursor.checked_add(8 + 8 + 32).ok_or(PakError::Truncated)?;
            if meta_end > buf.len() { return Err(PakError::Truncated); }
            let offset = read_u64(buf, cursor)?;
            let size = read_u64(buf, cursor + 8)?;
            let mut hash = [0u8; 32];
            hash.copy_from_slice(&buf[cursor + 16..meta_end]);
            cursor = meta_end;
            raw_entries.push(RawEntry { path, offset, size, hash });
        }

        let data_start = cursor as u64;
        let archive_len_u64 = buf.len() as u64;
        let mut entries = HashMap::with_capacity(entry_count);
        let mut sorted_paths = Vec::with_capacity(entry_count);
        let mut ranges = Vec::with_capacity(entry_count);
        for (idx, raw) in raw_entries.iter().enumerate() {
            if entries.contains_key(&raw.path) { return Err(PakError::DuplicatePath(raw.path.clone())); }
            let bounds_err = || PakError::InvalidEntryBounds {
                path: raw.path.clone(), offset: raw.offset, size: raw.size, archive_len: buf.len(),
            };
            let end_u64 = raw.offset.checked_add(raw.size).ok_or_else(bounds_err)?;
            if raw.offset < data_start || end_u64 > archive_len_u64 { return Err(bounds_err()); }
            let start = usize::try_from(raw.offset).map_err(|_| bounds_err())?;
            let end = usize::try_from(end_u64).map_err(|_| bounds_err())?;
            sorted_paths.push(raw.path.clone());
            entries.insert(raw.path.clone(), PakEntry { offset: start, len: end - start });
            ranges.push((start, end, idx));
        }
        ranges.sort_unstable_by_key(|(start, end, _)| (*start, *end));
        let mut prev_end = cursor;
        for &(start, end, idx) in &ranges {
            if start < prev_end || end > buf.len() {
                return Err(PakError::OverlappingEntries { path: raw_entries[idx].path.clone() });
            }
            prev_end = end;
        }
        if !archive_verified || force_entry_hashes {
            for &(start, end, idx) in &ranges {
                let raw = &raw_entries[idx];
                let actual = *blake3::hash(&buf[start..end]).as_bytes();
                if !ct_eq_32(&actual, &raw.hash) {
                    return Err(PakError::EntryHashMismatch { path: raw.path.clone() });
                }
            }
        }
        sorted_paths.sort_unstable();
        Ok(Self { bytes, entries, sorted_paths, archive_blake3, stamp_modified_ns })
    }

    /// Returns the number of files in the archive.
    pub fn entry_count(&self) -> usize { self.entries.len() }

    /// Returns the BLAKE3 digest of the full archive bytes.
    pub fn archive_blake3(&self) -> [u8; 32] {
        *self.archive_blake3.get_or_init(|| *blake3::hash(&self.bytes).as_bytes())
    }
}

impl VfsMount for PakArchiveMount {
    fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        self.read_bytes_normalized(&norm)
    }

    fn read_bytes_normalized(&self, norm: &str) -> Result<Vec<u8>, VfsError> {
        let entry = self.entries.get(norm).ok_or_else(|| VfsError::NotFound(norm.to_owned()))?;
        Ok(self.bytes[entry.offset..entry.offset + entry.len].to_vec())
    }

    fn read_shared_bytes(&self, rel_path: &str) -> Result<Arc<[u8]>, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        self.read_shared_bytes_normalized(&norm)
    }

    fn read_shared_bytes_normalized(&self, norm: &str) -> Result<Arc<[u8]>, VfsError> {
        let entry = self.entries.get(norm).ok_or_else(|| VfsError::NotFound(norm.to_owned()))?;
        Ok(Arc::from(&self.bytes[entry.offset..entry.offset + entry.len]))
    }

    fn open_reader(&self, rel_path: &str) -> Result<Box<dyn std::io::Read + '_>, VfsError> {
        Ok(Box::new(std::io::Cursor::new(self.read_shared_bytes(rel_path)?)))
    }

    fn exists(&self, rel_path: &str) -> bool {
        normalize_virtual_path_cow(rel_path).ok().is_some_and(|n| self.exists_normalized(&n))
    }

    fn exists_normalized(&self, norm: &str) -> bool {
        self.entries.contains_key(norm)
    }

    fn stamp(&self, rel_path: &str) -> Result<FileStamp, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        self.stamp_normalized(&norm)
    }

    fn stamp_normalized(&self, norm: &str) -> Result<FileStamp, VfsError> {
        let entry = self.entries.get(norm).ok_or_else(|| VfsError::NotFound(norm.to_owned()))?;
        Ok(FileStamp { modified_ns: self.stamp_modified_ns, len: entry.len as u64 })
    }

    fn list_paths(&self) -> Result<Vec<String>, VfsError> { Ok(self.sorted_paths.clone()) }
    fn resolve_os_path(&self, _rel_path: &str) -> Option<std::path::PathBuf> { None }
}

/// Serializes normalized, lexicographically sorted entries into deterministic `MEPAK001` bytes.
pub fn write_pak_bytes(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, PakError> {
    if entries.len() > MAX_PAK_ENTRIES {
        return Err(PakError::TooManyEntries { count: entries.len(), max: MAX_PAK_ENTRIES });
    }
    let mut sorted: BTreeMap<String, &[u8]> = BTreeMap::new();
    let (mut table_len, mut payload_len) = (0u64, 0u64);
    let too_large = || PakError::ArchiveTooLarge { size: u64::MAX, max: MAX_PAK_BYTES };
    for (raw_path, data) in entries {
        let norm = normalize_virtual_path(raw_path)?;
        let path_len = norm.len();
        if path_len == 0 || path_len > MAX_PAK_PATH_LEN { return Err(PakError::InvalidPathLength(path_len)); }
        if sorted.contains_key(&norm) { return Err(PakError::DuplicatePath(norm)); }
        table_len = table_len.checked_add(4 + path_len as u64 + 8 + 8 + 32).ok_or_else(too_large)?;
        payload_len = payload_len.checked_add(data.len() as u64).ok_or_else(too_large)?;
        sorted.insert(norm, data.as_slice());
    }
    let data_start = (HEADER_LEN as u64).checked_add(table_len).ok_or_else(too_large)?;
    let total_len = data_start.checked_add(payload_len).ok_or_else(too_large)?;
    if total_len > MAX_PAK_BYTES { return Err(PakError::ArchiveTooLarge { size: total_len, max: MAX_PAK_BYTES }); }

    let mut out = Vec::with_capacity(total_len as usize);
    out.extend_from_slice(&MEPAK_MAGIC);
    out.extend_from_slice(&MEPAK_VERSION.to_le_bytes());
    out.extend_from_slice(&(sorted.len() as u32).to_le_bytes());

    let mut offset = data_start;
    for (path, data) in &sorted {
        let hash = blake3::hash(data);
        out.extend_from_slice(&(path.len() as u32).to_le_bytes());
        out.extend_from_slice(path.as_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        out.extend_from_slice(hash.as_bytes());
        offset += data.len() as u64;
    }
    for data in sorted.values() {
        out.extend_from_slice(data);
    }
    Ok(out)
}

/// Writes a deterministic `MEPAK001` archive to disk atomically and returns `(blake3_hash, total_bytes)`.
pub fn write_pak_file(path: &Path, entries: &[(String, Vec<u8>)]) -> Result<([u8; 32], u64), PakError> {
    let bytes = write_pak_bytes(entries)?;
    let hash = *blake3::hash(&bytes).as_bytes();
    let total_bytes = bytes.len() as u64;
    if let Some(parent) = path.parent() && !parent.as_os_str().is_empty() {
        std::fs::create_dir_all(parent)?;
    }
    let seq = TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        "{}.tmp.{}.{seq}",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("archive.mepak"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    let write_res = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp_path)?;
        file.write_all(&bytes)?;
        file.sync_all()
    })();
    if let Err(err) = write_res { let _ = std::fs::remove_file(&tmp_path); return Err(PakError::Io(err)); }
    if let Err(err) = reject_symlink_or_reparse(path, true) { let _ = std::fs::remove_file(&tmp_path); return Err(err); }
    if let Err(err) = std::fs::rename(&tmp_path, path) { let _ = std::fs::remove_file(&tmp_path); return Err(PakError::Io(err)); }
    Ok((hash, total_bytes))
}

fn reject_symlink_or_reparse(path: &Path, allow_missing: bool) -> Result<(), PakError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if is_link(&meta) => Err(PakError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("refusing symlink or reparse point: `{}`", path.display()),
        ))),
        Ok(_) => Ok(()),
        Err(err) if allow_missing && err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(PakError::Io(err)),
    }
}



fn read_u32(buf: &[u8], offset: usize) -> Result<u32, PakError> {
    let end = offset.checked_add(4).ok_or(PakError::Truncated)?;
    let slice = buf.get(offset..end).ok_or(PakError::Truncated)?;
    Ok(u32::from_le_bytes(slice.try_into().expect("4 bytes")))
}

fn read_u64(buf: &[u8], offset: usize) -> Result<u64, PakError> {
    let end = offset.checked_add(8).ok_or(PakError::Truncated)?;
    let slice = buf.get(offset..end).ok_or(PakError::Truncated)?;
    Ok(u64::from_le_bytes(slice.try_into().expect("8 bytes")))
}

fn ct_eq_32(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for i in 0..32 { diff |= a[i] ^ b[i]; }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vfs::{MemoryMount, Vfs};

    fn sample_entries() -> Vec<(String, Vec<u8>)> {
        vec![
            (r"textures\hero.bin".to_owned(), b"hero-tex".to_vec()),
            ("audio/theme.ogg".to_owned(), b"ogg-data-123".to_vec()),
            ("data/config.ron".to_owned(), b"(volume: 0.8)".to_vec()),
        ]
    }

    #[test]
    fn deterministic_roundtrip_and_sorted_paths() {
        let e1 = sample_entries();
        let mut e2 = sample_entries();
        e2.reverse();
        let b1 = write_pak_bytes(&e1).unwrap();
        let b2 = write_pak_bytes(&e2).unwrap();
        assert_eq!(b1, b2);

        let mount = PakArchiveMount::from_bytes(b1.clone()).unwrap();
        assert_eq!(mount.entry_count(), 3);
        assert_eq!(mount.archive_blake3(), *blake3::hash(&b1).as_bytes());
        assert_eq!(
            mount.list_paths().unwrap(),
            vec!["audio/theme.ogg", "data/config.ron", "textures/hero.bin"]
        );
        assert_eq!(mount.read_bytes("textures/hero.bin").unwrap(), b"hero-tex");
        assert!(mount.exists("data/config.ron"));
        assert_eq!(mount.stamp("data/config.ron").unwrap().len, 13);
        assert!(mount.resolve_os_path("data/config.ron").is_none());
    }

    #[test]
    fn hot_mount_priority_override_replace_and_unmount_on_arc_vfs() {
        let base = Arc::new(MemoryMount::new());
        base.insert("data/config.ron", b"base-config".to_vec()).unwrap();
        base.insert("data/only_base.txt", b"stay".to_vec()).unwrap();
        let vfs = Arc::new(Vfs::new());
        vfs.mount_shared(0, base);

        let dlc_v1 = Arc::new(
            PakArchiveMount::from_bytes(
                write_pak_bytes(&[("data/config.ron".to_owned(), b"dlc-v1".to_vec())]).unwrap(),
            )
            .unwrap(),
        );
        let dlc_v2 = Arc::new(
            PakArchiveMount::from_bytes(
                write_pak_bytes(&[("data/config.ron".to_owned(), b"dlc-v2".to_vec())]).unwrap(),
            )
            .unwrap(),
        );

        let reader_vfs = Arc::clone(&vfs);
        reader_vfs.mount_named("pack.alpha", 10, dlc_v1);
        assert_eq!(vfs.mounted_ids(), vec![("pack.alpha".to_owned(), 10)]);
        assert_eq!(vfs.read_bytes("data/config.ron").unwrap(), b"dlc-v1");
        assert_eq!(vfs.read_bytes("data/only_base.txt").unwrap(), b"stay");

        // Replacing same id swaps atomically even at a lower priority still above base.
        vfs.mount_named("pack.alpha", 5, dlc_v2);
        assert_eq!(vfs.mounted_ids(), vec![("pack.alpha".to_owned(), 5)]);
        assert_eq!(vfs.read_bytes("data/config.ron").unwrap(), b"dlc-v2");

        assert!(vfs.unmount_named("pack.alpha"));
        assert!(!vfs.unmount_named("pack.alpha"));
        assert!(vfs.mounted_ids().is_empty());
        assert_eq!(vfs.read_bytes("data/config.ron").unwrap(), b"base-config");
    }

    #[test]
    fn rejects_corrupted_payload_and_expected_archive_hash_mismatch() {
        let mut bytes = write_pak_bytes(&sample_entries()).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x55;
        assert!(matches!(PakArchiveMount::from_bytes(bytes), Err(PakError::EntryHashMismatch { .. })));

        let tmp_dir = std::env::temp_dir().join(format!("mengine-pak-test-{}", std::process::id()));
        let pak_path = tmp_dir.join("bundle.mepak");
        let (hash, len) = write_pak_file(&pak_path, &sample_entries()).unwrap();
        assert!(len > HEADER_LEN as u64);
        let mount = PakArchiveMount::from_file(&pak_path, Some(hash)).unwrap();
        assert_eq!(mount.archive_blake3(), hash);
        let mut wrong = hash;
        wrong[0] ^= 1;
        assert!(matches!(PakArchiveMount::from_file(&pak_path, Some(wrong)), Err(PakError::ArchiveHashMismatch)));
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn rejects_traversal_duplicates_truncated_and_overflow_offsets() {
        assert!(matches!(
            write_pak_bytes(&[("../evil.txt".to_owned(), vec![1])]),
            Err(PakError::InvalidPath(VfsError::InvalidPath(_)))
        ));
        assert!(matches!(
            write_pak_bytes(&[
                ("a/b.bin".to_owned(), vec![1]),
                (r"a\b.bin".to_owned(), vec![2]),
            ]),
            Err(PakError::DuplicatePath(_))
        ));

        let good = write_pak_bytes(&[("a.bin".to_owned(), b"hello".to_vec())]).unwrap();
        assert!(matches!(PakArchiveMount::from_bytes(good[..8].to_vec()), Err(PakError::Truncated)));

        // Corrupt entry offset to u64::MAX - 2 so offset + size overflows.
        let mut overflow = good.clone();
        let offset_pos = HEADER_LEN + 4 + 5;
        overflow[offset_pos..offset_pos + 8].copy_from_slice(&(u64::MAX - 2).to_le_bytes());
        assert!(matches!(
            PakArchiveMount::from_bytes(overflow),
            Err(PakError::InvalidEntryBounds { .. })
        ));

        // Corrupt entry path inside raw archive to `../a`.
        let mut traversal = write_pak_bytes(&[("aa/bb".to_owned(), b"x".to_vec())]).unwrap();
        let path_pos = HEADER_LEN + 4;
        traversal[path_pos..path_pos + 5].copy_from_slice(b"../aa");
        assert!(matches!(
            PakArchiveMount::from_bytes(traversal),
            Err(PakError::InvalidPath(VfsError::InvalidPath(_)))
        ));
    }

    #[test]
    fn rejects_overlapping_slices_forged_entry_count_and_oversized_reader() {
        // Forged entry_count = 65535 on a 16-byte buffer must reject cleanly without huge alloc.
        let mut forged = Vec::from(MEPAK_MAGIC);
        forged.extend_from_slice(&MEPAK_VERSION.to_le_bytes());
        forged.extend_from_slice(&65_535u32.to_le_bytes());
        assert!(matches!(PakArchiveMount::from_bytes(forged), Err(PakError::Truncated)));

        // Overlapping payload ranges in a 2-entry archive must be rejected before hashing.
        let mut overlap = write_pak_bytes(&[
            ("a.bin".to_owned(), b"123456".to_vec()),
            ("b.bin".to_owned(), b"abcdef".to_vec()),
        ]).unwrap();
        let a_off_pos = HEADER_LEN + 4 + 5;
        let a_off = read_u64(&overlap, a_off_pos).unwrap();
        let b_off_pos = a_off_pos + 48 + 4 + 5;
        overlap[b_off_pos..b_off_pos + 8].copy_from_slice(&(a_off + 2).to_le_bytes());
        assert!(matches!(PakArchiveMount::from_bytes(overlap), Err(PakError::OverlappingEntries { .. })));

        // Bounded reader rejects input exceeding limit and accepts matching digest.
        let valid = write_pak_bytes(&[("a.bin".to_owned(), b"ok".to_vec())]).unwrap();
        let hash = *blake3::hash(&valid).as_bytes();
        assert!(matches!(
            PakArchiveMount::from_reader_with_limit(std::io::repeat(0u8), None, 64, 0, 0),
            Err(PakError::ArchiveTooLarge { max: 64, .. })
        ));
        assert!(PakArchiveMount::from_reader_bounded(std::io::Cursor::new(&valid), Some(hash)).is_ok());
    }
}
