//! Tile asset pickers for shared settings, animated frames and creation.

use super::{creation, draft, indexed, modify};
use crate::{menu_engine::{MenuEntry, item}, state::{EditorState, FocusedInput, OpenMenu}};
use me_asset::{SpriteKey, TileAnimationLoopMode as LoopMode, TileCollision, TilePhaseMode};

pub(crate) const LOOP_LABELS: [&str; 3] = ["Loop", "Ping-Pong", "Once"];
pub(crate) const PHASE_LABELS: [&str; 3] = ["Synchronized", "Spatial Linear", "Cell Hash"];
pub(crate) const COLLISION_LABELS: [&str; 2] = ["None", "Solid Cell"];
const LOOPS: [LoopMode; 3] = [LoopMode::Loop, LoopMode::PingPong, LoopMode::Once];
const PHASES: [TilePhaseMode; 3] = [TilePhaseMode::Synchronized, TilePhaseMode::SpatialLinear { step_ticks_x: 0, step_ticks_y: 0 }, TilePhaseMode::CellHash { seed: 0 }];
const COLLISIONS: [TileCollision; 2] = [TileCollision::None, TileCollision::SolidCell];

pub(crate) fn phase_label(mode: TilePhaseMode) -> &'static str {
    PHASE_LABELS[match mode { TilePhaseMode::Synchronized => 0, TilePhaseMode::SpatialLinear { .. } => 1, TilePhaseMode::CellHash { .. } => 2 }]
}
pub(crate) fn loop_label(mode: LoopMode) -> &'static str { LOOP_LABELS[mode as usize] }
pub(crate) fn collision_label(collision: TileCollision) -> &'static str { COLLISION_LABELS[collision as usize] }

fn picker_kind(id: &str) -> Option<(&str, Option<usize>)> {
    match id {
        "TileCreateSpritePick" | "TileBaseSpritePickBtn" | "TileCollisionPickBtn" | "TileAnimLoopModePickBtn" | "TileAnimPhaseModePickBtn" => Some((id, None)),
        _ => match indexed(id)? {
            (kind @ ("TileFrameSourcePick" | "TileFrameSlicePick" | "TileFrameRebind" | "TileFrameNewSourcePick"), i) => Some((kind, Some(i))),
            _ => None,
        },
    }
}

pub(super) fn handles(name: &str, state: &EditorState) -> bool {
    picker_kind(name).is_some() || choice(name, state).is_some()
}

pub(super) fn open(state: &mut EditorState, id: &str) {
    state.tile_asset_draft.picker_anchor = None;
    state.canvas_picker = Some(id.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
    state.focused_input = FocusedInput::None;
}

fn choice<'a>(name: &'a str, state: &EditorState) -> Option<(&'a str, &'a str)> {
    let (id, value) = name.strip_prefix("CanvasPick_")?.rsplit_once('_')?;
    (state.canvas_picker.as_deref() == Some(id) && picker_kind(id).is_some()).then_some((id, value))
}

fn menu(id: &str, value: impl std::fmt::Display, text: impl Into<String>) -> MenuEntry {
    item(format!("CanvasPick_{id}_{value}"), None, text, "")
}

pub(crate) fn entries(state: &EditorState, id: &str) -> Option<Vec<MenuEntry>> {
    let (kind, index) = picker_kind(id)?;
    let labels: &[&str] = match kind {
        "TileCollisionPickBtn" => &COLLISION_LABELS,
        "TileAnimLoopModePickBtn" => &LOOP_LABELS,
        "TileAnimPhaseModePickBtn" => &PHASE_LABELS,
        _ => &[],
    };
    if !labels.is_empty() { return Some(labels.iter().enumerate().map(|(i, s)| menu(id, i, *s)).collect()); }
    let reference = index.and_then(|i| draft(state)?.asset.sprite_reference(Some(i)));
    let current_source = (kind == "TileFrameSlicePick").then(|| reference.map(|r| r.sprite.guid)).flatten();
    let mut rows = crate::inspector_2d_actions::sprite_choices(state).into_iter().filter_map(|(i, slice, label)| {
        if matches!(kind, "TileFrameSourcePick" | "TileFrameNewSourcePick") && slice != 0 { return None; }
        if let Some(guid) = current_source {
            let meta = crate::canvas_preview::asset_meta(&state.asset_index.get(i)?.path)?;
            if meta.guid != guid { return None; }
        }
        Some(menu(id, format!("{}~{i}-{slice}", state.asset_index_revision), label))
    }).collect::<Vec<_>>();
    let page = state.canvas_picker_page.min(rows.len().saturating_sub(1) / 12);
    let more = rows.len() > (page + 1) * 12;
    let mut result = Vec::new();
    if matches!(kind, "TileFrameSourcePick" | "TileFrameSlicePick") { result.push(menu(id, "inherit", "Inherit Base Sprite")); }
    if kind == "TileFrameSlicePick" { result.push(menu(id, "source", "Choose Source Sprite…")); }
    result.extend(rows.drain(..).skip(page * 12).take(12));
    if page > 0 { result.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if more { result.push(item("CanvasPickerNext", None, "Next", "")); }
    if result.is_empty() { result.push(crate::menu_engine::item_ex("TilePickerEmpty", None, "No eligible Sprites", "", false, false)); }
    Some(result)
}

pub(super) fn command(name: &str, state: &mut EditorState) -> bool {
    if picker_kind(name).is_some() { open(state, name); return true; }
    let Some((id, value)) = choice(name, state) else { return false };
    let (kind, index) = picker_kind(id).unwrap();
    if value == "source" && let Some(i) = index {
        open(state, &format!("TileFrameNewSourcePick_{i}"));
        state.tile_asset_draft.picker_anchor = Some(id.into());
        return true;
    }
    state.close_menus();
    if kind == "TileCreateSpritePick" { state.focused_input = FocusedInput::TileCreateName; }
    if let Ok(i) = value.parse::<usize>() {
        modify(state, |asset| match kind {
            "TileCollisionPickBtn" => if let Some(&mode) = COLLISIONS.get(i) { asset.collision = mode; },
            "TileAnimLoopModePickBtn" => if let Some(anim) = &mut asset.animation && let Some(&mode) = LOOPS.get(i) { anim.loop_mode = mode; },
            "TileAnimPhaseModePickBtn" => if let Some(anim) = &mut asset.animation && let Some(&mode) = PHASES.get(i)
                && std::mem::discriminant(&anim.phase_mode) != std::mem::discriminant(&mode) { anim.phase_mode = mode; },
            _ => {}
        });
        return true;
    }
    if value == "inherit" && let Some(i) = index {
        modify(state, |asset| {
            if let Some(frame) = asset.animation.as_mut().and_then(|a| a.frames.get_mut(i)) {
                frame.sprite_guid = None;
                frame.sprite_path.clear();
                frame.sprite_slice_id = asset.sprite_slice_id;
            }
        });
        return true;
    }
    let Some((revision, choice)) = value.split_once('~') else { return true };
    if revision.parse::<u64>().ok() != Some(state.asset_index_revision) { return true; }
    let Some((entry, slice)) = choice.split_once('-').and_then(|(i, s)| Some((i.parse::<usize>().ok()?, s.parse::<u32>().ok()?))) else { return true };
    let Some(path) = state.asset_index.get(entry).map(|e| e.path.clone()) else { return true };
    let Some((mut key, relative, _)) = crate::rule_tile_actions::sprite(state, &path, slice) else { return true };
    if kind == "TileFrameSlicePick"
        && draft(state).and_then(|d| d.asset.sprite_reference(index)).is_none_or(|reference| reference.sprite.guid != key.guid)
    {
        return true;
    }
    if kind == "TileCreateSpritePick" { creation::pick_source(state, &path, slice); return true; }
    if matches!(kind, "TileFrameSourcePick" | "TileFrameNewSourcePick") {
        key.slice_id = creation::sprite_ids(&path).first().copied().unwrap_or(0);
    }
    modify(state, |asset| {
        if kind == "TileBaseSpritePickBtn" {
            asset.sprite_guid = key.guid;
            asset.sprite_slice_id = key.slice_id;
            asset.sprite_path = relative;
            if let Some(anim) = &mut asset.animation {
                for frame in &mut anim.frames {
                    if frame.sprite_guid.is_none() { frame.sprite_path.clear(); }
                }
            }
        } else if let Some(frame) = asset.animation.as_mut().and_then(|a| a.frames.get_mut(index?)) {
            bind(frame, asset.sprite_guid, key, relative);
        }
    });
    true
}

pub(super) fn bind(frame: &mut me_asset::TileAnimationFrame, base: me_base::AssetGuid, key: SpriteKey, relative: String) {
    frame.sprite_guid = (base != key.guid).then_some(key.guid);
    frame.sprite_path = if base == key.guid { String::new() } else { relative };
    frame.sprite_slice_id = key.slice_id;
}
