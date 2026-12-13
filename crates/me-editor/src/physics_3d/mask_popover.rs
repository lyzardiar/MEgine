use super::{actions, layer_label, raw_layer};
use crate::kit;
use crate::state::{EditorState, FocusPanel, OpenMenu};
use crate::theme_ext::pk;
use crate::workspace::find_rect;
use me_app::App;
use me_ecs::Entity;
use me_physics::Collider3D;
use me_scene::{SceneName, SceneOp};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

const ROW: f32 = 24.0;
const PANEL: &str = "Popover_Col3dCollisionMask";
const LAYER_PANEL: &str = "Popover_Phys3dEntityLayer";
const LIST: &str = "Phys3dLayerList";
const BACKDROP: &str = "Phys3dLayerBackdrop";
const ALL: &str = "Btn_Mask3dAll";
const NONE: &str = "Btn_Mask3dNone";
const INVERT: &str = "Btn_Mask3dInvert";
const CANCEL: &str = "Btn_Mask3dCancel";
const APPLY: &str = "Btn_Mask3dApply";
const BUTTONS: [&str; 5] = [ALL, NONE, INVERT, CANCEL, APPLY];

pub(super) struct Popup { entity: Entity, mask: Option<u32>, scroll: f32, focus: u8, list_height: f32 }

pub(super) fn summary(mask: u32) -> String {
    match mask {
        u32::MAX => "Everything".into(), 0 => "Nothing".into(),
        mask if mask.is_power_of_two() => layer_label(mask.trailing_zeros() as u8),
        mask => format!("{} Layers (0x{mask:08X})", mask.count_ones()),
    }
}

fn acceptance(app: &App, source: Entity) -> [(usize, usize); 32] {
    let mut results = [(0, 0); 32];
    let source_bit = 1u32 << raw_layer(&app.world, source).min(31);
    let Some(mut query) = app.world.try_query::<(Entity, &Collider3D)>() else { return results; };
    for (entity, col) in query.iter(&app.world) {
        if entity == source || !col.enabled { continue; }
        let result = &mut results[usize::from(raw_layer(&app.world, entity).min(31))];
        if col.collision_mask & source_bit == 0 { result.0 += 1; } else { result.1 += 1; }
    }
    results
}

pub(super) fn conflicts(app: &App, source: Entity, mask: u32) -> impl Iterator<Item = u8> + use<> {
    acceptance(app, source).into_iter().enumerate().filter_map(move |(layer, (reject, mutual))| {
        (reject > 0 && mutual == 0 && mask & (1u32 << layer) != 0).then_some(layer as u8)
    })
}

fn reveal(popup: &mut Popup) {
    if popup.focus >= 32 { return; }
    let top = f32::from(popup.focus) * ROW;
    popup.scroll = popup.scroll.clamp((top + ROW - popup.list_height).max(0.0), top);
}

fn dismiss(state: &mut EditorState) {
    state.physics_3d_ui.popup = None;
    state.close_menus();
}

pub(crate) fn press(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if super::joints::picker_press(name, state, app) { return true; }
    if matches!(name, "Col3dMaskBtn" | "InspLayerBtn") {
        if state.open_menu == OpenMenu::Physics3dLayers { dismiss(state); return true; }
        let Some(entity) = state.inspected_entity() else { return true; };
        if state.is_playing { return true; }
        let mask = if name == "Col3dMaskBtn" {
            let Some(col) = app.world.get::<Collider3D>(entity).filter(|col| col.enabled) else { return true; };
            Some(col.collision_mask)
        } else { None };
        let focus = raw_layer(&app.world, entity).min(31);
        state.physics_3d_ui.popup = Some(Popup { entity, mask, scroll: f32::from(focus.saturating_sub(3)) * ROW, focus, list_height: 96.0 });
        state.open_menu = OpenMenu::Physics3dLayers;
        state.focus_panel = FocusPanel::Inspector;
        state.physics_3d_ui.keyboard_target = Some(name.into());
        return true;
    }
    if state.open_menu != OpenMenu::Physics3dLayers { return false; }
    let inspected = state.inspected_entity();
    let Some(popup) = state.physics_3d_ui.popup.as_mut() else { dismiss(state); return true; };
    let entity = popup.entity;
    if state.is_playing || inspected != Some(entity) { dismiss(state); return true; }
    if let Some(index) = name.strip_prefix("Mask3dRow_").or_else(|| name.strip_prefix("Layer3dRow_")).and_then(|i| i.parse::<u8>().ok()).filter(|&i| i < 32) {
        popup.focus = index;
        if let Some(mask) = popup.mask.as_mut() { *mask ^= 1u32 << index; }
        else {
            dismiss(state);
            super::set_layer(state, app, entity, index);
        }
        return true;
    }
    let Some(mask) = popup.mask.as_mut() else {
        if !matches!(name, PANEL | LAYER_PANEL | LIST) { dismiss(state); }
        return true;
    };
    match name {
        ALL => { *mask = u32::MAX; popup.focus = 32; }
        NONE => { *mask = 0; popup.focus = 33; }
        INVERT => { *mask = !*mask; popup.focus = 34; }
        APPLY => {
            let mask = *mask;
            dismiss(state);
            if app.world.get::<Collider3D>(entity).is_some_and(|col| col.enabled && col.collision_mask != mask) {
                actions::commit(state, app, "Set Physics 3D Collision Mask", SceneOp::SetCollisionMasks3D { updates: vec![(entity.to_bits(), mask)] });
            }
        }
        PANEL | LAYER_PANEL | LIST => {}
        _ => dismiss(state),
    }
    true
}

pub(crate) fn key(code: KeyCode, reverse: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.open_menu != OpenMenu::Physics3dLayers { return false; }
    let Some(popup) = state.physics_3d_ui.popup.as_mut() else { dismiss(state); return true; };
    let is_mask = popup.mask.is_some();
    match code {
        KeyCode::Escape => dismiss(state),
        KeyCode::ArrowUp => { popup.focus = popup.focus.min(31).saturating_sub(1); reveal(popup); }
        KeyCode::ArrowDown => { popup.focus = popup.focus.saturating_add(1).min(31); reveal(popup); }
        KeyCode::Tab => {
            let index = match popup.focus { 32..=34 => popup.focus - 32, 35..=36 => popup.focus, layer if is_mask => layer + 3, layer => layer };
            let count = if is_mask { 37 } else { 32 };
            let next = (index + if reverse { count - 1 } else { 1 }) % count;
            popup.focus = match next { 0..=2 if is_mask => next + 32, 3..=34 if is_mask => next - 3, _ => next };
            reveal(popup);
        }
        KeyCode::Enter if is_mask => { press(APPLY, state, app); }
        KeyCode::Space | KeyCode::Enter => {
            let id = if popup.focus < 32 { format!("{}{}", if is_mask { "Mask3dRow_" } else { "Layer3dRow_" }, popup.focus) } else { BUTTONS[usize::from(popup.focus - 32)].into() };
            press(&id, state, app);
        }
        _ => {}
    }
    true
}

pub(crate) fn scroll(state: &mut EditorState, tree: &UiTree, at: [f32; 2], lines: f32) -> bool {
    if state.open_menu != OpenMenu::Physics3dLayers { return false; }
    if let Some(popup) = state.physics_3d_ui.popup.as_mut()
        && let Some(bounds) = find_rect(tree, LIST).filter(|bounds| bounds.contains(at[0], at[1])) {
        popup.list_height = bounds.height;
        popup.scroll = (popup.scroll - lines * ROW).clamp(0.0, (32.0 * ROW - bounds.height).max(0.0));
    }
    true
}

fn text(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4], size: f32) {
    let label = kit::text_grow(tree, id, value, size, color, FontKind::Sans);
    tree.add_child(parent, label);
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &App, window: [f32; 2]) {
    if super::joints::picking(state) { super::joints::attach_picker(tree, root, state, app, window); return; }
    let Some(popup) = state.physics_3d_ui.popup.as_ref() else { return; };
    if state.is_playing || state.inspected_entity() != Some(popup.entity) { return; }
    let is_mask = popup.mask.is_some();
    let id = if is_mask { PANEL } else { LAYER_PANEL };
    let anchor = find_rect(tree, if is_mask { "Col3dMaskBtn" } else { "InspLayerBtn" }).unwrap_or_default();
    let width = window[0].min(if is_mask { 382.0 } else { 242.0 });
    let padding = 6.0;
    let overhead = if is_mask { 122.0 } else { 36.0 };
    let list_height = (window[1] - overhead).clamp(ROW, 240.0);
    let height = (overhead + list_height).min(window[1]);
    let [x, y] = position(anchor, window, width, height);
    let backdrop = tree.spawn(BACKDROP, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        absolute_pos: Some([0.0, 0.0]), width: Some(window[0]), height: Some(window[1]), popup: true, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(root, backdrop);
    let panel = tree.spawn(id, WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(width), height: Some(height), popup: true, direction: FlexDir::Column, gap: 4.0,
        padding, fill_color: pk::POPOVER, border_color: pk::FLOAT_BORDER, border_width: 1.0, corner_radius: 4.0, ..Default::default()
    });
    let layer = raw_layer(&app.world, popup.entity).min(31);
    let entity_name = app.world.get::<SceneName>(popup.entity).map_or("Selected object", |name| name.0.as_str());
    let title = if is_mask { format!("Collision Mask · {entity_name} → {}", crate::state::tag_layers::layer_label(state, layer)) } else { "Entity Layer".into() };
    let header = kit::text(tree, format!("{id}::title"), &title, 11.5, pk::HI, FontKind::SansSemibold, Some(width - 12.0));
    tree.add_child(panel, header);
    if is_mask {
        let hint = kit::text(tree, format!("{id}::and"), "Both colliders must include each other's layer (AND rule)", 10.5, pk::TEXT, FontKind::Sans, Some(width - 12.0));
        tree.add_child(panel, hint);
        buttons(tree, panel, state, popup.focus, &[(ALL, "Everything", 32), (NONE, "Nothing", 33), (INVERT, "Invert", 34)]);
        let line = kit::hline(tree, format!("{id}::top"));
        tree.add_child(panel, line);
    }
    let list = tree.spawn(LIST, WidgetKind::Panel, UiStyle { height: Some(list_height), flex_shrink: 0.0, clip_children: true, corner_radius: 0.0, fill_color: pk::INPUT, ..Default::default() });
    let accepted = is_mask.then(|| acceptance(app, popup.entity));
    let scroll = popup.scroll.clamp(0.0, 32.0 * ROW - list_height);
    let start = (scroll / ROW).floor() as usize;
    for index in start..(start + (list_height / ROW).ceil() as usize + 1).min(32) {
        let row_id = format!("{}{index}", if is_mask { "Mask3dRow_" } else { "Layer3dRow_" });
        let selected = popup.mask.map_or(index == usize::from(layer), |mask| mask & (1u32 << index) != 0);
        let focused = usize::from(popup.focus) == index;
        let row = tree.spawn(&row_id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            absolute_pos: Some([0.0, index as f32 * ROW - scroll]), width: Some(width - padding * 2.0), height: Some(ROW), direction: FlexDir::Row,
            gap: 6.0, padding: 4.0, align_items: Some(Align::Center), corner_radius: 0.0, border_width: if focused { 1.0 } else { 0.0 }, border_color: pk::PINK,
            fill_color: if state.hovered == row_id { pk::HOVER } else { pk::CLEAR }, ..Default::default()
        });
        let check = tree.spawn(format!("{row_id}::box"), WidgetKind::Panel, UiStyle {
            width: Some(13.0), height: Some(13.0), flex_shrink: 0.0, corner_radius: 0.0, border_width: 1.0,
            border_color: if selected { pk::PINK } else { pk::INPUT_BORDER }, fill_color: if selected { pk::PINK } else { pk::INPUT },
            align_items: Some(Align::Center), justify: Some(Align::Center), ..Default::default()
        });
        if selected {
            let icon = kit::icon(tree, format!("{row_id}::check"), me_ui::icons::lucide::CHECK, 10.0, pk::WHITE);
            tree.add_child(check, icon);
        }
        tree.add_child(row, check);
        text(tree, row, &format!("{row_id}::name"), &crate::state::tag_layers::layer_label(state, index as u8), pk::TEXT, 11.0);
        if let Some(accepted) = &accepted {
            let (reject, mutual) = accepted[index];
            let (label, color) = if selected && reject > 0 && mutual == 0 {
                (format!("⚠ One-way (L{index} rejects L{layer})"), [0.99, 0.73, 0.31, 1.0])
            } else if selected && mutual > 0 { (format!("✓ Mutual with {mutual}"), super::SOLID) }
            else if index == usize::from(layer) { ("Self layer".into(), pk::MUTED) }
            else { (String::new(), pk::MUTED) };
            if !label.is_empty() && width >= 240.0 {
                let status = kit::text(tree, format!("{row_id}::status"), &label, 10.0, color, FontKind::Sans, None);
                tree.add_child(row, status);
            }
        }
        tree.add_child(list, row);
    }
    tree.add_child(panel, list);
    if is_mask {
        let line = kit::hline(tree, format!("{id}::bottom"));
        tree.add_child(panel, line);
        buttons(tree, panel, state, popup.focus, &[(CANCEL, "Cancel", 35), (APPLY, "Apply", 36)]);
    }
    tree.add_child(root, panel);
}

fn position(anchor: UiRect, window: [f32; 2], width: f32, height: f32) -> [f32; 2] {
    let preferred_y = if anchor.y + anchor.height + height <= window[1] { anchor.y + anchor.height } else { anchor.y - height };
    [anchor.x.clamp(0.0, (window[0] - width).max(0.0)), preferred_y.clamp(0.0, (window[1] - height).max(0.0))]
}

fn buttons(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, focus: u8, entries: &[(&str, &str, u8)]) {
    let row = kit::row(tree, format!("{}::actions", entries[0].0), 24.0, 5.0, [0.0; 2]);
    for &(id, title, index) in entries {
        let button = kit::text_btn(tree, state, id, None, title, false, 24.0, true, focus == index, pk::TEXT);
        let style = tree.get(button).unwrap().style;
        let border_color = if focus == index { pk::PINK } else { style.border_color };
        tree.set_style(button, UiStyle { border_color, flex_grow: 1.0, width: Some(0.0), ..style });
        tree.add_child(row, button);
    }
    tree.add_child(parent, row);
}
