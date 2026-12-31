//! File identity shared by preview invalidation and pending Project moves.
//! Input handlers use attributes only. Preview workers can additionally check small files.

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    time::{Instant, SystemTime},
};

const CONTENT_LIMIT: usize = 8 * 1024;

/// A native scan can verify the old page while it is still on screen. Only the
/// next publication may consume these observations. They contain no pixel data.
pub(crate) struct PageChecks {
    pub(super) checked: Instant,
    pub(super) revision: u64,
    pub(super) stamps: HashMap<PathBuf, PreviewStamp>,
}

impl PageChecks {
    #[cfg(test)]
    pub(crate) fn observed(&self) -> (u64, impl ExactSizeIterator<Item = &PathBuf>) {
        (self.revision, self.stamps.keys())
    }

    pub(crate) fn read(
        revision: u64, paths: Vec<PathBuf>, cancelled: impl Fn() -> bool,
    ) -> io::Result<Self> {
        let checked = Instant::now();
        let mut stamps = HashMap::with_capacity(paths.len());
        for path in paths {
            if cancelled() { return Err(io::ErrorKind::Interrupted.into()); }
            if let Some(stamp) = PreviewStamp::observe(&path) { stamps.insert(path, stamp); }
        }
        Ok(Self { checked, revision, stamps })
    }
}

/// Two in-place writes within one filesystem tick can have the same identity
/// and change time, especially when an importer restores the old mtime.
/// Only called by preview workers or the synchronous screenshot path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PreviewStamp {
    file: FileStamp,
    content: Option<blake3::Hash>,
}

impl PreviewStamp {
    pub(super) fn observe(path: &Path) -> Option<Self> {
        use std::io::Read;
        // Avoid opening special files such as named pipes on Unix.
        #[cfg(unix)]
        if !fs::metadata(path).ok()?.is_file() {
            return None;
        }
        let mut source = fs::File::open(path).ok()?;
        let file = FileStamp::from_open(&source)?;
        let content = if file.len <= CONTENT_LIMIT as u64 {
            let mut buffer = [0; CONTENT_LIMIT];
            let bytes = &mut buffer[..file.len as usize];
            source.read_exact(bytes).ok()?;
            Some(blake3::hash(bytes))
        } else {
            None
        };
        Some(Self { file, content })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileStamp {
    pub(crate) len: u64,
    modified: SystemTime,
    change: Option<[u64; 4]>,
}

impl FileStamp {
    pub(crate) fn has_change_token(self) -> bool { self.change.is_some() }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_stamp_hashes_small_inputs_only_and_catches_timestamp_aliases() {
        let dir = super::super::tests::stage();
        let path = dir.path().join("atlas.png");
        let mut pixels = vec![0; CONTENT_LIMIT];
        fs::write(&path, &pixels).unwrap();
        let before = PreviewStamp::observe(&path).unwrap();
        pixels[CONTENT_LIMIT - 1] = 1;
        fs::write(&path, &pixels).unwrap();
        let mut after = PreviewStamp::observe(&path).unwrap();
        after.file = before.file; // Simulate identical filesystem timestamps.
        assert_ne!(before, after);
        pixels.push(2);
        fs::write(&path, pixels).unwrap();
        assert!(PreviewStamp::observe(&path).unwrap().content.is_none());
    }
}
