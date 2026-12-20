use super::Issue;
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}};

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

#[derive(Clone)]
struct Captured {
    entries: Vec<Entry>,
    files: BTreeMap<String, Result<Option<Vec<u8>>, ReadError>>,
    signature: Vec<(Entry, Option<String>)>,
    issues: Vec<Issue>,
    fingerprint: String,
}

impl Captured {
    fn update_fingerprint(&mut self, builtin: Option<&Source>) -> Result<(), ReadError> {
        let mut digest = Sha256::new();
        for (entry, hash) in &self.signature {
            if let Some(hash) = hash {
                digest.update(hash.as_bytes());
                digest.update(b"  ");
                digest.update(entry.path.as_bytes());
                digest.update(b"\n");
            }
        }
        self.fingerprint = format!("{:x}", digest.finalize());
        if let Some(builtin) = builtin {
            let engine_digest = builtin.fingerprint().ok_or(ReadError::Changed)?;
            self.fingerprint = format!("{:x}", Sha256::digest(format!("project\n{}\nbuiltin\n{engine_digest}", self.fingerprint)));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    General,
    Creator,
    Builtins,
}

impl Scope {
    // A Creator checkout can share its root with unrelated servers, build outputs
    // and signing material. Never descend into those directories for a fingerprint.
    fn includes(self, dir: &str, name: &str) -> bool {
        match self {
            Self::General => true,
            Self::Builtins => !dir.is_empty() || name == "assets",
            Self::Creator => match dir {
                "" => matches!(name, "package.json" | "assets" | "settings" | ".creator" | ".gitignore" | "tsconfig.json"),
                ".creator" => name == "default-meta.json",
                "settings" => name == "v2",
                "settings/v2" => name == "packages",
                "settings/v2/packages" => matches!(name, "engine.json" | "project.json"),
                _ => dir == "assets" || dir.starts_with("assets/"),
            },
        }
    }

    fn deferred(self, path: &str) -> bool {
        self != Self::General && path.starts_with("assets/") &&
            path.rsplit_once('.').is_some_and(|(_, ext)| {
                ["png", "jpg", "jpeg", "webp", "prefab", "json", "atlas", "ttf", "otf", "wav", "ogg", "mp3"].iter().any(|format| ext.eq_ignore_ascii_case(format))
            })
    }
}

pub(super) struct Source {
    root: PathBuf,
    cancelled: Arc<AtomicBool>,
    reads: Cell<u64>,
    markers: &'static [&'static str],
    captured: Option<Arc<Captured>>,
    scope: Scope,
    changed: Cell<bool>,
    builtins: Option<Box<Source>>,
    linked_reads: Option<RefCell<BTreeSet<String>>>,
}

impl Source {
    pub fn new(root: &Path, cancelled: Arc<AtomicBool>) -> Result<Self, ReadError> {
        let root = normalized_absolute(root)?;
        check_chain(&root)?;
        let root = fs::canonicalize(root)?;
        if !fs::metadata(&root)?.is_dir() { return Err(ReadError::Io(io::ErrorKind::NotADirectory)); }
        Ok(Self { root, cancelled, reads: Cell::new(0), markers: &[], captured: None, scope: Scope::General, changed: Cell::new(false), builtins: None, linked_reads: None })
    }

    pub fn root(&self) -> &Path { &self.root }
    pub fn reads(&self) -> u64 { self.reads.get() + self.builtins.as_ref().map_or(0, |source| source.reads()) }

    pub fn configure_creator(&mut self, installation: Option<&Path>) -> Result<(), ReadError> {
        self.scope = Scope::Creator;
        if let Some(installation) = installation {
            let mut engine = Self::new(&installation.join("resources/resources/3d/engine"), Arc::clone(&self.cancelled))?;
            engine.set_markers(&["package.json", "editor/assets/"]);
            let manifest = engine.file("package.json")?.ok_or(ReadError::Io(io::ErrorKind::NotFound))?;
            let manifest = serde_json::from_slice::<serde_json::Value>(&manifest).map_err(|_| ReadError::Io(io::ErrorKind::InvalidData))?;
            if manifest["name"] != "cocos-creator" || manifest["version"] != super::cocos::VERSION || !engine.exists("editor/assets")? {
                return Err(ReadError::Io(io::ErrorKind::InvalidData));
            }
            self.mount_builtins(&engine.root.join("editor"))?;
            self.reads.set(self.reads.get() + engine.reads());
        }
        Ok(())
    }

    /// Mount only the assets subtree. Native recipes can supply a portable subset
    /// without probing an installation or adding documents to the source project.
    pub(super) fn mount_builtins(&mut self, root: &Path) -> Result<(), ReadError> {
        if self.scope != Scope::Creator || self.captured.is_some() || self.builtins.is_some() {
            return Err(ReadError::Boundary);
        }
        let mut builtin = Self::new(root, Arc::clone(&self.cancelled))?;
        builtin.scope = Scope::Builtins;
        self.builtins = Some(Box::new(builtin));
        Ok(())
    }

    pub fn builtin_entries(&self) -> &[Entry] { self.builtins.as_ref().map_or(&[], |source| source.entries()) }

    // A selected prefab shares the immutable index, but owns its own cancellation and I/O state.
    pub fn fork(&self, cancelled: Arc<AtomicBool>) -> Self {
        Self {
            root: self.root.clone(), reads: Cell::new(0), changed: Cell::new(false),
            markers: self.markers, captured: self.captured.clone(), scope: self.scope,
            builtins: self.builtins.as_ref().map(|source| Box::new(source.fork(Arc::clone(&cancelled)))),
            cancelled, linked_reads: None,
        }
    }

    pub fn ensure_current(&self) -> Result<(), ReadError> {
        self.check_cancelled()?;
        if self.changed.get() { return Err(ReadError::Changed); }
        if let Some(source) = &self.builtins { source.ensure_current()?; }
        Ok(())
    }

    // Compare the selected document and its sidecar with the published index.
    // Unlike file(), this also checks eagerly captured scene bytes against disk.
    pub fn linked_document_matches(&self, path: &str) -> bool {
        self.scope == Scope::Creator
            && path.starts_with("assets/")
            && (path.ends_with(".scene") || path.ends_with(".prefab"))
            && self.ensure_current().is_ok()
            && self.verify_linked_path(path).is_ok()
            && self.verify_linked_path(&format!("{path}.meta")).is_ok()
    }

    // Only the explicitly selected, previously readable document may change.
    // Keep the replacement private to the worker until the preview is complete.
    pub fn begin_linked_reload(&mut self, path: &str) -> Result<(), ReadError> {
        self.ensure_current()?;
        if self.scope != Scope::Creator || !path.starts_with("assets/") || !path.ends_with(".prefab") && !path.ends_with(".scene") {
            return Err(ReadError::Boundary);
        }
        let capture = self.captured.as_ref().ok_or(ReadError::Changed)?;
        let index = capture.signature.binary_search_by(|(entry, _)| entry.path.as_str().cmp(path)).map_err(|_| ReadError::Boundary)?;
        if capture.signature[index].1.is_none() || matches!(capture.files.get(path), Some(Err(_))) {
            return Err(ReadError::Changed);
        }
        let (digest, bytes) = self.read(path, true)?;
        let capture = Arc::make_mut(self.captured.as_mut().ok_or(ReadError::Changed)?);
        capture.signature[index].1 = Some(digest);
        capture.files.insert(path.to_owned(), Ok(bytes));
        capture.update_fingerprint(self.builtins.as_deref())?;
        self.linked_reads = Some(RefCell::new(self.marker_files().map(str::to_owned).collect()));
        Ok(())
    }

    // Include implicit reads (e.g. Spine atlas siblings) and references that
    // only used the immutable UUID index. Neither is covered by the other.
    pub fn finish_linked_reload<'a>(&mut self, document: &str, dependencies: impl Iterator<Item = &'a str>) -> Result<(), Issue> {
        self.ensure_current().map_err(|error| error.issue(document))?;
        let mut paths = self.linked_reads.take().ok_or_else(|| ReadError::Changed.issue(document))?.into_inner();
        paths.extend(dependencies.map(str::to_owned));
        paths.remove(document);
        for path in paths {
            if path.starts_with("assets/") || path.starts_with("builtin/assets/") {
                let meta = format!("{path}.meta");
                self.verify_linked_path(&meta).map_err(|error| error.issue(&meta))?;
            }
            self.verify_linked_path(&path).map_err(|error| error.issue(&path))?;
        }
        let meta = format!("{document}.meta");
        self.verify_linked_path(&meta).map_err(|error| error.issue(&meta))?;
        self.verify_linked_path(document).map_err(|error| error.issue(document))?;
        self.compact();
        Ok(())
    }

    fn verify_linked_path(&self, path: &str) -> Result<(), ReadError> {
        self.check_cancelled()?;
        if let Some(relative) = path.strip_prefix("builtin/") {
            return self.builtins.as_ref().ok_or(ReadError::Changed)?.verify_linked_path(relative);
        }
        let capture = self.captured.as_ref().ok_or(ReadError::Changed)?;
        let Ok(index) = capture.signature.binary_search_by(|(entry, _)| entry.path.as_str().cmp(path)) else {
            // Never open a newly introduced sidecar or an unindexed sibling.
            return match check_chain(&self.relative(path)?) {
                Err(ReadError::Io(io::ErrorKind::NotFound)) => Ok(()),
                Err(ReadError::Boundary) => Err(ReadError::Boundary),
                _ => Err(ReadError::Changed),
            };
        };
        let expected = capture.signature[index].1.as_ref().ok_or(ReadError::Changed)?;
        match self.read(path, false) {
            Ok((digest, _)) if &digest == expected => Ok(()),
            Err(error @ (ReadError::Cancelled | ReadError::Boundary)) => Err(error),
            _ => Err(ReadError::Changed),
        }
    }

    pub fn compact(&mut self) {
        // Only settings are needed after indexing. Textures and prefabs always use the frozen digest.
        if self.scope != Scope::General && let Some(snapshot) = self.captured.as_mut().and_then(Arc::get_mut) {
            snapshot.files.retain(|path, value| value.is_err() || !path.starts_with("assets/"));
        }
        if let Some(source) = &mut self.builtins { source.compact(); }
    }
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
        if let Some(paths) = &self.linked_reads { paths.borrow_mut().insert(path.to_owned()); }
        if let Some(builtin) = &self.builtins && let Some(relative) = path.strip_prefix("builtin/") {
            return builtin.file(relative);
        }
        if let Some(capture) = &self.captured {
            if let Some(value) = capture.files.get(path) { return value.clone(); }
            if !self.scope.deferred(path) { return Ok(None); }
            let Ok(index) = capture.signature.binary_search_by(|(entry, _)| entry.path.as_str().cmp(path)) else { return Ok(None); };
            let Some(expected) = &capture.signature[index].1 else { return Ok(None); };
            // No unchecked live read. Even if a preview converts a read failure into
            // a diagnostic, never publish a frame assembled from two generations.
            return match self.read(path, true) {
                Ok((digest, bytes)) if &digest == expected => Ok(bytes),
                Err(ReadError::Cancelled) => Err(ReadError::Cancelled),
                _ => {
                    self.changed.set(true);
                    Err(ReadError::Changed)
                }
            };
        }
        if !self.marker_files().any(|marker| marker == path) { return Err(ReadError::Boundary); }
        match self.read(path, true) {
            Ok((_, bytes)) => Ok(bytes),
            Err(ReadError::Io(io::ErrorKind::NotFound)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    #[cfg(test)]
    pub fn capture(&mut self, retain: impl Fn(&str) -> bool) -> Result<(), ReadError> {
        self.capture_snapshot(&retain, &AtomicUsize::default())
    }

    pub fn capture_snapshot(&mut self, retain: &dyn Fn(&str) -> bool, scanned: &AtomicUsize) -> Result<(), ReadError> {
        let mut capture = self.scan(Some(retain), scanned)?;
        if self.scope == Scope::Builtins {
            for entry in &mut capture.entries { entry.path.insert_str(0, "builtin/"); }
        }
        if let Some(builtin) = &mut self.builtins {
            builtin.capture_snapshot(&|path| path.ends_with(".meta"), scanned)?;
            capture.issues.extend(builtin.issues().iter().cloned().map(|mut issue| {
                issue.path.insert_str(0, "builtin/");
                issue
            }));
        }
        capture.update_fingerprint(self.builtins.as_deref())?;
        self.captured = Some(Arc::new(capture));
        Ok(())
    }

    #[cfg(test)]
    pub fn validate(&self) -> Result<(), ReadError> {
        self.validate_snapshot(&AtomicUsize::default())
    }

    pub fn validate_snapshot(&self, scanned: &AtomicUsize) -> Result<(), ReadError> {
        self.ensure_current()?;
        let original = self.captured.as_ref().ok_or(ReadError::Changed)?;
        let current = self.scan(None, scanned)?;
        if current.signature != original.signature { return Err(ReadError::Changed); }
        if let Some(builtin) = &self.builtins { builtin.validate_snapshot(scanned)?; }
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
        self.read_file(&full, retain)
    }

    fn read_file(&self, full: &Path, retain: bool) -> Result<(String, Option<Vec<u8>>), ReadError> {
        self.check_cancelled()?;
        let mut file = open_read(full)?;
        let before = file.metadata()?;
        if !before.is_file() || is_link(&before) || !opened_at(&file, full)? { return Err(ReadError::Boundary); }
        if before.len() > FILE_LIMIT { return Err(ReadError::Limit(FILE_LIMIT)); }
        let mut bytes = retain.then(|| Vec::with_capacity(before.len() as usize));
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
        if total != before.len() || stamp(&before) != stamp(&after) || !opened_at(&file, full)? { return Err(ReadError::Changed); }
        Ok((format!("{:x}", digest.finalize()), bytes))
    }

    fn scan(&self, retain: Option<&dyn Fn(&str) -> bool>, scanned: &AtomicUsize) -> Result<Captured, ReadError> {
        let mut capture = Captured { entries: Vec::new(), files: BTreeMap::new(), signature: Vec::new(), issues: Vec::new(), fingerprint: String::new() };
        let mut pending = vec![String::new()];
        let mut retained = 0u64;
        let mut tree_entries = 0usize;
        let mut entries_visited = 0usize;
        'scan: while let Some(dir) = pending.pop() {
            self.check_cancelled()?;
            let full = if dir.is_empty() { self.root.clone() } else { self.relative(&dir)? };
            check_chain(&full).map_err(|_| ReadError::Changed)?;
            // Hold all ordinary ancestors while visiting siblings. This keeps the
            // containment guarantee without restatting every ancestor per asset.
            #[cfg(windows)]
            let pins = full.ancestors().collect::<Vec<_>>().into_iter().rev()
                .map(me_project::pin_plain_directory).collect::<io::Result<Vec<_>>>();
            #[cfg(windows)]
            let pinned = pins.is_ok();
            #[cfg(not(windows))]
            let pinned = false;
            let mut children = Vec::new();
            for child in fs::read_dir(&full)? {
                self.check_cancelled()?;
                if entries_visited == SCAN_LIMIT {
                    capture.issues.push(ReadError::Limit(SCAN_LIMIT as u64).issue(&dir));
                    break 'scan;
                }
                entries_visited += 1;
                let child = child?;
                let Ok(name) = child.file_name().into_string() else {
                    capture.issues.push(ReadError::Boundary.issue(&dir));
                    continue;
                };
                if skip(&name) || !self.scope.includes(&dir, &name) { continue; }
                children.push((name, child));
            }
            children.sort_unstable_by(|left, right| left.0.cmp(&right.0));
            for (name, child) in children {
                let path = if dir.is_empty() { name } else { format!("{dir}/{name}") };
                let metadata = child.metadata().map_err(|e| if e.kind() == io::ErrorKind::NotFound { ReadError::Changed } else { e.into() })?;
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
                let read = if pinned { self.read_file(&self.relative(&path)?, payload && fits) }
                    else { self.read(&path, payload && fits) };
                let hash = match read {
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
                scanned.fetch_add(1, Ordering::Relaxed);
            }
        }
        capture.signature.sort_unstable_by(|left, right| left.0.path.cmp(&right.0.path));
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
    let mut short = [0u16; 512];
    let mut long;
    let mut buffer = &mut short[..];
    let mut length = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), buffer.as_mut_ptr(), buffer.len() as u32, 0) };
    if length as usize >= buffer.len() && length <= 32_768 {
        long = vec![0u16; length as usize];
        buffer = &mut long;
        length = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), buffer.as_mut_ptr(), buffer.len() as u32, 0) };
    }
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
