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

/// Read an absolute path without following links in any component. Reject hard-linked files.
pub fn open_plain_single_link_file(path: &Path) -> io::Result<File> {
    if !path.is_absolute() || path.components().any(|part| part == std::path::Component::ParentDir) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected an absolute path without parent traversal"));
    }
    #[cfg(windows)]
    let (file, links) = {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
        let mut pinned = Vec::new();
        for dir in path.ancestors().skip(1).collect::<Vec<_>>().into_iter().rev() {
            pinned.push(pin_plain_directory(dir)?);
        }
        let file = open_plain_file(path, false, false)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // Both the file and writable metadata outlive this call.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 { return Err(io::Error::last_os_error()); }
        (file, info.nNumberOfLinks)
    };
    #[cfg(unix)]
    let (file, links) = {
        use rustix::fs::{AtFlags, FileType, Mode, OFlags, open, openat, statat};
        use std::os::unix::fs::MetadataExt;
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let dirs = flags | OFlags::DIRECTORY;
        let mut parent = open("/", dirs, Mode::empty())?;
        let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        for part in path.parent().unwrap().components() {
            if let std::path::Component::Normal(part) = part {
                parent = openat(&parent, part, dirs, Mode::empty())?;
            }
        }
        let stat = statat(&parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile { return Err(io::Error::other("expected an ordinary file")); }
        let file = File::from(openat(&parent, name, flags | OFlags::NONBLOCK, Mode::empty())?);
        let meta = file.metadata()?;
        if !meta.is_file() { return Err(io::Error::other("expected an ordinary file")); }
        (file, meta.nlink())
    };
    if links != 1 { return Err(io::Error::other("expected a file without hard links")); }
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
