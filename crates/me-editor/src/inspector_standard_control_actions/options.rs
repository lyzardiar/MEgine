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

pub(crate) fn editable_options(state: &EditorState, world: &World, owner: Entity) -> Option<usize> {
    let targets = state.inspected_entities();
    if state.active_inspected_entity() != Some(owner) || targets.is_empty() || state.is_playing || state.is_paused { return None; }
    targets.iter().try_fold(DROPDOWN_MAX_OPTIONS, |len, &e| {
        if state.locked_entities.contains(&e.to_bits()) { return None; }
        Some(len.min(world.get::<UiDropdown>(e)?.options.len()))
    })
}

fn edit(state: &mut EditorState, app: &mut App, label: &str, change: impl Fn(&mut UiDropdown)) -> bool {
    let mut ops = Vec::new();
    for &e in state.inspected_entities() {
        let Some(old) = app.world.get::<UiDropdown>(e) else { return false; };
        let mut value = old.clone();
        change(&mut value);
        if &value != old { ops.extend(edit_ops(&app.world, e, value)); }
    }
    commit(state, app, label, ops)
}

pub(crate) fn set_localization(state: &mut EditorState, app: &mut App, owner: Entity, index: usize, key: &str) -> bool {
    if !editable_options(state, &app.world, owner).is_some_and(|len| index < len) { return false; }
    edit(state, app, "Set Dropdown Option Localization Key", |v| key.clone_into(&mut v.options[index].localization_key))
}

pub(super) fn handle(name: &str, state: &mut EditorState, app: &mut App, owner: Entity) -> bool {
    if !matches!(name, "Btn_DropdownAddOpt" | "Btn_DropdownOptPrev" | "Btn_DropdownOptNext")
        && !["Chk_DropdownOptInteractable_", "Btn_DropdownOptUp_", "Btn_DropdownOptDown_", "Btn_DropdownOptDel_"].iter().any(|prefix| name.starts_with(prefix)) { return false; }
    let world = &app.world;
    let Some(len) = editable_options(state, world, owner) else { return true; };
    let current = page(state, owner, len);
    let last = len.saturating_sub(1) / PAGE_SIZE;
    let label = "Edit Dropdown Options";
    let next = if name == "Btn_DropdownOptPrev" { current.saturating_sub(1) }
    else if name == "Btn_DropdownOptNext" { (current + 1).min(last) }
    else if name == "Btn_DropdownAddOpt" {
        if state.inspected_entities().iter().any(|&e| world.get::<UiDropdown>(e).unwrap().options.len() >= DROPDOWN_MAX_OPTIONS) { return true; }
        if !edit(state, app, label, |v| {
            // Insert at the end of the common prefix without changing a selected private option.
            if v.effective_value() >= len as i32 { v.value = v.effective_value() + 1; }
            v.options.insert(len, DropdownOption { text: format!("Option {}", len + 1), ..Default::default() });
        }) { return true; }
        len / PAGE_SIZE
    } else if let Some(i) = option_index(name, "Chk_DropdownOptInteractable_").filter(|&i| i < len) {
        let enable = !state.inspected_entities().iter().all(|&e| world.get::<UiDropdown>(e).unwrap().options[i].interactable);
        edit(state, app, label, |v| v.options[i].interactable = enable);
        return true;
    } else if let Some(i) = option_index(name, "Btn_DropdownOptDel_").filter(|&i| i < len) {
        if !edit(state, app, label, |v| {
            if v.effective_value() >= len as i32 { v.value = v.effective_value() - 1; }
            v.options.remove(i);
        }) { return true; }
        current.min(len.saturating_sub(2) / PAGE_SIZE)
    } else {
        let (i, j) = if let Some(i) = option_index(name, "Btn_DropdownOptUp_").filter(|&i| i > 0 && i < len) { (i, i - 1) }
            else if let Some(i) = option_index(name, "Btn_DropdownOptDown_").filter(|&i| i + 1 < len) { (i, i + 1) }
            else { return true; };
        if !edit(state, app, label, |v| v.options.swap(i, j)) { return true; }
        j / PAGE_SIZE
    };
    state.standard_dropdown_page = Some((owner, next));
    true
}

pub(super) fn apply_pick(state: &mut EditorState, app: &mut App, owner: Entity, id: &str, key: &str) -> bool {
    if let Some(index) = option_index(id, "Pick_DropdownOptSprite_") {
        if !editable_options(state, &app.world, owner).is_some_and(|len| index < len) { return true; }
        if key == "none" { set_sprite(state, app, index, (None, String::new(), 0)); }
        else {
            let (asset, slice) = key.split_once('-').unwrap_or((key, "0"));
            if let (Some(asset), Ok(slice)) = (asset.parse::<usize>().ok().and_then(|i| state.asset_index.get(i)).map(|a| a.path.clone()), slice.parse()) {
                bind_asset(state, app, index, &asset, slice);
            }
        }
        return true;
    }
    if id != "Drop_DropdownValue" { return false; }
    if let Ok(index) = key.parse::<usize>() && editable_options(state, &app.world, owner).is_some_and(|len| index < len)
        && state.inspected_entities().iter().all(|&e| app.world.get::<UiDropdown>(e).unwrap().options[index].interactable) {
        edit(state, app, "Change Dropdown Value", |v| v.value = index as i32);
    }
    true
}

pub(crate) fn drop_sprite(state: &mut EditorState, app: &mut App, id: &str, path: &Path, key: Option<me_asset::SpriteKey>) -> bool {
    let Some(index) = option_index(id, "Pick_DropdownOptSprite_") else { return false; };
    if let Some(owner) = state.active_inspected_entity() && editable_options(state, &app.world, owner).is_some_and(|len| index < len) {
        if let Some(key) = key { set_sprite(state, app, index, (Some(key.guid), state.rel_path(path), key.slice_id)); }
        else if crate::canvas_ops::image_asset(path) { bind_asset(state, app, index, path, 0); }
    }
    true
}

fn bind_asset(state: &mut EditorState, app: &mut App, index: usize, path: &Path, slice: u32) {
    use me_asset::{AssetMeta, ImporterKind};
    let relative = state.rel_path(path);
    match AssetMeta::load_or_create(path, &relative, ImporterKind::Sprite) {
        Ok(meta) if meta.importer == ImporterKind::Sprite && (slice == 0 || meta.sprite.slices.iter().any(|region| region.id == slice)) =>
            set_sprite(state, app, index, (Some(meta.guid), relative, slice)),
        Ok(_) => state.log("ERR", format!("Invalid Sprite reference: {relative} #{slice}")),
        Err(err) => state.log("ERR", format!("Sprite metadata: {err}")),
    }
}

fn set_sprite(state: &mut EditorState, app: &mut App, index: usize, reference: (Option<me_base::AssetGuid>, String, u32)) {
    edit(state, app, "Change Dropdown Option Sprite", |v| {
        let option = &mut v.options[index];
        (option.sprite_guid, option.sprite_path, option.sprite_slice_id) = reference.clone();
    });
}
