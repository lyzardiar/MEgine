use super::{super::*, choices, apply_choice};
use crate::state::{FocusPanel, FocusedInput, OpenMenu};
use winit::keyboard::KeyCode;

const OPTION: &str = "CanvasPick_SkinSwap_";
const PREV: &str = "CanvasPick_SkinSwapPrevious";
const NEXT: &str = "CanvasPick_SkinSwapNext";

pub(super) struct Choice {
    pub label: String,
    pub reason: Option<String>,
    pub selected: bool,
    pub value: super::Value,
}

pub(super) fn open(state: &mut EditorState, app: &App, anchor: &str, entity: Entity) {
    if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(anchor) {
        state.close_menus();
        return;
    }
    let options = choices(state, app, anchor, entity);
    if options.is_empty() { return; }
    state.close_menus();
    state.open_menu = OpenMenu::CanvasPicker;
    state.canvas_picker = Some(anchor.to_owned());
    state.skin2d.swap.active = options.iter().position(|choice| choice.selected).unwrap_or(0);
    state.skin2d.swap.owner = Some(entity);
}

pub(crate) fn is_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().is_some_and(super::is_picker)
}

pub(crate) fn keep_picker(state: &EditorState, name: &str) -> bool {
    is_open(state) && (state.canvas_picker.as_deref() == Some(name) || name.starts_with(OPTION) || matches!(name, PREV | NEXT))
}

pub(crate) fn wheel(state: &mut EditorState, app: &App, tree: &UiTree, cursor: [f32; 2], delta: f32) -> bool {
    if !is_open(state) || crate::controls_ctx::region_at(tree, cursor[0], cursor[1], &["ActivePopoverMenu"]).is_none() { return false; }
    if delta != 0.0 { move_active(state, app, if delta > 0.0 { -1 } else { 1 }); }
    true
}

fn confirm(state: &mut EditorState, app: &mut App, index: usize) {
    let Some(entity) = state.skin2d.swap.owner.filter(|owner| Some(*owner) == state.inspected_entity()) else { state.close_menus(); return; };
    let Some(anchor) = state.canvas_picker.as_deref() else { return; };
    let Some(choice) = choices(state, app, anchor, entity).into_iter().nth(index) else { return; };
    state.focus_panel = FocusPanel::Inspector;
    state.canvas_controls.focus = Some(anchor.to_owned());
    if choice.reason.is_some() {
        state.skin2d.swap.active = index;
        return;
    }
    state.close_menus();
    apply_choice(state, app, entity, choice.value);
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !is_open(state) { return false; }
    if let Some(index) = name.strip_prefix(OPTION).and_then(|value| value.parse().ok()) {
        confirm(state, app, index);
        return true;
    }
    if name == PREV || name == NEXT {
        state.focus_panel = FocusPanel::Inspector;
        state.canvas_controls.focus = state.canvas_picker.clone();
        move_active(state, app, if name == PREV { -1 } else { 1 });
        return true;
    }
    false
}

fn count(state: &EditorState, app: &App) -> usize {
    state.canvas_picker.as_deref().zip(state.skin2d.swap.owner).map_or(0, |(anchor, owner)| choices(state, app, anchor, owner).len())
}

fn move_active(state: &mut EditorState, app: &App, delta: isize) {
    let count = count(state, app);
    if count != 0 { state.skin2d.swap.active = (state.skin2d.swap.active as isize + delta).rem_euclid(count as isize) as usize; }
}

pub(crate) fn key(code: KeyCode, reverse: bool, state: &mut EditorState, app: &mut App) -> bool {
    if is_open(state) {
        match code {
            KeyCode::ArrowDown => move_active(state, app, 1),
            KeyCode::ArrowUp => move_active(state, app, -1),
            KeyCode::Home => state.skin2d.swap.active = 0,
            KeyCode::End => state.skin2d.swap.active = count(state, app).saturating_sub(1),
            KeyCode::Enter | KeyCode::NumpadEnter => confirm(state, app, state.skin2d.swap.active),
            KeyCode::Escape => { state.close_menus(); super::cancel_draft(state); }
            KeyCode::Tab => { state.close_menus(); crate::inspector_2d_actions::tab_field(state, app, reverse); }
            _ => {}
        }
        return true;
    }
    if state.focus_panel != FocusPanel::Inspector || state.focused_input != FocusedInput::None || state.open_menu != OpenMenu::None { return false; }
    if code == KeyCode::Escape && super::cancel_draft(state) { return true; }
    if !matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) { return false; }
    let Some(id) = state.canvas_controls.focus.clone().filter(|id| super::tab_control(id)) else { return false; };
    crate::control_actions::handle_unity_command(&id, state, app, None)
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &App, win: [f32; 2]) {
    use crate::workspace::find_rect;
    let Some(anchor) = state.canvas_picker.as_deref() else { return; };
    let Some(owner) = state.skin2d.swap.owner.filter(|owner| Some(*owner) == state.inspected_entity()) else { return; };
    let Some(rect) = find_rect(tree, anchor) else { return; };
    let options = choices(state, app, anchor, owner);
    if options.is_empty() { return; }
    let active = state.skin2d.swap.active.min(options.len() - 1);
    let width = rect.width.max(176.0).min((win[0] - 12.0).max(1.0));
    let start = active.saturating_sub(1);
    let end = (active + 2).min(options.len());
    let panel = column(tree, root, "ActivePopoverMenu", width, 3.0);
    let style = tree.get(panel).unwrap().style;
    tree.set_style(panel, UiStyle { absolute_pos: Some([0.0, 0.0]), pad: Some([6.0; 4]), fill_color: pk::POPOVER,
        popup: true, border_width: 1.0, border_color: pk::INPUT_BORDER, corner_radius: 4.0, ..style });
    let inner = (width - 12.0).max(1.0);
    for (index, item) in options.iter().enumerate().take(end).skip(start) {
        let id = format!("{OPTION}{index}");
        let color = if item.reason.is_some() { pk::MUTED } else { pk::TEXT };
        let line = if item.selected { format!("✓ {}", item.label) } else { item.label.clone() };
        let option = if item.reason.is_none() {
            let node = tree.spawn(&id, WidgetKind::Button { label: String::new(), hovered: state.hovered == id, pressed: false }, UiStyle { width: Some(inner), direction: FlexDir::Column, ..Default::default() });
            tree.add_child(panel, node);
            node
        } else { column(tree, panel, &id, inner, 1.0) };
        let style = tree.get(option).unwrap().style;
        if index == active || state.hovered == id {
            tree.set_style(option, UiStyle { border_width: 1.0, border_color: pk::HI, ..style });
        }
        wrapped(tree, option, &format!("{id}::label"), &line, color, inner - 4.0);
        if let Some(reason) = &item.reason {
            wrapped(tree, option, &format!("{id}::reason"), &format!("Unavailable · {reason}"), pk::ERR, inner - 4.0);
        }
    }
    if options.len() > end - start {
        let buttons = row(tree, panel, "SkinSwap::browse", inner);
        action(tree, state, buttons, PREV, "↑ Previous", pk::TEXT, (inner - 4.0) / 2.0);
        action(tree, state, buttons, NEXT, "↓ Next", pk::TEXT, (inner - 4.0) / 2.0);
    }
    tree.compute_layout(win[0], win[1]);
    let h = tree.get(panel).unwrap().computed_rect.height;
    let below = rect.y + rect.height + 2.0;
    let y = if below + h <= win[1] - 4.0 { below } else { (rect.y - h - 2.0).max(4.0) };
    let x = rect.x.min(win[0] - width - 6.0).max(4.0);
    let style = tree.get(panel).unwrap().style;
    tree.set_style(panel, UiStyle { absolute_pos: Some([x, y]), ..style });
}
