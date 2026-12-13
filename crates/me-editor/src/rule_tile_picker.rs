//! Paged RuleTile asset, Sprite, and predicate pickers.

use super::{COND_GROUP, collision, draft, focus_text, is_asset, is_selected, modify, sprite};
use crate::{menu_engine::{MenuEntry, item}, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_asset::{AssetMeta, ImporterKind, TileAsset, TileCollision};
use me_asset::{NeighborCondition as Cond, RuleSymmetry, RuleTileAsset};
use winit::keyboard::KeyCode;

pub(crate) const SYMMETRIES: [RuleSymmetry; 5] = [RuleSymmetry::Fixed, RuleSymmetry::Rotate90, RuleSymmetry::MirrorX, RuleSymmetry::MirrorY, RuleSymmetry::MirrorXY];
pub(crate) const SYMMETRY_NAMES: [&str; 5] = ["Fixed", "Rotate 90°", "Mirror X", "Mirror Y", "Mirror XY"];
const CONDITION_NAMES: [&str; 7] = ["Don't Care (*)", "This RuleTile (T)", "Not This / Empty (!T)", "Strictly Empty (0)", "Any Non-Empty Tile (+)", "Specific Tile…", "Match Group…"];
const COLLISIONS: [TileCollision; 2] = [TileCollision::None, TileCollision::SolidCell];

pub(crate) fn symmetry_index(symmetry: RuleSymmetry) -> usize { SYMMETRIES.iter().position(|&value| value == symmetry).unwrap_or(0) }

pub(crate) fn cell(name: &str) -> Option<(usize, usize)> {
    let (index, slot) = name.strip_prefix("RuleCell_")?.split_once('_')?;
    let slot = slot.parse().ok()?;
    (slot < 8).then_some((index.parse().ok()?, slot))
}

fn indexed(name: &str) -> Option<(&str, usize)> {
    let (kind, index) = name.rsplit_once('_')?;
    Some((kind, index.parse().ok()?))
}

fn asset_row(state: &EditorState, value: &str) -> Option<usize> {
    let (revision, row) = value.split_once('~')?;
    (revision.parse::<u64>().ok()? == state.asset_index_revision).then_some(row.parse().ok()?)
}

fn open(state: &mut EditorState, picker: &str) {
    state.rule_tile.picker_anchor = None;
    state.canvas_picker = Some(picker.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
    state.focused_input = FocusedInput::None;
}

pub(crate) fn right_click(name: &str, state: &mut EditorState) -> bool {
    if cell(name).is_none() || !is_selected(state) { return false; }
    state.focus_panel = FocusPanel::Inspector;
    if !state.is_playing { open(state, name); }
    true
}

fn page(state: &EditorState, mut rows: Vec<(String, String)>, prefix: Option<(&str, &str)>, id: &str) -> Vec<MenuEntry> {
    const PAGE: usize = 12;
    let page = state.canvas_picker_page.min(rows.len().saturating_sub(1) / PAGE);
    let more = rows.len() > (page + 1) * PAGE;
    let mut items: Vec<_> = prefix.into_iter().map(|(key, label)| item(format!("CanvasPick_{id}_{key}"), None, label, "")).collect();
    items.extend(rows.drain(..).skip(page * PAGE).take(PAGE).map(|(key, label)| item(format!("CanvasPick_{id}_{key}"), None, label, "")));
    if page > 0 { items.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if more { items.push(item("CanvasPickerNext", None, "Next", "")); }
    items
}

pub(crate) fn output(asset: &RuleTileAsset, i: usize) -> Option<(me_asset::SpriteKey, &str)> {
    let reference = asset.sprite_reference(Some(i))?;
    Some((reference.sprite, reference.sprite_path))
}

pub(crate) fn picker_entries(state: &EditorState, id: &str) -> Option<Vec<MenuEntry>> {
    let values: Vec<_> = match id {
        "RuleSpecificPicker" => return Some(specific_entries(state)),
        "RuleTileCreateFolderPick" => {
            let rows = state.asset_index.iter().enumerate().filter(|(_, e)| e.is_dir && e.path.starts_with(&state.assets_root))
                .map(|(i, e)| (format!("{}~{i}", state.asset_index_revision), state.rel_path(&e.path))).collect();
            return Some(page(state, rows, Some(("root", "assets")), id));
        }
        "RuleTileCreateSpritePick" | "RuleTileDefaultSpritePickBtn" => return Some(sprite_entries(state, id, None, false)),
        "RuleTileDefaultCollisionPickBtn" => COLLISIONS.into_iter().map(collision).collect(),
        _ if cell(id).is_some() || id.starts_with("RuleAdvancedCondBtn_") => CONDITION_NAMES.to_vec(),
        _ => {
            let (kind, i) = indexed(id)?;
            let asset = &draft(state)?.author;
            let (key, _) = output(asset, i)?;
            match kind {
                "RuleSpriteSourcePick" => return Some(sprite_entries(state, id, None, true)),
                "RuleSlicePick" | "RuleRebindSlice" => return Some(sprite_entries(state, id, Some(key.guid), false)),
                "RuleSymmetryPick" => SYMMETRY_NAMES.to_vec(),
                "RuleCollisionPick" => vec!["Inherit Default", "None", "Solid Cell"],
                _ => return None,
            }
        }
    };
    Some(values.into_iter().enumerate().map(|(index, label)| item(format!("CanvasPick_{id}_{index}"), None, label, "")).collect())
}

fn sprite_entries(state: &EditorState, id: &str, source: Option<me_base::AssetGuid>, override_only: bool) -> Vec<MenuEntry> {
    let prefix = override_only.then_some(("inherit", "Inherit Default Sprite"));
    let rows = crate::inspector_2d_actions::sprite_choices(state).into_iter().filter_map(|(i, slice, label)| {
        if override_only && slice != 0 { return None; }
        let (key, _, name) = sprite(state, &state.asset_index[i].path, slice)?;
        if source.is_some_and(|guid| guid != key.guid) { return None; }
        let label = if source.is_none() { label } else if slice == 0 { "Whole Sprite · #0".into() } else { format!("{name} · #{slice}") };
        Some((format!("{}~{i}-{slice}", state.asset_index_revision), label))
    }).collect();
    page(state, rows, prefix, id)
}

pub(crate) fn specific_entries(state: &EditorState) -> Vec<MenuEntry> {
    let mut rows: Vec<_> = state.asset_index.iter().enumerate()
        .filter(|(_, e)| !e.is_dir && (TileAsset::is_asset_path(&e.path) || is_asset(&e.path)))
        .map(|(i, e)| (format!("{}~{i}", state.asset_index_revision), state.rel_path(&e.path))).collect();
    rows.sort_by_cached_key(|(_, path)| path.to_lowercase());
    page(state, rows, None, "RuleSpecificPicker")
}

pub(super) fn command(name: &str, state: &mut EditorState) -> bool {
    if let Some((id, value)) = name.strip_prefix("CanvasPick_").and_then(|tail| tail.rsplit_once('_')) {
        if !id.starts_with("Rule") || state.canvas_picker.as_deref() != Some(id) { return false; }
        if !state.is_playing { pick(state, id, value); }
        return true;
    }
    if state.rule_tile.create.is_none() && (!is_selected(state) || !matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets | FocusPanel::Inspector)) { return false; }
    if name == "RuleTileOpenAtlasBtn" || name == "RuleTilePingDefaultBtn" || name.starts_with("RuleLocateSprite_") {
        if let Some(draft) = draft(state) {
            let asset = &draft.author;
            let path = if name == "RuleTileOpenAtlasBtn" { crate::rule_tile_diagnostics::atlas_fallback(state, asset) }
                else {
                    let (key, path) = indexed(name).and_then(|(_, i)| output(asset, i)).unwrap_or((asset.default_sprite_key(), &asset.default_sprite_path));
                    crate::canvas_preview::resolve_sprite_source(state, Some(key.guid), path)
                };
            if let Some(path) = path { crate::tile_palette::ping_path(state, path); }
        }
        return true;
    }
    if name.starts_with("RuleRebindSlice_") && let Some((_, i)) = indexed(name)
        && let Some((key, path)) = draft(state).and_then(|draft| output(&draft.author, i))
        && crate::canvas_preview::resolve_sprite_source(state, Some(key.guid), path).is_none()
    {
        if !state.is_playing { open(state, &format!("RuleSpriteSourcePick_{i}")); state.rule_tile.picker_anchor = Some(name.into()); }
        return true;
    }
    if matches!(name, "RuleSpecificPicker" | COND_GROUP) { return false; }
    if name == "RuleTileRebindDefault" { if !state.is_playing { open(state, "RuleTileDefaultSpritePickBtn"); state.rule_tile.picker_anchor = Some(name.into()); } return true; }
    if !name.starts_with("Rule") || cell(name).is_some() || picker_entries(state, name).is_none() { return false; }
    if !state.is_playing {
        if state.rule_tile.create.is_none() { state.focus_panel = FocusPanel::Inspector; }
        open(state, name);
    }
    true
}

fn pick(state: &mut EditorState, id: &str, value: &str) {
    if id == "RuleTileCreateFolderPick" {
        let path = if value == "root" { Some(state.assets_root.clone()) } else {
            asset_row(state, value).and_then(|i| state.asset_index.get(i)).filter(|e| e.is_dir && e.path.starts_with(&state.assets_root)).map(|e| e.path.clone())
        };
        if let Some(dialog) = &mut state.rule_tile.create && let Some(path) = path { dialog.folder = path; dialog.error = None; }
        state.focused_input = FocusedInput::RuleTileCreateName;
        return;
    }
    let sprite = || {
        let (index, slice) = value.split_once('-')?;
        sprite(state, &state.asset_index.get(asset_row(state, index)?)?.path, slice.parse().ok()?)
    };
    if id == "RuleTileCreateSpritePick" || id == "RuleTileDefaultSpritePickBtn" {
        if let Some((key, path, _)) = sprite() {
            if id == "RuleTileCreateSpritePick" {
                if let Some(dialog) = &mut state.rule_tile.create { dialog.sprite = Some((key, path)); dialog.error = None; }
                state.focused_input = FocusedInput::RuleTileCreateName;
            } else {
                modify(state, |d| {
                    d.author.default_sprite_guid = key.guid;
                    d.author.default_sprite_path = path;
                    d.author.default_sprite_slice_id = key.slice_id;
                });
            }
        }
        return;
    }
    if id == "RuleSpecificPicker" {
        if let Some(e) = asset_row(state, value).and_then(|i| state.asset_index.get(i))
            .filter(|e| !e.is_dir && (TileAsset::is_asset_path(&e.path) || is_asset(&e.path))) {
            let importer = if is_asset(&e.path) { ImporterKind::RuleTile } else { ImporterKind::Tile };
            if let Ok(meta) = AssetMeta::read(&e.path, "", importer) && meta.importer == importer && !meta.guid.is_zero() {
                let cond = Cond::Specific { guid: meta.guid, path: state.rel_path(&e.path) };
                set_advanced(state, cond);
            }
        }
        return;
    }
    let advanced = || {
        let i = id.strip_prefix("RuleAdvancedCondBtn_")?.parse::<usize>().ok()?;
        let draft = draft(state)?;
        let rule = draft.author.rules.get(i)?;
        Some((i, draft.selected_cell.filter(|(id, _)| *id == rule.id).map_or(0, |(_, slot)| slot)))
    };
    if let Some((i, slot)) = cell(id).or_else(advanced) {
        let Some(rule) = draft(state).and_then(|d| d.author.rules.get(i)) else { return };
        let (rule_id, group) = (rule.id, match &rule.neighbors[slot] { Cond::MatchGroup(group) => group.clone(), _ => String::new() });
        state.rule_tile.condition_target = Some((rule_id, slot, id.to_owned()));
        match value {
            "0" => set_advanced(state, Cond::DontCare),
            "1" => set_advanced(state, Cond::This),
            "2" => set_advanced(state, Cond::NotThis),
            "3" => set_advanced(state, Cond::Empty),
            "4" => set_advanced(state, Cond::AnyNonEmpty),
            "5" => open(state, "RuleSpecificPicker"),
            "6" => focus_text(state, group, FocusedInput::RuleTileConditionGroup),
            _ => {}
        }
        return;
    }
    if id == "RuleTileDefaultCollisionPickBtn" {
        if let Some(&value) = value.parse::<usize>().ok().and_then(|i| COLLISIONS.get(i)) { modify(state, |d| d.author.default_collision = value); }
        return;
    }
    let Some((kind, i)) = indexed(id) else { return };
    let chosen = sprite();
    let existing_source = draft(state).and_then(|draft| output(&draft.author, i)).map(|(key, _)| key.guid);
    let n = value.parse::<usize>().ok();
    modify(state, |d| {
        let Some(rule) = d.author.rules.get_mut(i) else { return };
        match kind {
            "RuleSymmetryPick" => if let Some(&symmetry) = n.and_then(|i| SYMMETRIES.get(i)) { rule.symmetry = symmetry; },
            "RuleCollisionPick" => if let Some(i @ 0..=2) = n { rule.collision_override = i.checked_sub(1).map(|i| COLLISIONS[i]); },
            "RuleSpriteSourcePick" if value == "inherit" => {
                rule.sprite_guid = None;
                rule.sprite_path.clear();
                rule.sprite_slice_id = d.author.default_sprite_slice_id;
            }
            "RuleSpriteSourcePick" => if let Some((key, path, _)) = chosen {
                rule.sprite_guid = Some(key.guid);
                rule.sprite_path = path;
                rule.sprite_slice_id = key.slice_id;
            },
            "RuleSlicePick" | "RuleRebindSlice" => {
                if let Some((key, _, _)) = chosen.filter(|(key, _, _)| Some(key.guid) == existing_source) {
                    rule.sprite_slice_id = key.slice_id;
                }
            }
            _ => {}
        }
    });
}

fn set_advanced(state: &mut EditorState, value: Cond) {
    let Some((id, slot, _)) = state.rule_tile.condition_target.take() else { return };
    modify(state, |draft| {
        draft.selected_cell = Some((id, slot));
        if let Some(rule) = draft.author.rules.iter_mut().find(|rule| rule.id == id) { rule.neighbors[slot] = value; }
    });
}

pub(crate) fn commit_text(state: &mut EditorState) -> bool {
    let focus = state.focused_input;
    if !matches!(focus, FocusedInput::RuleTileMatchGroup | FocusedInput::RuleTileConditionGroup) { return false; }
    let input = std::mem::take(&mut state.rule_tile.input);
    let input = input.trim();
    let group: String = input.chars().take(RuleTileAsset::MAX_GROUP_LENGTH).collect();
    let truncated = input != group;
    if focus == FocusedInput::RuleTileMatchGroup { modify(state, |draft| draft.author.match_group = group); }
    else { set_advanced(state, Cond::MatchGroup(group)); }
    if truncated { state.log("WARN", "Match Group was shortened to 64 characters"); }
    state.focused_input = FocusedInput::None;
    true
}

pub(super) fn text_key(code: KeyCode, ctrl: bool, state: &mut EditorState) -> bool {
    if !matches!(state.focused_input, FocusedInput::RuleTileMatchGroup | FocusedInput::RuleTileConditionGroup) { return false; }
    match code {
        KeyCode::Enter => { commit_text(state); }
        KeyCode::Escape => state.focused_input = FocusedInput::None,
        KeyCode::KeyA if ctrl => state.rule_tile.replace = true,
        KeyCode::Backspace => if std::mem::take(&mut state.rule_tile.replace) { state.rule_tile.input.clear(); } else { state.rule_tile.input.pop(); },
        _ => return false,
    }
    true
}
