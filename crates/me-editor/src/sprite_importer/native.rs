//! Native Inspector only. A single sleeping worker handles one read at a time;
//! the UI retains the latest selection and never queues intervening selections.
use super::{ImportSnapshot, SpriteImportDraft, disk_stamps, live, normal_map::{Binding, Catalog}};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_asset::{AssetMeta, CookedTexture};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{fs::File, io::Read, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc}, time::{Duration, Instant}};

#[cfg(test)]
mod tests;

const CHECK: Duration = Duration::from_millis(250);
const RETRY: Duration = Duration::from_secs(3);
// The native Inspector retains one RGBA image. Headless captures and the explicit
// Sprite Editor continue to use their GPU/device limits.
const BYTE_LIMIT: u64 = 512 * 1024 * 1024;

#[derive(Clone)]
struct Target {
    project: PathBuf,
    mount: PathBuf,
    path: PathBuf,
    session: Arc<()>,
    epoch: u64,
}

impl Target {
    fn new(state: &EditorState, path: &Path) -> Self {
        Self { project: state.project_root.clone(), mount: state.assets_root.clone(), path: path.into(),
            session: state.native_sprite_preview.session.clone(), epoch: state.native_sprite_preview.epoch }
    }

    fn current(&self, state: &EditorState, path: &Path) -> bool {
        self.project == state.project_root && self.mount == state.assets_root && self.path == path
            && self.epoch == state.native_sprite_preview.epoch && Arc::ptr_eq(&self.session, &state.native_sprite_preview.session)
    }
}

pub(crate) struct Ready {
    target: Target,
    pub(crate) serial: u64,
    pub(crate) binding: Binding,
    pub(crate) live: Arc<live::Source>,
    pub(crate) pixels: Result<CookedTexture, String>,
    pub(crate) upload_error: std::cell::RefCell<Option<String>>,
}

#[derive(Default)]
pub(crate) struct Preview {
    pub(crate) enabled: bool,
    pub(super) pending_source: Arc<live::Source>,
    session: Arc<()>,
    epoch: u64,
    published: Option<Ready>,
    fault: Option<String>,
}

impl Preview {
    pub(crate) fn invalidate(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.published = None;
        self.fault = None;
    }

    pub(crate) fn ready(&self, state: &EditorState, path: &Path) -> Option<&Ready> {
        self.published.as_ref().filter(|ready| self.enabled && ready.target.current(state, path))
    }
}

struct Request { target: Target, revision: u64, known: Option<Arc<live::Source>>, atlas_paths: Arc<[PathBuf]>, cancel: Arc<AtomicBool> }

struct Loaded { binding: Binding, draft: SpriteImportDraft, source: live::Source, pixels: Result<CookedTexture, String> }

enum Outcome { Same(Binding), ChangedDuringRead, Loaded(Box<Loaded>) }

struct Reply { request: Request, outcome: Outcome }

struct Channel { send: mpsc::SyncSender<Request>, receive: mpsc::Receiver<Reply> }

impl Channel {
    fn start(mut work: impl FnMut(&Request) -> Outcome + Send + 'static) -> std::io::Result<Self> {
        let (send, input) = mpsc::sync_channel(1);
        let (output, receive) = mpsc::sync_channel(1);
        std::thread::Builder::new().name("inspector-texture".into()).spawn(move || {
            while let Ok(request) = input.recv() {
                let outcome = work(&request);
                if output.send(Reply { request, outcome }).is_err() { break; }
            }
        })?;
        Ok(Self { send, receive })
    }
}

#[derive(Default)]
pub(crate) struct Worker {
    channel: Option<Channel>,
    target: Option<Target>,
    busy: bool,
    cancel: Option<Arc<AtomicBool>>,
    serial: u64,
    checked: Option<Instant>,
    failed: Option<Instant>,
    revision: Option<u64>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancel { cancel.store(true, Ordering::Relaxed); }
        // Dropping the channel wakes the idle worker; closing a window must not join slow I/O.
    }
}

impl Worker {
    pub(crate) fn tick(&mut self, state: &mut EditorState, now: Instant) {
        let selected = crate::inspector_panel::asset_lock::selected_preview(state)
            .filter(|path| crate::canvas_ops::image_asset(path));
        let changed = match (selected, &self.target) {
            (Some(path), Some(target)) => !target.current(state, path),
            (None, None) => false,
            _ => true,
        };
        if (changed || self.revision != Some(state.asset_index_revision)) && let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        if changed {
            let path = selected.map(Path::to_owned);
            state.native_sprite_preview.invalidate();
            self.target = path.as_deref().map(|path| Target::new(state, path));
            self.checked = None;
            self.failed = None;
            self.revision = None;
        }
        if self.busy && let Some(channel) = &self.channel {
            match channel.receive.try_recv() {
                Ok(reply) => {
                    self.busy = false;
                    let selected = crate::inspector_panel::asset_lock::selected_preview(state);
                    if reply.request.revision == state.asset_index_revision && selected.is_some_and(|path| reply.request.target.current(state, path)) {
                        match reply.outcome {
                            Outcome::Same(binding) => {
                                if let Some(ready) = &mut state.native_sprite_preview.published { ready.binding = binding; }
                                self.checked = Some(now);
                            }
                            Outcome::ChangedDuringRead => self.checked = None,
                            Outcome::Loaded(loaded) => {
                                self.serial = self.serial.wrapping_add(1);
                                self.failed = loaded.pixels.is_err().then_some(now);
                                self.checked = Some(now);
                                publish(state, reply.request.target, self.serial, *loaded);
                            }
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.channel = None;
                    self.busy = false;
                    self.checked = Some(now);
                    state.native_sprite_preview.fault = Some("Texture preview worker stopped; retrying".into());
                }
            }
        }
        let Some(target) = &self.target else { return; };
        let revision = state.asset_index_revision;
        let new_revision = self.revision != Some(revision);
        if !new_revision && self.checked.is_some_and(|last| now.saturating_duration_since(last) < CHECK) { return; }
        if self.channel.is_none() {
            let mut normals = Catalog::default();
            match Channel::start(move |request| load(request, &mut normals)) {
                Ok(channel) => self.channel = Some(channel),
                Err(error) => {
                    state.native_sprite_preview.fault = Some(format!("Texture preview worker: {error}"));
                    self.checked = Some(now);
                    self.revision = Some(revision);
                    return;
                }
            }
        }
        let retry = self.failed.is_some_and(|last| new_revision || now.saturating_duration_since(last) >= RETRY);
        let known = state.native_sprite_preview.published.as_ref().filter(|_| !retry).map(|ready| Arc::clone(&ready.live));
        let cancel = Arc::new(AtomicBool::new(false));
        let request = Request { target: target.clone(), revision, known, atlas_paths: state.inspector_atlas_paths(), cancel: cancel.clone() };
        if self.channel.as_ref().unwrap().send.try_send(request).is_ok() {
            self.cancel = Some(cancel);
            self.busy = true;
            self.revision = Some(revision);
        } else {
            self.channel = None;
            self.checked = Some(now);
            self.revision = Some(revision);
        }
    }
}

fn load(request: &Request, normals: &mut Catalog) -> Outcome {
    let cancelled = || request.cancel.load(Ordering::Relaxed);
    if cancelled() { return Outcome::ChangedDuringRead; }
    let target = &request.target;
    let path = &target.path;
    let stamps = || [live::stamp(path), live::stamp(&AssetMeta::sidecar_path(path))];
    let before = stamps();
    let mut check_binding = |source: &live::Source| {
        let Some(settings) = source.meta.as_ref().map(|meta| &meta.sprite).filter(|s| !s.is_normal_unpaired()) else { return Binding::Unpaired; };
        let relative = path.strip_prefix(&target.project).unwrap_or(path).to_string_lossy().replace('\\', "/");
        normals.check(&target.project, request.revision, path, &relative, settings, settings.slices.first().map_or(0, |s| s.id), |guid| {
            request.atlas_paths.iter().find(|p| crate::canvas_preview::asset_meta(p).is_some_and(|meta| meta.guid == guid)).cloned()
        })
    };
    if let Some(known) = &request.known && known.stamps == before { return Outcome::Same(check_binding(known)); }
    let bytes = (|| {
        let mut bytes = Vec::new();
        let mut file = File::open(path).map_err(|e| format!("Read Sprite {}: {e}", path.display()))?;
        if file.metadata().map(|m| m.len()).unwrap_or(0) > BYTE_LIMIT { return Err("Texture preview source exceeds 512 MiB".to_owned()); }
        let mut chunk = [0u8; 64 * 1024];
        while !cancelled() {
            let read = file.read(&mut chunk).map_err(|e| e.to_string())?;
            if read == 0 { break; }
            if bytes.len() as u64 + read as u64 > BYTE_LIMIT { return Err("Texture preview source exceeds 512 MiB".to_owned()); }
            bytes.extend_from_slice(&chunk[..read]);
        }
        Ok(bytes)
    })();
    if cancelled() { return Outcome::ChangedDuringRead; }
    let snapshot = bytes.as_ref().map_err(Clone::clone).and_then(|b| ImportSnapshot::from_bytes(path, b, blake3::hash(b)));
    let size = match &snapshot {
        Ok((_, size)) => Some(*size),
        Err(_) => bytes.as_ref().ok().and_then(|b| image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?.into_dimensions().ok()).map(|(w,h)| [w,h]),
    };
    let meta = crate::canvas_preview::asset_meta(path).map(Arc::new);
    let source = live::Source { stamps: before, size, meta, preview_error: Default::default(), fallback: Default::default() };
    let draft = SpriteImportDraft::from_snapshot(path, disk_stamps(path), snapshot.map(|(s, _)| s), size.unwrap_or_default());
    if cancelled() { return Outcome::ChangedDuringRead; }
    let pixels = bytes.and_then(|bytes| {
        let [w, h] = size.ok_or("Texture preview source is missing or unreadable")?;
        if u64::from(w) * u64::from(h) > BYTE_LIMIT / 4 { return Err("Texture preview RGBA image exceeds 512 MiB".into()); }
        me_asset::decode_sprite_texture(&bytes, source.srgb()).map_err(|e| e.to_string())
    });
    if cancelled() { return Outcome::ChangedDuringRead; }
    let binding = check_binding(&source);
    if cancelled() || before != stamps() { return Outcome::ChangedDuringRead; }
    Outcome::Loaded(Box::new(Loaded { binding, draft, source, pixels }))
}

fn publish(state: &mut EditorState, target: Target, serial: u64, loaded: Loaded) {
    let Loaded { binding, mut draft, source, pixels } = loaded;
    if let Err(error) = &pixels { let _ = source.preview_error.set(error.clone()); }
    match state.sprite_import.as_mut() {
        Some(old) if old.path != target.path && old.dirty() => { let _ = source.fallback.set(draft); }
        Some(old) if old.path == target.path => {
            let unchanged = old.original.as_ref().ok().zip(draft.original.as_ref().ok()).is_some_and(|(a,b)| a.matches(b));
            if old.dirty() {
                old.disk_stamps = draft.disk_stamps;
                old.disk_error = (!unchanged).then(|| format!("Sprite {} changed on disk. Restore it and retry, or revert to reload.", target.path.display()));
            } else if !unchanged && !(draft.original.is_err() && old.original.is_ok() && state.dock.is_tab_active("sprite_editor")
                && source.stamps[0].is_some_and(|stamp| stamp.len > BYTE_LIMIT)) {
                draft.preview = old.preview;
                draft.show_border = old.show_border;
                if draft.settings.slices.iter().any(|s| s.id == old.selected_slice) { draft.selected_slice = old.selected_slice; }
                *old = draft;
            }
        }
        _ => state.sprite_import = Some(draft),
    }
    state.native_sprite_preview.fault = None;
    state.native_sprite_preview.published = Some(Ready { target, serial, binding, live: Arc::new(source), pixels, upload_error: Default::default() });
}

pub(super) fn loading(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn("SpriteImporter", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), padding: 8.0, clip_children: true, fill_color: pk::SIDE, ..Default::default()
    });
    let title = path.file_name().unwrap_or_default().to_string_lossy();
    for (id, text) in [("SpriteImporterName", title.as_ref()), ("SpritePreviewLoading", state.native_sprite_preview.fault.as_deref().unwrap_or("Loading texture preview…"))] {
        let line = kit::text(tree, id, text, 12.0, pk::TEXT, FontKind::Sans, Some((w - 16.0).max(1.0)));
        tree.add_child(root, line);
    }
    root
}
