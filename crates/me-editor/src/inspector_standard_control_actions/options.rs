use super::*;
use me_scene::{DROPDOWN_MAX_OPTIONS, DropdownOption, UiImage, UiText};
use std::path::Path;

pub(crate) const PAGE_SIZE: usize = 8;

pub(super) fn option_index(id: &str, prefix: &str) -> Option<usize> {
    id.strip_prefix(prefix)?.parse::<usize>().ok().filter(|&i| i < DROPDOWN_MAX_OPTIONS)
}

pub(super) fn option_text(value: &UiDropdown) -> &str {
    value.options.get(value.effective_value() as usize).map_or(value.placeholder_text.as_str(), |option| option.text.as_str())
}

fn option_sprite(value: &UiDropdown) -> (Option<me_base::AssetGuid>, &str, u32) {
    value.options.get(value.effective_value() as usize).map_or((None, "", 0), |v| (v.sprite_guid, v.sprite_path.as_str(), v.sprite_slice_id))
}

pub(super) fn caption_ops(world: &World, owner: Entity, value: &UiDropdown) -> Vec<SceneOp> {
    let old = world.get::<UiDropdown>(owner);
    let mut ops = Vec::new();
    if old.is_none_or(|v| v.caption_text != value.caption_text || option_text(v) != option_text(value))
        && let Some(target) = value.caption_text.resolve(world) && Slot::DropdownCaptionText.validate_target(world, owner, target).is_ok()
        && let Some(mut component) = world.get::<UiText>(target).cloned() && component.text != option_text(value) {
        component.text = option_text(value).into();
        ops.push(edit_op(target, Edit::Text(Some(component))));
    }
    if old.is_none_or(|v| v.caption_image != value.caption_image || option_sprite(v) != option_sprite(value))
        && let Some(target) = value.caption_image.resolve(world) && Slot::DropdownCaptionImage.validate_target(world, owner, target).is_ok()
        && let Some(mut component) = world.get::<UiImage>(target).cloned() {
        let (guid, path, slice) = option_sprite(value);
        if (component.sprite_guid, component.sprite_path.as_str(), component.sprite_slice_id) != (guid, path, slice) {
            component.sprite_guid = guid;
            component.sprite_path = path.into();
            component.sprite_slice_id = slice;
            ops.push(edit_op(target, Edit::Image(Some(component))));
        }
    }
    ops
}

pub(super) fn edit_ops(world: &World, owner: Entity, mut value: UiDropdown) -> Vec<SceneOp> {
    value.normalize_values();
    let mut ops = caption_ops(world, owner, &value);
    if world.get::<UiDropdown>(owner) != Some(&value) { ops.insert(0, edit_op(owner, Edit::Dropdown(Some(value)))); }
    ops
}

pub(crate) fn page(state: &EditorState, owner: Entity, len: usize) -> usize {
    state.standard_dropdown_page.filter(|(e, _)| *e == owner).map_or(0, |(_, page)| page).min(len.saturating_sub(1) / PAGE_SIZE)
}

pub(super) fn picker_available(world: &World, owner: Entity, id: &str) -> bool {
    world.get::<UiDropdown>(owner).is_some_and(|dropdown| if id == "Drop_DropdownValue" {
        !dropdown.options.is_empty()
    } else { option_index(id, "Pick_DropdownOptSprite_").is_some_and(|i| i < dropdown.options.len()) })
}

pub(super) fn picker_entries(state: &EditorState, world: &World, owner: Entity, id: &str) -> Option<Vec<MenuEntry>> {
    if !picker_available(world, owner, id) { return None; }
    if id == "Drop_DropdownValue" {
        let values: Vec<_> = state.inspected_entities().iter().map(|&e| world.get::<UiDropdown>(e)).collect::<Option<_>>()?;
        let count = values.iter().map(|v| v.options.len()).min()?.min(DROPDOWN_MAX_OPTIONS);
        return Some(paged(state, (0..count).map(|i| {
            let text = &values[0].options[i].text;
            let label = if values.iter().all(|v| v.options[i].text == *text) { text.as_str() } else { "—" };
            let enabled = values.iter().all(|v| v.options[i].interactable);
            let checked = values.iter().all(|v| v.effective_value() == i as i32);
            item_ex(format!("StandardCanvasPick_{id}_{i}"), None, format!("{i}  {label}"), "", enabled, checked)
        })));
    }
    Some(crate::inspector_2d_actions::sprite_picker_entries(state, id))
}

pub(super) fn handle(name: &str, state: &mut EditorState, app: &mut App, owner: Entity) -> bool {
    if !name.starts_with("Btn_Dropdown") && !name.starts_with("Chk_DropdownOptInteractable_") { return false; }
    let world = &app.world;
    let Some(mut value) = world.get::<UiDropdown>(owner).cloned() else { return false; };
    let len = value.options.len().min(DROPDOWN_MAX_OPTIONS);
    let current_page = page(state, owner, len);
    if matches!(name, "Btn_DropdownOptPrev" | "Btn_DropdownOptNext") {
        let next = if name.ends_with("Prev") { current_page.saturating_sub(1) } else { (current_page + 1).min(len.saturating_sub(1) / PAGE_SIZE) };
        state.standard_dropdown_page = Some((owner, next));
        return true;
    }
    if name == "Btn_DropdownAddOpt" {
        if len >= DROPDOWN_MAX_OPTIONS { return true; }
        value.options.push(DropdownOption { text: format!("Option {}", len + 1), ..Default::default() });
        state.standard_dropdown_page = Some((owner, len / PAGE_SIZE));
    } else if let Some(i) = option_index(name, "Chk_DropdownOptInteractable_").filter(|&i| i < len) {
        value.options[i].interactable = !value.options[i].interactable;
    } else if let Some(i) = option_index(name, "Btn_DropdownOptUp_").filter(|&i| i > 0 && i < len) {
        value.options.swap(i, i - 1);
        state.standard_dropdown_page = Some((owner, (i - 1) / PAGE_SIZE));
    } else if let Some(i) = option_index(name, "Btn_DropdownOptDown_").filter(|&i| i + 1 < len) {
        value.options.swap(i, i + 1);
        state.standard_dropdown_page = Some((owner, (i + 1) / PAGE_SIZE));
    } else if let Some(i) = option_index(name, "Btn_DropdownOptDel_").filter(|&i| i < len) {
        value.options.remove(i);
        state.standard_dropdown_page = Some((owner, current_page.min(len.saturating_sub(2) / PAGE_SIZE)));
    } else { return false; }
    let ops = edit_ops(world, owner, value);
    commit(state, app, "Edit Dropdown Options", ops);
    true
}

pub(super) fn apply_pick(state: &mut EditorState, app: &mut App, owner: Entity, id: &str, key: &str) -> bool {
    if let Some(index) = option_index(id, "Pick_DropdownOptSprite_") {
        if key == "none" { set_sprite(state, app, owner, index, (None, String::new(), 0)); }
        else {
            let (asset, slice) = key.split_once('-').unwrap_or((key, "0"));
            if let (Some(asset), Ok(slice)) = (asset.parse::<usize>().ok().and_then(|i| state.asset_index.get(i)).map(|a| a.path.clone()), slice.parse()) {
                bind_asset(state, app, owner, index, &asset, slice);
            }
        }
        return true;
    }
    if id != "Drop_DropdownValue" { return false; }
    if let Some(mut value) = app.world.get::<UiDropdown>(owner).cloned()
        && let Some(index) = key.parse::<usize>().ok().filter(|&index| index < DROPDOWN_MAX_OPTIONS && value.options.get(index).is_some_and(|opt| opt.interactable)) {
        value.value = index as i32;
        let ops = edit_ops(&app.world, owner, value);
        commit(state, app, "Change Dropdown Value", ops);
    }
    true
}

pub(crate) fn drop_sprite(state: &mut EditorState, app: &mut App, id: &str, path: &Path, key: Option<me_asset::SpriteKey>) -> bool {
    let Some(index) = option_index(id, "Pick_DropdownOptSprite_") else { return false; };
    if state.inspected_entities().len() > 1 { return true; }
    if let Some(owner) = state.inspected_entity() && picker_available(&app.world, owner, id) {
        if let Some(key) = key { set_sprite(state, app, owner, index, (Some(key.guid), state.rel_path(path), key.slice_id)); }
        else if crate::canvas_ops::image_asset(path) { bind_asset(state, app, owner, index, path, 0); }
    }
    true
}

fn bind_asset(state: &mut EditorState, app: &mut App, owner: Entity, index: usize, path: &Path, slice: u32) {
    use me_asset::{AssetMeta, ImporterKind};
    let relative = state.rel_path(path);
    match AssetMeta::load_or_create(path, &relative, ImporterKind::Sprite) {
        Ok(meta) if meta.importer == ImporterKind::Sprite && (slice == 0 || meta.sprite.slices.iter().any(|region| region.id == slice)) =>
            set_sprite(state, app, owner, index, (Some(meta.guid), relative, slice)),
        Ok(_) => state.log("ERR", format!("Invalid Sprite reference: {relative} #{slice}")),
        Err(err) => state.log("ERR", format!("Sprite metadata: {err}")),
    }
}

fn set_sprite(state: &mut EditorState, app: &mut App, owner: Entity, index: usize, reference: (Option<me_base::AssetGuid>, String, u32)) {
    if let Some(mut value) = app.world.get::<UiDropdown>(owner).cloned() && let Some(option) = value.options.get_mut(index) {
        (option.sprite_guid, option.sprite_path, option.sprite_slice_id) = reference;
        let ops = edit_ops(&app.world, owner, value);
        commit(state, app, "Change Dropdown Option Sprite", ops);
    }
}
