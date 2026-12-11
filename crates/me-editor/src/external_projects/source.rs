use super::Issue;
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

const FILE_LIMIT: u64 = 64 * 1024 * 1024;
const TREE_LIMIT: usize = 50_000;
const SNAPSHOT_LIMIT: u64 = 256 * 1024 * 1024;
const SCAN_LIMIT: usize = TREE_LIMIT * 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub path: String,
    pub directory: bool,
}

#[derive(Clone, Debug)]
pub(super) enum ReadError {
    Boundary,
    Limit(u64),
    Io(io::ErrorKind),
    Changed,
    Cancelled,
}

impl ReadError {
    pub fn issue(self, path: &str) -> Issue {
        let (code, token) = match self {
            Self::Boundary => ("PATH_OUTSIDE_ROOT", None),
            Self::Limit(max) => ("LIMIT_EXCEEDED", Some(serde_json::json!(max))),
            Self::Io(kind) => ("IO_ERROR", Some(serde_json::json!(format!("{kind:?}")))),
            Self::Changed => ("SOURCE_CHANGED", None),
            Self::Cancelled => ("CANCELLED", None),
        };
        let mut issue = Issue::new(if matches!(code, "SOURCE_CHANGED" | "IO_ERROR" | "CANCELLED") { "error" } else { "warning" }, code, path);
        issue.raw_token = token;
        issue
    }
}

impl From<io::Error> for ReadError {
    fn from(error: io::Error) -> Self { Self::Io(error.kind()) }
}

struct Captured {
    entries: Vec<Entry>,
    files: BTreeMap<String, Result<Option<Vec<u8>>, ReadError>>,
    signature: Vec<(Entry, Option<String>)>,
    issues: Vec<Issue>,
    fingerprint: String,
}

pub(super) struct Source {
    root: PathBuf,
    cancelled: Arc<AtomicBool>,
    reads: Cell<u64>,
    markers: &'static [&'static str],
    captured: Option<Captured>,
}

impl Source {
    pub fn new(root: &Path, cancelled: Arc<AtomicBool>) -> Result<Self, ReadError> {
        let root = normalized_absolute(root)?;
        check_chain(&root)?;
        let root = fs::canonicalize(root)?;
        if !fs::metadata(&root)?.is_dir() { return Err(ReadError::Io(io::ErrorKind::NotADirectory)); }
        Ok(Self { root, cancelled, reads: Cell::new(0), markers: &[], captured: None })
    }

    pub fn root(&self) -> &Path { &self.root }
    pub fn reads(&self) -> u64 { self.reads.get() }
    pub fn check_cancelled(&self) -> Result<(), ReadError> {
        if self.cancelled.load(Ordering::Relaxed) { Err(ReadError::Cancelled) } else { Ok(()) }
    }

    pub fn entries(&self) -> &[Entry] { self.captured.as_ref().map_or(&[], |capture| capture.entries.as_slice()) }
    pub fn issues(&self) -> &[Issue] { self.captured.as_ref().map_or(&[], |capture| capture.issues.as_slice()) }
    pub fn fingerprint(&self) -> Option<String> { self.captured.as_ref().map(|capture| capture.fingerprint.clone()) }
    pub fn set_markers(&mut self, markers: &'static [&'static str]) { self.markers = markers; }

    pub fn marker_files(&self) -> impl Iterator<Item = &'static str> + use<> {
        self.markers.iter().filter(|label| !label.ends_with('/')).map(|label| marker_path(label))
    }

    pub fn exists(&self, path: &str) -> Result<bool, ReadError> {
        self.check_cancelled()?;
        let full = self.relative(path)?;
        if let Some(capture) = &self.captured {
            if let Some(Err(error)) = capture.files.get(path) { return Err(error.clone()); }
            return Ok(capture.signature.iter().any(|(entry, _)| entry.path == path));
        }
        let marker = self.markers.iter().find(|label| marker_path(label) == path).ok_or(ReadError::Boundary)?;
        match check_chain(&full) {
            Ok(()) => {
                let metadata = fs::metadata(full)?;
                if (marker.ends_with('/') && metadata.is_dir()) || (!marker.ends_with('/') && metadata.is_file()) { Ok(true) }
                else { Err(ReadError::Io(io::ErrorKind::InvalidData)) }
            }
            Err(ReadError::Io(io::ErrorKind::NotFound)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub fn file(&self, path: &str) -> Result<Option<Vec<u8>>, ReadError> {
        self.check_cancelled()?;
        self.relative(path)?;
        if let Some(capture) = &self.captured {
            return capture.files.get(path).cloned().unwrap_or(Ok(None));
        }
        if !self.marker_files().any(|marker| marker == path) { return Err(ReadError::Boundary); }
        match self.read(path, true) {
            Ok((_, bytes)) => Ok(bytes),
            Err(ReadError::Io(io::ErrorKind::NotFound)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn capture(&mut self, retain: impl Fn(&str) -> bool) -> Result<(), ReadError> {
        self.captured = Some(self.scan(Some(&retain))?);
        Ok(())
    }

    pub fn validate(&self) -> Result<(), ReadError> {
        let original = self.captured.as_ref().ok_or(ReadError::Changed)?;
        let current = self.scan(None)?;
        if current.signature != original.signature { return Err(ReadError::Changed); }
        Ok(())
    }

    fn relative(&self, path: &str) -> Result<PathBuf, ReadError> {
        if path.is_empty() || path.split('/').any(|part| part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':'])) {
            return Err(ReadError::Boundary);
        }
        Ok(self.root.join(path))
    }

    fn read(&self, path: &str, retain: bool) -> Result<(String, Option<Vec<u8>>), ReadError> {
        self.check_cancelled()?;
        let full = self.relative(path)?;
        check_chain(&full)?;
        let mut file = open_read(&full)?;
        let before = file.metadata()?;
        if !before.is_file() || is_link(&before) || !opened_at(&file, &full)? { return Err(ReadError::Boundary); }
        if before.len() > FILE_LIMIT { return Err(ReadError::Limit(FILE_LIMIT)); }
        let mut bytes = retain.then(Vec::new);
        let mut digest = Sha256::new();
        self.reads.set(self.reads.get() + 1);
        let mut total = 0;
        let mut buffer = [0u8; 32 * 1024];
        loop {
            self.check_cancelled()?;
            let count = file.read(&mut buffer)?;
            if count == 0 { break; }
            total += count as u64;
            if total > FILE_LIMIT { return Err(ReadError::Changed); }
            digest.update(&buffer[..count]);
            if let Some(bytes) = &mut bytes { bytes.extend_from_slice(&buffer[..count]); }
        }
        let after = file.metadata()?;
        if total != before.len() || stamp(&before) != stamp(&after) || !opened_at(&file, &full)? { return Err(ReadError::Changed); }
        Ok((format!("{:x}", digest.finalize()), bytes))
    }

    fn scan(&self, retain: Option<&dyn Fn(&str) -> bool>) -> Result<Captured, ReadError> {
        let mut capture = Captured { entries: Vec::new(), files: BTreeMap::new(), signature: Vec::new(), issues: Vec::new(), fingerprint: String::new() };
        let mut pending = vec![String::new()];
        let mut retained = 0u64;
        let mut tree_entries = 0usize;
        let mut scanned = 0usize;
        'scan: while let Some(dir) = pending.pop() {
            self.check_cancelled()?;
            let full = if dir.is_empty() { self.root.clone() } else { self.relative(&dir)? };
            check_chain(&full).map_err(|_| ReadError::Changed)?;
            let mut children = Vec::new();
            for child in fs::read_dir(&full)? {
                self.check_cancelled()?;
                if scanned == SCAN_LIMIT {
                    capture.issues.push(ReadError::Limit(SCAN_LIMIT as u64).issue(&dir));
                    break 'scan;
                }
                scanned += 1;
                let child = child?;
                let Ok(name) = child.file_name().into_string() else {
                    capture.issues.push(ReadError::Boundary.issue(&dir));
                    continue;
                };
                if skip(&name) { continue; }
                children.push((name, child.path()));
            }
            children.sort_unstable_by(|left, right| left.0.cmp(&right.0));
            for (name, full_path) in children {
                let path = if dir.is_empty() { name } else { format!("{dir}/{name}") };
                let metadata = fs::symlink_metadata(full_path).map_err(|e| if e.kind() == io::ErrorKind::NotFound { ReadError::Changed } else { e.into() })?;
                let entry = Entry { path: path.clone(), directory: metadata.is_dir() };
                if is_link(&metadata) {
                    capture.issues.push(ReadError::Boundary.issue(&path));
                    capture.files.insert(path, Err(ReadError::Boundary));
                    capture.signature.push((entry, None));
                    continue;
                }
                let tree = path == "assets" || path.starts_with("assets/");
                if tree {
                    if !path.ends_with(".meta") { tree_entries += 1; }
                    if tree_entries > TREE_LIMIT {
                        if !capture.issues.iter().any(|issue| issue.code == "LIMIT_EXCEEDED" && issue.path == "assets") {
                            capture.issues.push(ReadError::Limit(TREE_LIMIT as u64).issue("assets"));
                        }
                        continue;
                    }
                    capture.entries.push(entry.clone());
                }
                if metadata.is_dir() {
                    pending.push(path);
                    capture.signature.push((entry, None));
                    continue;
                }
                if !metadata.is_file() {
                    capture.issues.push(ReadError::Boundary.issue(&path));
                    continue;
                }
                let payload = retain.is_some_and(|include| include(&path) || self.marker_files().any(|marker| marker == path));
                let fits = metadata.len() <= SNAPSHOT_LIMIT.saturating_sub(retained);
                let hash = match self.read(&path, payload && fits) {
                    Ok((digest, bytes)) => {
                        if let Some(bytes) = bytes {
                            retained += bytes.len() as u64;
                            if retained > SNAPSHOT_LIMIT { return Err(ReadError::Changed); }
                            capture.files.insert(path, Ok(Some(bytes)));
                        } else if payload {
                            let error = ReadError::Limit(SNAPSHOT_LIMIT);
                            capture.issues.push(error.clone().issue(&path));
                            capture.files.insert(path, Err(error));
                        }
                        Some(digest)
                    }
                    Err(ReadError::Changed | ReadError::Io(io::ErrorKind::NotFound)) => return Err(ReadError::Changed),
                    Err(ReadError::Cancelled) => return Err(ReadError::Cancelled),
                    Err(error) => {
                        capture.issues.push(error.clone().issue(&path));
                        capture.files.insert(path, Err(error));
                        None
                    }
                };
                capture.signature.push((entry, hash));
            }
        }
        capture.signature.sort_unstable_by(|left, right| left.0.path.cmp(&right.0.path));
        let mut digest = Sha256::new();
        for (entry, hash) in &capture.signature {
            if let Some(hash) = hash { digest.update(format!("{hash}  {}\n", entry.path)); }
        }
        capture.fingerprint = format!("{:x}", digest.finalize());
        Ok(capture)
    }
}

fn marker_path(label: &str) -> &str { label.split(':').next().unwrap_or(label).trim_end_matches('/') }

fn skip(name: &str) -> bool {
    (name.starts_with('.') && !matches!(name, ".creator" | ".gitignore")) ||
        matches!(name.to_ascii_lowercase().as_str(), "library" | "temp" | "local" | "build" | "node_modules" | "extensions" | "thumbs.db" | "desktop.ini")
}

fn stamp(metadata: &fs::Metadata) -> (u64, Option<std::time::SystemTime>) { (metadata.len(), metadata.modified().ok()) }

fn normalized_absolute(path: &Path) -> io::Result<PathBuf> {
    let mut normalized = PathBuf::new();
    for component in std::path::absolute(path)?.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => { normalized.pop(); }
            _ => normalized.push(component),
        }
    }
    Ok(normalized)
}

pub(super) fn check_chain(path: &Path) -> Result<(), ReadError> {
    let mut prefix = PathBuf::new();
    for component in path.components() {
        if matches!(component, Component::ParentDir) { return Err(ReadError::Boundary); }
        prefix.push(component);
        if matches!(component, Component::Normal(_)) && is_link(&fs::symlink_metadata(&prefix)?) { return Err(ReadError::Boundary); }
    }
    if is_link(&fs::symlink_metadata(path)?) { return Err(ReadError::Boundary); }
    Ok(())
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    { metadata.file_type().is_symlink() }
}

#[cfg(any(windows, unix))]
fn open_read(path: &Path) -> io::Result<File> { me_project::open_plain_file(path, false, false) }

#[cfg(not(any(windows, unix)))]
fn open_read(path: &Path) -> io::Result<File> { File::open(path) }

#[cfg(windows)]
fn opened_at(file: &File, expected: &Path) -> io::Result<bool> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut buffer = vec![0u16; 32_768];
    let length = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), buffer.as_mut_ptr(), buffer.len() as u32, 0) };
    if length == 0 || length as usize >= buffer.len() { return Err(io::Error::last_os_error()); }
    let path = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..length as usize]));
    Ok(path == expected)
}

#[cfg(target_os = "linux")]
fn opened_at(file: &File, expected: &Path) -> io::Result<bool> {
    use std::os::fd::AsRawFd;
    Ok(fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))? == expected)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn opened_at(_: &File, expected: &Path) -> io::Result<bool> { Ok(fs::canonicalize(expected)? == expected) }
