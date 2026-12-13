use crate::cache_paths::is_reparse_or_symlink;
use serde::{Deserialize, Serialize};
use std::{fs::{File, OpenOptions}, io, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryFileId { volume: u64, index: [u8; 16] }

/// Open an ordinary file without following a symlink or Windows reparse point at the final component.
pub fn open_plain_file(path: &Path, write: bool, create: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(write).create(create);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    if is_reparse_or_symlink(&meta) || !meta.is_file() { return Err(io::Error::other("expected an ordinary file")); }
    Ok(file)
}

/// Compare open file identities without using modification dates or path names.
pub fn same_open_file(first: &File, second: &File) -> io::Result<bool> {
    #[cfg(windows)]
    return Ok(crate::paths::windows_file_id(first)? == crate::paths::windows_file_id(second)?);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let first = first.metadata()?;
        let second = second.metadata()?;
        return Ok((first.dev(), first.ino()) == (second.dev(), second.ino()));
    }
    #[cfg(not(any(unix, windows)))]
    Err(io::Error::new(io::ErrorKind::Unsupported, "open file identity is unavailable"))
}

/// Hold an ordinary directory handle. On Windows this blocks renaming the directory while held.
pub fn pin_plain_directory(path: &Path) -> io::Result<File> { open_directory(path, true) }

pub fn directory_file_id(path: &Path) -> io::Result<DirectoryFileId> {
    let dir = open_directory(path, false)?;
    #[cfg(windows)]
    let (volume, index) = crate::paths::windows_file_id(&dir)?;
    #[cfg(unix)]
    let (volume, index) = {
        use std::os::unix::fs::MetadataExt;
        let meta = dir.metadata()?;
        let mut index = [0; 16];
        index[..8].copy_from_slice(&meta.ino().to_le_bytes());
        (meta.dev(), index)
    };
    Ok(DirectoryFileId { volume, index })
}

fn open_directory(path: &Path, _pin: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE};
        // A metadata-only handle (desired access 0) does not participate in the
        // Windows sharing check. Request listing access when denying deletion.
        let access = if _pin { windows_sys::Win32::Storage::FileSystem::FILE_LIST_DIRECTORY } else { 0 };
        options.access_mode(access).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
        if _pin { options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE); }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY);
    }
    let dir = options.open(path)?;
    let meta = dir.metadata()?;
    if is_reparse_or_symlink(&meta) || !meta.is_dir() { return Err(io::Error::other("expected an ordinary directory")); }
    Ok(dir)
}
