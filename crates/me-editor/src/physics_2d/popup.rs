//! Scrollable 32-layer picker and atomic collision-mask draft.

use super::{composite, composite_picker, has_physics, joints_picker, layer_label};
use crate::canvas_ops::edit_components;
use crate::kit;
use crate::state::{ActiveModal, EditorState, OpenMenu, SettingsCategory};
use crate::theme_ext::pk;
use crate::workspace::find_rect;
use me_app::App;
use me_ecs::Entity;
use me_physics::{Collider2D, CompositeCollider2D};
use me_scene::SceneLayer;
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_ui::{FlexDir, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

pub(super) const ROW: f32 = 22.0;
const ALL: &str = "P2PopupAll";
const NOTHING: &str = "P2PopupNothing";
const CANCEL: &str = "P2PopupCancel";
const APPLY: &str = "P2PopupApply";

pub(super) struct LayerPopup {
    entity: Entity,
    mask: Option<u32>,
    scroll: f32,
    focus: u8,
    composite: bool,
}

pub(super) fn mask_label(mask: u32) -> String {
    match mask {
        0 => "Nothing".into(),
        u32::MAX => "Everything".into(),
        mask if mask.is_power_of_two() => layer_label(mask.trailing_zeros() as u8),
        mask => format!("{} layers", mask.count_ones()),
    }
}

pub(crate) fn popup_press(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if super::interpolation::press(name, state, app) { return true; }
    if composite_picker::press(name, state, app) { return true; }
    if joints_picker::press(name, state, app) { return true; }
    if state.open_menu == OpenMenu::PhysicsLayers && (name.starts_with("P2Popup") || name == "P2LayerPopup") {
        if state.is_playing { state.close_menus(); return true; }
        let inspected = state.inspected_entity();
        let Some(popup) = state.physics_ui.popup.as_mut() else { return true };
        if inspected != Some(popup.entity) { state.close_menus(); return true; }
        if let Some(layer) = name.strip_prefix("P2PopupLayer_").and_then(|n| n.parse::<u8>().ok()).filter(|&n| n < 32) {
            popup.focus = layer;
            if let Some(mask) = popup.mask.as_mut() { *mask ^= 1 << layer; }
            else {
                let entity = popup.entity;
                state.close_menus();
                if app.world.get::<SceneLayer>(entity).map_or(0, |l| l.0) != layer {
                    edit_components(state, app, entity, "Edit Physics Layer", [Edit::Layer(Some(layer))]);
                }
            }
        } else {
            match name {
                ALL => { if let Some(mask) = popup.mask.as_mut() { *mask = u32::MAX; } popup.focus = 32; }
                NOTHING => { if let Some(mask) = popup.mask.as_mut() { *mask = 0; } popup.focus = 33; }
                CANCEL => state.close_menus(),
                APPLY => {
                    let (entity, mask, composite) = (popup.entity, popup.mask, popup.composite);
                    state.close_menus();
                    if composite {
                        if let (Some(mask), Some(mut group)) = (mask, app.world.get::<CompositeCollider2D>(entity).copied()) && group.collision_mask != mask {
                            group.collision_mask = mask;
                            composite::set_group(state, app, entity, Some(group), "Edit Composite Collision Mask");
                        }
                    } else if let (Some(mask), Some(mut collider)) = (mask, app.world.get::<Collider2D>(entity).cloned()) && collider.enabled && collider.collision_mask != mask {
                        collider.collision_mask = mask;
                        edit_components(state, app, entity, "Edit Collision Mask", [Edit::Collider2D(Some(collider))]);
                    }
                }
                _ => {}
            }
        }
        return true;
    }
    if !matches!(name, "InspLayerPick" | "P2Mask" | composite::MASK) { return false; }
    let Some(entity) = state.inspected_entity().filter(|&e| has_physics(&app.world, e)) else { return name != "InspLayerPick"; };
    let mask = if name == "P2Mask" {
        let Some(collider) = app.world.get::<Collider2D>(entity).filter(|c| c.enabled) else { return true; };
        Some(collider.collision_mask)
    } else if name == composite::MASK {
        let Some(group) = app.world.get::<CompositeCollider2D>(entity) else { return true; };
        Some(group.collision_mask)
    } else { None };
    if state.is_playing || state.open_menu == OpenMenu::PhysicsLayers { state.close_menus(); return true; }
    let focus = app.world.get::<SceneLayer>(entity).map_or(0, |l| l.0.min(31));
    state.physics_ui.popup = Some(LayerPopup { entity, mask, scroll: f32::from(focus.saturating_sub(4)) * ROW, focus, composite: name == composite::MASK });
    state.open_menu = OpenMenu::PhysicsLayers;
    true
}

pub(crate) fn popup_key(code: KeyCode, backwards: bool, state: &mut EditorState, app: &mut App) -> bool {
    if super::interpolation::key(code, state, app) { return true; }
    if composite_picker::key(code, backwards, state, app) { return true; }
    if state.open_menu != OpenMenu::PhysicsLayers { return false; }
    let Some(popup) = state.physics_ui.popup.as_mut() else { return false; };
    match code {
        KeyCode::ArrowUp => popup.focus = popup.focus.min(31).saturating_sub(1),
        KeyCode::ArrowDown => popup.focus = (popup.focus + 1).min(31),
        KeyCode::Tab => {
            let count = if popup.mask.is_some() { 36 } else { 32 };
            popup.focus = (popup.focus + if backwards { count - 1 } else { 1 }) % count;
        }
        KeyCode::Space | KeyCode::Enter => {
            let command = match popup.focus {
                32 => ALL.into(), 33 => NOTHING.into(), 34 => CANCEL.into(), 35 => APPLY.into(),
                layer => format!("P2PopupLayer_{layer}"),
            };
            return popup_press(&command, state, app);
        }
        _ => return false,
    }
    if popup.focus < 32 {
        let top = f32::from(popup.focus) * ROW;
        // Reserve enough room for the focused row even at the minimum popup height.
        popup.scroll = if top < popup.scroll { top } else { popup.scroll.max(top - 3.0 * ROW) };
    }
    true
}

pub(crate) fn scroll(state: &mut EditorState, app: &mut App, tree: &UiTree, at: [f32; 2], lines: f32) -> bool {
    if composite_picker::scroll(state, tree, at, lines) { return true; }
    if joints_picker::scroll(state, app, tree, at, lines) { return true; }
    let inside = |id| find_rect(tree, id).filter(|r| r.contains(at[0], at[1]));
    if state.open_menu == OpenMenu::PhysicsLayers && inside("P2LayerPopup").is_some() {
        if let Some(popup) = state.physics_ui.popup.as_mut() && let Some(bounds) = find_rect(tree, "P2LayerList") {
            popup.scroll = (popup.scroll - lines * ROW).clamp(0.0, (32.0 * ROW - bounds.height).max(0.0));
        }
        return true;
    }
    if state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::Physics
        && let (Some(pane), Some(content)) = (inside("SettingsPane"), find_rect(tree, "SettingsPhysicsContent")) {
        state.physics_ui.settings_scroll = (state.physics_ui.settings_scroll - lines * ROW).clamp(0.0, (content.height + 24.0 - pane.height).max(0.0));
        return true;
    }
    false
}

pub(crate) fn attach_popup(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &mut App, window: [f32; 2]) {
    if state.open_menu == OpenMenu::Composite2DPicker { return composite_picker::attach(tree, root, state, window); }
    if state.open_menu == OpenMenu::PhysicsBodies { return joints_picker::attach(tree, root, state, app, window); }
    let Some(popup) = state.physics_ui.popup.as_ref() else { return; };
    if state.inspected_entity() != Some(popup.entity) || state.is_playing { return; }
    let mask_popup = popup.mask.is_some();
    let anchor = find_rect(tree, if popup.composite { composite::MASK } else if mask_popup { "P2Mask" } else { "InspLayerPick" }).unwrap_or_default();
    let width = 242.0_f32.min(window[0]);
    let list_height = (window[1] - 118.0).clamp(88.0, 242.0);
    let height = list_height + if mask_popup { 93.0 } else { 31.0 };
    let panel = popup_panel(tree, "P2LayerPopup", anchor, window, width, height);
    let layer = app.world.get::<SceneLayer>(popup.entity).map_or(0, |l| l.0.min(31));
    let title = if mask_popup { format!("Collision Mask · {}", layer_label(layer)) } else { "Layer".into() };
    let header = kit::text(tree, "P2LayerPopup::title", &title, 11.5, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(panel, header);
    if mask_popup { buttons(tree, panel, state, popup.focus, [(ALL, "Everything", 32), (NOTHING, "Nothing", 33)]); }
    let list = tree.spawn("P2LayerList", WidgetKind::Panel, UiStyle {
        height: Some(list_height), flex_shrink: 0.0, clip_children: true, corner_radius: 0.0, fill_color: pk::INPUT, ..Default::default()
    });
    let scroll = popup.scroll.clamp(0.0, 32.0 * ROW - list_height);
    let offset = (scroll / ROW).floor() as u8;
    let count = (list_height / ROW).ceil() as u8 + 1;
    for index in offset..offset.saturating_add(count).min(32) {
        let id = format!("P2PopupLayer_{index}");
        let selected = popup.mask.map_or(index == layer, |mask| mask & (1 << index) != 0);
        let button = kit::text_btn(tree, state, &id, selected.then_some(me_ui::icons::lucide::CHECK), &layer_label(index), false, ROW, false, popup.focus == index, pk::TEXT);
        tree.set_style(button, UiStyle {
            absolute_pos: Some([0.0, f32::from(index) * ROW - scroll]), width: Some((width - 12.0).max(0.0)), ..tree.get(button).unwrap().style
        });
        tree.add_child(list, button);
    }
    tree.add_child(panel, list);
    if mask_popup { buttons(tree, panel, state, popup.focus, [(CANCEL, "Cancel", 34), (APPLY, "Apply", 35)]); }
    tree.add_child(root, panel);
}

fn buttons(tree: &mut UiTree, panel: UiNodeId, state: &EditorState, focus: u8, entries: [(&str, &str, u8); 2]) {
    let row = kit::row(tree, format!("{}::actions", entries[0].0), 26.0, 6.0, [0.0; 2]);
    for (id, title, index) in entries {
        let button = kit::text_btn(tree, state, id, None, title, false, 24.0, true, focus == index, pk::TEXT);
        tree.add_child(row, button);
    }
    tree.add_child(panel, row);
}

pub(crate) fn popup_panel(tree: &mut UiTree, id: &str, anchor: UiRect, window: [f32; 2], width: f32, height: f32) -> UiNodeId {
    let x = anchor.x.clamp(0.0, (window[0] - width).max(0.0));
    let preferred_y = if anchor.y + anchor.height + height <= window[1] { anchor.y + anchor.height } else { anchor.y - height };
    let y = preferred_y.clamp(0.0, (window[1] - height).max(0.0));
    tree.spawn(id, WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(width), height: Some(height), popup: true, direction: FlexDir::Column,
        gap: 3.0, padding: 5.0, fill_color: pk::POPOVER, border_color: pk::FLOAT_BORDER, border_width: 1.0, corner_radius: 4.0, ..Default::default()
    })
}
