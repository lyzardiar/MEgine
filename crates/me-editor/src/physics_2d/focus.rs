//! Keyboard traversal of the Physics Inspector and scene gravity form.

use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu, SettingsCategory};
use crate::theme_ext::pk;
use crate::workspace::find_rect;
use me_app::App;
use me_ui::{UiRect, UiStyle, UiTree};
use winit::keyboard::KeyCode;

pub(super) type TabOrder = (UiRect, Vec<(String, UiRect)>);

pub(crate) fn register(tree: &mut UiTree, app: &App, state: &EditorState) {
    let mut order = state.physics_ui.keyboard_order.borrow_mut();
    order.1.clear();
    let settings = settings_focus(state);
    if !settings && (state.active_modal != ActiveModal::None
        || !state.inspected_entity().is_some_and(|e| super::has_physics(&app.world, e))) { return; }
    let Some(bounds) = find_rect(tree, if settings { "SettingsPane" } else { "InspectorBody" }) else { return };
    order.0 = bounds;
    let mut highlight = None;
    for (id, node) in tree.iter() {
        let name = node.name.as_str();
        if name.contains("::") { continue; }
        let eligible = if settings {
            name.starts_with("CanvasEdit_P2_Gravity_") || matches!(name, "P2ResetEarth" | "P2ZeroGravity")
        } else {
            let button = matches!(node.kind, me_ui::WidgetKind::Button { .. });
            if node.style.hit_test_transparent { continue; }
            let read_only = matches!(node.kind, me_ui::WidgetKind::Panel) && (name.starts_with("CanvasEdit_Rect") || name == crate::canvas_layout_actions::aspect::FIELD);
            name == "InspLayerPick" || name.starts_with("CanvasEdit_") && !read_only || button && super::composite::is_control(name) || (button && super::joints::is_joint_control(name) && !name.starts_with("P2Fold") && !name.ends_with("Menu")) || button
                && (name == crate::canvas_layout_actions::aspect::PICK || crate::inspector_canvas_control_actions::is_field(name) || crate::inspector_canvas_control_actions::is_check(name) || crate::inspector_standard_control_actions::is_scrollbar_control(name)) || matches!(name,
                "P2FoldBody" | "P2FoldCollider" | "P2FoldSurface" | "P2BodyEnabled" | "P2ColliderEnabled" | "P2BodyMenu" | "P2ColliderMenu"
                | "P2BodyKind" | super::interpolation::PICK | "P2Shape" | "P2EditVertices" | "P2Direction" | "P2Lock" | "P2Ccd" | "P2Sleep" | "P2Trigger" | "P2Mask")
        };
        if !eligible { continue; }
        order.1.push((node.name.clone(), node.computed_rect));
        if state.physics_ui.keyboard_target.as_deref() == Some(name) {
            highlight = Some((id, node.style));
        }
    }
    order.1.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
    crate::inspector_standard_control_actions::order_scrollbar_header(&mut order.1, |(id, _)| id);
    if let Some((id, style)) = highlight {
        tree.set_style(id, UiStyle { border_color: pk::PINK, border_width: 1.0, ..style });
    }
}

fn settings_focus(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::Physics
}

pub(crate) fn navigate(key: KeyCode, reverse: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.open_menu != OpenMenu::None || (state.focus_panel != FocusPanel::Inspector && !settings_focus(state))
        || !matches!(state.focused_input, FocusedInput::None | FocusedInput::InspectorCanvas) { return false; }
    if !settings_focus(state) && crate::inspector_canvas_control_actions::inspector_key(key, reverse, state, app) { return true; }
    if key == KeyCode::Tab {
        let is_check = crate::inspector_canvas_control_actions::is_check;
        let numeric = state.numeric_field.as_ref().map(|field| if crate::inspector_canvas_control_actions::is_field(field) { field.clone() } else { format!("CanvasEdit_{field}") });
        let current = numeric.as_deref().or(state.canvas_controls.focus.as_deref()).or(state.physics_ui.keyboard_target.as_deref());
        let (name, offset) = {
            let order = state.physics_ui.keyboard_order.borrow();
            let (bounds, fields) = &*order;
            let count = fields.len();
            if count == 0 { return false; }
            let index = match current.and_then(|current| fields.iter().position(|(name, _)| name == current)) {
                Some(i) if reverse => (i + count - 1) % count,
                Some(i) => (i + 1) % count,
                None if reverse => count - 1,
                None => 0,
            };
            let (name, next) = &fields[index];
            let offset = if next.y < bounds.y { next.y - bounds.y } else { (next.y + next.height - bounds.y - bounds.height).max(0.0) };
            (name.clone(), offset)
        };
        if state.focused_input == FocusedInput::InspectorCanvas && !super::same_draft_group(state, &name) {
            if !crate::canvas_layout_actions::aspect::cancel_ratio(state) && !crate::inspector_canvas_control_actions::cancel_softness_draft(state) {
                crate::inspector_2d_actions::commit_field(state, app);
            }
            if state.focused_input == FocusedInput::InspectorCanvas { return true; }
        }
        let scroll = if settings_focus(state) { &mut state.physics_ui.settings_scroll } else { &mut state.insp_scroll };
        *scroll = (*scroll + offset).max(0.0);
        state.canvas_controls.focus = (is_check(&name) || name == crate::canvas_layout_actions::aspect::PICK || crate::inspector_standard_control_actions::is_scrollbar_control(&name)).then_some(name.clone());
        state.physics_ui.keyboard_target = Some(name.clone());
        if !super::begin_field(&name, state, app) && (name.starts_with("CanvasEdit_") || crate::inspector_canvas_control_actions::is_field(&name)) {
            crate::inspector_2d_actions::handle_command(&name, state, app);
        }
        return true;
    }
    if state.focused_input == FocusedInput::None && let Some(name) = state.physics_ui.keyboard_target.clone()
        && (matches!(key, KeyCode::Enter | KeyCode::Space) || key == KeyCode::NumpadEnter && name == super::interpolation::PICK) {
        let target_exists = state.physics_ui.keyboard_order.borrow().1.iter().any(|(target, _)| *target == name);
        if target_exists { return super::popup_press(&name, state, app) || super::handle_command(&name, state, app); }
    }
    false
}
