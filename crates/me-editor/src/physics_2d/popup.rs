//! Scrollable 32-layer picker and atomic collision-mask draft.

use super::{area_force, composite, composite_picker, has_physics, joints_picker, layer_label};
use crate::canvas_ops::edit_components;
use crate::kit;
use crate::state::{ActiveModal, EditorState, OpenMenu, SettingsCategory};
use crate::theme_ext::pk;
use crate::workspace::find_rect;
use me_app::App;
use me_ecs::Entity;
use me_physics::{AreaDirectionalForce2D, Collider2D, CompositeCollider2D};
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
    anchor: &'static str,
    list_height: std::cell::Cell<f32>,
}

const AREA_MENU_PANEL: &str = "P2AreaForceActions";

pub(crate) fn area_popup_panel(state: &EditorState) -> Option<&'static str> {
    if state.open_menu == OpenMenu::PhysicsLayers && state.physics_ui.popup.as_ref().is_some_and(|popup| popup.anchor == area_force::MASK) { Some("P2LayerPopup") }
    else if state.open_menu == OpenMenu::PhysicsAreaMenu { Some(AREA_MENU_PANEL) }
    else { None }
}

pub(super) fn area_popup_open(state: &EditorState) -> bool { area_popup_panel(state).is_some() }

pub(super) fn mask_label(mask: u32) -> String {
    match mask {
        0 => "Nothing".into(),
        u32::MAX => "Everything".into(),
        mask if mask.is_power_of_two() => layer_label(mask.trailing_zeros() as u8),
        mask => format!("{} layers", mask.count_ones()),
    }
}

pub(crate) fn popup_press(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == area_force::MENU {
        if !state.is_playing && let Some(entity) = state.inspected_entity().filter(|&entity| app.world.get::<AreaDirectionalForce2D>(entity).is_some()) {
            state.close_menus();
            area_force::focus(state, area_force::MENU);
            state.physics_ui.area_menu = Some((entity, false));
            state.open_menu = OpenMenu::PhysicsAreaMenu;
        }
        return true;
    }
    if state.open_menu == OpenMenu::PhysicsAreaMenu && matches!(name, AREA_MENU_PANEL | area_force::REMOVE) {
        if name == area_force::REMOVE {
            let owner = state.physics_ui.area_menu.map(|(entity, _)| entity);
            state.close_menus();
            if !state.is_playing && let Some(entity) = owner.filter(|&entity| state.inspected_entity() == Some(entity) && app.world.get::<AreaDirectionalForce2D>(entity).is_some()) {
                edit_components(state, app, entity, "Remove Area Directional Force 2D", [Edit::AreaDirectionalForce2D(None)]);
                area_force::focus(state, area_force::ADD_COMPONENT);
            }
        }
        return true;
    }
    if super::interpolation::press(name, state, app) { return true; }
    if composite_picker::press(name, state, app) { return true; }
    if joints_picker::press(name, state, app) { return true; }
    if state.open_menu == OpenMenu::PhysicsLayers && (name.starts_with("P2Popup") || matches!(name, "P2LayerPopup" | "P2LayerList")) {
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
                    let (entity, mask, anchor) = (popup.entity, popup.mask, popup.anchor);
                    state.close_menus();
                    if anchor == area_force::MASK {
                        if let (Some(mask), Some(mut force)) = (mask, app.world.get::<AreaDirectionalForce2D>(entity).copied()) && force.affected_layers != mask {
                            force.affected_layers = mask;
                            edit_components(state, app, entity, "Edit Affected Layers", [Edit::AreaDirectionalForce2D(Some(force))]);
                        }
                    } else if anchor == composite::MASK {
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
    let anchor = match name {
        "InspLayerPick" => "InspLayerPick",
        "P2Mask" => "P2Mask",
        composite::MASK => composite::MASK,
        area_force::MASK => area_force::MASK,
        _ => return false,
    };
    let Some(entity) = state.inspected_entity().filter(|&e| has_physics(&app.world, e)) else { return name != "InspLayerPick"; };
    let mask = if name == "P2Mask" {
        let Some(collider) = app.world.get::<Collider2D>(entity).filter(|c| c.enabled) else { return true; };
        Some(collider.collision_mask)
    } else if name == composite::MASK {
        let Some(group) = app.world.get::<CompositeCollider2D>(entity) else { return true; };
        Some(group.collision_mask)
    } else if name == area_force::MASK {
        let Some(force) = app.world.get::<AreaDirectionalForce2D>(entity) else { return true; };
        Some(force.affected_layers)
    } else { None };
    if state.is_playing || state.open_menu == OpenMenu::PhysicsLayers { state.close_menus(); return true; }
    let (focus, scroll) = if anchor == area_force::MASK {
        area_force::focus(state, area_force::MASK);
        (32, 0.0)
    } else {
        let layer = app.world.get::<SceneLayer>(entity).map_or(0, |l| l.0.min(31));
        (layer, f32::from(layer.saturating_sub(4)) * ROW)
    };
    state.physics_ui.popup = Some(LayerPopup { entity, mask, scroll, focus, anchor, list_height: std::cell::Cell::new(88.0) });
    state.open_menu = OpenMenu::PhysicsLayers;
    true
}

pub(crate) fn popup_key(code: KeyCode, backwards: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.open_menu == OpenMenu::PhysicsAreaMenu {
        match code {
            KeyCode::Escape => state.close_menus(),
            KeyCode::ArrowDown | KeyCode::ArrowUp | KeyCode::Tab => {
                if let Some((_, focused)) = state.physics_ui.area_menu.as_mut() { *focused = true; }
            }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space if state.physics_ui.area_menu.is_some_and(|(_, focused)| focused) => {
                return popup_press(area_force::REMOVE, state, app);
            }
            _ => {}
        }
        return true;
    }
    if super::interpolation::key(code, state, app) { return true; }
    if composite_picker::key(code, backwards, state, app) { return true; }
    if state.open_menu != OpenMenu::PhysicsLayers { return false; }
    let Some(popup) = state.physics_ui.popup.as_mut() else { return false; };
    let area = popup.anchor == area_force::MASK;
    match code {
        KeyCode::Escape if area => { state.close_menus(); return true; }
        KeyCode::ArrowDown | KeyCode::ArrowUp if area && popup.focus >= 32 => {
            popup.focus = if code == KeyCode::ArrowDown { 0 } else { 31 };
        }
        KeyCode::ArrowUp => popup.focus = popup.focus.min(31).saturating_sub(1),
        KeyCode::ArrowDown => popup.focus = (popup.focus + 1).min(31),
        KeyCode::Tab => {
            const AREA_ORDER: [u8; 36] = [32, 33, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 34, 35];
            let count = if popup.mask.is_some() { 36 } else { 32 };
            let index = if area { AREA_ORDER.iter().position(|&entry| entry == popup.focus).unwrap_or(0) } else { usize::from(popup.focus) };
            let next = (index + if backwards { count - 1 } else { 1 }) % count;
            popup.focus = if area { AREA_ORDER[next] } else { next as u8 };
        }
        KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter => {
            let command = match popup.focus {
                32 => ALL.into(), 33 => NOTHING.into(), 34 => CANCEL.into(), 35 => APPLY.into(),
                layer => format!("P2PopupLayer_{layer}"),
            };
            return popup_press(&command, state, app);
        }
        _ => return area,
    }
    if popup.focus < 32 {
        let top = f32::from(popup.focus) * ROW;
        let visible = if area { popup.list_height.get() } else { 4.0 * ROW };
        popup.scroll = if top < popup.scroll { top } else { popup.scroll.max(top + ROW - visible) };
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
    if state.open_menu == OpenMenu::PhysicsAreaMenu {
        let Some((entity, focused)) = state.physics_ui.area_menu else { return; };
        if state.is_playing || state.inspected_entity() != Some(entity) || app.world.get::<AreaDirectionalForce2D>(entity).is_none() { return; }
        let Some(anchor) = find_rect(tree, area_force::MENU) else { return; };
        let panel = popup_panel(tree, AREA_MENU_PANEL, anchor, window, 166.0_f32.min(window[0]), 34.0);
        let remove = kit::text_btn(tree, state, area_force::REMOVE, None, "Remove Component", false, 24.0, false, focused, pk::TEXT);
        tree.add_child(panel, remove);
        tree.add_child(root, panel);
        return;
    }
    if state.open_menu == OpenMenu::Composite2DPicker { return composite_picker::attach(tree, root, state, window); }
    if state.open_menu == OpenMenu::PhysicsBodies { return joints_picker::attach(tree, root, state, app, window); }
    let Some(popup) = state.physics_ui.popup.as_ref() else { return; };
    if state.inspected_entity() != Some(popup.entity) || state.is_playing { return; }
    let mask_popup = popup.mask.is_some();
    let anchor = find_rect(tree, popup.anchor).unwrap_or_default();
    let width = 242.0_f32.min(window[0]);
    let chrome = if mask_popup { 93.0 } else { 31.0 };
    let area = popup.anchor == area_force::MASK;
    let list_height = if area { (window[1] - chrome).clamp(0.0, 242.0) } else { (window[1] - 118.0).clamp(88.0, 242.0) };
    popup.list_height.set(list_height);
    let height = list_height + chrome;
    let panel = popup_panel(tree, "P2LayerPopup", anchor, window, width, height);
    let layer = app.world.get::<SceneLayer>(popup.entity).map_or(0, |l| l.0.min(31));
    let title = if area { "Affected Layers".into() } else if mask_popup { format!("Collision Mask · {}", layer_label(layer)) } else { "Layer".into() };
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
