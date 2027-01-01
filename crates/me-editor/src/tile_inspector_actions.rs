//! Tile asset drafts, persistence, and independent history.

#[path = "tile_inspector_creation.rs"]
pub(crate) mod creation;
#[path = "tile_inspector_input.rs"]
pub(crate) mod input;
#[path = "tile_inspector_preview.rs"]
pub(crate) mod preview;
#[path = "tile_inspector_picker.rs"]
pub(crate) mod picker;

use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, RuleTileSpriteRef, TileAnimation, TileAnimationFrame, TileAsset};
use me_base::AssetGuid;
use std::{collections::{HashMap, VecDeque}, path::{Path, PathBuf}};

#[cfg(test)]
#[path = "tile_inspector_tests.rs"]
mod tests;

const HISTORY_LIMIT: usize = 64;
pub(crate) const PLAY_NOTICE: &str = "Asset editing is disabled in Play Mode";

#[derive(Default)]
pub(crate) struct TileAssetState {
    drafts: HashMap<AssetGuid, Draft>,
    selected: Option<(PathBuf, AssetGuid)>,
    pub show: bool,
    pub error: Option<String>,
    pub batch: Option<u32>,
    pub input: Option<String>,
    pub drag: Option<input::Drag>,
    pub drop_hot: bool,
    pub picker_anchor: Option<String>,
    pub tint: Option<TileAsset>,
    pub creation: Option<creation::Mode>,
    pub sprite_selection: Option<(PathBuf, Vec<u32>)>,
}

struct Disk {
    asset: TileAsset,
    bytes: Vec<u8>,
    sidecar: Vec<u8>,
}

pub(crate) struct Draft {
    pub asset: TileAsset,
    disk: Disk,
    legacy: Option<(TileAsset, Vec<u8>)>,
    undo: VecDeque<History>,
    redo: VecDeque<History>,
    pub error: Option<String>,
    pub preview: preview::Preview,
}

struct History {
    asset: TileAsset,
    persisted: bool,
}

// Invalid normal strengths from old files remain editable. A NaN read from
// disk must not be treated as a new edit on every redraw or history step.
fn same_tile(a: &TileAsset, b: &TileAsset) -> bool {
    a == b || (a.normal_scale.is_nan() && b.normal_scale.is_nan()
        && a.version == b.version && a.sprite_guid == b.sprite_guid && a.sprite_slice_id == b.sprite_slice_id
        && a.sprite_path == b.sprite_path && a.tint == b.tint && a.collision == b.collision && a.animation == b.animation)
}

impl Draft {
    fn new(disk: Disk) -> Self {
        let legacy = disk.asset.animation.is_none().then(|| (disk.asset.clone(), disk.bytes.clone()));
        Self { asset: disk.asset.clone(), disk, legacy, undo: VecDeque::new(), redo: VecDeque::new(), error: None, preview: Default::default() }
    }

    pub(crate) fn dirty(&self) -> bool { !same_tile(&self.asset, &self.disk.asset) }

    fn record(&mut self, before: TileAsset) {
        if same_tile(&self.asset, &before) { return; }
        push(&mut self.undo, History { asset: before, persisted: false });
        self.redo.clear();
        self.error = None;
    }
}

fn push(stack: &mut VecDeque<History>, entry: History) {
    if stack.len() == HISTORY_LIMIT { stack.pop_front(); }
    stack.push_back(entry);
}

fn read_regular(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut file = me_project::open_plain_file(path, false, false).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn read(path: &Path, guid: AssetGuid) -> Result<Disk, String> {
    let sidecar = read_regular(&AssetMeta::sidecar_path(path))?;
    let bytes = read_regular(path)?;
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    let asset: TileAsset = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    asset.validate().map_err(|e| e.to_string())?;
    if identity(path)? != guid || read_regular(&AssetMeta::sidecar_path(path))? != sidecar {
        return Err("Tile identity changed. Refresh the asset database.".into());
    }
    Ok(Disk { asset, bytes, sidecar })
}

fn identity(path: &Path) -> Result<AssetGuid, String> {
    let meta = AssetMeta::read(path, "", ImporterKind::Tile).map_err(|e| e.to_string())?;
    if meta.importer != ImporterKind::Tile || meta.guid.is_zero() { return Err("Invalid Tile sidecar".into()); }
    Ok(meta.guid)
}

impl TileAssetState {
    pub(crate) fn dirty(&self) -> bool {
        self.drafts.values().any(Draft::dirty)
    }
}

pub(crate) fn is_tile_path(path: &Path) -> bool {
    TileAsset::is_asset_path(path)
}

pub(crate) fn is_selected(state: &EditorState) -> bool {
    !state.inspector_locked && (state.tile_asset_draft.show || matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets))
        && state.selected_asset.as_deref().is_some_and(TileAsset::is_asset_path)
}

pub(crate) fn inspect(state: &mut EditorState, path: &Path) {
    let tile = TileAsset::is_asset_path(path);
    if state.selected_asset.as_deref() != Some(path) {
        input::suspend(state);
        state.insp_scroll = 0.0;
        state.tile_asset_draft.batch = None;
    }
    state.tile_asset_draft.show = tile;
    if tile { load(state, path); }
    else { state.tile_asset_draft.selected = None; state.tile_asset_draft.error = None; }
}

pub(crate) fn refresh(state: &mut EditorState) {
    if let Some(path) = state.selected_asset.clone().filter(|p| TileAsset::is_asset_path(p)) { load(state, &path); }
}

fn load(state: &mut EditorState, path: &Path) {
    let result: Result<_, String> = (|| {
        let guid = identity(path)?;
        let indexed = crate::tile_palette::with_tile_assets(state, |index| index.resolve(guid, &state.rel_path(path)).map(|tile| tile.source.path.clone()).map_err(|e| e.to_string()))
            .ok_or("Tile asset catalog is unavailable")??;
        if path != indexed { return Err("Tile sidecar identity does not resolve to this path".into()); }
        Ok((guid, read(path, guid)?))
    })();
    let pool = &mut state.tile_asset_draft;
    // A watcher refresh must not detach a dirty editor from the file it owns,
    // even if an external edit removed the file or replaced its GUID.
    if let Some((previous, id)) = &pool.selected && previous == path
        && let Some(d) = pool.drafts.get_mut(id).filter(|draft| draft.dirty()) {
        if !matches!(&result, Ok((guid, disk)) if id == guid && d.disk.bytes == disk.bytes && d.disk.sidecar == disk.sidecar) {
            d.error = Some("Tile or sidecar changed on disk. Restore it and retry, or discard this draft.".into());
        }
        return;
    }
    pool.selected = None;
    pool.error = None;
    match result {
        Ok((guid, disk)) => {
            use std::collections::hash_map::Entry;
            match pool.drafts.entry(guid) {
                Entry::Vacant(entry) => { entry.insert(Draft::new(disk)); }
                Entry::Occupied(mut entry) if !entry.get().dirty() &&
                    (entry.get().disk.bytes != disk.bytes || entry.get().disk.sidecar != disk.sidecar) => { entry.insert(Draft::new(disk)); }
                _ => {}
            }
            pool.selected = Some((path.into(), guid));
        }
        Err(error) => pool.error = Some(error),
    }
}

fn selected(state: &EditorState) -> Option<&(PathBuf, AssetGuid)> {
    state.tile_asset_draft.selected.as_ref().filter(|(path, _)| state.selected_asset.as_ref() == Some(path))
}

pub(crate) fn draft(state: &EditorState) -> Option<&Draft> { state.tile_asset_draft.drafts.get(&selected(state)?.1) }

pub(crate) fn has_dirty(state: &EditorState) -> bool {
    state.tile_asset_draft.drafts.values().any(Draft::dirty)
}

pub(crate) fn draft_mut(state: &mut EditorState) -> Option<&mut Draft> {
    let id = selected(state)?.1;
    state.tile_asset_draft.drafts.get_mut(&id)
}

pub(crate) fn modify(state: &mut EditorState, edit: impl FnOnce(&mut TileAsset)) {
    if state.is_playing { return; }
    let Some(draft) = draft_mut(state) else { return };
    let before = draft.asset.clone();
    edit(&mut draft.asset);
    draft.record(before);
}

fn save(state: &EditorState, asset: &TileAsset) -> Result<Vec<u8>, String> {
    let (path, guid) = selected(state).ok_or("Select a Tile asset")?;
    let draft = draft(state).ok_or("Select a Tile asset")?;
    let check = || -> Result<(), String> {
        if read_regular(path)? != draft.disk.bytes { return Err("Tile changed on disk. Revert to reload it.".into()); }
        if read_regular(&AssetMeta::sidecar_path(path))? != draft.disk.sidecar || identity(path)? != *guid {
            return Err("Tile sidecar changed on disk. Restore it and retry or discard this draft.".into());
        }
        Ok(())
    };
    check()?;
    asset.validate().map_err(|e| e.to_string())?;
    let sprites = me_asset::SpriteAssetIndex::scan(&state.project_root).map_err(|e| e.to_string())?;
    asset.resolve_sprite(&sprites).map_err(|e| e.to_string())?;
    let bytes = if let Some((_, original)) = draft.legacy.as_ref().filter(|(legacy, _)| same_tile(legacy, asset)) {
        original.clone()
    } else {
        ron::ser::to_string_pretty(asset, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())?.into_bytes()
    };
    if bytes != draft.disk.bytes {
        let parent = path.parent().ok_or("Invalid Tile path")?;
        me_project::atomic_bytes_checked(path, parent, &bytes, true, || {
            check().map_err(|reason| me_project::ProjectError::at("RevisionConflict", path, reason))
        }).map_err(|e| e.to_string())?;
    }
    Ok(bytes)
}

fn publish(state: &mut EditorState, app: &mut App) {
    state.refresh_assets();
    app.tick_edit_only();
}

pub(crate) fn apply(state: &mut EditorState, app: &mut App) {
    if state.is_playing || state.inspector_locked { return; }
    let Some(d) = draft(state).filter(|d| d.dirty()) else { return };
    let asset = d.asset.clone();
    let result = save(state, &asset);
    let d = draft_mut(state).unwrap();
    match result {
        Ok(bytes) => {
            d.disk.asset = asset;
            d.disk.bytes = bytes;
            for entry in &mut d.undo { entry.persisted = true; }
            for entry in &mut d.redo { entry.persisted = true; }
            d.error = None;
            publish(state, app);
        }
        Err(e) => d.error = Some(e),
    }
}

pub(crate) fn discard(state: &mut EditorState) {
    if let Some(d) = draft_mut(state) {
        d.asset = d.disk.asset.clone();
        d.undo.retain(|entry| entry.persisted);
        d.redo.retain(|entry| entry.persisted);
        d.error = None;
        d.preview.pause();
    }
}

fn revert(state: &mut EditorState) {
    let Some((path, guid)) = selected(state) else { return };
    let result = read(path, *guid);
    let d = draft_mut(state).unwrap();
    match result {
        Ok(disk) if disk.bytes != d.disk.bytes || disk.sidecar != d.disk.sidecar => *d = Draft::new(disk),
        Ok(_) => discard(state),
        Err(e) => d.error = Some(e),
    }
}

pub(crate) fn history(state: &mut EditorState, app: &mut App, redo: bool) {
    let Some(d) = draft(state) else { return };
    let Some(entry) = (if redo { &d.redo } else { &d.undo }).back() else { return };
    let (asset, persisted) = (entry.asset.clone(), entry.persisted);
    let bytes = if persisted {
        match save(state, &asset) {
            Ok(bytes) => Some(bytes),
            Err(e) => { draft_mut(state).unwrap().error = Some(e); return; }
        }
    } else { None };
    let d = draft_mut(state).unwrap();
    let entry = History { asset: std::mem::replace(&mut d.asset, asset.clone()), persisted };
    if redo { d.redo.pop_back(); push(&mut d.undo, entry); }
    else { d.undo.pop_back(); push(&mut d.redo, entry); }
    d.error = None;
    if let Some(bytes) = bytes { d.disk.asset = asset; d.disk.bytes = bytes; publish(state, app); }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if creation::command(name, state) { return true; }
    if !is_selected(state) { return false; }
    if name == "TileOpenAtlasBtn" && let Some(path) = draft(state).and_then(|d| atlas(state, &d.asset)) {
        crate::tile_palette::ping_path(state, path);
        return true;
    }
    let fold = match name {
        "Fold_TileBase" => Some("Fold_TileBase"),
        "Fold_TileAnimation" => Some("Fold_TileAnimation"),
        "Fold_TileFrames" => Some("Fold_TileFrames"),
        "Fold_TilePreview" => Some("Fold_TilePreview"),
        _ => None,
    };
    if let Some(fold) = fold {
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    if !name.starts_with("Tile") && name != "OpenColor_TileTint" && !name.starts_with("CanvasPick_Tile") { return false; }
    if !matches!(name, "TileAssetApplyBtn" | "TileAssetRevertBtn" | "TileAnimAttachBtn" | "TileAnimRemoveBtn" | "TileAnimEnabledToggle" | "TileBasePingBtn" | "OpenColor_TileTint")
        && name != "TileNormalScaleInput" && !name.starts_with("TileFrame") && !name.starts_with("TileAnim") && !name.starts_with("TilePreview") && !picker::handles(name, state) { return false; }
    if name == "TileBasePingBtn" {
        if let Some(path) = draft(state).and_then(|d| crate::canvas_preview::resolve_sprite_source(state, Some(d.asset.sprite_guid), &d.asset.sprite_path)) {
            crate::tile_palette::ping_path(state, path);
        }
        return true;
    }
    if let Some(("TileFrameLocate", index)) = indexed(name) {
        if let Some(path) = draft(state).and_then(|d| d.asset.sprite_reference(Some(index)))
            .and_then(|frame| crate::canvas_preview::resolve_sprite_source(state, Some(frame.sprite.guid), frame.sprite_path)) {
            crate::tile_palette::ping_path(state, path);
        }
        return true;
    }
    if state.is_playing { return true; }
    state.focus_panel = FocusPanel::Inspector;
    if picker::command(name, state) || input::field_command(name, state) || preview::command(name, state) { return true; }
    match name {
        "TileAssetApplyBtn" => apply(state, app),
        "TileAssetRevertBtn" => revert(state),
        "TileAnimAttachBtn" => modify(state, |asset| { asset.animation.get_or_insert_with(|| TileAnimation::from_base_slice(asset.sprite_slice_id)); }),
        "TileAnimRemoveBtn" => modify(state, |asset| asset.animation = None),
        "TileAnimEnabledToggle" => modify(state, |asset| { if let Some(anim) = &mut asset.animation { anim.enabled = !anim.enabled; } }),
        "TileFrameBatchApplyBtn" => {
            let ticks = state.tile_asset_draft.batch.unwrap_or(15);
            modify(state, |asset| { if let Some(anim) = &mut asset.animation { for frame in &mut anim.frames { frame.duration_ticks = ticks.min(anim.ticks_per_second * 3600); } } });
        }
        "TileFrameAddBtn" => add_frame(state),
        "OpenColor_TileTint" => input::open_tint(state),
        _ => if let Some((kind, i)) = indexed(name) { frame_command(state, kind, i); },
    }
    true
}

pub(crate) fn indexed(name: &str) -> Option<(&str, usize)> {
    let (kind, index) = name.rsplit_once('_')?;
    Some((kind, index.parse().ok()?))
}

fn frame_command(state: &mut EditorState, kind: &str, i: usize) {
    modify(state, |asset| {
        let Some(a) = &mut asset.animation else { return };
        if i >= a.frames.len() { return; }
        match kind {
            "TileFrameUp" if i > 0 => a.frames.swap(i, i - 1),
            "TileFrameDown" if i + 1 < a.frames.len() => a.frames.swap(i, i + 1),
            "TileFrameDup" if a.frames.len() < TileAnimation::MAX_FRAMES => a.frames.insert(i + 1, a.frames[i].clone()),
            "TileFrameDel" if a.frames.len() > 1 => { a.frames.remove(i); }
            "TileFrameUseBase" => {
                let duration_ticks = a.frames[i].duration_ticks;
                a.frames[i] = TileAnimationFrame { sprite_slice_id: asset.sprite_slice_id, duration_ticks, ..Default::default() };
            }
            _ => {}
        }
    });
}

fn add_frame(state: &mut EditorState) {
    let Some(d) = draft(state) else { return };
    let Some(last) = d.asset.animation.as_ref().and_then(|a| a.frames.last()) else { return };
    let output = d.asset.sprite_reference(Some(d.asset.animation.as_ref().unwrap().frames.len() - 1)).unwrap();
    let mut frame = last.clone();
    if let Some(path) = crate::canvas_preview::resolve_sprite_source(state, Some(output.sprite.guid), output.sprite_path)
        && let Some(next) = creation::sprite_ids(&path).into_iter().find(|&id| id > frame.sprite_slice_id) { frame.sprite_slice_id = next; }
    append(state, [frame]);
}

pub(crate) fn append(state: &mut EditorState, frames: impl IntoIterator<Item = TileAnimationFrame>) {
    let mut capped = false;
    modify(state, |asset| {
        let Some(anim) = &mut asset.animation else { return };
        let remaining = TileAnimation::MAX_FRAMES - anim.frames.len();
        let mut frames = frames.into_iter();
        anim.frames.extend(frames.by_ref().take(remaining));
        capped = frames.next().is_some();
    });
    if capped { state.status_message = "Frame count capped at 64".into(); }
}

pub(crate) fn atlas(state: &EditorState, asset: &TileAsset) -> Option<PathBuf> {
    let base = RuleTileSpriteRef { rule_id: None, rule_index: None, sprite: asset.sprite_key(), sprite_path: &asset.sprite_path };
    let frames = 0..asset.animation.as_ref().map_or(0, |a| a.frames.len());
    crate::tile_palette::rule_atlas_fallback(state, std::iter::once(base).chain(frames.filter_map(|i| asset.sprite_reference(Some(i)).map(|frame| {
        RuleTileSpriteRef { rule_id: None, rule_index: None, sprite: frame.sprite, sprite_path: frame.sprite_path }
    }))))
}
