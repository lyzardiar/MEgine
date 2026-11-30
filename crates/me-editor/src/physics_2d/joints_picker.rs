//! Searchable connected-body picker using the physics popover layout.

use super::{joints, popup::{ROW, popup_panel}};
use crate::kit;
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use crate::workspace::find_rect;
use me_app::App;
use me_ecs::Entity;
use me_physics::{JointKind2D, RigidBody2D};
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

const PANEL: &str = "ConnectedBodyPopup";
const LIST: &str = "P2ConnectedBodyList";
const SEARCH: &str = "P2ConnectedBodySearch";
const NONE: &str = "P2ConnectedBodyNone";

pub(super) struct ConnectedBodyPopup {
    owner: Entity,
    kind: JointKind2D,
    search: String,
    focus: usize,
    scroll: f32,
    visible_height: std::cell::Cell<f32>,
}

pub(super) fn open_connected(state: &mut EditorState, owner: Entity, kind: JointKind2D) {
    state.open_menu = OpenMenu::PhysicsBodies;
    state.focus_panel = FocusPanel::Inspector;
    state.focused_input = FocusedInput::PhysicsBodySearch;
    state.physics_ui.connected_popup = Some(ConnectedBodyPopup { owner, kind, search: String::new(), focus: 0, scroll: 0.0, visible_height: 88.0.into() });
}

pub(super) fn connected_open(state: &EditorState, owner: Entity, kind: JointKind2D) -> bool {
    popup(state).is_some_and(|p| p.owner == owner && p.kind == kind)
}

fn popup(state: &EditorState) -> Option<&ConnectedBodyPopup> {
    if state.open_menu != OpenMenu::PhysicsBodies || state.is_playing { return None; }
    state.physics_ui.connected_popup.as_ref().filter(|p| state.inspected_entity() == Some(p.owner))
}

pub(crate) fn connected_search_text(state: &mut EditorState, text: &str) {
    if let Some(p) = state.physics_ui.connected_popup.as_mut() {
        p.search.push_str(text);
        p.focus = 1;
        p.scroll = 0.0;
    }
}

pub(crate) fn connected_search_key(code: KeyCode, backward: bool, ctrl: bool, state: &mut EditorState, app: &mut App) -> bool {
    let Some(popup) = popup(state) else { return false; };
    match code {
        KeyCode::Escape => { state.close_menus(); return true; }
        KeyCode::Backspace | KeyCode::KeyA if code == KeyCode::Backspace || ctrl => {
            let p = state.physics_ui.connected_popup.as_mut().unwrap();
            if ctrl { p.search.clear(); } else { p.search.pop(); }
            p.focus = usize::from(!p.search.trim().is_empty());
            p.scroll = 0.0;
            return true;
        }
        KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Tab | KeyCode::Enter if !ctrl => {}
        _ => return ctrl,
    }
    let rows = rows(app, popup);
    if code == KeyCode::Enter {
        if let Some(row) = rows.get(popup.focus) { select(state, app, row.0); }
        return true;
    }
    let p = state.physics_ui.connected_popup.as_mut().unwrap();
    let count = rows.len();
    p.focus = p.focus.min(count - 1);
    p.focus = match code {
        KeyCode::ArrowUp => p.focus.saturating_sub(1),
        KeyCode::ArrowDown => (p.focus + 1).min(count - 1),
        KeyCode::Tab if backward => (p.focus + count - 1) % count,
        _ => (p.focus + 1) % count,
    };
    let top = p.focus as f32 * ROW;
    p.scroll = p.scroll.min(top).max(top + ROW - p.visible_height.get());
    true
}

pub(super) fn press(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if popup(state).is_none() { return false; }
    if name == NONE { select(state, app, None); return true; }
    if let Some(target) = name.strip_prefix("P2ConnectedBody_").and_then(|bits| bits.parse().ok()).and_then(Entity::try_from_bits) {
        select(state, app, Some(target));
        return true;
    }
    matches!(name, PANEL | LIST | SEARCH)
}

fn select(state: &mut EditorState, app: &mut App, target: Option<Entity>) {
    if let Some(p) = popup(state) {
        let (owner, kind) = (p.owner, p.kind);
        state.close_menus();
        joints::bind(state, app, owner, kind, target);
    }
}

fn rows(app: &mut App, popup: &ConnectedBodyPopup) -> Vec<(Option<Entity>, String)> {
    let query = popup.search.trim().to_lowercase();
    let mut bodies = app.world.query_filtered::<Entity, me_ecs::With<RigidBody2D>>();
    let mut rows: Vec<_> = bodies.iter(&app.world).filter(|&entity| joints::target_allowed(&app.world, popup.owner, entity).is_ok()).filter_map(|entity| {
        let label = joints::body_label(&app.world, entity);
        label.to_lowercase().contains(&query).then_some((Some(entity), label))
    }).collect();
    rows.sort_unstable_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then(a.0.cmp(&b.0)));
    rows.insert(0, (None, "None (Unassigned)".into()));
    rows
}

pub(super) fn scroll(state: &mut EditorState, app: &mut App, tree: &UiTree, at: [f32; 2], lines: f32) -> bool {
    let Some(p) = popup(state) else { return false; };
    if !find_rect(tree, PANEL).is_some_and(|r| r.contains(at[0], at[1])) { return false; }
    let limit = (rows(app, p).len() as f32 * ROW - p.visible_height.get()).max(0.0);
    let p = state.physics_ui.connected_popup.as_mut().unwrap();
    p.scroll = (p.scroll - lines * ROW).clamp(0.0, limit);
    true
}

pub(super) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &mut App, window: [f32; 2]) {
    let Some(p) = popup(state) else { return; };
    let Some(anchor) = find_rect(tree, &joints::control(p.kind, "BodyPick")) else { return; };
    let width = window[0].min(300.0);
    let rows = rows(app, p);
    let height = (rows.len() as f32 * ROW).min((window[1] - 64.0).clamp(88.0, 242.0));
    p.visible_height.set(height);
    let panel = popup_panel(tree, PANEL, anchor, window, width, height + 37.0);
    let search = tree.spawn(SEARCH, WidgetKind::TextInput { value: p.search.clone(), placeholder: "Search RigidBody 2D".into(),
        focused: state.focused_input == FocusedInput::PhysicsBodySearch, ime_preedit: state.ime_preedit.clone() }, UiStyle {
        height: Some(24.0), flex_shrink: 0.0, fill_color: pk::INPUT, text_color: pk::HI, border_color: pk::INPUT_BORDER,
        border_width: 1.0, padding: 5.0, ..Default::default()
    });
    tree.add_child(panel, search);
    let list = tree.spawn(LIST, WidgetKind::Panel, UiStyle { height: Some(height), flex_shrink: 0.0, clip_children: true, corner_radius: 0.0,
        fill_color: pk::INPUT, ..Default::default() });
    let scroll = p.scroll.min((rows.len() as f32 * ROW - height).max(0.0));
    for (i, (entity, label)) in rows.iter().enumerate().skip((scroll / ROW).floor() as usize).take((height / ROW).ceil() as usize + 1) {
        let id = entity.map_or_else(|| NONE.into(), |e| format!("P2ConnectedBody_{}", e.to_bits()));
        let label = joints::fit_label(label, width - 44.0);
        let selected = joints::Joint::read(&app.world, p.owner, p.kind).is_some_and(|joint| {
            if let Some(e) = entity { joint.target(&app.world) == Some(*e) } else { joint.common.connected_body == me_physics::RuntimeBodyBinding::Unassigned }
        });
        let row = kit::text_btn(tree, state, &id, selected.then_some(me_ui::icons::lucide::CHECK), &label, false, ROW, false, i == p.focus, pk::TEXT);
        tree.set_style(row, UiStyle { absolute_pos: Some([0.0, i as f32 * ROW - scroll]), width: Some(width - 12.0), ..tree.get(row).unwrap().style });
        tree.add_child(list, row);
    }
    tree.add_child(panel, list);
    tree.add_child(root, panel);
}
