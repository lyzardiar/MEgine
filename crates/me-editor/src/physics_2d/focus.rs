//! Keyboard traversal of the Physics Inspector and scene gravity form.

use super::{area_force as area, buoyancy_effector as buoyancy, constant_force as constant, relative, surface_effector as surface};
use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu, SettingsCategory};
use crate::theme_ext::pk;
use crate::workspace::find_rect;
use me_app::App;
use me_ui::{UiNode, UiNodeId, UiRect, UiStyle, UiTree};
use std::cell::RefMut;
use winit::keyboard::KeyCode;

pub(super) type TabOrder = (UiRect, Vec<(String, UiRect)>);

pub(crate) struct FocusRegistration<'a> {
    order: RefMut<'a, TabOrder>,
    state: &'a EditorState,
    settings: bool,
    active: bool,
    area_entry: bool,
    headers: [Option<f32>; 3],
    highlight: Option<UiNodeId>,
}

impl<'a> FocusRegistration<'a> {
    pub(crate) fn new(app: &App, state: &'a EditorState) -> Self {
        let mut order = state.physics_ui.keyboard_order.borrow_mut();
        order.1.clear();
        let settings = settings_focus(state);
        let active = settings || state.active_modal == ActiveModal::None && state.inspected_entity().is_some_and(|e| super::has_physics(&app.world, e) || area_focus_active(state) || super::sprite_outline::present(&app.world, e));
        let area_entry = active && !state.is_playing && (area_focus_active(state) || state.inspected_entity().is_some_and(|e| app.world.get::<me_physics::AreaDirectionalForce2D>(e).is_some() || surface::get(&app.world, e).is_some() || constant::get(&app.world, e).is_some() || buoyancy::get(&app.world, e).is_some()));
        Self { order, state, settings, active, area_entry, headers: [None; 3], highlight: None }
    }

    pub(crate) fn visit(&mut self, id: UiNodeId, node: &UiNode) {
        if !self.active { return; }
        let name = node.name.as_str();
        if name.contains("::") { return; }
        if let Some(index) = match name {
            constant::FOLD => Some(0),
            super::one_way::FOLD => Some(1),
            relative::FOLD => Some(2),
            _ => None,
        } { self.headers[index].get_or_insert(node.computed_rect.y); }
        let eligible = if self.settings {
            name.starts_with("CanvasEdit_P2_Gravity_") || matches!(name, "P2ResetEarth" | "P2ZeroGravity")
        } else {
            let button = matches!(node.kind, me_ui::WidgetKind::Button { .. });
            if node.style.hit_test_transparent { return; }
            let read_only = matches!(node.kind, me_ui::WidgetKind::Panel) && (name.starts_with("CanvasEdit_Rect") || name == crate::canvas_layout_actions::aspect::FIELD);
            name == "InspLayerPick" || super::material::is_control(name) || name == "P2FoldTilemapSurface" || super::tile_collider::is_control(name) || area::is_control(name) || surface::is_control(name) || constant::is_control(name) || buoyancy::is_control(name) || name == area::ADD_COMPONENT && self.area_entry
                || name.starts_with("CanvasEdit_") && !read_only || button && (super::composite::is_control(name) || super::relative::is_control(name)) || (button && super::joints::is_joint_control(name) && !name.starts_with("P2Fold") && !name.ends_with("Menu")) || button
                && (name == crate::canvas_layout_actions::aspect::PICK || crate::inspector_canvas_control_actions::is_field(name) || crate::inspector_canvas_control_actions::is_check(name) || crate::inspector_standard_control_actions::is_scrollbar_control(name) || crate::inspector_canvas_sprite_swap::tab_control(name)) || matches!(name,
                "P2FoldOneWay" | "P2OneWayEnabled" | "P2OneWayMenu" | "P2OneWayConvertSolidBtn" | "P2OneWayAddBoxColBtn"
                | "P2OneWayPreset_Up" | "P2OneWayPreset_Down" | "P2OneWayPreset_Left" | "P2OneWayPreset_Right" | "Slider_P2OneWayArc"
                | "P2FoldBody" | "P2FoldCollider" | "P2FoldSurface" | "P2BodyEnabled" | "P2ColliderEnabled" | "P2BodyMenu" | "P2ColliderMenu"
                | "P2BodyKind" | super::interpolation::PICK | "P2Shape" | "P2EditVertices" | super::sprite_outline::COMMAND | "P2Direction" | "P2Lock" | "P2Ccd" | "P2Sleep" | "P2Trigger" | "P2Mask")
        };
        if !eligible { return; }
        self.order.1.push((node.name.clone(), node.computed_rect));
        if self.state.physics_ui.keyboard_target.as_deref() == Some(name) && !name.strip_prefix("CanvasEdit_").is_some_and(|field| self.state.numeric_field.as_deref() == Some(field)) {
            self.highlight = Some(id);
        }
    }

    pub(crate) fn finish(mut self, tree: &mut UiTree, inspector: Option<UiRect>, settings_pane: Option<UiRect>) {
        let bounds = if self.settings { settings_pane } else { inspector };
        let Some(bounds) = bounds.filter(|_| self.active) else { self.order.1.clear(); return; };
        self.order.0 = bounds;
        let [constant_header, one_way_header, relative_header] = self.headers;
        let top = |name: &str, rect: UiRect| match name {
            constant::ENABLE | constant::MENU => constant_header.unwrap_or(rect.y),
            "P2OneWayEnabled" | "P2OneWayMenu" => one_way_header.unwrap_or(rect.y),
            relative::ENABLE | relative::MENU => relative_header.unwrap_or(rect.y),
            _ => rect.y,
        };
        self.order.1.sort_by(|a, b| top(&a.0, a.1).total_cmp(&top(&b.0, b.1)).then(a.1.x.total_cmp(&b.1.x)));
        for (menu_name, mask, enable) in [(area::MENU, area::MASK, area::ENABLE), (buoyancy::MENU, buoyancy::MASK, buoyancy::ENABLE)] {
            if let Some(menu) = self.order.1.iter().position(|(name, _)| name == menu_name)
                && let Some(end) = self.order.1.iter().rposition(|(name, _)| name == mask || name == enable) {
                let item = self.order.1.remove(menu);
                self.order.1.insert(if menu < end { end } else { end + 1 }, item);
            }
        }
        crate::inspector_standard_control_actions::order_scrollbar_header(&mut self.order.1, |(id, _)| id);
        if let Some(id) = self.highlight {
            let style = tree.get(id).unwrap().style;
            tree.set_style(id, UiStyle { border_color: pk::PINK, border_width: 1.0, ..style });
        }
    }
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn register(tree: &mut UiTree, app: &App, state: &EditorState) {
    let mut focus = FocusRegistration::new(app, state);
    if !focus.active { return; }
    let bounds = find_rect(tree, if focus.settings { "SettingsPane" } else { "InspectorBody" });
    if bounds.is_none() { return; }
    for (id, node) in tree.iter() { focus.visit(id, node); }
    focus.finish(tree, bounds, bounds);
}

pub(crate) fn area_focus_active(state: &EditorState) -> bool {
    state.focus_panel == FocusPanel::Inspector
        && state.physics_ui.keyboard_target.as_deref().is_some_and(|id| area::is_control(id) || surface::is_control(id) || constant::is_control(id) || buoyancy::is_control(id) || id == area::ADD_COMPONENT)
}

pub(crate) fn reveal(tree: &mut UiTree, state: &EditorState) -> bool {
    let Some(target) = state.physics_ui.reveal.take() else { return false; };
    let Some((bounds, rect)) = find_rect(tree, "InspectorBody").zip(find_rect(tree, &target)) else { return false; };
    let delta = scroll_delta(bounds, rect);
    if delta == 0.0 { return false; }
    let Some((content, node)) = tree.iter().find(|(_, node)| node.name == "InspectorContent") else { return false; };
    let style = node.style;
    let scroll = (-style.absolute_pos.unwrap_or_default()[1] + delta).max(0.0);
    state.prefab_ui.reveal_scroll.set(None);
    state.script_ui.reveal_scroll.set(Some(scroll));
    tree.set_style(content, UiStyle { absolute_pos: Some([0.0, -scroll]), ..style });
    true
}

fn scroll_delta(bounds: UiRect, next: UiRect) -> f32 {
    if next.y < bounds.y { next.y - bounds.y } else { (next.y + next.height - bounds.y - bounds.height).max(0.0) }
}

pub(super) fn settings_focus(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::Physics
}

pub(crate) fn navigate(key: KeyCode, reverse: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.open_menu != OpenMenu::None || (state.focus_panel != FocusPanel::Inspector && !settings_focus(state))
        || !matches!(state.focused_input, FocusedInput::None | FocusedInput::InspectorCanvas) { return false; }
    if state.focused_input == FocusedInput::None && state.physics_ui.keyboard_target.as_deref() == Some(super::one_way::ARC_SLIDER)
        && matches!(key, KeyCode::ArrowLeft | KeyCode::ArrowRight) {
        return super::adjust_one_way_slider(if key == KeyCode::ArrowLeft { -1.0 } else { 1.0 }, state, app);
    }
    if !settings_focus(state) && crate::inspector_canvas_control_actions::inspector_key(key, reverse, state, app) { return true; }
    if key == KeyCode::Tab {
        if !settings_focus(state)
            && !area_focus_active(state)
            && !state.inspected_entity().is_some_and(|e| super::has_physics(&app.world, e))
            && state.physics_ui.keyboard_target.as_deref() != Some(super::sprite_outline::COMMAND)
            && state.canvas_controls.focus.as_deref().is_some_and(crate::insp_widgets::shared_tab_control)
        {
            return false;
        }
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
            let offset = scroll_delta(*bounds, *next);
            (name.clone(), offset)
        };
        if state.focused_input == FocusedInput::InspectorCanvas && !super::same_draft_group(state, &name) {
            if super::area_draft_active(state) {
                super::commit_field(state, app, false);
            } else if !crate::canvas_layout_actions::aspect::cancel_ratio(state) && !crate::inspector_canvas_control_actions::cancel_softness_draft(state) {
                crate::inspector_2d_actions::commit_field(state, app);
            }
            if state.focused_input == FocusedInput::InspectorCanvas { return true; }
        }
        if settings_focus(state) {
            state.physics_ui.settings_scroll = (state.physics_ui.settings_scroll + offset).max(0.0);
        } else if area_focus_active(state) || area::is_control(&name) || surface::is_control(&name) || constant::is_control(&name) || buoyancy::is_control(&name) || super::relative::is_control(&name) || name.starts_with("CanvasEdit_P2_Relative") {
            *state.physics_ui.reveal.get_mut() = Some(name.clone());
        } else {
            state.insp_scroll = (state.insp_scroll + offset).max(0.0);
        }
        state.canvas_controls.focus = (is_check(&name) || name == crate::canvas_layout_actions::aspect::PICK || crate::inspector_standard_control_actions::is_scrollbar_control(&name) || crate::inspector_canvas_sprite_swap::tab_control(&name)).then_some(name.clone());
        state.physics_ui.keyboard_target = Some(name.clone());
        if !super::begin_field(&name, state, app) && (name.starts_with("CanvasEdit_") || crate::inspector_canvas_control_actions::is_field(&name)) {
            crate::inspector_2d_actions::handle_command(&name, state, app);
        }
        return true;
    }
    if state.focused_input == FocusedInput::None && let Some(name) = state.physics_ui.keyboard_target.clone()
        && (matches!(key, KeyCode::Enter | KeyCode::Space) || key == KeyCode::NumpadEnter && (name == super::interpolation::PICK || area_focus_active(state))) {
        let target_exists = state.physics_ui.keyboard_order.borrow().1.iter().any(|(target, _)| *target == name);
        if target_exists {
            if name == area::ADD_COMPONENT && !state.is_playing {
                crate::component_search::reset(state);
                state.submenu_id = None;
                state.menu_navigation.reset();
                state.open_menu = OpenMenu::AddComponent;
                return true;
            }
            return super::popup_press(&name, state, app) || super::handle_command(&name, state, app);
        }
    }
    false
}
