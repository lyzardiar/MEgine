//! Flipbook authoring commands and ephemeral Inspector state.

use super::{apply_fields, editable, fields, open_picker, settings, show_result};
use crate::{canvas_preview::{asset_meta, resolve_sprite_source}, menu_engine::{MenuEntry, item}, state::{EditorState, FocusPanel}};
use me_app::App;
use me_asset::{ImporterKind, SpriteAssetIndex, SpriteKey, SpriteMode};
use me_render::sprite_assets::SpriteReference;
use me_vfx::{FlipbookStartPhase2D as Phase, FlipbookWrap2D as Wrap, ParticleFlipbook2D, ParticleFlipbookFrame2D as Frame, ParticleFlipbookMode2D as Mode};
use std::path::{Path, PathBuf};

pub(super) const PAGE: usize = 8;
pub(super) const LIMIT: usize = me_vfx::MAX_PARTICLE_FLIPBOOK_FRAMES;
pub(super) const PREFIX: &str = "Particle2DFlipbook";
pub(crate) const DROP: &str = "Particle2DFlipbookDropZone";
pub(super) const ADD: &str = "Particle2DFlipbookAddFrame";
pub(super) const CYCLES: &str = "flipbook.mode.cycles";
pub(super) const FPS: &str = "flipbook.mode.fps";
pub(super) const START: &str = "flipbook.start_phase";
pub(super) const EDIT_MODE: &str = "Edit Particle Flipbook Mode";

#[derive(Default)]
pub(super) struct State {
    pub page: usize,
    picker_owner: Option<me_ecs::Entity>,
    pub hover: Option<(String, DropFeedback)>,
    pub scrub: Option<fields::NumericScrub>,
}

#[derive(Clone, Copy)]
pub(super) enum DropFeedback { Append, Replace(usize), Slot, Full, Invalid }

#[path = "inspector_particle_2d_flipbook_assets.rs"]
mod assets;
pub(crate) use assets::{FrameAssets, FrameAssetProblem, sync_frame_assets};

pub(super) fn reference(frame: &Frame) -> SpriteReference {
    SpriteReference { guid: frame.sprite_guid, path: frame.sprite_path.clone(), slice_id: frame.sprite_slice_id }
}

pub(crate) fn references(state: &EditorState, app: &App) -> Vec<SpriteReference> {
    let mut refs: Vec<_> = settings(state, app).into_iter().chain(state.selected.and_then(|id| app.world.get::<me_vfx::ParticleSystem2D>(id)))
        .filter(|value| value.flipbook.is_active()).flat_map(|value| value.flipbook.frames.iter().take(LIMIT))
        .filter(|frame| !frame.is_empty()).map(reference).collect();
    refs.sort_unstable();
    refs.dedup();
    refs
}

pub(super) fn source(state: &EditorState, frame: &Frame) -> Option<PathBuf> {
    resolve_sprite_source(state, frame.sprite_guid, &frame.sprite_path)
}

pub(super) fn source_slice(state: &EditorState, frame: &Frame) -> Option<PathBuf> {
    crate::canvas_preview::sprite_preview_source_slice(state, frame.sprite_guid, &frame.sprite_path, frame.sprite_slice_id)
}

pub(crate) fn missing<'a>(state: &'a EditorState, frame: &Frame) -> Option<&'a str> {
    if frame.is_empty() { return None; }
    match state.particle_inspector.frame_assets.get(frame) {
        Some(FrameAssetProblem::Missing(reason)) => Some(reason),
        Some(FrameAssetProblem::Ready | FrameAssetProblem::Atlas | FrameAssetProblem::Fallback(..)) => None,
        None if source_slice(state, frame).is_none() => Some("Sprite source or slice unavailable"),
        None => None,
    }
}

pub(super) fn page(value: &ParticleFlipbook2D, requested: usize) -> usize { requested.min(value.frames.len().saturating_sub(1) / PAGE) }

fn clamp_start(value: &mut ParticleFlipbook2D) {
    if let Phase::FixedFrame(i) = &mut value.start_phase {
        *i = (*i).min(value.frames.len().saturating_sub(1).min(LIMIT - 1) as u32);
    }
}

fn mutate(state: &mut EditorState, app: &mut App, label: &str, action: impl FnOnce(&mut ParticleFlipbook2D)) -> bool {
    let Some(mut candidate) = settings(state, app).cloned().filter(|_| editable(state, app)) else { return false; };
    action(&mut candidate.flipbook);
    let result = apply_fields(state, app, candidate, label);
    let success = result.is_ok();
    show_result(state, result);
    success
}

fn append(state: &mut EditorState, app: &mut App, frame: Frame, label: &str) {
    let Some(len) = settings(state, app).map(|value| value.flipbook.frames.len()).filter(|&len| len < LIMIT) else { return; };
    if mutate(state, app, label, |value| { value.frames.push(frame); value.enabled = true; clamp_start(value); }) {
        state.particle_inspector.flipbook.page = len / PAGE;
    }
}

fn replace_slot(state: &mut EditorState, app: &mut App, index: usize, frame: Frame) {
    mutate(state, app, "Set Particle Flipbook Frame", |value| { if let Some(slot) = value.frames.get_mut(index) { *slot = frame; } });
}

fn sprite_meta(path: &Path) -> Option<me_asset::AssetMeta> { asset_meta(path).filter(|meta| meta.importer == ImporterKind::Sprite) }

fn multiple(path: &Path) -> Option<me_asset::AssetMeta> {
    sprite_meta(path).filter(|meta| meta.sprite.mode == SpriteMode::Multiple && !meta.sprite.slices.is_empty())
}

pub(super) fn selected_multiple(state: &EditorState) -> Option<&Path> {
    state.selected_asset.as_deref().filter(|path| state.project_sprite_slice == 0 && multiple(path).is_some())
}

fn valid_frame(state: &EditorState, path: &Path, key: Option<SpriteKey>) -> Option<Frame> {
    let meta = sprite_meta(path)?;
    if key.is_some_and(|key| key.guid != meta.guid) { return None; }
    let frame = Frame { sprite_guid: Some(meta.guid), sprite_path: state.rel_path(path), sprite_slice_id: key.map_or(0, |key| key.slice_id) };
    let index = SpriteAssetIndex::scan(&state.project_root).ok()?;
    let source = index.resolve(frame.sprite_guid, &frame.sprite_path).ok()?;
    let size = source.dimensions().ok()?;
    source.meta.sprite.region(size, frame.sprite_slice_id).ok()?;
    Some(frame)
}

fn sorted_slices(path: &Path, meta: &me_asset::AssetMeta) -> Option<(Vec<u32>, bool)> {
    let (width, height) = image::image_dimensions(path).ok()?;
    let mut ids: Vec<_> = meta.sprite.slices.iter().map(|slice| slice.id).collect();
    ids.sort_unstable();
    let truncated = ids.len() > LIMIT;
    ids.truncate(LIMIT);
    ids.iter().all(|&id| meta.sprite.region([width, height], id).is_ok()).then_some((ids, truncated))
}

fn fill(state: &mut EditorState, app: &mut App, path: &Path) {
    let Some(meta) = multiple(path) else { return; };
    let Some((frame, (ids, truncated))) = valid_frame(state, path, None).zip(sorted_slices(path, &meta)) else {
        state.status_message = "Choose a valid Multiple Sprite with applied slices".into();
        return;
    };
    let frames = ids.into_iter().map(|sprite_slice_id| Frame { sprite_slice_id, ..frame.clone() }).collect();
    if mutate(state, app, "Fill Particle Flipbook Slices", |value| { value.frames = frames; value.enabled = true; clamp_start(value); }) {
        state.particle_inspector.flipbook.page = 0;
        if truncated { state.status_message = "Truncated to max 64 flipbook frames".into(); }
    }
}

fn indexed(id: &str, prefix: &str) -> Option<usize> { id.strip_prefix(prefix)?.strip_prefix('_')?.parse().ok() }

fn options(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        "Particle2DFlipbookMode" => &["Over Lifetime", "Fixed FPS", "Static"],
        "Particle2DFlipbookStartPhase" => &["Fixed Frame", "Random Frame"],
        "Particle2DFlipbookWrap" => &["Loop", "Clamp"],
        _ => return None,
    })
}

fn picker_slot(id: &str) -> Option<usize> {
    indexed(id, "Particle2DFlipbookFrame").or_else(|| indexed(id, "Particle2DFlipbookRebind"))
}

pub(super) fn picker_entries(state: &EditorState, id: &str) -> Option<Vec<MenuEntry>> {
    if let Some(values) = options(id) {
        return Some(values.iter().enumerate().map(|(i, value)| item(format!("CanvasPick_{id}_{i}"), None, *value, "")).collect());
    }
    if id != ADD && picker_slot(id).is_none() { return None; }
    let rebind = id.starts_with("Particle2DFlipbookRebind_");
    let sprites: Vec<_> = crate::inspector_2d_actions::sprite_choices(state).into_iter()
        .filter(|(i, _, _)| sprite_meta(&state.asset_index[*i].path).is_some()).collect();
    let page = state.canvas_picker_page.min(sprites.len().saturating_sub(1) / 16);
    let mut entries = if rebind { Vec::new() } else { vec![item(format!("CanvasPick_{id}_none"), None, "None (Solid Quad)", "")] };
    for (i, slice, name) in sprites.iter().skip(page * 16).take(16) {
        let label = if *slice == 0 && !name.ends_with("Whole Sprite #0") { format!("{name} / Whole Sprite #0") } else { name.clone() };
        entries.push(item(format!("CanvasPick_{id}_{i}-{slice}"), None, &label, ""));
    }
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if (page + 1) * 16 < sprites.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    if entries.is_empty() { entries.push(crate::menu_engine::item_ex("Particle2DFlipbookNoSprites", None, "No Sprite assets", "", false, false)); }
    Some(entries)
}

fn open_frame_picker(state: &mut EditorState, id: &str) {
    state.particle_inspector.flipbook.picker_owner = state.inspected_entity();
    open_picker(state, id);
}

fn current_picker(state: &EditorState) -> Option<&str> {
    let id = state.canvas_picker.as_deref()?;
    (state.open_menu == crate::state::OpenMenu::CanvasPicker && id.starts_with(PREFIX)
        && state.particle_inspector.flipbook.picker_owner.is_some()
        && state.particle_inspector.flipbook.picker_owner == state.inspected_entity()).then_some(id)
}

const MARKER: &str = "ParticleFlipbookPicker::";

pub(crate) fn marker(state: &EditorState) -> Option<String> {
    let id = current_picker(state)?;
    let owner = state.particle_inspector.flipbook.picker_owner?;
    Some(format!("{MARKER}{}:{id}:{}:{}", owner.to_bits(), state.canvas_picker_page, state.asset_index_revision))
}

pub(crate) fn stale_tree(state: &EditorState, tree: &me_ui::UiTree) -> bool {
    let rendered = tree.iter().find_map(|(_, node)| node.name.starts_with(MARKER).then_some(node.name.as_str()));
    rendered != marker(state).as_deref()
}

pub(crate) fn keep_menu(state: &EditorState, id: &str) -> bool {
    id.starts_with("CanvasPick_Particle2DFlipbook") || current_picker(state).is_some()
        && matches!(id, "CanvasPickerNext" | "CanvasPickerPrevious")
}

pub(super) fn select(state: &mut EditorState, app: &mut App, id: &str, key: &str) {
    if current_picker(state) != Some(id) { return; }
    let command = format!("CanvasPick_{id}_{key}");
    if !picker_entries(state, id).is_some_and(|rows| rows.iter().any(|row|
        matches!(row, MenuEntry::Item { id, enabled: true, .. } if id == &command))) { return; }
    state.close_menus();
    if options(id).is_some() {
        mutate(state, app, EDIT_MODE, |value| match (id, key) {
            ("Particle2DFlipbookMode", "0") if !matches!(value.mode, Mode::OverLifetime { .. }) => value.mode = Mode::default(),
            ("Particle2DFlipbookMode", "1") if !matches!(value.mode, Mode::FixedFps { .. }) => value.mode = Mode::FixedFps { fps: 30.0 },
            ("Particle2DFlipbookMode", "2") => value.mode = Mode::Static,
            ("Particle2DFlipbookStartPhase", "0") if value.start_phase == Phase::RandomFrame => value.start_phase = Phase::FixedFrame(0),
            ("Particle2DFlipbookStartPhase", "1") => value.start_phase = Phase::RandomFrame,
            ("Particle2DFlipbookWrap", "0") if value.mode != Mode::Static => value.wrap = Wrap::Loop,
            ("Particle2DFlipbookWrap", "1") if value.mode != Mode::Static => value.wrap = Wrap::Clamp,
            _ => {}
        });
        return;
    }
    let frame = if key == "none" && !id.starts_with("Particle2DFlipbookRebind_") { Some(Frame::default()) }
    else { key.split_once('-').and_then(|(i, slice)| {
        let path = &state.asset_index.get(i.parse::<usize>().ok()?)?.path;
        valid_frame(state, path, Some(SpriteKey { guid: sprite_meta(path)?.guid, slice_id: slice.parse().ok()? }))
    }) };
    if let Some(frame) = frame {
        if id == ADD { append(state, app, frame, "Add Particle Flipbook Frame"); }
        else if let Some(index) = picker_slot(id) { replace_slot(state, app, index, frame); }
    }
}

fn reveal(state: &mut EditorState, path: PathBuf, key: Option<SpriteKey>) {
    if let Some(parent) = path.parent() { state.open_folder(parent.to_owned()); }
    if let Some(key) = key.filter(|key| key.slice_id != 0) { state.expanded_project_sprites.insert(key.guid); }
    crate::sprite_draft_leave::select_slice(state, path, key.map_or(0, |key| key.slice_id));
}

pub(super) fn command(state: &mut EditorState, app: &mut App, id: &str) {
    let Some(value) = settings(state, app).map(|value| &value.flipbook) else { return; };
    let len = value.frames.len();
    let current = page(value, state.particle_inspector.flipbook.page);
    match id {
        "Particle2DFlipbookPagePrev" => state.particle_inspector.flipbook.page = current.saturating_sub(1),
        "Particle2DFlipbookPageNext" => state.particle_inspector.flipbook.page = page(value, current + 1),
        "Particle2DFlipbookEnabled" | "Particle2DFlipbookDisableBtn" => { mutate(state, app, "Toggle Particle Flipbook", |value| {
            value.enabled = id != "Particle2DFlipbookDisableBtn" && !value.enabled;
            if value.enabled { clamp_start(value); }
        }); }
        "Particle2DFlipbookFillSelected" => { if let Some(path) = selected_multiple(state).map(Path::to_path_buf) { fill(state, app, &path); } }
        "Particle2DFlipbookAddEmpty" => append(state, app, Frame::default(), "Add Solid Flipbook Slot"),
        "Particle2DFlipbookClearAll" if len != 0 => {
            if mutate(state, app, "Clear Particle Flipbook Frames", |value| { value.frames.clear(); value.enabled = true; clamp_start(value); }) {
                state.particle_inspector.flipbook.page = 0;
            }
        }
        "Particle2DFlipbookOpenAtlas" => {
            let atlas = value.frames.iter().find_map(|frame| match state.particle_inspector.frame_assets.get(frame)? {
                FrameAssetProblem::Fallback(atlas, _) => Some(*atlas), _ => None,
            });
            if let Some(path) = state.asset_index.iter().find(|entry| crate::sprite_atlas_ui::is_atlas(&entry.path)
                && asset_meta(&entry.path).is_some_and(|meta| Some(meta.guid) == atlas)).map(|entry| entry.path.clone()) { reveal(state, path, None); }
        }
        ADD if editable(state, app) && len < LIMIT => open_frame_picker(state, id),
        _ if editable(state, app) && (options(id).is_some() || picker_slot(id).is_some_and(|i| i < len)) => open_frame_picker(state, id),
        _ => {
            let Some((action, i)) = id.strip_prefix(PREFIX).and_then(|part| part.rsplit_once('_'))
                .and_then(|(action, i)| i.parse::<usize>().ok().filter(|&i| i < len).map(|i| (action, i))) else { return; };
            match action {
                "Up" | "Down" => {
                    let other = if action == "Up" { i.checked_sub(1) } else { Some(i + 1).filter(|&j| j < len) };
                    if let Some(j) = other { mutate(state, app, "Reorder Particle Flipbook Frame", |value| value.frames.swap(i, j)); }
                }
                "Delete" => { if mutate(state, app, "Remove Particle Flipbook Frame", |value| { value.frames.remove(i); clamp_start(value); }) {
                    state.particle_inspector.flipbook.page = current.min(len.saturating_sub(2) / PAGE);
                } }
                "SetEmpty" | "Convert" => replace_slot(state, app, i, Frame::default()),
                "Ping" | "LocateBroken" => {
                    let frame = &value.frames[i];
                    if let Some(path) = source(state, frame) {
                        let slice_id = if action == "Ping" { frame.sprite_slice_id } else { 0 };
                        let key = asset_meta(&path).map(|meta| SpriteKey { guid: meta.guid, slice_id });
                        reveal(state, path.clone(), key);
                        if action == "LocateBroken" && state.selected_asset.as_ref() == Some(&path) {
                            crate::sprite_importer::handle_command("SpriteEditorOpenBtn", state, app);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

pub(crate) fn keep_fill_target(state: &mut EditorState, tree: &me_ui::UiTree, path: &Path, double_click: bool) {
    if !double_click && state.focus_panel == FocusPanel::Project && selected_multiple(state) == Some(path)
        && crate::workspace::find_rect(tree, DROP).is_some() {
        state.focus_panel = FocusPanel::Inspector;
        state.particle_inspector.focus = Some("Particle2DFlipbookEnabled".into());
    }
}

pub(crate) fn drag_hover(state: &mut EditorState, app: &App, hit: &str, path: &Path, key: Option<SpriteKey>) {
    state.sprite_drop_hint = state.scene_is_2d && hit == "scene_view" && crate::canvas_ops::image_asset(path);
    if state.particle_inspector.flipbook.hover.as_ref().is_some_and(|(target, _)| target == hit) { return; }
    state.particle_inspector.flipbook.hover = drop_feedback(state, app, hit, path, key).map(|feedback| (hit.into(), feedback));
}

fn drop_feedback(state: &EditorState, app: &App, hit: &str, path: &Path, key: Option<SpriteKey>) -> Option<DropFeedback> {
    let slot = indexed(hit, "Particle2DFlipbookFrame");
    if hit != DROP && slot.is_none() { return None; }
    let value = &settings(state, app)?.flipbook;
    if !editable(state, app) || !value.enabled || slot.is_some_and(|i| i >= value.frames.len()) { return None; }
    let Some(meta) = sprite_meta(path) else { return Some(DropFeedback::Invalid); };
    if valid_frame(state, path, key).is_none() { return Some(DropFeedback::Invalid); }
    if key.is_none_or(|key| key.slice_id == 0) && meta.sprite.mode == SpriteMode::Multiple {
        let count = (hit == DROP).then(|| sorted_slices(path, &meta)).flatten().map_or(0, |(ids, _)| ids.len());
        return Some(if count == 0 { DropFeedback::Invalid } else { DropFeedback::Replace(count) });
    }
    Some(if slot.is_some() { DropFeedback::Slot } else if value.frames.len() < LIMIT { DropFeedback::Append } else { DropFeedback::Full })
}

pub(crate) fn drop_sprite(state: &mut EditorState, app: &mut App, hit: &str, path: &Path, key: Option<SpriteKey>) -> bool {
    if hit != DROP && indexed(hit, "Particle2DFlipbookFrame").is_none() { return false; }
    match drop_feedback(state, app, hit, path, key) {
        Some(DropFeedback::Replace(_)) => fill(state, app, path),
        Some(DropFeedback::Append | DropFeedback::Slot) => {
            if let Some(frame) = valid_frame(state, path, key) {
                if hit == DROP { append(state, app, frame, "Add Particle Flipbook Frame"); }
                else if let Some(i) = indexed(hit, "Particle2DFlipbookFrame") { replace_slot(state, app, i, frame); }
            }
        }
        Some(DropFeedback::Full) => state.status_message = "Maximum 64 frames reached".into(),
        _ => {}
    }
    true
}

pub(crate) fn cancel_drag(state: &mut EditorState) {
    state.sprite_drop_hint = false;
    state.particle_inspector.flipbook.hover = None;
}
