//! Selection-scoped background loading for the native AudioClip Inspector.
use super::{host, importer::{self, AudioImportDraft}, AssetInfo, ImportError, Owner};
use crate::state::EditorState;
use me_app::App;
use std::{
    fs, io::Read, path::{Path, PathBuf},
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

type Preview = Result<AssetInfo, ImportError>;
pub(crate) type ReadPreview = fn(&Path, &Path, bool, &AtomicBool) -> Preview;

#[derive(PartialEq, Eq, Debug)]
struct Stamp {
    bytes: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
    identity: Option<(u64, [u8; 16])>,
}

#[derive(PartialEq, Eq, Debug)]
enum SidecarStamp {
    Missing,
    Present { file: Stamp, content: blake3::Hash },
    Invalid,
}

#[cfg(windows)]
fn identity(file: &fs::File) -> Option<(u64, [u8; 16])> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ID_INFO, FileIdInfo, GetFileInformationByHandleEx};
    let mut info = FILE_ID_INFO::default();
    // The file handle remains open and the output buffer has exactly the requested size.
    let ok = unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FileIdInfo, (&raw mut info).cast(), size_of::<FILE_ID_INFO>() as u32) };
    (ok != 0).then_some((info.VolumeSerialNumber, info.FileId.Identifier))
}
#[cfg(unix)]
fn identity(file: &fs::File) -> Option<(u64, [u8; 16])> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata().ok()?;
    let mut id = [0; 16];
    id[..8].copy_from_slice(&metadata.ino().to_le_bytes());
    Some((metadata.dev(), id))
}

fn stamp(path: &Path) -> Option<Stamp> {
    let file = me_project::open_plain_file(path, false, false).ok()?;
    let metadata = file.metadata().ok()?;
    Some(Stamp { bytes: metadata.len(), modified: metadata.modified().ok()?, created: metadata.created().ok(), identity: identity(&file) })
}

fn sidecar_stamp(path: &Path) -> SidecarStamp {
    let metadata = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return SidecarStamp::Missing,
        Ok(metadata) if metadata.is_file() && !me_project::cache_paths::is_reparse_or_symlink(&metadata) => metadata,
        _ => return SidecarStamp::Invalid,
    };
    if metadata.len() > 1 << 20 { return SidecarStamp::Invalid; }
    let mut file = match me_project::open_plain_file(path, false, false) {
        Ok(file) => file,
        Err(_) => return SidecarStamp::Invalid,
    };
    let Some(opened) = file.metadata().ok().filter(|m| m.len() == metadata.len()) else { return SidecarStamp::Invalid; };
    let Ok(modified) = opened.modified() else { return SidecarStamp::Invalid; };
    let mut bytes = Vec::with_capacity(opened.len() as usize);
    if file.by_ref().take((1 << 20) + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 != opened.len() {
        return SidecarStamp::Invalid;
    }
    SidecarStamp::Present {
        file: Stamp { bytes: opened.len(), modified, created: opened.created().ok(), identity: identity(&file) },
        content: blake3::hash(&bytes),
    }
}

#[derive(PartialEq, Eq, Debug)]
pub(crate) struct Revision { source: Option<Stamp>, sidecar: SidecarStamp }

impl Revision {
    pub(super) fn read(path: &Path) -> Self {
        Self { source: stamp(path), sidecar: sidecar_stamp(&me_asset::AssetMeta::sidecar_path(path)) }
    }

    // A successful first import may have created the missing sidecar itself.
    pub(super) fn compatible_import(&self, after: &Self) -> bool {
        self.source == after.source && (self.sidecar == SidecarStamp::Missing || self.sidecar == after.sidecar)
    }

    pub(super) fn has_regular_sidecar(&self) -> bool {
        matches!(&self.sidecar, SidecarStamp::Present { .. })
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Selection { root: PathBuf, path: PathBuf, playing: bool }

struct Request { selection: Selection, read: ReadPreview }
struct Completed { revision: Revision, changed: bool, result: Preview }
struct Job { selection: Selection, cancelled: Arc<AtomicBool>, thread: JoinHandle<Completed> }

#[derive(Default)]
pub(crate) struct Loader {
    selected: Option<Selection>,
    pending: Option<Request>,
    active: Option<Job>,
    pub(super) published: Option<Revision>,
    retain_draft: bool,
    next_check: Option<Instant>,
}

impl Loader {
    pub(super) fn clear(&mut self) {
        if let Some(job) = &self.active { job.cancelled.store(true, Ordering::Relaxed); }
        self.pending = None;
        self.selected = None;
        self.published = None;
        self.retain_draft = false;
        self.next_check = None;
    }

    fn schedule(&mut self, request: Request) {
        self.clear();
        self.selected = Some(request.selection.clone());
        self.pending = Some(request);
    }

    fn advance(&mut self) -> Option<(Selection, Completed)> {
        if self.active.as_ref().is_some_and(|job| job.thread.is_finished()) {
            let job = self.active.take().unwrap();
            let result = job.thread.join();
            if !job.cancelled.load(Ordering::Relaxed) && self.selected.as_ref() == Some(&job.selection) {
                let finished = result.unwrap_or_else(|_| failed(&job.selection.path, "Audio inspection worker panicked"));
                return Some((job.selection, finished));
            }
        }
        if self.active.is_none() && let Some(request) = self.pending.take() {
            let selection = request.selection;
            let worker_selection = selection.clone();
            let cancelled = Arc::new(AtomicBool::new(false));
            let flag = cancelled.clone();
            use crate::profiler_cpu::workers::{Job as ProfileJob, measure};
            let worker = thread::Builder::new().name("audio-inspector".into()).spawn(move || measure(ProfileJob::AudioInspect, || {
                let Selection { root, path, playing } = worker_selection;
                let before = Revision::read(&path);
                let result = (request.read)(&root, &path, playing, &flag);
                let revision = Revision::read(&path);
                Completed { changed: !before.compatible_import(&revision), revision, result }
            }));
            match worker {
                Ok(thread) => self.active = Some(Job { selection, cancelled, thread }),
                Err(error) => {
                    let failure = failed(&selection.path, &format!("Could not start audio inspection: {error}"));
                    return Some((selection, failure));
                }
            }
        }
        None
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.clear();
        // No App, device or UI handles are owned by the worker. Never block window teardown on a cook.
    }
}

fn failed(path: &Path, message: &str) -> Completed {
    Completed { revision: Revision::read(path), changed: false,
        result: Err(ImportError { message: message.into(), retained_cook: false }) }
}

pub(super) fn request(state: &mut EditorState, app: &App, path: &Path) -> bool {
    request_reimport(state, app, path, false)
}

pub(super) fn request_reimport(state: &mut EditorState, app: &App, path: &Path, retain_draft: bool) -> bool {
    let Some(read) = host(app).and_then(|host| host.inspection_worker(app)) else { return false; };
    let selection = Selection { root: state.project_root.clone(), path: path.to_owned(), playing: state.is_playing };
    let published = state.audio.inspection.published.take();
    state.audio.inspection.schedule(Request { selection, read });
    if retain_draft && let Some(draft) = state.audio.draft.as_mut().filter(|draft| draft.path == path) {
        state.audio.inspection.retain_draft = true;
        state.audio.inspection.published = published;
        draft.loading = true;
    } else {
        state.audio.draft = Some(AudioImportDraft::pending(path));
    }
    true
}

pub(super) fn safe_to_apply(state: &EditorState, path: &Path) -> bool {
    state.audio.inspection.published.as_ref().is_none_or(|revision| *revision == Revision::read(path))
}

pub(super) fn current_for_playback(state: &mut EditorState, app: &mut App, path: &Path) -> bool {
    if safe_to_apply(state, path) { return true; }
    if matches!(state.audio.preview_owner, Some(Owner::Asset(_))) { importer::invalidate_preview(state, app); }
    if state.audio.draft.as_ref().is_some_and(AudioImportDraft::dirty) {
        state.audio.draft.as_mut().unwrap().error = Some("Audio source or sidecar changed. Revert these edits to load the current file.".into());
    } else {
        request(state, app, path);
    }
    false
}

pub(crate) fn poll(state: &mut EditorState, app: &mut App) {
    if let Some(selection) = state.audio.inspection.selected.as_ref() {
        let path = selection.path.clone();
        if selection.root != state.project_root || state.audio.draft.as_ref().is_none_or(|draft| draft.path != path) {
            state.audio.inspection.clear();
        } else if selection.playing != state.is_playing {
            if state.audio.draft.as_ref().is_some_and(AudioImportDraft::dirty) {
                // A Play transition cannot authorize replacement of a dirty Inspector draft.
                let published = state.audio.inspection.published.take();
                state.audio.inspection.clear();
                state.audio.inspection.published = published;
                if let Some(draft) = &mut state.audio.draft { draft.loading = false; }
            } else { request(state, app, &path); }
        } else if state.audio.inspection.published.is_some() && state.selected_asset.as_ref() == Some(&path)
            && !state.audio.draft.as_ref().is_some_and(|draft| draft.loading)
        {
            let now = Instant::now();
            if state.audio.inspection.next_check.is_none_or(|time| time <= now) {
                state.audio.inspection.next_check = Some(now + Duration::from_millis(750));
                current_for_playback(state, app, &path);
            }
        }
    }
    let Some((selection, done)) = state.audio.inspection.advance() else { return; };
    if done.changed || Revision::read(&selection.path) != done.revision {
        let retain = state.audio.inspection.retain_draft;
        request_reimport(state, app, &selection.path, retain);
        return;
    }
    if state.audio.inspection.retain_draft && let Err(error) = &done.result {
        state.audio.inspection.retain_draft = false;
        if let Some(draft) = &mut state.audio.draft {
            draft.loading = false;
            draft.error = Some(error.message.clone());
        }
        return;
    }
    state.audio.inspection.retain_draft = false;
    state.audio.inspection.published = Some(done.revision);
    state.audio.inspection.next_check = Some(Instant::now() + Duration::from_millis(750));
    if let Ok(asset) = &done.result && !selection.playing && let Some(host) = host(app) {
        host.accept_inspection(app, &selection.root, &selection.path, asset);
        if let Some(paths) = &mut state.audio.indexed_paths && paths.insert(selection.path.clone()) {
            state.project_results.get_mut().take();
        }
    }
    state.audio.draft = Some(AudioImportDraft::new(&selection.path, done.result));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn switching_back_discards_the_first_result_and_only_runs_the_latest_pending_request() {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        fn read(_: &Path, _: &Path, _: bool, cancel: &AtomicBool) -> Preview {
            let number = CALLS.fetch_add(1, Ordering::SeqCst);
            if number == 0 {
                let deadline = Instant::now() + Duration::from_secs(5);
                while !cancel.load(Ordering::Relaxed) && Instant::now() < deadline { thread::yield_now(); }
            }
            Err(ImportError { message: format!("request {number}"), retained_cook: false })
        }
        let request = |name: &str| Request {
            selection: Selection { root: PathBuf::new(), path: name.into(), playing: false }, read,
        };
        let mut loader = Loader::default();
        loader.schedule(request("first.wav"));
        assert!(loader.advance().is_none());
        loader.schedule(request("intermediate.ogg"));
        loader.schedule(request("first.wav"));
        let deadline = Instant::now() + Duration::from_secs(10);
        let (selection, completed) = loop {
            if let Some(done) = loader.advance() { break done; }
            assert!(Instant::now() < deadline, "inspector queue stalled");
            thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(selection.path, Path::new("first.wav"));
        assert_eq!(completed.result.unwrap_err().message, "request 1");
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
        assert!(loader.active.is_none() && loader.pending.is_none());
    }

    #[test]
    fn inspector_revision_hash_detects_sidecar_rewrite_and_allows_first_creation() {
        let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let path = temp.path().join("clip.wav");
        fs::write(&path, b"audio source").unwrap();
        let missing = Revision::read(&path);
        let relative = "clip.wav";
        let meta = me_asset::AssetMeta::for_path(relative, me_asset::ImporterKind::Audio);
        meta.write(&path).unwrap();
        let imported = Revision::read(&path);
        assert!(missing.compatible_import(&imported));
        assert!(!missing.has_regular_sidecar());
        assert!(imported.has_regular_sidecar());

        let sidecar = me_asset::AssetMeta::sidecar_path(&path);
        let before = Revision::read(&path);
        let mut bytes = fs::read(&sidecar).unwrap();
        let index = bytes.iter().position(|byte| byte.is_ascii_hexdigit()).unwrap();
        bytes[index] = if bytes[index] == b'0' { b'1' } else { b'0' };
        fs::write(&sidecar, bytes).unwrap();
        assert_ne!(before, Revision::read(&path));
    }
}
