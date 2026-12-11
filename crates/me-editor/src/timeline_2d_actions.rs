//! Authoring state and transactions for the integer 2D Timeline.
mod author;
mod commands;
pub(crate) mod event_receivers;
pub(crate) mod events;
mod preview;
#[cfg(test)]
mod save_clip_tests;

pub(crate) use author::{author_value, component, display, auto_record, record_color, driven, recorded_color, key_color, set_key_color, begin_color_drag, finish_color_drag};
pub(crate) use author::linear;
use author::add_missing_component;
pub(crate) use commands::{command, key, commit_field, drop_entity, drop_motion, pick_entries, begin_pointer, move_pointer, finish_pointer, PointerDrag, source_path};
pub(crate) use commands::{open_picker, focus_field, paginate_by};
pub(crate) use preview::{pose, advance, begin_fixed_runtime, begin_play, end_play, refresh_diagnostics, refresh_shared_parts, render_app, image_fill_amount};

use crate::state::{EditorState, FocusPanel};
use me_anim::anim2d::{AnimationClip2D, ClipRef, TrackProperty2D, TrackValue2D};
use me_app::App;
use me_asset::{AnimationAssetIndex, AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_ecs::{Entity, World};
use me_scene::{animation_2d::{AnimationDiagnostic2D, AnimationDriver2D, AnimationFaultKey2D, AnimationPlayer2D, SpriteFaults2D}, transaction::CanvasComponentEdit};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PreviewSession2D {
    pub owner: Entity,
    pub guid: AssetGuid,
    pub tick: u32,
    pub playing: bool,
    fraction: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct KeySelection {
    pub track: usize,
    pub tick: Option<u32>,
}

pub(crate) struct History<T> {
    pub value: T,
    pub saved: String,
    undo: Vec<T>,
    redo: Vec<T>,
}

impl<T: Clone> History<T> {
    pub fn new(value: T, saved: String) -> Self { Self { value, saved, undo: Vec::new(), redo: Vec::new() } }

    pub fn checkpoint(&mut self, before: T) {
        self.undo.push(before);
        self.redo.clear();
    }

    pub fn lengths(&self) -> (usize, usize) { (self.undo.len(), self.redo.len()) }

    pub fn step(&mut self, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(item) = from.pop() { to.push(std::mem::replace(&mut self.value, item)); }
    }
}

impl History<AnimationClip2D> {
    pub fn dirty(&self) -> bool { !self.value.to_ron().is_ok_and(|text| text == self.saved) }

    pub(crate) fn edit(&mut self, edit: impl FnOnce(&mut AnimationClip2D)) {
        let before = self.value.clone();
        edit(&mut self.value);
        if self.value != before { self.checkpoint(before); }
    }
}

#[derive(Default)]
pub(crate) struct Timeline2D {
    pub documents: HashMap<AssetGuid, History<AnimationClip2D>>,
    pub active: Option<ClipRef>,
    pub motion_missing: bool,
    motion_revision: Option<u64>,
    pub owner: Option<Entity>,
    pub read_only: bool,
    pub legacy: bool,
    pub cursor: u32,
    pub selection: Option<KeySelection>,
    pub event_selection: Option<events::EventSelection>,
    event_drafts: HashMap<&'static str, String>,
    event_load: HashMap<AssetGuid, events::LoadNotice>,
    pub event_drag_tick: Option<u32>,
    pub event_drag_group: bool,
    event_drag_from: Option<u32>,
    pub preview_event_tick: Option<u32>,
    preview_event_until: Option<std::time::Instant>,
    pub preview: Option<PreviewSession2D>,
    pub runtime_tick: Option<u32>,
    runtime_clip: Option<AnimationClip2D>,
    pub key_edit_drag: Option<(AssetGuid, AnimationClip2D)>,
    suspended: Option<PreviewSession2D>,
    pub auto_key: bool,
    pub curves: bool,
    pub seconds: bool,
    pub pending_duration: Option<u32>,
    pub dragged_tick: Option<u32>,
    pub slice_picker_anchor: Option<String>,
    pub slice_source: Option<AssetGuid>,
    pub slice_filter: String,
    pub source_filter: String,
    pub slice_page: usize,
    pub interval: Option<u32>,
    pub picker_owner: Option<Entity>,
    pub diagnostics: Vec<AnimationDiagnostic2D>,
    pub sprite_faults: SpriteFaults2D,
    logged: HashSet<AnimationFaultKey2D>,
    source_revision: Option<u64>,
    source_checked_at: Option<std::time::Instant>,
    source_stamps: Vec<(PathBuf, SpriteStamp)>,
    source_signature: Vec<me_render::sprite_assets::SpriteReference>,
    pub scroll: usize,
}

type SpriteStamp = (Option<std::time::SystemTime>, Option<std::time::SystemTime>);

pub(crate) const PROPERTIES: [TrackProperty2D; TrackProperty2D::ALL.len()] = TrackProperty2D::ALL;

pub(crate) fn is_clip(path: &Path) -> bool { path.to_string_lossy().ends_with(".anim2d.ron") }
pub(crate) fn supports(world: &World, e: Entity) -> bool {
    world.get::<me_render::SpriteRenderer>(e).is_some() || world.get::<me_scene::UiImage>(e).is_some()
        || world.get::<me_scene::UiText>(e).is_some() || world.get::<me_scene::RectTransform>(e).is_some()
}

pub(crate) fn motion_path(state: &EditorState, guid: AssetGuid, hint: &str, importer: ImporterKind) -> Result<PathBuf, String> {
    Ok(AnimationAssetIndex::scan(&state.project_root)?.resolve(guid, hint, importer)?.to_owned())
}

pub(crate) fn clip_reference(state: &EditorState, path: &Path) -> Option<ClipRef> {
    let meta = crate::canvas_preview::asset_meta(path)?;
    (meta.importer == ImporterKind::Animation2DClip).then(|| ClipRef { guid: meta.guid, path: state.rel_path(path) })
}

pub(crate) fn clip(state: &EditorState) -> Option<&AnimationClip2D> {
    if state.anim2d.motion_missing { return None; }
    Some(&state.anim2d.documents.get(&state.anim2d.active.as_ref()?.guid)?.value)
}

pub(crate) fn display_clip(state: &EditorState) -> Option<&AnimationClip2D> {
    if state.is_playing && state.anim2d.owner.is_some() { state.anim2d.runtime_clip.as_ref() } else { clip(state) }
}

pub(crate) fn active_player(state: &EditorState, app: &App) -> Option<Entity> {
    state.inspected_entity().filter(|e| app.world.get::<AnimationPlayer2D>(*e).is_some())
}

fn player_for_skin(state: &EditorState, app: &App) -> Option<Entity> {
    let target = state.inspected_entity().filter(|&e| app.world.get::<me_render::SpriteSkin2D>(e).is_some())?;
    let drives = |owner: Entity| app.world.get::<AnimationPlayer2D>(owner).is_some_and(|p| {
        p.enabled && matches!(p.driver, AnimationDriver2D::Timeline(_)) && p.bindings().values().any(|binding| binding.target(&app.world) == Some(target))
    });
    state.anim2d.owner.filter(|&owner| drives(owner)).or_else(|| {
        app.world.iter_entities().map(|e| e.id()).filter(|&owner| drives(owner)).min_by_key(|&owner| {
            (app.world.get::<me_ecs::HierarchyOrder>(owner).map_or(u32::MAX, |o| o.0), owner)
        })
    })
}

pub(crate) fn uses_panel(state: &EditorState, app: &App) -> bool {
    if state.anim2d.legacy && state.inspected_entity().is_some_and(|e| app.world.get::<me_anim::TimelinePlayer>(e).is_some()) { return false; }
    state.anim2d.read_only || state.anim2d.preview.is_some() || active_player(state, app).is_some()
        || state.inspected_entity().is_some_and(|e| app.world.get::<me_render::SpriteSkin2D>(e).is_some() && state.anim2d.owner.is_some())
        || state.inspected_entity().is_some_and(|e| supports(&app.world, e) && app.world.get::<me_anim::TimelinePlayer>(e).is_none())
}

pub(crate) fn load_clip(state: &mut EditorState, reference: &ClipRef) -> Result<(), String> {
    let path = motion_path(state, reference.guid, &reference.path, ImporterKind::Animation2DClip)?;
    let source = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (clip, diagnostics) = AnimationClip2D::from_ron(&source).map_err(|e| e.to_string())?;
    let event_diagnostics: Vec<_> = diagnostics.iter().filter_map(|diagnostic| match diagnostic {
        me_anim::anim2d::ClipDiagnostic2D::Event(event) => Some(event), _ => None,
    }).collect();
    if let Some(first) = event_diagnostics.first() {
        if state.anim2d.event_load.get(&reference.guid).is_none_or(|notice| notice.source != source) {
            state.anim2d.event_load.insert(reference.guid, events::LoadNotice { skipped: event_diagnostics.iter().map(|event| event.skipped_count).sum(),
                detail: format!("{:?}", first.reason), source, acknowledged: false });
        }
    } else { state.anim2d.event_load.remove(&reference.guid); }
    for diagnostic in diagnostics { state.log("WARN", format!("Animation 2D: {diagnostic}")); }
    let saved = clip.to_ron().map_err(|e| e.to_string())?;
    if state.anim2d.documents.get(&reference.guid).is_none_or(|doc| !doc.dirty() && doc.saved != saved) {
        state.anim2d.documents.insert(reference.guid, History::new(clip, saved));
    }
    Ok(())
}

pub(crate) fn activate(state: &mut EditorState, owner: Option<Entity>, reference: Option<ClipRef>, read_only: bool) {
    if state.anim2d.owner == owner && state.anim2d.active == reference && state.anim2d.read_only == read_only { return; }
    state.anim2d.exit_preview();
    state.anim2d.owner = owner;
    state.anim2d.active = reference;
    state.anim2d.read_only = read_only;
    state.anim2d.cursor = 0;
    state.anim2d.selection = None;
    state.anim2d.clear_events();
    state.anim2d.pending_duration = None;
    state.anim2d.scroll = 0;
    state.anim2d.motion_revision = None;
    refresh_active_clip(state);
}

pub(crate) fn sync(state: &mut EditorState, app: &App) {
    if state.is_playing { return; }
    if matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets) && state.selected.is_none()
        && let Some(reference) = state.selected_asset.as_deref().filter(|path| is_clip(path)).and_then(|path| clip_reference(state, path))
    {
        activate(state, None, Some(reference), true);
    } else if let Some(e) = active_player(state, app).or_else(|| player_for_skin(state, app)) {
        let player = app.world.get::<AnimationPlayer2D>(e).unwrap();
        let reference = match &player.driver { AnimationDriver2D::Timeline(clip) => Some(clip.clone()), _ => None };
        if !state.anim2d.read_only || !matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets | FocusPanel::Timeline) {
            activate(state, Some(e), reference, false);
        }
    } else if (state.anim2d.read_only && state.selected.is_some()) || state.anim2d.owner.is_some_and(|owner| {
        app.world.get::<AnimationPlayer2D>(owner).is_none() || (state.anim2d.preview.is_none() && state.selected != Some(owner))
    }) {
        activate(state, None, None, false);
    }
    refresh_active_clip(state);
    crate::inspector_anim2d::sync_controller(state, app);
    crate::animator_override_preview::sync(state, app);
}

fn refresh_active_clip(state: &mut EditorState) {
    if state.anim2d.motion_revision == Some(state.asset_index_revision) { return; }
    state.anim2d.motion_revision = Some(state.asset_index_revision);
    state.anim2d.motion_missing = false;
    if let Some(reference) = state.anim2d.active.clone() && let Err(error) = load_clip(state, &reference) {
        state.anim2d.motion_missing = true;
        state.anim2d.exit_preview();
        state.log("WARN", format!("Animation 2D: {error}"));
    }
}

impl Timeline2D {
    pub fn step_interval(&self) -> u32 { self.interval.unwrap_or(15) }

    pub fn exit_preview(&mut self) {
        self.preview = None;
        self.preview_event_tick = None;
        self.preview_event_until = None;
        self.auto_key = false;
        self.slice_picker_anchor = None;
        self.logged.retain(|key| key.kind == me_scene::animation_2d::AnimationFaultKind2D::UnknownJointTrack);
    }

    pub fn dirty(&self) -> bool {
        !self.event_drafts.is_empty() || self.active.as_ref().and_then(|r| self.documents.get(&r.guid)).is_some_and(History::dirty)
    }

    fn clear_events(&mut self) {
        self.event_selection = None;
        self.event_drafts.clear();
        self.event_drag_from = None;
        self.event_drag_tick = None;
        self.event_drag_group = false;
    }

    pub(crate) fn edit(&mut self, edit: impl FnOnce(&mut AnimationClip2D)) {
        if self.read_only { return; }
        let Some(reference) = &self.active else { return };
        if let Some(doc) = self.documents.get_mut(&reference.guid) {
            if self.key_edit_drag.as_ref().is_some_and(|(guid, _)| *guid == reference.guid) { edit(&mut doc.value); }
            else { doc.edit(edit); }
        }
    }

    pub fn seek(&mut self, tick: u32) {
        let Some(reference) = &self.active else { return };
        let Some(doc) = self.documents.get(&reference.guid) else { return };
        self.cursor = tick.min(doc.value.duration_ticks);
        self.preview_event_tick = (!events::tick_range(&doc.value, self.cursor).is_empty()).then_some(self.cursor);
        self.preview_event_until = None;
        if let Some(owner) = self.owner {
            self.preview = Some(PreviewSession2D { owner, guid: reference.guid, tick: self.cursor, playing: false, fraction: 0.0 });
        }
    }

    pub(crate) fn write_key(&mut self, track: usize, tick: u32, value: TrackValue2D) {
        self.edit(|clip| { if let Some(row) = clip.tracks.get_mut(track) { row.kind.upsert_key(tick.min(clip.duration_ticks), value); } });
        self.clear_events();
        self.selection = Some(KeySelection { track, tick: Some(tick) });
        self.seek(tick);
    }

    pub(crate) fn selected_key(&self) -> Option<(usize, u32)> {
        let selected = self.selection?;
        Some((selected.track, selected.tick?))
    }
}

pub(crate) fn edit_player(state: &mut EditorState, app: &mut App, owner: Entity, label: &str, edit: impl FnOnce(&mut AnimationPlayer2D)) -> bool {
    if state.is_playing || app.world.get::<me_ecs::LocalTransform>(owner).is_none() { return false; }
    let before = app.world.get::<AnimationPlayer2D>(owner);
    let mut player = before.cloned().unwrap_or_default();
    edit(&mut player);
    if before == Some(&player) { return true; }
    crate::canvas_ops::edit_components(state, app, owner, label, [CanvasComponentEdit::AnimationPlayer2D(Some(player))]);
    sync(state, app);
    true
}

pub(crate) fn open_clip(state: &mut EditorState, app: &mut App, path: &Path) {
    let Some(reference) = clip_reference(state, path) else { state.log("WARN", "Animation 2D Clip requires its asset sidecar"); return };
    if let Err(error) = load_clip(state, &reference) { state.log("WARN", format!("Animation 2D: {error}")); return; }
    let owner = state.selected;
    if let Some(owner) = owner {
        if !edit_player(state, app, owner, "Attach Animation 2D Clip", |player| player.driver = AnimationDriver2D::Timeline(reference.clone())) { return; }
        state.selected_asset = None;
        state.focus_panel = FocusPanel::Timeline;
    } else {
        state.selected_asset = Some(path.to_owned());
        state.focus_panel = FocusPanel::Project;
    }
    state.anim2d.legacy = false;
    activate(state, owner, Some(reference), owner.is_none());
    state.open_dock_panel("timeline", "Timeline", &["project", "console"]);
    if owner.is_none() { state.focus_panel = FocusPanel::Project; }
}

fn create_clip(state: &mut EditorState, app: &mut App, attach: bool) -> Result<(), String> {
    if state.is_playing { return Ok(()); }
    let folder = if state.current_dir.is_dir() && state.current_dir.starts_with(&state.assets_root) { &state.current_dir } else { &state.assets_root };
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let path = (1..).map(|n| folder.join(if n == 1 { "NewAnimation2D.anim2d.ron".into() } else { format!("NewAnimation2D_{n}.anim2d.ron") }))
        .find(|p| !p.exists() && !AssetMeta::sidecar_path(p).exists()).unwrap();
    let clip = AnimationClip2D::default().to_ron().map_err(|e| e.to_string())?;
    let relative = state.rel_path(&path);
    let mut sidecar = AssetMeta::for_path(&relative, ImporterKind::Animation2DClip);
    let timestamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    sidecar.guid = AssetGuid::from_hash(format!("{relative}:{timestamp}:{}", std::process::id()).as_bytes());
    let mut created = std::fs::OpenOptions::new().create_new(true).write(true).open(&path).map_err(|e| e.to_string())?;
    use std::io::Write;
    if let Err(error) = created.write_all(clip.as_bytes()).and_then(|_| created.sync_all()) {
        drop(created);
        let _ = std::fs::remove_file(&path);
        return Err(error.to_string());
    }
    drop(created);
    if let Err(error) = sidecar.write(&path) {
        let _ = std::fs::remove_file(&path);
        return Err(error.to_string());
    }
    state.refresh_assets();
    if attach { open_clip(state, app, &path); }
    else {
        state.selected_asset = Some(path);
        state.focus_panel = FocusPanel::Project;
        state.begin_rename_selected_asset();
    }
    Ok(())
}

fn save_clip(state: &mut EditorState) -> Result<(), String> {
    if let Some(error) = events::save_error(state) { return Err(error); }
    if state.anim2d.read_only { return Ok(()); }
    let Some(reference) = state.anim2d.active.clone() else { return Ok(()) };
    let path = motion_path(state, reference.guid, &reference.path, ImporterKind::Animation2DClip)?;
    let Some(doc) = state.anim2d.documents.get_mut(&reference.guid) else { return Ok(()) };
    let disk = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let cleanup = state.anim2d.event_load.get(&reference.guid).filter(|notice| notice.acknowledged);
    if cleanup.is_some_and(|notice| notice.source != disk) { return Err("Animation Clip changed on disk while open".into()); }
    let (decoded, _) = AnimationClip2D::from_ron(&disk).map_err(|e| e.to_string())?;
    if decoded.to_ron().map_err(|e| e.to_string())? != doc.saved { return Err("Animation Clip changed on disk while open".into()); }
    let body = doc.value.to_ron().map_err(|e| e.to_string())?;
    if body == doc.saved && cleanup.is_none() { return Ok(()); }
    crate::scene_document::atomic_write(&path, body.as_bytes()).map_err(|e| e.to_string())?;
    doc.saved = body;
    state.anim2d.event_load.remove(&reference.guid);
    Ok(())
}

pub(crate) fn slot_target(world: &World, owner: Entity, slot: u32) -> Option<Entity> {
    if slot == 0 { Some(owner) }
    else { world.get::<AnimationPlayer2D>(owner)?.bindings().get(&slot)?.target(world) }
}

pub(crate) fn duplicate_animated_subtree(state: &mut EditorState, app: &mut App, root: Entity) -> bool {
    let world = &mut app.world;
    let animated = world.query_filtered::<Entity, me_ecs::Or<(me_ecs::With<AnimationPlayer2D>, me_ecs::With<me_render::SpriteIk2D>)>>().iter(world).any(|owner| {
        let mut current = owner;
        for _ in 0..world.entities().len() {
            if current == root { return true; }
            let Some(parent) = world.get::<me_ecs::ParentEntity>(current) else { return false };
            current = parent.0;
        }
        false
    });
    if !animated { return false; }
    let parent = world.get::<me_ecs::ParentEntity>(root).map(|parent| parent.0);
    let Some(subtree) = me_scene::capture_scene_subtree(world, root) else { return true };
    let batch = me_scene::TransactionBatch { label: "Duplicate Animation Subtree".into(), ops: vec![
        me_scene::SceneOp::PasteSubtree { subtree: Box::new(subtree), parent, root_offset: [1.2, 0.0, 0.0] },
    ] };
    if let Some(entity) = state.commit_tx(app, batch).and_then(|spawned| spawned.first().copied()) {
        state.select_entity(Some(entity), app);
    }
    true
}

pub(crate) fn entity_name(world: &World, entity: Entity) -> &str {
    world.get::<me_scene::SceneName>(entity).map_or("Entity", |name| &name.0)
}
