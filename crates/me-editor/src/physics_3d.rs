use std::cell::{RefCell, RefMut};

use me_app::App;
use me_ecs::{Entity, World};
use me_physics::{Collider3D, RigidBody3D};
use me_scene::SceneLayer;
use me_ui::{UiNode, UiNodeId, UiRect, UiTree, WidgetKind, UiStyle};
use winit::keyboard::KeyCode;

use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu, SettingsCategory};
use crate::theme_ext::pk;
use crate::workspace::find_rect;

#[path = "physics_3d/actions.rs"]
mod actions;
#[cfg(test)]
#[path = "physics_3d/picker_owner_tests.rs"]
mod picker_owner_tests;
#[cfg(test)]
#[path = "physics_3d/contact_filter_tests.rs"]
mod contact_filter_tests;
#[path = "physics_3d/material.rs"]
pub(crate) mod material;
#[path = "physics_3d/inspector.rs"]
mod inspector;
#[path = "physics_3d/mask_popover.rs"]
mod mask_popover;
#[path = "physics_3d/settings.rs"]
mod settings;
#[path = "physics_3d/verification.rs"]
pub(crate) mod verification;
#[path = "inspector_joints_3d.rs"]
mod joints;
#[path = "gizmo_joints_3d.rs"]
pub(crate) mod joint_tool;

pub(crate) use actions::{command, creation_entries, component_menu, commit_field, same_group, cancel_field};
pub(crate) use inspector::{build_inspector, make_readonly};
pub(crate) use actions::{DIRECTIONS, Field, body_edit, capsule, collider_edit, default_shape, is_attachment, shape_kind};
pub(crate) use mask_popover::{attach, key as popup_key, press as popup_press, scroll};
pub(crate) use settings::build_settings;
pub(crate) use joints::{is_joint_menu_anchor, joint_menu_anchor_for_action, joint_menu_entries, joint_menu_present};

pub(crate) fn joint_picker_key(code: Option<KeyCode>, text: Option<&str>, reverse: bool, state: &mut EditorState, app: &mut App) -> bool {
    joints::picker_key(code, text, reverse, state, app)
}
pub(crate) use verification::{verify_authoring_ui, verify_narrow_ui};

pub(crate) const SOLID: [f32; 4] = [87.0 / 255.0, 227.0 / 255.0, 137.0 / 255.0, 1.0];
pub(crate) const SENSOR: [f32; 4] = [56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 1.0];

#[derive(Default)]
pub(crate) struct Physics3dUi {
    draft: Option<actions::Draft>,
    material_page: Option<(Entity, usize)>,
    popup: Option<mask_popover::Popup>,
    pub(crate) keyboard_target: Option<String>,
    tab_order: RefCell<(UiRect, Vec<(String, UiRect)>)>,
    diagnosed: std::collections::HashSet<(Entity, &'static str)>,
    joints: joints::JointUi,
}

impl Physics3dUi {
    pub(crate) fn clear_popup(&mut self) { self.popup = None; self.joints.close_picker(); }
}

pub(crate) fn pointer_focus(name: &str, state: &mut EditorState) -> bool {
    if !actions::focusable(name, settings_focus(state)) { return false; }
    state.physics_3d_ui.keyboard_target = Some(name.into());
    true
}

pub(crate) fn has_physics(world: &World, entity: Entity) -> bool {
    world.get::<RigidBody3D>(entity).is_some() || world.get::<Collider3D>(entity).is_some() || world.get::<me_physics::FixedJoint3D>(entity).is_some() || world.get::<me_physics::HingeJoint3D>(entity).is_some()
}

fn raw_layer(world: &World, entity: Entity) -> u8 { world.get::<SceneLayer>(entity).map_or(0, |layer| layer.0) }

pub(crate) fn set_layer(state: &mut EditorState, app: &mut App, entity: Entity, layer: u8) {
    if layer < 32 && raw_layer(&app.world, entity) != layer {
        actions::commit(state, app, "Set Physics 3D Entity Layer", me_scene::SceneOp::SetSceneLayer { entity_bits: entity.to_bits(), layer });
    }
}

pub(crate) fn layer_label(layer: u8) -> String {
    if layer > 31 { format!("! Invalid Layer ({layer} → 31)") }
    else { crate::physics_2d::layer_label(layer) }
}

fn settings_focus(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::Physics
}

fn focusable_2d_settings(name: &str) -> bool {
    name.starts_with("CanvasEdit_P2_Gravity_") || matches!(name, "P2ResetEarth" | "P2ZeroGravity")
}

pub(crate) struct FocusRegistration<'a> {
    order: RefMut<'a, (UiRect, Vec<(String, UiRect)>)>,
    state: &'a EditorState,
    settings: bool,
    active: bool,
    highlight: Option<UiNodeId>,
}

impl<'a> FocusRegistration<'a> {
    pub(crate) fn new(state: &'a EditorState) -> Self {
        let mut order = state.physics_3d_ui.tab_order.borrow_mut();
        order.1.clear();
        let settings = settings_focus(state);
        Self { order, state, settings, active: settings || state.active_modal == ActiveModal::None, highlight: None }
    }

    pub(crate) fn visit(&mut self, id: UiNodeId, node: &UiNode) {
        let name = node.name.as_str();
        if !self.active || !matches!(node.kind, WidgetKind::Button { .. }) || name.contains("::") || !(actions::focusable(name, self.settings) || self.settings && focusable_2d_settings(name)) { return; }
        self.order.1.push((name.to_owned(), node.computed_rect));
        if self.state.physics_3d_ui.keyboard_target.as_deref() == Some(name) { self.highlight = Some(id); }
    }

    pub(crate) fn finish(mut self, tree: &mut UiTree, inspector: Option<UiRect>, settings_pane: Option<UiRect>) {
        let bounds = if self.settings { settings_pane } else { inspector };
        let Some(bounds) = bounds.filter(|_| self.active) else { self.order.1.clear(); return; };
        self.order.0 = bounds;
        self.order.1.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
        if let Some(id) = self.highlight {
            let style = tree.get(id).unwrap().style;
            tree.set_style(id, UiStyle { border_color: if style.border_color == pk::ERR { pk::ERR } else { pk::PINK }, border_width: 1.0, ..style });
        }
    }
}

pub(crate) fn register_focus(tree: &mut UiTree, state: &EditorState) {
    let mut focus = FocusRegistration::new(state);
    if !focus.active { return; }
    let bounds = find_rect(tree, if focus.settings { "SettingsPane" } else { "InspectorBody" });
    if bounds.is_none() { return; }
    for (id, node) in tree.iter() { focus.visit(id, node); }
    focus.finish(tree, bounds, bounds);
}

pub(crate) fn navigate(key: KeyCode, reverse: bool, state: &mut EditorState, app: &mut App) -> bool {
    let settings = settings_focus(state);
    if state.open_menu != OpenMenu::None || (!settings && state.focus_panel != FocusPanel::Inspector) { return false; }
    if state.focused_input != FocusedInput::None && (state.focused_input != FocusedInput::InspectorCanvas || state.physics_3d_ui.draft.is_none() && !state.numeric_field.as_deref().is_some_and(joints::focusable) && !settings) { return false; }
    if key == KeyCode::Tab {
        let physics_2d_name = state.numeric_field.as_deref().filter(|name| name.starts_with("P2_Gravity_")).map(|name| format!("CanvasEdit_{name}"));
        let current = physics_2d_name.as_deref().or(state.numeric_field.as_deref()).or(state.physics_3d_ui.keyboard_target.as_deref());
        let (name, offset) = {
            let order = state.physics_3d_ui.tab_order.borrow();
            let (bounds, fields) = &*order;
            let count = fields.len();
            if count == 0 { return false; }
            let index = match current.and_then(|name| fields.iter().position(|(field, _)| field == name)) {
                Some(i) if reverse => (i + count - 1) % count,
                Some(i) => (i + 1) % count,
                None if reverse => count - 1,
                None => 0,
            };
            let (name, next) = &fields[index];
            let offset = if next.y < bounds.y { next.y - bounds.y } else { (next.y + next.height - bounds.y - bounds.height).max(0.0) };
            (name.clone(), offset)
        };
        if !same_group(state, &name) && commit_field(state, app, true) && state.focused_input != FocusedInput::None { return true; }
        if physics_2d_name.is_some() && !crate::physics_2d::same_draft_group(state, &name) {
            crate::physics_2d::commit_field(state, app, true);
            if state.focused_input != FocusedInput::None { return true; }
        }
        let scroll = if settings { &mut state.physics_ui.settings_scroll } else { &mut state.insp_scroll };
        *scroll = (*scroll + offset).max(0.0);
        state.physics_3d_ui.keyboard_target = Some(name.clone());
        if !actions::begin_field(&name, state, app) && settings { crate::physics_2d::begin_field(&name, state, app); }
        return true;
    }
    if matches!(key, KeyCode::Enter | KeyCode::Space) && state.focused_input == FocusedInput::None
        && let Some(name) = state.physics_3d_ui.keyboard_target.clone()
        && state.physics_3d_ui.tab_order.borrow().1.iter().any(|(field, _)| *field == name) {
        return popup_press(&name, state, app) || command(&name, state, app) || settings && crate::physics_2d::handle_command(&name, state, app);
    }
    false
}

// Edit-mode diagnostics mirror runtime validation without mutating scene components.
pub(crate) fn report_diagnostics(state: &mut EditorState, app: &mut App) {
    if state.is_playing { return; }
    let mut query = app.world.query::<(Entity, &Collider3D)>();
    let mut active = std::collections::HashSet::new();
    for (entity, collider) in query.iter(&app.world) {
        if raw_layer(&app.world, entity) > 31 { active.insert((entity, "InvalidSceneLayer3D")); }
        if let Some(issue) = inspector::geometry_issue(app, entity, collider) { active.insert((entity, issue)); }
    }
    let mut new: Vec<_> = active.difference(&state.physics_3d_ui.diagnosed).copied().collect();
    new.sort_unstable_by_key(|(entity, issue)| (entity.to_bits(), *issue));
    state.physics_3d_ui.diagnosed = active;
    for (entity, issue) in new {
        let name = app.world.get::<me_scene::SceneName>(entity).map_or("Physics 3D", |name| name.0.as_str());
        state.log("WARN", format!("{name} · {issue}"));
    }
}

fn effective_outline(app: &App, entity: Entity, collider: &Collider3D, selected: bool) -> Option<me_render::ColliderOutline3D> {
    use me_physics::{ColliderShape3D, effective_collider_3d};
    use me_render::{ColliderOutline3D as Outline, ColliderOutlineShape3D as Shape};
    let geometry = effective_collider_3d(&app.world, entity, collider)?;
    let shape = match geometry.shape {
        ColliderShape3D::Cuboid { half_extents } => Shape::Box(half_extents),
        ColliderShape3D::Ball { radius } => Shape::Sphere(radius),
        capsule => {
            let (axis, half_height, radius) = actions::capsule(capsule)?;
            Shape::Capsule { axis, half_height, radius }
        }
    };
    Some(Outline { shape, center: geometry.center, rotation: geometry.rotation, sensor: collider.is_sensor, selected })
}

/// Scene-only read model. The runtime resolves shape, signed offset, and world rotation.
pub(crate) fn scene_outlines(app: &App, state: &EditorState) -> std::sync::Arc<[me_render::ColliderOutline3D]> {
    if state.scene_is_2d || state.scene_is_iso { return Default::default(); }
    let build = |entity: Entity| {
        if state.hidden_entities.contains(&entity.to_bits()) || !EditorState::is_entity_active(app, entity) { return None; }
        let collider = app.world.get::<Collider3D>(entity).filter(|collider| collider.enabled)?;
        effective_outline(app, entity, collider, state.selected == Some(entity))
    };
    let selected = state.selected.and_then(build);
    let joints = joint_tool::outlines(app, state);
    if !state.show_gizmos { return selected.into_iter().chain(joints).collect(); }
    let Some(mut query) = app.world.try_query::<(Entity, &Collider3D)>() else { return Default::default(); };
    let mut outlines: Vec<_> = query.iter(&app.world).filter(|(entity, _)| Some(*entity) != state.selected)
        .filter_map(|(entity, _)| build(entity).map(|outline| (entity.to_bits(), outline))).collect();
    outlines.sort_unstable_by_key(|(entity, _)| *entity);
    selected.into_iter().chain(outlines.into_iter().map(|(_, outline)| outline)).chain(joints).collect()
}

pub(crate) fn drop_joint_body(state: &mut EditorState, app: &mut App, name: &str, entity: Entity) -> bool { joints::drop_body(state, app, name, entity) }
