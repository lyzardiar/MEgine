//! Pure-`std` filesystem safety, path normalization, hex encoding, and atomic file publishing.
//!
//! Lives in Layer-0 `me-base` so every workspace crate shares one audited implementation
//! with zero extra dependencies and full `wasm32` compatibility.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

/// Returns `true` when `part` matches a reserved Windows DOS/Win32 device name
/// (including `CONIN$`, `CONOUT$`, `CLOCK$`, and `COM`/`LPT` `1..=9`/`¹`/`²`/`³`).
pub fn is_windows_reserved_device_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default().trim_end();
    if stem.is_empty() {
        return false;
    }
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        upper.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

/// Returns `true` when `part` is an invalid Windows path component (trailing dot/space,
/// forbidden characters `<>:"|?*`, or a reserved Windows device name). Allows `"."`.
pub fn is_invalid_windows_name(part: &str) -> bool {
    if part == "." {
        return false;
    }
    part.ends_with(['.', ' '])
        || part.contains(['<', '>', ':', '"', '|', '?', '*'])
        || is_windows_reserved_device_name(part)
}

/// Strips a Windows verbatim prefix (`\\?\` or `\\?\UNC\`) while preserving non-UTF-8 `OsStr`.
#[cfg(windows)]
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Component, Prefix};

    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return path.to_owned();
    };
    let units: Vec<u16> = path.as_os_str().encode_wide().collect();
    let wide: Vec<u16> = match prefix.kind() {
        Prefix::VerbatimDisk(_) => units[4..].to_vec(),
        Prefix::VerbatimUNC(..) => [b'\\' as u16; 2]
            .into_iter()
            .chain(units.into_iter().skip(8))
            .collect(),
        Prefix::Verbatim(_) => {
            // Also normalize case-insensitive `\\?\unc\...` spellings.
            if units.len() >= 8
                && matches!(units[4], 85 | 117) // U / u
                && matches!(units[5], 78 | 110) // N / n
                && matches!(units[6], 67 | 99) // C / c
                && units[7] == b'\\' as u16
            {
                [b'\\' as u16; 2]
                    .into_iter()
                    .chain(units.into_iter().skip(8))
                    .collect()
            } else {
                return path.to_owned();
            }
        }
        _ => return path.to_owned(),
    };
    PathBuf::from(OsString::from_wide(&wide))
}

/// Strips a Windows verbatim prefix on Windows; returns an owned copy on other targets.
#[cfg(not(windows))]
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    path.to_owned()
}

/// Strips all occurrences of `\\?\` and case-insensitive `\\?\UNC\` inside arbitrary text.
/// Zero-allocation fast path when `\\?\` is absent.
pub fn strip_verbatim_str(text: &str) -> Cow<'_, str> {
    if !text.contains(r"\\?\") {
        return Cow::Borrowed(text);
    }
    let mut parts = text.split(r"\\?\");
    let mut clean = String::with_capacity(text.len());
    clean.push_str(parts.next().unwrap_or_default());
    for part in parts {
        if part
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(r"UNC\"))
        {
            clean.push_str(r"\\");
            clean.push_str(&part[4..]);
        } else {
            clean.push_str(part);
        }
    }
    Cow::Owned(clean)
}

/// Encodes `bytes` as lowercase hexadecimal.
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX_LOWER[(byte >> 4) as usize] as char);
        out.push(HEX_LOWER[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Decodes a 64-character hexadecimal string into 32 bytes.
/// When `allow_upper` is `false`, uppercase `A..=F` digits are rejected.
pub fn hex_decode_32(hex: &str, allow_upper: bool) -> Option<[u8; 32]> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (dst, pair) in out.iter_mut().zip(bytes.chunks_exact(2)) {
        let hi = hex_nibble(pair[0], allow_upper)?;
        let lo = hex_nibble(pair[1], allow_upper)?;
        *dst = (hi << 4) | lo;
    }
    Some(out)
}

/// Decodes a 64-character lowercase hexadecimal string into 32 bytes.
pub fn hex_decode_32_lower(hex: &str) -> Option<[u8; 32]> {
    hex_decode_32(hex, false)
}

#[inline]
fn hex_nibble(byte: u8, allow_upper: bool) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' if allow_upper => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::fs::{self, Metadata, OpenOptions};
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

    /// Returns `true` when `meta` describes a symlink or a Windows reparse point (junction/mount/symlink).
    pub fn is_reparse_or_symlink(meta: &Metadata) -> bool {
        if meta.file_type().is_symlink() {
            return true;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    /// Returns `true` for transient Windows file-lock / sharing / access errors during atomic rename.
    pub fn is_transient_windows_error(err: &io::Error) -> bool {
        #[cfg(windows)]
        {
            // ERROR_ACCESS_DENIED (5), ERROR_SHARING_VIOLATION (32), ERROR_LOCK_VIOLATION (33)
            matches!(err.raw_os_error(), Some(5 | 32 | 33))
        }
        #[cfg(not(windows))]
        {
            let _ = err;
            false
        }
    }

    /// Generates a process- and thread-unique alphanumeric/hyphen token (`{pid}-{nanos:x}-{seq}`).
    pub fn unique_token() -> String {
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        format!("{pid}-{nanos:x}-{seq}")
    }

    /// Generates a process- and thread-unique temporary filename in the target's parent directory.
    pub fn unique_temp_name(prefix: &str, label: &str) -> String {
        let short: String = label
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .take(24)
            .collect();
        let tag = if short.is_empty() { "file" } else { short.as_str() };
        format!(".{prefix}.{tag}.{}.tmp", unique_token())
    }

    /// Options controlling [`atomic_write_with`].
    #[derive(Debug, Clone, Copy)]
    pub struct AtomicWriteOptions {
        /// Create missing parent directories before staging the temporary file.
        pub create_parent: bool,
        /// Flush file data and metadata via `File::sync_all` before renaming.
        pub sync: bool,
        /// Reject overwriting a target path that is a symlink or Windows reparse point.
        pub reject_symlink_target: bool,
    }

    impl Default for AtomicWriteOptions {
        fn default() -> Self {
            Self {
                create_parent: true,
                sync: true,
                reject_symlink_target: false,
            }
        }
    }

    struct TempFileGuard {
        path: Option<PathBuf>,
    }

    impl TempFileGuard {
        fn new(path: PathBuf) -> Self {
            Self { path: Some(path) }
        }

        fn disarm(&mut self) {
            self.path = None;
        }
    }

    impl Drop for TempFileGuard {
        fn drop(&mut self) {
            if let Some(path) = self.path.take() {
                let _ = fs::remove_file(path);
            }
        }
    }

    fn reject_symlink_at(path: &Path) -> io::Result<()> {
        match fs::symlink_metadata(path) {
            Ok(meta) if is_reparse_or_symlink(&meta) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("refusing to overwrite symlink or reparse point: {}", path.display()),
            )),
            Ok(_) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err),
        }
    }

    /// Atomically writes `bytes` to `path` (creates parent dirs, `create_new` temp, `sync_all`,
    /// drops handle before rename, retries transient Windows lock errors, cleans up on failure).
    pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
        atomic_write_with(path, bytes, AtomicWriteOptions::default(), || Ok(true))?;
        Ok(())
    }

    /// Atomically writes `bytes` to `path` with configurable options and a pre-rename gate `check`.
    ///
    /// Returns `Ok(true)` if the file was published, or `Ok(false)` if `check` aborted before rename
    /// (cleaning up the temporary file). `check` is re-invoked before every Windows rename retry.
    pub fn atomic_write_with(
        path: &Path,
        bytes: &[u8],
        opts: AtomicWriteOptions,
        mut check: impl FnMut() -> io::Result<bool>,
    ) -> io::Result<bool> {
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
        if opts.create_parent
            && let Some(dir) = parent
        {
            fs::create_dir_all(dir)?;
        }
        if opts.reject_symlink_target {
            reject_symlink_at(path)?;
        }

        let dir = parent.unwrap_or_else(|| Path::new("."));
        let label = path
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_else(|| std::borrow::Cow::Borrowed("file"));

        let (temp_path, mut file) = {
            let mut created = None;
            for _ in 0..16 {
                let candidate = dir.join(unique_temp_name("me", &label));
                if candidate == path {
                    continue;
                }
                match OpenOptions::new().write(true).create_new(true).open(&candidate) {
                    Ok(file) => {
                        created = Some((candidate, file));
                        break;
                    }
                    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(err) => return Err(err),
                }
            }
            created.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "failed to allocate unique temporary file",
                )
            })?
        };

        let mut guard = TempFileGuard::new(temp_path.clone());
        file.write_all(bytes)?;
        if opts.sync {
            file.sync_all()?;
        }
        drop(file);

        for attempt in 0..5 {
            if !check()? {
                return Ok(false);
            }
            if opts.reject_symlink_target {
                reject_symlink_at(path)?;
            }
            match fs::rename(&temp_path, path) {
                Ok(()) => {
                    guard.disarm();
                    return Ok(true);
                }
                Err(err) if attempt < 4 && is_transient_windows_error(&err) => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(err) => return Err(err),
            }
        }
        unreachable!("rename retry loop exits via return")
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{
    AtomicWriteOptions, atomic_write, atomic_write_with, is_reparse_or_symlink,
    is_transient_windows_error, unique_temp_name, unique_token,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_windows_device_names_cover_all_variants() {
        for name in [
            "CON", "con.txt", "CON ", "CON .ron", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$",
            "CLOCK$", "clock$.bin", "COM1", "com9.png", "LPT1", "LPT³.ron", "COM¹", "lpt²",
        ] {
            assert!(is_windows_reserved_device_name(name), "expected reserved: {name}");
            assert!(is_invalid_windows_name(name), "expected invalid: {name}");
        }
        for ok in ["console", "COM0", "LPT10", "my_aux", "normal.ron", "."] {
            assert!(!is_windows_reserved_device_name(ok), "unexpected reserved: {ok}");
            assert!(!is_invalid_windows_name(ok), "unexpected invalid: {ok}");
        }
        assert!(is_invalid_windows_name("trailing."));
        assert!(is_invalid_windows_name("trailing "));
        assert!(is_invalid_windows_name("bad<name"));
        assert!(is_invalid_windows_name("asset:stream"));
    }

    #[test]
    fn verbatim_stripping_handles_disk_unc_and_mixed_case() {
        assert_eq!(strip_verbatim_str("plain/path.ron"), Cow::Borrowed("plain/path.ron"));
        assert_eq!(
            strip_verbatim_str(r"err \\?\G:\work\项目 and \\?\uNc\srv\share\a.ron"),
            r"err G:\work\项目 and \\srv\share\a.ron"
        );
        #[cfg(windows)]
        {
            assert_eq!(
                strip_verbatim_prefix(Path::new(r"\\?\G:\work\scene.ron")),
                PathBuf::from(r"G:\work\scene.ron")
            );
            assert_eq!(
                strip_verbatim_prefix(Path::new(r"\\?\UNC\server\share\scene.ron")),
                PathBuf::from(r"\\server\share\scene.ron")
            );
            assert_eq!(
                strip_verbatim_prefix(Path::new(r"\\?\uNc\server\share\scene.ron")),
                PathBuf::from(r"\\server\share\scene.ron")
            );
        }
    }

    #[test]
    fn hex_roundtrip_respects_case_policy() {
        let raw = [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23];
        let lower = hex_encode(&raw);
        let upper = lower.to_ascii_uppercase();
        assert_eq!(hex_decode_32_lower(&lower), Some(raw));
        assert_eq!(hex_decode_32_lower(&upper), None);
        assert_eq!(hex_decode_32(&upper, true), Some(raw));
        assert_eq!(hex_decode_32("zz", true), None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn atomic_write_publishes_and_cleans_temp_on_abort() {
        let root = std::env::temp_dir().join(format!(
            "me_base_fs_safe_test_{}",
            unique_temp_name("dir", "atomic")
        ));
        let target = root.join("nested/data.bin");
        atomic_write(&target, b"hello-v1").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"hello-v1");

        let published = atomic_write_with(&target, b"hello-v2", AtomicWriteOptions::default(), || Ok(false)).unwrap();
        assert!(!published);
        assert_eq!(std::fs::read(&target).unwrap(), b"hello-v1");
        let entries: Vec<_> = std::fs::read_dir(target.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(entries.len(), 1, "temp file must be removed on abort: {entries:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
