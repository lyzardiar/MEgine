//! Asset importer draft, preview ownership and deferred navigation.

use super::{host, is_audio, AssetInfo, ImportError, ImportSettings, Lifecycle, LoadType, Owner, Playback, Transport};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_render::SceneRenderer;
use std::path::{Path, PathBuf};

pub(crate) struct AudioImportDraft {
    pub path: PathBuf,
    pub loading: bool,
    pub asset: Result<AssetInfo, ImportError>,
    pub settings: Option<ImportSettings>,
    pub error: Option<String>,
    cue_frame: u64,
    undo: Vec<ImportSettings>,
    redo: Vec<ImportSettings>,
}

impl AudioImportDraft {
    pub(super) fn new(path: &Path, asset: Result<AssetInfo, ImportError>) -> Self {
        let settings = asset.as_ref().ok().map(|asset| asset.settings);
        Self { path: path.to_owned(), loading: false, asset, settings, error: None, cue_frame: 0, undo: Vec::new(), redo: Vec::new() }
    }

    pub(super) fn pending(path: &Path) -> Self {
        let mut draft = Self::new(path, Err(ImportError { message: "Audio preview is loading".into(), retained_cook: false }));
        draft.loading = true;
        draft
    }

    pub(crate) fn dirty(&self) -> bool { self.asset.as_ref().is_ok_and(|asset| Some(asset.settings) != self.settings) }

    fn set(&mut self, next: ImportSettings) {
        let Some(old) = self.settings.replace(next) else { return };
        if old == next { return; }
        self.undo.push(old);
        self.redo.clear();
        self.error = None;
    }

    fn history(&mut self, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(settings) = from.pop() && let Some(old) = self.settings.replace(settings) { to.push(old); }
        self.error = None;
    }
}

#[derive(Clone)]
pub(crate) enum Deferred {
    Asset { path: PathBuf, directory: bool, double: bool },
    ProjectContext(crate::project_panel::hit::Context),
    CodeAsset(PathBuf),
    Command(String),
    Select(crate::selection::Selection, FocusPanel),
    Scene(PathBuf),
    Reimport(PathBuf),
    Play,
}

pub(crate) fn inspect(state: &mut EditorState, app: &mut App, path: &Path) {
    if state.audio.draft.as_ref().is_some_and(|draft| draft.path == path) { return; }
    invalidate_preview(state, app);
    state.audio.keyboard = None;
    state.audio.inspection.clear();
    if is_audio(path) && super::inspection::request(state, app, path) { return; }
    state.audio.draft = if is_audio(path) {
        host(app).map(|host| {
            let result = if state.is_playing { host.asset(app, &state.project_root, path) } else { host.inspect_asset(app, &state.project_root, path) };
            state.audio.inspection.published = Some(super::inspection::Revision::read(path));
            AudioImportDraft::new(path, result)
        })
    } else { None };
}

pub(crate) fn invalidate_preview(state: &mut EditorState, app: &mut App) {
    super::lifecycle(app, Lifecycle::StopPreview);
    state.audio.preview_owner = None;
    state.audio.asset_loop = false;
    state.audio.preview_spatial = false;
    state.audio.preview_cursor = 0;
    state.audio.transport_error = None;
    if let Some(draft) = &mut state.audio.draft { draft.cue_frame = 0; }
}

pub(crate) fn guard(state: &mut EditorState, next: Deferred) -> bool {
    if state.audio.scene_replacement_confirmed
        && (matches!(&next, Deferred::Scene(_))
            || matches!(&next, Deferred::Command(name) if matches!(name.as_str(), "ResetDefaultSceneBtn" | "New2DSceneBtn")))
    {
        return false;
    }
    if state.audio.draft.as_ref().is_some_and(AudioImportDraft::dirty) {
        state.audio.deferred = Some(next);
        state.insp_scroll = 0.0;
        state.close_menus();
        return true;
    }
    false
}

fn selected_audio(state: &EditorState) -> Option<&Path> {
    crate::inspector_panel::asset_lock::selected_preview(state)
        .filter(|path| is_audio(path) || super::unsupported(path))
}

pub(super) fn has_surface(state: &EditorState) -> bool {
    state.audio.deferred.is_some() || selected_audio(state).is_some()
}

pub(crate) fn active(state: &EditorState) -> bool {
    state.audio.deferred.is_some() || state.audio.draft.as_ref()
        .is_some_and(|draft| selected_audio(state) == Some(draft.path.as_path()))
}

pub(crate) fn history(state: &mut EditorState, redo: bool) -> bool {
    if !active(state) { return false; }
    if state.is_playing { return true; }
    if let Some(draft) = &mut state.audio.draft { draft.history(redo); }
    true
}

pub(crate) fn request_reimport(state: &mut EditorState, app: &mut App, path: &Path) {
    if state.is_playing || !is_audio(path) { return; }
    if state.audio.deferred.is_some() || state.audio.draft.as_ref().is_some_and(|draft| draft.loading) { return; }
    if state.audio.draft.as_ref().is_some_and(|draft| draft.dirty() && draft.path != path) {
        state.log("WARN", "Apply or revert the pending audio settings before reimporting another clip.");
        return;
    }
    if !guard(state, Deferred::Reimport(path.to_owned())) { reimport(state, app, path, false); }
}

fn reimport(state: &mut EditorState, app: &mut App, path: &Path, retain_draft: bool) -> bool {
    let Some(host) = host(app) else { return false; };
    invalidate_preview(state, app);
    if super::inspection::request_reimport(state, app, path, retain_draft) { return true; }
    match host.import(app, &state.project_root, path, None) {
        Ok(asset) => {
            state.audio.inspection.published = Some(super::inspection::Revision::read(path));
            state.audio.draft = Some(AudioImportDraft::new(path, Ok(asset)));
            super::input::index_project(state, app);
            true
        }
        Err(error) => {
            if retain_draft && let Some(draft) = state.audio.draft.as_mut() {
                draft.error = Some(error.message);
            } else {
                state.audio.draft = Some(AudioImportDraft::new(path, Err(error)));
            }
            false
        }
    }
}

fn apply(state: &mut EditorState, app: &mut App) -> bool {
    let Some(host) = host(app) else { return false };
    let Some(draft) = &state.audio.draft else { return false };
    if draft.loading { return false; }
    if state.is_playing { return false; }
    if !draft.dirty() { return true; }
    if state.audio.inspection.published.is_none() || !super::inspection::safe_to_apply(state, &draft.path) {
        state.audio.draft.as_mut().unwrap().error = Some("Audio source or sidecar changed. Revert these edits to load the current file.".into());
        return false;
    }
    let path = draft.path.clone();
    let Some(settings) = draft.settings else { return false; };
    invalidate_preview(state, app);
    let Some(expected) = &state.audio.inspection.published else { return false; };
    match host.import_draft(app, &state.project_root, &path, settings, expected) {
        Ok(asset) => {
            state.audio.draft = Some(AudioImportDraft::new(&path, Ok(asset)));
            super::input::index_project(state, app);
            if !super::inspection::request(state, app, &path) {
                state.audio.inspection.published = Some(super::inspection::Revision::read(&path));
            }
            true
        }
        Err(error) => {
            if let Some(draft) = &mut state.audio.draft {
                draft.error = Some(error.message);
            }
            false
        }
    }
}

pub(crate) fn resolve_dirty(state: &mut EditorState, app: &mut App, save: bool) -> bool {
    if save { return apply(state, app); }
    let Some(draft) = state.audio.draft.as_mut() else { return false; };
    *draft = AudioImportDraft::new(&draft.path, draft.asset.clone());
    true
}

pub(crate) fn voice(state: &EditorState, app: &App, owner: &Owner) -> super::Voice {
    let mut voice = host(app).map_or_else(super::Voice::default, |host| host.voice(app, owner));
    if voice.playback == Playback::Stopped {
        match owner {
            Owner::Asset(path) => {
                if let Some(draft) = state.audio.draft.as_ref().filter(|draft| draft.path == *path) {
                    voice.frame = draft.cue_frame;
                }
            }
            Owner::Source(_) if state.audio.preview_owner.as_ref() == Some(owner) => {
                voice.frame = state.audio.preview_cursor;
            }
            _ => {}
        }
    }
    voice
}

pub(crate) fn transport(state: &mut EditorState, app: &mut App, owner: Owner, action: Transport) {
    let Some(host) = host(app) else { return };
    let preview = !matches!(owner, Owner::Runtime(_));
    if preview && state.is_playing { return; }
    let playback = host.voice(app, &owner).playback;
    let mut action = action;
    let mut asset_cue = None;
    if let Owner::Asset(path) = &owner {
        if !active(state) || state.audio.draft.as_ref().is_none_or(|draft| {
            draft.path != *path || draft.loading || draft.asset.is_err()
        }) { return; }
        if !matches!(action, Transport::Stop) && !super::inspection::current_for_playback(state, app, path) { return; }
        let draft = state.audio.draft.as_mut().unwrap();
        match action {
            Transport::Seek(frame) => {
                let clip = &draft.asset.as_ref().unwrap().clip;
                let frame = frame.min(clip.frames.saturating_sub(1));
                if playback == Playback::Stopped {
                    // Position the next playback without taking another panel's preview slot.
                    draft.cue_frame = frame;
                    return;
                }
                action = Transport::Seek(frame);
            }
            Transport::Play { .. } => asset_cue = Some(draft.cue_frame),
            Transport::Stop => draft.cue_frame = 0,
            _ => {}
        }
    }
    let owns = state.audio.preview_owner.as_ref() == Some(&owner);
    if preview && matches!(action, Transport::Play { .. } | Transport::Seek(_)) && !owns {
        super::lifecycle(app, Lifecycle::StopPreview);
        state.audio.preview_owner = Some(owner.clone());
        state.audio.preview_cursor = 0;
    }
    let mut result = match action {
        Transport::Seek(frame) if preview && playback == Playback::Stopped => { state.audio.preview_cursor = frame; Ok(()) }
        _ => host.transport(app, &state.project_root, &owner, action),
    };
    if preview && matches!(action, Transport::Play { .. }) && result.is_ok() {
        if matches!(owner, Owner::Asset(_)) { result = host.transport(app, &state.project_root, &owner, Transport::Loop(state.audio.asset_loop)); }
        let cursor = asset_cue.unwrap_or(state.audio.preview_cursor);
        if result.is_ok() && cursor != 0 {
            result = host.transport(app, &state.project_root, &owner, Transport::Seek(cursor));
        }
        if result.is_ok() && asset_cue.is_some() && let Some(draft) = &mut state.audio.draft {
            draft.cue_frame = 0;
        }
        state.audio.preview_cursor = 0;
    }
    if preview && matches!(action, Transport::Stop) && owns { state.audio.preview_cursor = 0; }
    state.audio.transport_error = result.err().map(|message| (owner, message));
}

pub(crate) fn toggle_transport(state: &mut EditorState, app: &mut App, owner: Owner) {
    let action = match voice(state, app, &owner).playback {
        Playback::Stopped => Transport::Play { spatialize_preview: state.audio.preview_spatial }, Playback::Playing => Transport::Pause, Playback::Paused => Transport::Resume,
    };
    transport(state, app, owner, action);
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App, mut renderer: Option<&mut SceneRenderer>) -> bool {
    if !id.starts_with("AudioImport") && !id.starts_with("AudioAssetPreview") { return false; }
    if !active(state) || state.is_playing { return true; }
    if id == "AudioImportDirtyStayBtn" { state.audio.deferred = None; return true; }
    let Some(draft) = &state.audio.draft else { return true };
    if draft.loading { return true; }
    let owner = Owner::Asset(draft.path.clone());
    match id {
        "AudioImportDirtyApplyBtn" | "AudioImportDirtyDiscardBtn" => {
            let save = id == "AudioImportDirtyApplyBtn";
            if let Some(Deferred::Reimport(path)) = state.audio.deferred.clone() {
                if save {
                    if apply(state, app) { state.audio.deferred = None; }
                } else {
                    state.audio.deferred = None;
                    reimport(state, app, &path, true);
                }
                return true;
            }
            if !save && let Some(Deferred::Scene(path)) = state.audio.deferred.clone() {
                state.audio.deferred = None;
                crate::scene_leave::open_discarding_audio(path, state, app, renderer);
                return true;
            }
            if !resolve_dirty(state, app, save) { return true; }
            match state.audio.deferred.take() {
                Some(Deferred::ProjectContext(context)) => context.open(state, app),
                Some(Deferred::CodeAsset(path)) => crate::code_editor::reveal_code_asset(state, app, path),
                Some(Deferred::Asset { path, directory, double }) => crate::control_actions::click_asset(state, path, directory, double, app, renderer),
                Some(Deferred::Command(command)) => {
                    if !crate::control_actions::handle_unity_command(&command, state, app, renderer.as_deref_mut()) {
                        crate::control_actions::route_dynamic_click(&command, false, state, app, renderer);
                    }
                }
                Some(Deferred::Select(selection, panel)) => super::actions::select_group(state, app, selection, panel),
                Some(Deferred::Scene(path)) => crate::scene_leave::request(crate::scene_leave::Action::Open(path), state, app, renderer),
                Some(Deferred::Play) => crate::control_actions::toggle_play(state, app),
                Some(Deferred::Reimport(_)) => unreachable!("reimport decisions are handled before ordinary navigation"),
                None => {}
            }
        }
        "AudioImportApplyBtn" => { apply(state, app); }
        "AudioImportReimportBtn" => if let Owner::Asset(path) = owner { request_reimport(state, app, &path); },
        "AudioImportRevertBtn" => {
            if !super::inspection::safe_to_apply(state, &draft.path) {
                let path = draft.path.clone();
                state.audio.draft = None;
                inspect(state, app, &path);
            } else {
                let draft = state.audio.draft.as_mut().unwrap();
                *draft = AudioImportDraft::new(&draft.path, draft.asset.clone());
            }
        }
        "AudioImportLoadTypePickBtn" if draft.settings.is_some() => state.open_menu = OpenMenu::AudioLoadTypePick,
        "AudioAssetPreviewPlayPauseBtn" if draft.settings.is_some() => toggle_transport(state, app, owner),
        "AudioAssetPreviewStopBtn" if draft.settings.is_some() => {
            transport(state, app, owner, Transport::Stop);
            if state.audio.keyboard.as_deref() == Some(id) {
                state.audio.keyboard = Some("AudioAssetPreviewPlayPauseBtn".into());
            }
        }
        "AudioAssetPreviewLoopToggle" if draft.settings.is_some() => {
            state.audio.asset_loop = !state.audio.asset_loop;
            if state.audio.preview_owner.as_ref() == Some(&owner) {
                transport(state, app, owner, Transport::Loop(state.audio.asset_loop));
            }
        }
        _ => {
            let Some(mut next) = draft.settings else { return true };
            match id {
                "AudioImportForceMonoToggle" => next.force_to_mono = !next.force_to_mono,
                "AudioImportPreloadToggle" if next.load_type != LoadType::Streaming => next.preload = !next.preload,
                _ => {
                    let Some(kind) = id.strip_prefix("AudioImportType_").and_then(|i| i.parse::<usize>().ok()).and_then(|i| LoadType::ALL.get(i)) else { return true };
                    next.load_type = *kind;
                    state.close_menus();
                }
            }
            state.audio.draft.as_mut().unwrap().set(next);
        }
    }
    true
}
