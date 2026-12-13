//! Atomic 32-layer collision-mask selection.

use super::{MASK, layers};
use crate::{kit, state::{EditorState, OpenMenu}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_ecs::Entity;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

pub(crate) const PANEL: &str = "Particle2DLayerPopup";
const LIST: &str = "P2ColLayerList";
const ALL: &str = "P2ColPopupAll";
const NOTHING: &str = "P2ColPopupNothing";
const CANCEL: &str = "P2ColPopupCancel";
const APPLY: &str = "P2ColPopupApply";
const ACTIONS: [&str; 4] = [ALL, NOTHING, CANCEL, APPLY];
const ROW: f32 = 24.0;

pub(in crate::inspector_particle_2d) struct Draft {
    entity: Entity,
    before: u32,
    mask: u32,
    focus: u8,
    scroll: f32,
}

pub(super) fn summary(mask: u32) -> String {
    match mask {
        0 => "Nothing".into(),
        u32::MAX => "Everything".into(),
        value if value.is_power_of_two() => crate::physics_2d::layer_label(value.trailing_zeros() as u8),
        value => format!("{} layers", value.count_ones()),
    }
}

pub(super) fn open(state: &mut EditorState, app: &App, mask: u32) {
    let Some(entity) = state.inspected_entity() else { return; };
    if state.is_playing || app.world.get::<me_vfx::ParticleSystem2D>(entity).is_none() { return; }
    let focus = mask.trailing_zeros().min(31) as u8 * u8::from(mask != 0);
    state.close_menus();
    state.open_menu = OpenMenu::ParticleCollisionLayers;
    state.particle_inspector.collision.popup = Some(Draft { entity, before: mask, mask, focus, scroll: f32::from(focus.saturating_sub(3)) * ROW });
}

pub(crate) fn changed(state: &EditorState) -> bool {
    state.particle_inspector.collision.popup.as_ref().is_some_and(|draft| draft.mask != draft.before)
}

pub(crate) fn dismiss(state: &mut EditorState) {
    if state.particle_inspector.collision.popup.take().is_some() {
        state.particle_inspector.focus = Some(MASK.into());
    }
    if state.open_menu == OpenMenu::ParticleCollisionLayers { state.open_menu = OpenMenu::None; }
}

pub(crate) fn press(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.open_menu != OpenMenu::ParticleCollisionLayers { return false; }
    let inspected = state.inspected_entity();
    let Some(draft) = state.particle_inspector.collision.popup.as_mut() else { return false; };
    if state.is_playing || inspected != Some(draft.entity) { dismiss(state); return true; }
    if let Some(layer) = name.strip_prefix("P2ColPopupLayer_").and_then(|value| value.parse::<u8>().ok()).filter(|&layer| layer < 32) {
        draft.mask ^= 1u32 << layer;
        draft.focus = layer;
        return true;
    }
    match name {
        ALL => { draft.mask = u32::MAX; draft.focus = 32; }
        NOTHING => { draft.mask = 0; draft.focus = 33; }
        CANCEL | MASK => dismiss(state),
        APPLY => {
            let mask = draft.mask;
            dismiss(state);
            super::super::change(state, app, "Edit Particle Collision Mask", |value| value.collision.collides_with = mask);
        }
        PANEL | LIST => {}
        _ => { dismiss(state); return false; }
    }
    true
}

pub(crate) fn key(code: KeyCode, backwards: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.open_menu != OpenMenu::ParticleCollisionLayers { return false; }
    let Some(draft) = state.particle_inspector.collision.popup.as_mut() else { return false; };
    match code {
        KeyCode::Escape => dismiss(state),
        KeyCode::ArrowUp => draft.focus = draft.focus.min(31).saturating_sub(1),
        KeyCode::ArrowDown => draft.focus = (draft.focus + 1).min(31),
        KeyCode::Tab => draft.focus = (draft.focus + if backwards { 35 } else { 1 }) % 36,
        KeyCode::Space | KeyCode::Enter => {
            let action = ACTIONS.get(draft.focus.saturating_sub(32) as usize).filter(|_| draft.focus >= 32)
                .map_or_else(|| format!("P2ColPopupLayer_{}", draft.focus), |action| (*action).into());
            return press(&action, state, app);
        }
        _ => return false,
    }
    if let Some(draft) = &mut state.particle_inspector.collision.popup && draft.focus < 32 {
        let top = f32::from(draft.focus) * ROW;
        draft.scroll = draft.scroll.clamp((top - 3.0 * ROW).max(0.0), top);
    }
    true
}

pub(crate) fn scroll(state: &mut EditorState, tree: &UiTree, cursor: [f32; 2], delta: f32) -> bool {
    if state.open_menu != OpenMenu::ParticleCollisionLayers { return false; }
    let Some(rect) = find_rect(tree, PANEL).filter(|rect| rect.contains(cursor[0], cursor[1])) else { return false; };
    if let Some(draft) = &mut state.particle_inspector.collision.popup {
        let height = find_rect(tree, LIST).map_or(rect.height, |list| list.height);
        draft.scroll = (draft.scroll - delta * ROW).clamp(0.0, (32.0 * ROW - height).max(0.0));
    }
    true
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &App, window: [f32; 2]) {
    let Some(draft) = state.particle_inspector.collision.popup.as_ref().filter(|draft| state.inspected_entity() == Some(draft.entity) && !state.is_playing) else { return; };
    let Some(anchor) = find_rect(tree, MASK) else { return; };
    let width = (window[0] - 8.0).clamp(1.0, 242.0);
    let list_height = (window[1] - 144.0).clamp(4.0 * ROW, 240.0);
    let panel = crate::physics_2d::popup::popup_panel(tree, PANEL, anchor, window, width, list_height + 132.0);
    for (id, text) in [("title", "Particle Collides With (32 Layers)"), ("info", "Solid Collider 2D & Tilemap Collider 2D only"), ("summary", &format!("Triggers ignored · {}", summary(draft.mask)))] {
        let node = kit::text(tree, format!("{PANEL}::{id}"), text, 11.0, pk::TEXT, FontKind::Sans, None);
        tree.add_child(panel, node);
    }
    buttons(tree, panel, state, draft.focus, 32, [(ALL, "Everything"), (NOTHING, "Nothing")]);
    let list = tree.spawn(LIST, WidgetKind::Panel, UiStyle {
        height: Some(list_height), flex_shrink: 0.0, clip_children: true, corner_radius: 0.0, fill_color: pk::INPUT, ..Default::default()
    });
    let counts = layers(state, app).unwrap_or_default();
    let scroll = draft.scroll.clamp(0.0, (32.0 * ROW - list_height).max(0.0));
    let first = (scroll / ROW).floor() as u8;
    let visible = (list_height / ROW).ceil() as u8 + 1;
    for layer in first..first.saturating_add(visible).min(32) {
        let id = format!("P2ColPopupLayer_{layer}");
        let text = format!("{} · {} solid", crate::physics_2d::layer_label(layer), counts.solid_by_layer[layer as usize]);
        let checked = (draft.mask & (1u32 << layer) != 0).then_some(me_ui::icons::lucide::CHECK);
        let row = kit::text_btn(tree, state, &id, checked, &text, false, ROW, false, draft.focus == layer, pk::TEXT);
        let style = tree.get(row).unwrap().style;
        tree.set_style(row, UiStyle { absolute_pos: Some([0.0, f32::from(layer) * ROW - scroll]), width: Some((width - 12.0).max(1.0)), ..style });
        tree.add_child(list, row);
    }
    tree.add_child(panel, list);
    buttons(tree, panel, state, draft.focus, 34, [(CANCEL, "Cancel"), (APPLY, "Apply")]);
    tree.add_child(root, panel);
}

fn buttons(tree: &mut UiTree, panel: UiNodeId, state: &EditorState, focus: u8, first: u8, entries: [(&str, &str); 2]) {
    let row = kit::row(tree, format!("{}::actions", entries[0].0), 24.0, 4.0, [0.0; 2]);
    for (i, (id, label)) in entries.into_iter().enumerate() {
        let btn = kit::text_btn(tree, state, id, None, label, false, 24.0, true, focus == first + i as u8, pk::TEXT);
        tree.add_child(row, btn);
    }
    tree.add_child(panel, row);
}
