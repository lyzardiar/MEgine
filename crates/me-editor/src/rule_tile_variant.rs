//! RuleTile variant authoring and asset-local publish history.

mod input;
pub(crate) mod ui;
#[cfg(test)]
mod tests;
pub(crate) use input::{CREATE_BASE, ROOT, clear_input, command, key, picker_key, picker_open, visible_entries, wheel};

use crate::{rule_tile_actions::{History, push}, state::{EditorState, FocusPanel}};
use me_app::App;
use me_asset::{AssetMeta, RuleTileBaseRef, RuleTileOverrideSprite, RuleTileRuleOverride, RuleTileVariantAsset};
use me_base::AssetGuid;
use std::{cell::{Cell, RefCell}, collections::{HashMap, VecDeque}, fs, path::{Path, PathBuf}};

const CONFLICT: &str = "Variant changed on disk. Revert to reload it before applying.";

#[derive(Default)]
pub(crate) struct State {
    selected: Option<(PathBuf, AssetGuid)>,
    drafts: HashMap<AssetGuid, Draft>,
    error: Option<String>,
    pending_base: Option<RuleTileBaseRef>,
    slot: Slot,
    focus: Option<String>,
    focus_order: RefCell<Vec<String>>,
    reveal: Cell<bool>,
    preview_reveal: Cell<bool>,
    pub reveal_scroll: Cell<Option<f32>>,
    picker_max: Cell<usize>,
    picker_rows: Cell<usize>,
    picker_cursor: Option<usize>,
    picker_items: Vec<(String, String)>,
}

struct Draft {
    author: RuleTileVariantAsset,
    applied: RuleTileVariantAsset,
    disk: Disk,
    undo: VecDeque<History<RuleTileVariantAsset>>,
    redo: VecDeque<History<RuleTileVariantAsset>>,
    error: Option<String>,
    conflict: bool,
}

#[derive(PartialEq)]
struct Disk { asset: Vec<u8>, sidecar: Vec<u8>, stamps: [Option<(std::time::SystemTime, u64)>; 2] }

impl Disk {
    fn read(path: &Path) -> std::io::Result<Self> {
        Ok(Self { asset: fs::read(path)?, sidecar: fs::read(AssetMeta::sidecar_path(path))?, stamps: Self::stamps(path) })
    }

    fn stamps(path: &Path) -> [Option<(std::time::SystemTime, u64)>; 2] {
        [path, &AssetMeta::sidecar_path(path)].map(|file| {
            let meta = fs::metadata(file).ok()?;
            Some((meta.modified().ok()?, meta.len()))
        })
    }
}

impl Draft {
    fn dirty(&self) -> bool { self.author != self.applied }

    fn new(asset: RuleTileVariantAsset, disk: Disk) -> Self {
        Self { author: asset.clone(), applied: asset, disk, undo: VecDeque::new(), redo: VecDeque::new(), error: None, conflict: false }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Slot {
    #[default]
    Default,
    Rule(u32),
}

impl Slot {
    fn rule_id(self) -> Option<u32> { match self { Self::Default => None, Self::Rule(id) => Some(id) } }
    fn suffix(self) -> String { self.rule_id().map_or_else(|| "Default".into(), |id| id.to_string()) }
    fn title(self) -> String { self.rule_id().map_or_else(|| "Default".into(), |id| format!("Rule ID {id}")) }
    fn parse(suffix: &str) -> Option<Self> {
        if suffix == "Default" { return Some(Self::Default); }
        let id = suffix.parse().ok()?;
        (id != 0).then_some(Self::Rule(id))
    }
}

pub(crate) fn is_asset(path: &Path) -> bool { RuleTileVariantAsset::is_asset_path(path) }

pub(crate) fn read_only(state: &EditorState) -> bool { state.is_playing || state.is_paused || state.code.debugger.paused.is_some() }

pub(crate) fn is_selected(state: &EditorState) -> bool {
    !state.inspector_locked && (state.rule_tile.show_inspector || matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets))
        && state.selected_asset.as_deref().is_some_and(is_asset)
}

fn selected(state: &EditorState) -> Option<(&Path, AssetGuid)> {
    let (path, guid) = state.rule_tile.variant.selected.as_ref()?;
    (state.selected_asset.as_ref() == Some(path)).then_some((path, *guid))
}

fn draft(state: &EditorState) -> Option<&Draft> { state.rule_tile.variant.drafts.get(&selected(state)?.1) }

pub(crate) fn selected_dirty(state: &EditorState) -> bool { draft(state).is_some_and(Draft::dirty) }

fn draft_mut(state: &mut EditorState) -> Option<&mut Draft> {
    let guid = selected(state)?.1;
    state.rule_tile.variant.drafts.get_mut(&guid)
}

fn load(state: &EditorState, path: &Path) -> Result<(AssetGuid, RuleTileVariantAsset, Disk), String> {
    let disk = Disk::read(path).map_err(|err| err.to_string())?;
    let meta: AssetMeta = ron::from_str(std::str::from_utf8(&disk.sidecar).map_err(|err| err.to_string())?.trim_start_matches('\u{feff}')).map_err(|err| err.to_string())?;
    crate::tile_palette::with_tile_assets(state, |index| {
        let resolved = index.resolve_rule_tile_variant_source(meta.guid, &state.rel_path(path)).map_err(|err| err.to_string())?;
        if resolved.path != path { return Err(format!("Variant identity moved to {}", resolved.relative)); }
        Ok(())
    }).ok_or("Tile asset index is unavailable")??;
    let asset = RuleTileVariantAsset::load(path).map_err(|err| err.to_string())?;
    Ok((meta.guid, asset, disk))
}

pub(crate) fn inspect(state: &mut EditorState, path: &Path) {
    let same_path = state.rule_tile.variant.selected.as_ref().is_some_and(|(old, _)| old == path);
    if !same_path {
        clear_input(state);
        state.rule_tile.variant.selected = None;
        state.rule_tile.variant.error = None;
    }
    if !is_asset(path) { return; }
    if !same_path { state.insp_scroll = 0.0; state.rule_tile.variant.slot = Slot::Default; }
    let result = load(state, path);
    let ui = &mut state.rule_tile.variant;
    ui.error = None;
    if let Some((_, guid)) = ui.selected.as_ref()
        && let Some(draft) = ui.drafts.get_mut(guid)
        && draft.dirty()
    {
        draft.conflict = !result.as_ref().is_ok_and(|(actual, _, disk)| actual == guid && *disk == draft.disk);
        ui.error = result.err();
        return;
    }
    match result {
        Ok((guid, asset, disk)) => {
            let entry = ui.drafts.entry(guid);
            match entry {
                std::collections::hash_map::Entry::Occupied(mut entry) if entry.get().dirty() => entry.get_mut().conflict = entry.get().disk != disk,
                std::collections::hash_map::Entry::Occupied(mut entry) if entry.get().disk != disk => { entry.insert(Draft::new(asset, disk)); }
                std::collections::hash_map::Entry::Vacant(entry) => { entry.insert(Draft::new(asset, disk)); }
                _ => {}
            }
            ui.selected = Some((path.to_owned(), guid));
        }
        Err(error) => { ui.selected = None; ui.error = Some(error); }
    }
}

pub(crate) fn refresh(state: &mut EditorState) {
    if let Some(path) = state.selected_asset.clone().filter(|path| is_asset(path)) { inspect(state, &path); }
}

fn modify(state: &mut EditorState, edit: impl FnOnce(&mut RuleTileVariantAsset)) {
    if read_only(state) { return; }
    let Some(draft) = draft_mut(state) else { return; };
    let mut next = draft.author.clone();
    edit(&mut next);
    if next == draft.author { return; }
    if let Err(error) = next.validate() { draft.error = Some(error.to_string()); return; }
    let before = std::mem::replace(&mut draft.author, next);
    push(&mut draft.undo, before, false);
    draft.redo.clear();
    draft.error = None;
}

fn save(state: &EditorState, asset: &RuleTileVariantAsset) -> Result<(RuleTileVariantAsset, Disk), String> {
    let (path, guid) = selected(state).ok_or("Select a Rule Tile Variant")?;
    let previous = &draft(state).ok_or("Select a Rule Tile Variant")?.disk;
    let unchanged = |destination: &Path| destination == path && Disk::read(destination).is_ok_and(|disk| disk == *previous);
    if !unchanged(path) { return Err(CONFLICT.into()); }
    let saved = asset.update_checked(&state.project_root, &state.rel_path(path), guid, |destination| {
        if unchanged(destination) { Ok(()) } else { Err(std::io::Error::other(CONFLICT)) }
    }).map_err(|err| if unchanged(path) { err.to_string() } else { CONFLICT.into() })?;
    let disk = Disk::read(&saved.path).map_err(|err| err.to_string())?;
    Ok((saved.asset, disk))
}

fn write_error(state: &mut EditorState, error: String) {
    if let Some(draft) = draft_mut(state) {
        draft.conflict |= error == CONFLICT;
        draft.error = Some(error);
    }
}

fn apply(state: &mut EditorState, app: &mut App) {
    let Some(asset) = draft(state).filter(|draft| draft.dirty() && !draft.conflict).map(|draft| draft.author.clone()) else { return; };
    let (asset, disk) = match save(state, &asset) { Ok(saved) => saved, Err(error) => { write_error(state, error); return; } };
    let draft = draft_mut(state).unwrap();
    draft.author = asset.clone();
    draft.applied = asset;
    draft.disk = disk;
    draft.error = None;
    for entry in &mut draft.undo { entry.persisted = true; }
    state.refresh_assets();
    app.tick_edit_only();
}

fn history(state: &mut EditorState, app: &mut App, redo: bool) {
    let Some(draft) = draft(state) else { return; };
    let Some(entry) = (if redo { &draft.redo } else { &draft.undo }).back() else { return; };
    let persisted = entry.persisted;
    let mut next = entry.asset.clone();
    let mut disk = None;
    if persisted {
        let moving_draft = draft.dirty();
        if moving_draft || draft.conflict { return; }
        match save(state, &next) {
            Ok((asset, snapshot)) => { next = asset; disk = Some(snapshot); }
            Err(error) => { write_error(state, error); return; }
        }
    }
    let draft = draft_mut(state).unwrap();
    let before = std::mem::replace(&mut draft.author, next.clone());
    if redo { draft.redo.pop_back(); push(&mut draft.undo, before, persisted); }
    else { draft.undo.pop_back(); push(&mut draft.redo, before, persisted); }
    draft.error = None;
    if let Some(disk) = disk {
        draft.applied = next;
        draft.disk = disk;
        state.refresh_assets();
        app.tick_edit_only();
    }
}

fn revert(state: &mut EditorState) {
    let Some(path) = state.selected_asset.clone() else { return; };
    let old_guid = selected(state).map(|(_, guid)| guid);
    let pending = old_guid.and_then(|guid| state.rule_tile.variant.drafts.remove(&guid));
    state.refresh_assets();
    let ui = &mut state.rule_tile.variant;
    if let Some((old, mut draft)) = old_guid.zip(pending) {
        if ui.selected.as_ref().is_some_and(|(_, guid)| *guid == old)
            && let Some(new) = ui.drafts.get_mut(&old) && new.disk == draft.disk
        {
            draft.undo.retain(|entry| entry.persisted);
            draft.redo.retain(|entry| entry.persisted);
            new.undo = draft.undo;
            new.redo = draft.redo;
        } else if ui.selected.is_none() {
            draft.conflict = true;
            ui.drafts.insert(old, draft);
            ui.selected = Some((path, old));
        }
    }
}

fn set_override(state: &mut EditorState, slot: Slot, replacement: Option<RuleTileOverrideSprite>) {
    modify(state, |asset| {
        if asset.sprite_override(slot.rule_id()).map(RuleTileOverrideSprite::key) == replacement.as_ref().map(RuleTileOverrideSprite::key) { return; }
        match slot {
            Slot::Default => asset.default_override = replacement,
            Slot::Rule(rule_id) => {
                asset.rule_overrides.retain(|entry| entry.rule_id != rule_id);
                if let Some(sprite) = replacement { asset.rule_overrides.push(RuleTileRuleOverride { rule_id, sprite }); }
                asset.rule_overrides.sort_unstable_by_key(|entry| entry.rule_id);
            }
        }
    });
}
