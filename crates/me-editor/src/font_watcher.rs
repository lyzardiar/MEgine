//! Editor mount for shared font authoring and frame-start publication.

use crate::{compositor::EditorCompositor, state::EditorState};
use me_app::App;
use me_base::FontFaceKey;
pub(crate) use me_base::{FontAssetRef as FontRef, MAX_FALLBACK_FONTS as MAX_FALLBACKS};
use me_ecs::{Entity, Resource, bevy_ecs};
use me_scene::{CanvasComponentEdit, UiText};
use std::{path::{Path, PathBuf}, sync::{Arc, atomic::AtomicBool}, time::{Duration, Instant}};

mod assets;
mod background;
pub(crate) use assets::mount;
#[cfg(test)]
pub(crate) use assets::mount_test_index;

const RETRY_DELAY: Duration = Duration::from_millis(50);
const MAX_RETRIES: u8 = 6;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct FontStack {
    pub primary: Option<FontRef>,
    pub fallback: Vec<FontRef>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FontIssue {
    pub code: &'static str,
    pub message: String,
}

#[derive(Clone, Debug)]
pub(crate) struct FontChoice {
    pub reference: FontRef,
    pub face: u32,
    pub count: u32,
    pub fields: [String; 8],
    pub restricted: bool,
}

impl FontChoice {
    pub fn label(&self) -> String {
        if self.count > 1 { format!("{} #{} (of {})", self.fields[0], self.face, self.count) }
        else { format!("{} #{}", self.fields[0], self.face) }
    }

    pub fn key(&self) -> Option<FontFaceKey> { Some(FontFaceKey { guid: self.reference.guid?, face_index: self.face }) }
}

pub(crate) trait FontSnapshot: Send {
    /// Install shared layout, diagnostic, glyph and atlas state before either Canvas view rebuilds.
    fn publish(self: Box<Self>, app: &mut App, compositor: &mut EditorCompositor, epoch: u64);
}

pub(crate) enum Observation {
    Unchanged,
    PendingWrite,
    NeedsImport,
    Ready { fingerprint: [u8; 32], snapshot: Box<dyn FontSnapshot> },
}

/// Implemented by the shared font integration. Returned summaries and diagnostic queries
/// use the published snapshot; draft inspection is explicitly isolated.
pub(crate) trait FontBackend: Send + Sync {
    fn observe(&self, project: &Path, final_read: bool) -> Observation;
    fn observe_requested(&self, project: &Path, final_read: bool) -> Observation { self.observe(project, final_read) }
    /// Observe disk changes without creating assets, sidecars, or directories.
    fn observe_background(&self, _: &Path, _: bool, _: &AtomicBool) -> Observation { Observation::Unchanged }
    fn prefetch_startup(&self, _: &Path, _: &AtomicBool) {}
    fn inspect(&self, project: &Path, path: &Path, face: Option<u32>) -> Result<ImportView, FontIssue>;
    fn apply(&self, project: &Path, path: &Path, face: Option<u32>) -> Result<(), FontIssue>;
    fn apply_settings(&self, project: &Path, path: &Path, settings: me_asset::FontImportSettings) -> Result<(), FontIssue> {
        self.apply(project, path, Some(settings.face_index))
    }
    fn choices(&self, app: &App) -> Vec<FontChoice>;
    fn resolve(&self, app: &App, reference: &FontRef) -> Result<FontChoice, FontIssue>;
    fn missing_glyphs(&self, app: &App, entity: Entity) -> Vec<char>;
    fn specimen(&self, project: &Path, path: &Path, face: u32, text: &str, size: f32, width: Option<f32>) -> Result<Specimen, FontIssue>;
}

pub(crate) struct ImportView {
    pub selected_face: u32,
    pub persisted: bool,
    pub summary: Result<FontChoice, FontIssue>,
    pub faces: Vec<String>,
}

/// Pixel rectangles and coverage from the isolated draft shaper.
/// The bridge publishes layout glyph textures separately for Scene and Game.
#[derive(Default)]
pub(crate) struct Specimen {
    pub baseline: f32,
    pub covered: usize,
    pub missing: Vec<char>,
    pub segments: Vec<[f32; 4]>,
}

pub(crate) fn text_stack(app: &App, entity: Entity) -> Option<FontStack> {
    let text = app.world.get::<UiText>(entity)?;
    Some(FontStack { primary: text.font.clone(), fallback: text.fallback_fonts.clone() })
}

pub(crate) fn text_edit(app: &App, entity: Entity, stack: FontStack) -> Option<CanvasComponentEdit> {
    let mut text = app.world.get::<UiText>(entity)?.clone();
    text.font = stack.primary;
    text.fallback_fonts = stack.fallback;
    Some(CanvasComponentEdit::Text(Some(text)))
}

#[derive(Resource)]
pub(crate) struct EditorFontBridge(pub Arc<dyn FontBackend>);

pub(crate) fn backend(app: &App) -> Option<Arc<dyn FontBackend>> {
    Some(Arc::clone(&app.world.get_resource::<EditorFontBridge>()?.0))
}

#[derive(Default)]
pub(crate) struct Watcher {
    root: PathBuf,
    next_poll: Option<Instant>,
    retries: u8,
    fingerprint: Option<[u8; 32]>,
    epoch: u64,
    background: Option<background::Background>,
}

impl Watcher {
    pub fn epoch(&self) -> u64 { self.epoch }

    pub fn request(&mut self) {
        self.next_poll = None;
        if let Some(background) = &mut self.background { background.cancel(); }
    }

    pub(crate) fn enable_background(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.background = Some(background::Background::new(wake));
    }

    fn prefetch_startup(&mut self, root: &Path, now: Instant, bridge: Arc<dyn FontBackend>) {
        self.update_root(root);
        if root.as_os_str().is_empty() || self.next_poll.is_some() { return; }
        let project = self.root.clone();
        if let Some(background) = &mut self.background {
            background.schedule(now, 0, move |_, cancelled| {
                bridge.prefetch_startup(&project, cancelled);
                Observation::Unchanged
            });
        }
    }

    fn update_root(&mut self, root: &Path) {
        if self.root != root {
            self.root = root.to_owned();
            self.request();
            self.fingerprint = None;
            self.retries = 0;
        }
    }

    pub fn poll(&mut self, root: &Path, now: Instant, observe: impl FnOnce(bool) -> Observation) -> Option<(u64, Box<dyn FontSnapshot>)> {
        self.update_root(root);
        if self.next_poll.is_some_and(|time| now < time) { return None; }
        self.next_poll = Some(now + RETRY_DELAY);
        self.finish(observe(self.retries >= MAX_RETRIES))
    }

    fn poll_frame(&mut self, root: &Path, now: Instant, bridge: Arc<dyn FontBackend>) -> Option<(u64, Box<dyn FontSnapshot>)> {
        self.update_root(root);
        if self.background.is_none() { return self.poll(root, now, |last| bridge.observe(root, last)); }
        if root.as_os_str().is_empty() { return None; }
        let background = self.background.as_mut().expect("font background enabled");
        if self.next_poll.is_none() {
            background.cancel();
            let snapshot = self.poll(root, now, |last| bridge.observe_requested(root, last));
            if self.retries > 0 { self.schedule(now + RETRY_DELAY, bridge); }
            return snapshot;
        }
        let snapshot = match background.poll() {
            Ok(Some(Observation::NeedsImport)) => {
                // The worker only reports missing sidecars. Rediscover the current project on the editor thread.
                let snapshot = self.finish(bridge.observe_requested(root, self.retries >= MAX_RETRIES));
                if self.retries > 0 { self.schedule(now + RETRY_DELAY, bridge.clone()); }
                snapshot
            }
            Ok(observation) => observation.and_then(|observation| self.finish(observation)),
            Err(()) => {
                self.request();
                return self.poll(root, now, |last| bridge.observe_requested(root, last));
            }
        };
        if self.next_poll.is_some_and(|time| now < time) { return snapshot; }
        let queued = self.schedule(now, bridge.clone());
        if !queued && snapshot.is_none() { return self.poll(root, now, |last| bridge.observe_requested(root, last)); }
        self.next_poll = Some(now + RETRY_DELAY);
        snapshot
    }

    fn schedule(&mut self, start: Instant, bridge: Arc<dyn FontBackend>) -> bool {
        let project = self.root.clone();
        self.background.as_mut().expect("font background enabled").schedule(start, self.retries, move |last, cancelled| {
            bridge.observe_background(&project, last, cancelled)
        })
    }

    fn finish(&mut self, observation: Observation) -> Option<(u64, Box<dyn FontSnapshot>)> {
        match observation {
            Observation::PendingWrite => {
                self.retries = self.retries.saturating_add(1);
                None
            }
            Observation::Unchanged | Observation::NeedsImport => { self.retries = 0; None }
            Observation::Ready { fingerprint, snapshot } => {
                self.retries = 0;
                if self.fingerprint == Some(fingerprint) { return None; }
                self.fingerprint = Some(fingerprint);
                self.epoch += 1;
                Some((self.epoch, snapshot))
            }
        }
    }
}

pub(crate) fn start_native(state: &mut EditorState, app: &App, wake: impl Fn() + Send + Sync + 'static) {
    state.font_watcher.enable_background(wake);
    if let Some(bridge) = backend(app) { state.font_watcher.prefetch_startup(&state.project_root, Instant::now(), bridge); }
}

pub(crate) fn frame_start(state: &mut EditorState, app: &mut App, compositor: &mut EditorCompositor, now: Instant) {
    crate::font_importer::sync(state, app);
    if let Some(bridge) = backend(app) {
        let root = &state.project_root;
        if let Some((epoch, snapshot)) = state.font_watcher.poll_frame(root, now, bridge) {
            snapshot.publish(app, compositor, epoch);
            state.refresh_canvas_reference(app);
            state.font_settings.reload(root);
            state.font_import.invalidate();
            crate::font_importer::sync(state, app);
        }
    }
}

pub(crate) fn deduplicate(stack: &mut FontStack, key: impl Fn(&FontRef) -> Option<FontFaceKey>) {
    let mut seen = std::collections::BTreeSet::new();
    if let Some(primary) = stack.primary.as_ref().and_then(&key) { seen.insert(primary); }
    stack.fallback.retain(|reference| key(reference).is_none_or(|face| seen.insert(face)));
}
