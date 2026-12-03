//! Stable Inspector action IDs, shared asset popovers and keyboard routing.

use super::*;
use crate::{menu_engine::{MenuEntry, item_ex}, state::{FocusedInput, OpenMenu}};
use me_asset::{RuleTileAssetSource, RuleTileSpriteRef, SpriteAssetIndex, SpriteKey, TileAssetIndex};
use me_ui::UiTree;
use winit::keyboard::KeyCode;

pub(crate) const ROOT: &str = "RuleTileVariantInspector";
pub(crate) const CREATE_BASE: &str = "RuleTileCreateVariantBasePick";
pub(super) const CHANGE_BASE: &str = "RuleTileVariantChangeBaseBtn";
pub(super) const LOCATE_BASE: &str = "RuleTileVariantLocateBaseBtn";
pub(super) const CONFIRM_BASE: &str = "RuleTileVariantConfirmBaseBtn";
pub(super) const CANCEL_BASE: &str = "RuleTileVariantCancelBaseBtn";
pub(super) const APPLY: &str = "RuleTileVariantApplyBtn";
pub(super) const REVERT: &str = "RuleTileVariantRevertBtn";
pub(super) const CHOOSE: &str = "RuleTileVariantChooseSprite_";
pub(super) const LOCATE: &str = "RuleTileVariantLocateSprite_";
pub(super) const CLEAR: &str = "RuleTileVariantClearOverride_";
pub(super) const PREVIEW: &str = "RuleTileVariantPreview_";

pub(crate) fn clear_input(state: &mut EditorState) {
    let ui = &mut state.rule_tile.variant;
    ui.pending_base = None;
    ui.focus = None;
    ui.reveal.set(false);
    ui.preview_reveal.set(false);
    ui.reveal_scroll.set(None);
    if picker_open(state) { state.close_menus(); }
}

pub(super) fn base(state: &EditorState, reference: &RuleTileBaseRef) -> Result<RuleTileAssetSource, String> {
    crate::tile_palette::with_tile_assets(state, |index| {
        index.resolve_rule_tile(reference.guid, &reference.path).map(|resolved| resolved.source.clone()).map_err(|err| err.to_string())
    }).ok_or_else(|| "Tile asset index is unavailable".to_owned())?
}

fn is_picker(name: &str) -> bool { matches!(name, CREATE_BASE | CHANGE_BASE) || name.starts_with(CHOOSE) }

pub(crate) fn picker_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().is_some_and(is_picker)
}

fn open(state: &mut EditorState, id: &str) {
    let items = picker_items(state, id);
    state.close_menus();
    state.open_menu = OpenMenu::CanvasPicker;
    state.canvas_picker = Some(id.into());
    state.canvas_picker_page = 0;
    state.rule_tile.variant.picker_max.set(0);
    state.rule_tile.variant.picker_rows.set(0);
    state.rule_tile.variant.picker_cursor = None;
    state.rule_tile.variant.picker_items = items;
    state.focused_input = FocusedInput::None;
}

pub(super) fn current_slot(state: &EditorState, slot: Slot) -> bool {
    let Some(draft) = draft(state) else { return false; };
    slot.rule_id().is_none_or(|id| base(state, &draft.author.base).is_ok_and(|source| source.asset.rules.iter().any(|r| r.id == id)))
}

fn locate_override(state: &EditorState, slot: Slot) -> Option<PathBuf> {
    let override_sprite = draft(state)?.author.sprite_override(slot.rule_id())?;
    crate::tile_palette::variant_sprite_path(state, override_sprite.key(), &override_sprite.path)
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some((id, value)) = name.strip_prefix("CanvasPick_").and_then(|s| s.rsplit_once('_')).filter(|(id, _)| is_picker(id)) {
        if !read_only(state) && picker_open(state) && state.canvas_picker.as_deref() == Some(id) {
            state.close_menus();
            if id == CREATE_BASE { state.focused_input = FocusedInput::RuleTileCreateName; }
            if let Err(error) = pick(state, id, value) {
                if id == CREATE_BASE {
                    if let Some(dialog) = &mut state.rule_tile.create { dialog.error = Some(error); }
                } else if let Some(draft) = draft_mut(state) { draft.error = Some(error); }
            }
        }
        return true;
    }
    if name == CREATE_BASE {
        if !read_only(state) && state.rule_tile.create.as_ref().is_some_and(|dialog| dialog.variant) { open(state, name); }
        return true;
    }
    let slot_action = [CHOOSE, LOCATE, CLEAR, PREVIEW].into_iter().find_map(|prefix| Some((prefix, Slot::parse(name.strip_prefix(prefix)?)?)));
    if slot_action.is_none() && !matches!(name, CHANGE_BASE | LOCATE_BASE | CONFIRM_BASE | CANCEL_BASE | APPLY | REVERT) { return false; }
    if !is_selected(state) || read_only(state) { return true; }
    state.focus_panel = FocusPanel::Inspector;
    state.rule_tile.variant.focus = Some(name.into());
    if state.rule_tile.variant.pending_base.is_some() && !matches!(name, CONFIRM_BASE | CANCEL_BASE) { return true; }
    if let Some((action, slot)) = slot_action {
        match action {
            PREVIEW => {
                state.rule_tile.variant.slot = slot;
                state.rule_tile.variant.preview_reveal.set(true);
                state.rule_tile.variant.reveal.set(true);
            }
            CHOOSE if current_slot(state, slot) => { state.rule_tile.variant.slot = slot; open(state, name); }
            CLEAR => { state.rule_tile.variant.slot = slot; set_override(state, slot, None); }
            LOCATE => if let Some(path) = locate_override(state, slot) { crate::tile_palette::ping_path(state, path); },
            _ => {}
        }
        return true;
    }
    match name {
        CHANGE_BASE if draft(state).is_some() => open(state, name),
        LOCATE_BASE => {
            if let Some(path) = draft(state).and_then(|draft| base(state, &draft.author.base).ok()).map(|source| source.path) {
                crate::tile_palette::ping_path(state, path);
            }
        }
        CONFIRM_BASE => confirm_base(state),
        CANCEL_BASE => finish_confirm(state),
        APPLY => apply(state, app),
        REVERT => revert(state),
        _ => {}
    }
    true
}

fn pick(state: &mut EditorState, id: &str, value: &str) -> Result<(), String> {
    if matches!(id, CREATE_BASE | CHANGE_BASE) {
        let guid = value.parse().map_err(|_| "Invalid Base Rule Tile identity")?;
        let source = TileAssetIndex::scan(&state.project_root).and_then(|index| {
            index.resolve_rule_tile(guid, "").map(|resolved| resolved.source.relative.clone())
        }).map_err(|err| err.to_string())?;
        let reference = RuleTileBaseRef { guid, path: source };
        if id == CREATE_BASE {
            if let Some(dialog) = state.rule_tile.create.as_mut().filter(|dialog| dialog.variant) { dialog.base = Some(reference); dialog.error = None; }
        } else if is_selected(state) && draft(state).is_some_and(|draft| draft.author.base.guid != guid) {
            state.rule_tile.variant.pending_base = Some(reference);
            focus(state, CONFIRM_BASE);
        }
        return Ok(());
    }
    let slot = id.strip_prefix(CHOOSE).and_then(Slot::parse).ok_or("Invalid override slot")?;
    if !is_selected(state) || state.rule_tile.variant.pending_base.is_some() { return Ok(()); }
    if let Some(rule_id) = slot.rule_id() {
        let reference = &draft(state).ok_or("Select a Rule Tile Variant")?.author.base;
        let tiles = TileAssetIndex::scan(&state.project_root).map_err(|err| err.to_string())?;
        let base = tiles.resolve_rule_tile(reference.guid, &reference.path).map_err(|err| err.to_string())?;
        if !base.source.asset.rules.iter().any(|rule| rule.id == rule_id) { return Err(format!("Rule ID {rule_id} is unavailable")); }
    }
    let (guid, slice) = value.split_once('~').ok_or("Select a Sprite slice")?;
    let key = SpriteKey { guid: guid.parse().map_err(|_| "Invalid Sprite identity")?, slice_id: slice.parse().map_err(|_| "Invalid Sprite slice")? };
    let sprites = SpriteAssetIndex::scan(&state.project_root).map_err(|err| err.to_string())?;
    let reference = RuleTileSpriteRef { rule_id: slot.rule_id(), rule_index: None, sprite: key, sprite_path: "" };
    let resolved = reference.resolve(&sprites).map_err(|err| err.to_string())?;
    set_override(state, slot, Some(RuleTileOverrideSprite::new(key, &resolved.source.relative)));
    Ok(())
}

fn confirm_base(state: &mut EditorState) {
    let Some(next) = state.rule_tile.variant.pending_base.take() else { return; };
    let result = TileAssetIndex::scan(&state.project_root).and_then(|index| {
        index.resolve_rule_tile(next.guid, &next.path).map(|resolved| resolved.source.relative.clone())
    });
    match result {
        Ok(path) => {
            modify(state, |asset| {
                if asset.base.guid != next.guid { asset.base = RuleTileBaseRef { guid: next.guid, path }; asset.rule_overrides.clear(); }
            });
            state.rule_tile.variant.slot = Slot::Default;
        }
        Err(error) => if let Some(draft) = draft_mut(state) { draft.error = Some(error.to_string()); },
    }
    finish_confirm(state);
}

fn finish_confirm(state: &mut EditorState) {
    state.rule_tile.variant.pending_base = None;
    focus(state, CHANGE_BASE);
}

fn focus(state: &mut EditorState, id: &str) {
    state.rule_tile.variant.focus = Some(id.into());
    state.rule_tile.variant.reveal.set(true);
}

pub(crate) fn key(code: KeyCode, ctrl: bool, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    if !is_selected(state) || state.focus_panel != FocusPanel::Inspector || state.tile_brush.captured() { return false; }
    if read_only(state) {
        clear_input(state);
        return ctrl && matches!(code, KeyCode::KeyZ | KeyCode::KeyY);
    }
    if code == KeyCode::Escape && state.rule_tile.variant.pending_base.is_some() { finish_confirm(state); return true; }
    if ctrl && matches!(code, KeyCode::KeyZ | KeyCode::KeyY) {
        if state.rule_tile.variant.pending_base.is_none() { history(state, app, code == KeyCode::KeyY || shift); }
        return true;
    }
    if state.open_menu != OpenMenu::None || ctrl { return false; }
    let order = state.rule_tile.variant.focus_order.borrow();
    if order.is_empty() { return false; }
    let current = state.rule_tile.variant.focus.as_ref().and_then(|id| order.iter().position(|entry| entry == id));
    let next = match code {
        KeyCode::Tab => current.map_or(if shift { order.len() - 1 } else { 0 }, |i| if shift { (i + order.len() - 1) % order.len() } else { (i + 1) % order.len() }),
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
            let Some(id) = current.map(|i| order[i].clone()) else { return false; };
            drop(order);
            return command(&id, state, app);
        }
        _ => return false,
    };
    let id = order[next].clone();
    drop(order);
    focus(state, &id);
    true
}

pub(crate) fn picker_key(code: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
    if !picker_open(state) { return false; }
    let create = state.canvas_picker.as_deref() == Some(CREATE_BASE);
    if read_only(state) || matches!(code, KeyCode::Escape | KeyCode::Tab) {
        state.close_menus();
        if create && !read_only(state) { state.focused_input = FocusedInput::RuleTileCreateName; }
        else { state.rule_tile.variant.reveal.set(true); }
        return true;
    }
    let ui = &mut state.rule_tile.variant;
    match code {
        KeyCode::ArrowDown | KeyCode::ArrowUp => {
            let count = ui.picker_rows.get();
            let max = ui.picker_max.get();
            let offset = state.canvas_picker_page.min(max);
            if count != 0 {
                let cursor = ui.picker_cursor.map_or(offset, |index| index.saturating_add_signed(if code == KeyCode::ArrowDown { 1 } else { -1 })).min(max + count - 1);
                ui.picker_cursor = Some(cursor);
                state.canvas_picker_page = offset.clamp(cursor.saturating_sub(count - 1), cursor);
            }
        }
        KeyCode::Enter | KeyCode::NumpadEnter => {
            if let Some((key, _)) = ui.picker_cursor.and_then(|index| ui.picker_items.get(index)) {
                let id = state.canvas_picker.as_deref().unwrap_or("");
                command(&format!("CanvasPick_{id}_{key}"), state, app);
            }
        }
        _ => {}
    }
    true
}

fn picker_items(state: &EditorState, id: &str) -> Vec<(String, String)> {
    if matches!(id, CREATE_BASE | CHANGE_BASE) {
        crate::tile_palette::with_tile_assets(state, |index| index.iter_rule_tiles().map(|base| (base.meta.guid.to_string(), base.relative.clone())).collect()).unwrap_or_default()
    } else {
        crate::inspector_2d_actions::sprite_choices(state).into_iter().filter_map(|(index, slice_id, label)| {
            let (key, _, _) = crate::rule_tile_actions::sprite(state, &state.asset_index[index].path, slice_id)?;
            Some((format!("{}~{}", key.guid, slice_id), label))
        }).collect()
    }
}

pub(crate) fn visible_entries(state: &EditorState, client: [f32; 2]) -> Vec<MenuEntry> {
    let Some(id) = state.canvas_picker.as_deref().filter(|_| !read_only(state)) else { return Vec::new(); };
    let ui = &state.rule_tile.variant;
    let rows = &ui.picker_items;
    let count = (((client[1] - 42.0) / 25.0).floor().max(1.0) as usize).min(rows.len());
    let max = rows.len().saturating_sub(count);
    ui.picker_max.set(max);
    ui.picker_rows.set(count);
    let offset = state.canvas_picker_page.min(max);
    if rows.is_empty() { return vec![item_ex("RuleTileVariantPickerEmpty", None, "No matching assets", "", false, false)]; }
    rows.iter().enumerate().skip(offset).take(count).map(|(index, (key, label))| {
        let name = format!("CanvasPick_{id}_{key}");
        item_ex(name, None, label.as_str(), "", true, ui.picker_cursor == Some(index))
    }).collect()
}

pub(crate) fn scroll_picker(state: &mut EditorState, step: isize) {
    let max = state.rule_tile.variant.picker_max.get();
    state.canvas_picker_page = state.canvas_picker_page.min(max).saturating_add_signed(step).min(max);
    state.rule_tile.variant.picker_cursor = None;
}

pub(crate) fn wheel(tree: &UiTree, state: &mut EditorState, cursor: [f32; 2], lines: f32) -> bool {
    if !picker_open(state) || crate::controls_ctx::region_at(tree, cursor[0], cursor[1], &["ActivePopoverMenu"]).is_none() { return false; }
    if !read_only(state) { scroll_picker(state, (-lines * 3.0).round() as isize); }
    true
}
