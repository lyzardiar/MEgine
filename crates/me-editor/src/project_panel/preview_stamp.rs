//! File identity shared by preview invalidation and pending Project moves.
//! Query attributes only, including for large image and sprite metadata files.

use std::{fs, path::Path, time::SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileStamp {
    pub(crate) len: u64,
    modified: SystemTime,
    change: Option<[u64; 4]>,
}

impl FileStamp {
    pub(crate) fn observe(path: &Path) -> Option<Self> {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_READ_ATTRIBUTES;
            // Query metadata without opening the file for content reads. Size,
            // time and identity describe one handle even during replacement.
            if let Ok(file) = fs::OpenOptions::new()
                .access_mode(FILE_READ_ATTRIBUTES)
                .open(path)
            {
                return Self::from_open(&file);
            }
        }
        Self::from_metadata(fs::metadata(path).ok()?)
    }

    pub(crate) fn from_open(file: &fs::File) -> Option<Self> {
        #[cfg(windows)]
        return Self::from_meta(file.metadata().ok()?, change_token(file));
        #[cfg(not(windows))]
        Self::from_metadata(file.metadata().ok()?)
    }

    fn from_metadata(meta: fs::Metadata) -> Option<Self> {
        #[cfg(unix)]
        let change = {
            use std::os::unix::fs::MetadataExt;
            Some([
                meta.dev(),
                meta.ino(),
                meta.ctime() as u64,
                meta.ctime_nsec() as u64,
            ])
        };
        #[cfg(not(unix))]
        let change = None;
        Self::from_meta(meta, change)
    }

    fn from_meta(meta: fs::Metadata, change: Option<[u64; 4]>) -> Option<Self> {
        meta.is_file().then(|| Self {
            len: meta.len(),
            modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            change,
        })
    }
}

#[cfg(windows)]
fn change_token(file: &fs::File) -> Option<[u64; 4]> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx,
    };
    let handle = file.as_raw_handle();
    let mut times = FILE_BASIC_INFO::default();
    let mut identity = BY_HANDLE_FILE_INFORMATION::default();
    // The handle stays open while the OS fills these correctly sized records.
    let success = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileBasicInfo,
            (&raw mut times).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        ) != 0
            && GetFileInformationByHandle(handle, &raw mut identity) != 0
    };
    success.then_some([
        u64::from(identity.dwVolumeSerialNumber),
        (u64::from(identity.nFileIndexHigh) << 32) | u64::from(identity.nFileIndexLow),
        times.ChangeTime as u64,
        0,
    ])
}
