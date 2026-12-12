//! UiMask authoring commands and single-transaction cutoff gestures.

use super::inspector_ui_mask_diag as diag;
use crate::{canvas_ops::{edit_components, edit_op, order_key}, menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, ParentEntity, World};
use me_scene::{CanvasEdit as Edit, RectMask2D, RectTransform, SceneOp, TransactionBatch, UiImage, UiMask};
use me_ui::UiRect;
use std::{path::PathBuf, time::{Duration, Instant}};

// The bundled Lucide font maps scan to U+E256.
pub(crate) const SCAN: char = '\u{e256}';
pub(crate) const FOLD: &str = "Fold_UiMask";
pub(crate) const MENU: &str = "CompMenu_UiMask";
pub(crate) const ADD: &str = "Add2D_UiMask";
pub(crate) const SLIDER: &str = "UiMaskCutoffSlider";
pub(crate) const FIELD: &str = "UiMaskAlphaCutoff";
pub(crate) const NUMBER: &str = "CanvasEdit_UiMaskAlphaCutoff";
const PICK: &str = "UiMaskSpritePicker";
const RELINK: &str = "Btn_UiMaskRelinkSlice";

pub(crate) fn editable(state: &EditorState, entity: Entity) -> bool { !state.is_playing && !state.locked_entities.contains(&entity.to_bits()) }

pub(crate) fn add_entry(world: &World, owner: Option<Entity>, enabled: bool) -> MenuEntry {
    let reason = add_reason(world, owner);
    item_ex(ADD, Some(SCAN), "Mask", reason, enabled && reason.is_empty(), false)
}

fn add_reason(world: &World, owner: Option<Entity>) -> &'static str {
    let Some(entity) = owner else { return "Select a GameObject"; };
    if world.get::<UiMask>(entity).is_some() { return "Already added"; }
    if world.get::<me_scene::UiRawImage>(entity).is_some() { return "Mask requires Image and conflicts with Raw Image"; }
    ""
}

fn same(a: UiMask, b: UiMask) -> bool {
    (a.enabled, a.show_mask_graphic, a.alpha_cutoff.to_bits()) == (b.enabled, b.show_mask_graphic, b.alpha_cutoff.to_bits())
}

fn commit(state: &mut EditorState, app: &mut App, entity: Entity, value: Option<UiMask>, label: &str) {
    if !editable(state, entity) { return; }
    let before = app.world.get::<UiMask>(entity).copied();
    if before.zip(value).is_some_and(|(a, b)| same(a, b)) || before.is_none() && value.is_none() { return; }
    edit_components(state, app, entity, label, [Edit::UiMask(value)]);
}

pub(crate) fn parse_cutoff(text: &str) -> Option<f32> {
    let value = text.trim().parse::<f32>().ok()?;
    (0.0..=1.0).contains(&value).then_some(if value == 0.0 { 0.0 } else { value })
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, entity: Entity, field: &str) -> bool {
    if field != FIELD { return false; }
    if state.canvas_controls.mask_number_owner.take() != Some(entity) || !editable(state, entity) { return true; }
    let Some(mut mask) = app.world.get::<UiMask>(entity).copied() else { return true };
    if let Some(value) = parse_cutoff(&state.numeric_draft) {
        mask.alpha_cutoff = value;
        commit(state, app, entity, Some(mask), "Edit UI Mask Cutoff");
    } else {
        state.canvas_controls.mask_flash = Some((entity, Instant::now() + Duration::from_millis(200)));
    }
    true
}

#[derive(Clone, Copy)]
pub(crate) struct UiMaskCutoffDragSession { owner: Entity, bounds: UiRect, before: UiMask, last_bits: u32 }

impl UiMaskCutoffDragSession {
    pub(crate) fn begin(state: &EditorState, app: &App, bounds: UiRect) -> bool {
        let Some(owner) = state.inspected_entity().filter(|&e| editable(state, e)) else { return false };
        let Some(before) = app.world.get::<UiMask>(owner).copied() else { return false };
        state.canvas_controls.mask_drag.set(Some(Self { owner, bounds, before, last_bits: before.alpha_cutoff.to_bits() }));
        true
    }

    pub(crate) fn update(state: &EditorState, app: &mut App, x: f32) {
        Self::cancel_if_stale(state, app);
        let Some(mut drag) = state.canvas_controls.mask_drag.get() else { return };
        let value = (((x - drag.bounds.x) / drag.bounds.width.max(1.0)).clamp(0.0, 1.0) * 100.0).round() / 100.0;
        if let Some(mut mask) = app.world.get_mut::<UiMask>(drag.owner) { mask.alpha_cutoff = value; }
        drag.last_bits = value.to_bits();
        state.canvas_controls.mask_drag.set(Some(drag));
    }

    pub(crate) fn finish(state: &mut EditorState, app: &mut App, x: f32, save: bool) {
        if save { Self::update(state, app, x); }
        let Some(drag) = state.canvas_controls.mask_drag.get() else { return };
        let after = app.world.get::<UiMask>(drag.owner).copied();
        Self::cancel(state, app);
        if save { commit(state, app, drag.owner, after, "Edit UI Mask Cutoff"); }
    }

    pub(crate) fn cancel(state: &EditorState, app: &mut App) -> bool {
        let Some(drag) = state.canvas_controls.mask_drag.take() else { return false };
        if let Some(mut mask) = app.world.get_mut::<UiMask>(drag.owner) && mask.alpha_cutoff.to_bits() == drag.last_bits {
            mask.alpha_cutoff = drag.before.alpha_cutoff;
        }
        true
    }

    pub(crate) fn cancel_if_stale(state: &EditorState, app: &mut App) {
        if state.canvas_controls.mask_drag.get().is_some_and(|drag| state.inspected_entity() != Some(drag.owner)
            || !editable(state, drag.owner) || app.world.get::<UiMask>(drag.owner).is_none_or(|mask| mask.alpha_cutoff.to_bits() != drag.last_bits)) {
            Self::cancel(state, app);
        }
    }
}

fn open(state: &mut EditorState, picker: &str, anchor: &str, owner: Entity) {
    let controls = &mut state.canvas_controls;
    controls.mask_picker_anchor = Some(anchor.into());
    controls.mask_picker_owner = Some(owner);
    controls.mask_picker_generation = controls.mask_picker_generation.wrapping_add(1);
    state.canvas_picker = Some(picker.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
}

fn active_sprite_picker(state: &EditorState, picker: &str) -> bool {
    matches!(picker, PICK | RELINK)
        && state.open_menu == OpenMenu::CanvasPicker
        && state.canvas_picker.as_deref() == Some(picker)
        && state.canvas_controls.mask_picker_owner.is_some_and(|owner| {
            state.inspected_entity() == Some(owner) && editable(state, owner)
        })
}

fn sprite_choice(name: &str) -> Option<(&str, &str)> {
    name.strip_prefix("CanvasPick_")?.rsplit_once('_').filter(|(id, _)| matches!(*id, PICK | RELINK))
}

pub(crate) fn keep_sprite_picker(state: &EditorState, name: &str) -> bool {
    state.canvas_picker.as_deref().is_some_and(|picker| {
        active_sprite_picker(state, picker)
            && (sprite_choice(name).is_some_and(|(id, _)| id == picker)
                || matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious"))
    })
}

pub(crate) fn picker_anchor<'a>(state: &'a EditorState, picker: &str) -> Option<&'a str> {
    matches!(picker, PICK | RELINK | MENU).then(|| state.canvas_controls.mask_picker_anchor.as_deref()).flatten()
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    match picker {
        MENU => {
            let can_edit = state.inspected_entity().is_some_and(|entity| editable(state, entity));
            Some(vec![item_ex("Reset2D_UiMask", None, "Reset", "", can_edit, false),
                item_ex("Remove2D_UiMask", None, "Remove Component", "", can_edit, false)])
        }
        PICK | RELINK => {
            if !active_sprite_picker(state, picker) { return Some(Vec::new()); }
            let choices = if picker == RELINK {
                relink_choices(state, app).unwrap_or_default()
            } else {
                crate::inspector_2d_actions::sprite_choices(state)
            };
            let generation = state.canvas_controls.mask_picker_generation;
            let revision = state.asset_index_revision;
            let page = state.canvas_picker_page.min(choices.len().saturating_sub(1) / 16);
            let mut entries: Vec<_> = choices.iter().skip(page * 16).take(16).map(|(index, slice, label)| {
                item(format!("CanvasPick_{picker}_{generation}.{revision}.{index}-{slice}"), None, label, "")
            }).collect();
            if (page + 1) * 16 < choices.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
            if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            Some(entries)
        }
        _ => None,
    }
}

fn relink_choices(state: &EditorState, app: &App) -> Option<Vec<(usize, u32, String)>> {
    let image = app.world.get::<UiImage>(state.inspected_entity()?)?;
    let path = crate::canvas_preview::resolve_sprite_source(state, image.sprite_guid, &image.sprite_path)?;
    let (index, entry) = state.asset_index.iter().enumerate().find(|(_, entry)| !entry.is_dir && entry.path == path)?;
    // The bound source is authoritative for repair even if its Project slice cache is empty.
    let meta = crate::canvas_preview::asset_meta(&path)?;
    if meta.sprite.mode != me_asset::SpriteMode::Multiple { return None; }
    let (width, height) = image::image_dimensions(&path).ok()?;
    Some(meta.sprite.slices.iter().filter(|slice| slice.id != 0 && meta.sprite.region([width, height], slice.id).is_ok())
        .map(|slice| (index, slice.id, format!("{} / {} #{}", entry.name, slice.name, slice.id))).collect())
}

fn bind(state: &mut EditorState, app: &mut App, owner: Entity, path: PathBuf, slice: u32, slice_only: bool) {
    let Some(mut image) = app.world.get::<UiImage>(owner).cloned() else { return };
    let relative = state.rel_path(&path);
    let Ok(meta) = me_asset::AssetMeta::load_or_create(&path, &relative, me_asset::ImporterKind::Sprite) else { return };
    if meta.importer != me_asset::ImporterKind::Sprite { return; }
    let Ok((w, h)) = image::image_dimensions(&path) else { return };
    if meta.sprite.region([w, h], slice).is_err() { return; }
    if slice_only {
        if crate::canvas_preview::resolve_sprite_source(state, image.sprite_guid, &image.sprite_path).as_ref() != Some(&path) || image.sprite_slice_id == slice { return; }
        image.sprite_slice_id = slice;
    } else {
        if image.sprite_guid == Some(meta.guid) && image.sprite_path == relative && image.sprite_slice_id == slice { return; }
        (image.sprite_guid, image.sprite_path, image.sprite_slice_id) = (Some(meta.guid), relative, slice);
    }
    edit_components(state, app, owner, "Bind Mask Sprite", [Edit::Image(Some(image))]);
}

fn locate(state: &mut EditorState, path: PathBuf, slice: u32) {
    if let Some(parent) = path.parent() {
        state.open_folder(parent.to_owned());
        state.selected_asset = Some(path);
        state.project_sprite_slice = slice;
        state.focus_panel = FocusPanel::Project;
    }
}

fn select(state: &mut EditorState, app: &mut App, entity: Entity) {
    for parent in diag::parents(app, entity) { state.collapsed_nodes.remove(&parent.to_bits()); }
    state.collapsed_nodes.remove(&u64::MAX);
    state.hierarchy_search.clear();
    state.select_entity(Some(entity), app);
    state.script_ui.reveal_hierarchy.set(Some(entity));
    state.focus_panel = FocusPanel::Hierarchy;
}

fn convert(state: &mut EditorState, app: &mut App, entity: Entity, mask: UiMask) {
    let rect = RectMask2D { enabled: true, ..app.world.get::<RectMask2D>(entity).copied().unwrap_or_default() };
    let mut edits = vec![Edit::UiMask(None), Edit::RectMask2D(Some(rect))];
    if !mask.show_mask_graphic && let Some(mut image) = app.world.get::<UiImage>(entity).cloned() {
        image.color[3] = 0.0;
        edits.push(Edit::Image(Some(image)));
    }
    edit_components(state, app, entity, "Convert to RectMask2D", edits);
}

fn lift(state: &mut EditorState, app: &mut App, entity: Entity, eighth: Entity) {
    let Some(parent) = app.world.get::<ParentEntity>(eighth).map(|p| p.0) else { return };
    let Some(mut rect) = app.world.get::<RectTransform>(entity).copied() else { return };
    let frame = crate::inspector_canvas_control_actions::frame(app);
    let (Some(node), Some(eighth_node)) = (frame.node(entity), frame.node(eighth)) else { return };
    let Some(inverse) = eighth_node.plane_from_parent.try_inverse() else { return };
    let transform = inverse * node.plane_from_local;
    let pivot_in_parent = transform.transform_point2(Vec2::ZERO);
    let axis = transform.transform_vector2(Vec2::X);
    if !pivot_in_parent.is_finite() || !axis.is_finite() { return; }
    let parent_rect = eighth_node.parent_local_rect;
    let anchor_min = Vec2::from_array(rect.anchor_min);
    let anchor_size = (Vec2::from_array(rect.anchor_max).max(anchor_min) - anchor_min) * parent_rect.size();
    rect.size_delta = (node.local_rect.size() - anchor_size).to_array();
    rect.anchored_position = (pivot_in_parent - Vec2::from_array(parent_rect.min) - anchor_min * parent_rect.size() - Vec2::from_array(rect.pivot) * anchor_size).to_array();
    rect.rotation_degrees = axis.y.atan2(axis.x).to_degrees();
    let mut siblings: Vec<_> = app.world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id())
        .filter(|&e| e != entity && app.world.get::<ParentEntity>(e).is_some_and(|p| p.0 == parent)).collect();
    siblings.sort_by_key(|&e| order_key(&app.world, e));
    let Some(index) = siblings.iter().position(|&e| e == eighth) else { return };
    siblings.insert(index + 1, entity);
    let mut ops = vec![SceneOp::SetParent { entity_bits: entity.to_bits(), parent_bits: Some(parent.to_bits()) }, edit_op(entity, Edit::Rect(Some(rect)))];
    ops.extend(siblings.into_iter().enumerate().filter(|(i, e)| order_key(&app.world, *e).0 != *i as u32)
        .map(|(i, e)| edit_op(e, Edit::Sibling(Some(i as u32)))));
    if state.commit_tx(app, TransactionBatch { label: "Lift Above Mask #8".into(), ops }).is_some() { state.collapsed_nodes.remove(&parent.to_bits()); }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let mask_pick = sprite_choice(name);
    if !matches!(name, ADD | MENU | NUMBER | "Reset2D_UiMask" | "Remove2D_UiMask" | "Chk_UiMaskEnabled" | "Chk_UiMaskShowGraphic")
        && !name.starts_with("Btn_UiMask") && mask_pick.is_none() { return false; }
    let owner = if name == ADD && state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    let Some(entity) = owner else { return true };
    if name == ADD {
        if add_reason(&app.world, Some(entity)).is_empty() { commit(state, app, entity, Some(UiMask::default()), "Add Mask"); }
        return true;
    }
    let Some(mut mask) = app.world.get::<UiMask>(entity).copied() else { return true };
    let image = app.world.get::<UiImage>(entity).cloned();
    if name == "Btn_UiMaskRevealUiImage" {
        state.canvas_fields_folded.remove("Fold_UiImage");
        state.canvas_controls.mask_reveal_image.set(Some(entity));
        state.hovered = "Fold_UiImage".into();
        return true;
    }
    if matches!(name, "Btn_UiMaskLocateSprite" | "Btn_UiMaskLocateBrokenSource") {
        if let Some(image) = image {
            if let Some(path) = crate::canvas_preview::resolve_sprite_source(state, image.sprite_guid, &image.sprite_path) {
                locate(state, path, image.sprite_slice_id);
            } else if let Some(folder) = state.project_root.join(image.sprite_path).parent().filter(|path| path.starts_with(&state.assets_root) && path.is_dir()) {
                state.open_folder(folder.to_owned());
                state.focus_panel = FocusPanel::Project;
            }
        }
        return true;
    }
    if let Some(level) = name.strip_prefix("Btn_UiMaskSelectAncestor_").and_then(|s| s.parse::<usize>().ok()).and_then(|i| i.checked_sub(1)) {
        if let Some(&parent) = diag::status(state, app, entity, mask).ancestors.get(level) { select(state, app, parent); }
        return true;
    }
    if name == "Btn_UiMaskSelectSingularAncestor" {
        if let Some(diag::Gate::Singular(owner)) = diag::status(state, app, entity, mask).gate { select(state, app, owner); }
        return true;
    }
    if !editable(state, entity) { return true; }
    if let Some((picker, value)) = mask_pick {
        let Some((generation, value)) = value.split_once('.') else { return true };
        let Some((revision, value)) = value.split_once('.') else { return true };
        if !active_sprite_picker(state, picker)
            || generation.parse::<u64>().ok() != Some(state.canvas_controls.mask_picker_generation)
            || revision.parse::<u64>().ok() != Some(state.asset_index_revision)
        {
            return true;
        }
        if let Some((index, slice)) = value.split_once('-').and_then(|(i, s)| Some((i.parse::<usize>().ok()?, s.parse::<u32>().ok()?)))
            && let Some(path) = state.asset_index.get(index).map(|entry| entry.path.clone()) {
            bind(state, app, entity, path, slice, picker == RELINK);
        }
        state.close_menus();
        return true;
    }
    match name {
        MENU => open(state, MENU, MENU, entity),
        NUMBER => {
            if state.numeric_field.as_deref() != Some(FIELD) {
                state.canvas_controls.mask_number_owner.set(Some(entity));
                state.focused_input = FocusedInput::InspectorCanvas;
                state.focus_panel = FocusPanel::Inspector;
                state.numeric_field = Some(FIELD.into());
                state.numeric_draft = format!("{:.2}", mask.alpha_cutoff);
                state.canvas_replace_draft = true;
            }
        }
        "Reset2D_UiMask" => { state.close_menus(); commit(state, app, entity, Some(UiMask::default()), "Reset Mask"); }
        "Remove2D_UiMask" => { state.close_menus(); commit(state, app, entity, None, "Remove Mask"); }
        "Chk_UiMaskEnabled" => { mask.enabled = !mask.enabled; commit(state, app, entity, Some(mask), "Toggle Mask"); }
        "Chk_UiMaskShowGraphic" => { mask.show_mask_graphic = !mask.show_mask_graphic; commit(state, app, entity, Some(mask), "Show Mask Graphic"); }
        "Btn_UiMaskNormalizeCutoff" => { mask.alpha_cutoff = UiMask::default().alpha_cutoff; commit(state, app, entity, Some(mask), "Normalize Mask Cutoff"); }
        "Btn_UiMaskAddUiImage" | "Btn_UiMaskAddAndPickSprite" => {
            if image.is_none() && app.world.get::<me_scene::UiRawImage>(entity).is_some() { return true; }
            if image.is_none() { edit_components(state, app, entity, "Add UI Image", [Edit::Image(Some(UiImage::default()))]); }
            if name == "Btn_UiMaskAddAndPickSprite" && app.world.get::<UiImage>(entity).is_some() { open(state, PICK, "Btn_UiMaskPickSprite", entity); }
        }
        "Btn_UiMaskOpenSpritePicker" | "Btn_UiMaskPickSprite" | "Btn_UiMaskRelinkSprite" => open(state, PICK, name, entity),
        RELINK => open(state, RELINK, RELINK, entity),
        "Btn_UiMaskUseFullRect0" => {
            if let Some(image) = image && let Some(path) = crate::canvas_preview::resolve_sprite_source(state, image.sprite_guid, &image.sprite_path) {
                bind(state, app, entity, path, 0, true);
            }
        }
        "Btn_UiMaskConvertToRectMask" => convert(state, app, entity, mask),
        "Btn_UiMaskLiftAboveParentMask" => {
            let status = diag::status(state, app, entity, mask);
            if status.gate == Some(diag::Gate::Depth) && let Some(&eighth) = status.ancestors.last() && app.world.get::<me_scene::UiCanvas>(eighth).is_none() { lift(state, app, entity, eighth); }
        }
        "Btn_UiMaskFixZeroSize" | "Btn_UiMaskResetStretchOffsets" => {
            if let Some(mut rect) = app.world.get::<RectTransform>(entity).copied() {
                if name == "Btn_UiMaskResetStretchOffsets" { rect.size_delta = [0.0; 2]; rect.anchored_position = [0.0; 2]; }
                else { rect.anchor_max = rect.anchor_min; rect.size_delta = [100.0; 2]; }
                edit_components(state, app, entity, "Restore Mask Area", [Edit::Rect(Some(rect))]);
            }
        }
        "Btn_UiMaskFixSingularScale" => {
            let mut ops = Vec::new();
            if let Some(tr) = app.world.get::<LocalTransform>(entity).copied() {
                let scale = tr.scale.map(|s| if s.is_finite() && s.abs() > f32::EPSILON { s } else { 1.0 });
                if scale != tr.scale { ops.push(SceneOp::SetTransform { entity_bits: entity.to_bits(), translation: tr.translation, rotation: tr.rotation, scale }); }
            }
            if let Some(mut rect) = app.world.get::<RectTransform>(entity).copied() {
                let before = rect;
                fn finite_pair(value: [f32; 2], fallback: [f32; 2]) -> [f32; 2] {
                    std::array::from_fn(|axis| if value[axis].is_finite() { value[axis] } else { fallback[axis] })
                }
                let default = RectTransform::default();
                rect.anchor_min = finite_pair(rect.anchor_min, default.anchor_min);
                rect.anchor_max = finite_pair(rect.anchor_max, default.anchor_max);
                rect.pivot = finite_pair(rect.pivot, default.pivot);
                rect.anchored_position = finite_pair(rect.anchored_position, default.anchored_position);
                rect.size_delta = finite_pair(rect.size_delta, default.size_delta);
                if !rect.rotation_degrees.is_finite() { rect.rotation_degrees = 0.0; }
                if before != rect { ops.push(edit_op(entity, Edit::Rect(Some(rect)))); }
            }
            if !ops.is_empty() { state.commit_tx(app, TransactionBatch { label: "Restore Mask Transform".into(), ops }); }
        }
        "Btn_UiMaskLocateAtlas" | "Btn_UiMaskRebuildAtlas" => {
            let guid = diag::atlas_fallback(state, image.as_ref()).map(|(guid, _)| guid);
            if let Some(path) = state.asset_index.iter().filter(|entry| crate::sprite_atlas_ui::is_atlas(&entry.path))
                .find(|entry| crate::canvas_preview::asset_meta(&entry.path).is_some_and(|meta| Some(meta.guid) == guid)).map(|entry| entry.path.clone()) {
                locate(state, path, 0);
                if name == "Btn_UiMaskRebuildAtlas" { crate::sprite_atlas_ui::handle_command("SpriteAtlasPackBtn", state); }
            }
        }
        _ => return false,
    }
    true
}
