//! Surface Effector 2D authoring and mount eligibility shared by Inspector and Scene.

use super::{Field, form::Form};
use crate::canvas_ops::edit_components;
use crate::insp_widgets::component_header_checkable;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, World, WorldTransform};
use me_physics::{BodyKind, Collider2D, ColliderShape2D, RigidBody2D, SurfaceEffector2D, effective_collider_2d, effective_surface_effector_direction_2d, live_physics_transform_2d};
use me_scene::CanvasComponentEdit as Edit;
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};

pub(crate) const ADD: &str = "P2AddSurfaceEffector";
const FOLD: &str = "P2FoldSurfaceEffector";
const ENABLE: &str = "P2SurfaceEffectorEnabled";
pub(super) const MASK: &str = "P2SurfaceEffectorMask";
pub(super) const MENU: &str = "P2SurfaceEffectorMenu";
pub(super) const REMOVE: &str = "P2RemoveSurfaceEffector";
const TITLE: &str = "Surface Effector 2D";

pub(super) fn is_control(name: &str) -> bool {
    matches!(name, FOLD | ENABLE | MASK | MENU | "CanvasEdit_P2_SurfaceSpeed_0")
}

pub(super) fn get(world: &World, entity: Entity) -> Option<SurfaceEffector2D> {
    world.get::<SurfaceEffector2D>(entity).copied()
}

pub(super) fn speed(value: f32) -> f32 {
    if value.is_finite() && value != 0.0 { value.clamp(-1000.0, 1000.0) } else { 0.0 }
}

pub(super) fn menu_entry(state: &EditorState, app: &App, target: Option<Entity>) -> MenuEntry {
    let hint = if state.is_playing { "Read-only while playing" }
        else if target.is_none() { "Select an object" }
        else if target.is_some_and(|entity| get(&app.world, entity).is_some()) { "Already added" }
        else { "" };
    item_ex(ADD, Some(ic::PACKAGE), TITLE, hint, hint.is_empty(), false)
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(name, ADD | FOLD | ENABLE) { return false; }
    if name == FOLD {
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    let target = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    if name == ADD { state.close_menus(); }
    let Some(entity) = target else { return true; };
    match (name, get(&app.world, entity)) {
        (ADD, None) if !state.is_playing => {
            edit_components(state, app, entity, "Add Surface Effector 2D", [Edit::SurfaceEffector2D(Some(SurfaceEffector2D::default()))]);
            state.canvas_fields_folded.remove(FOLD);
            if state.inspected_entity() == Some(entity) { super::area_force::focus(state, FOLD); }
        }
        (ENABLE, Some(mut value)) => {
            value.enabled = !value.enabled;
            edit_components(state, app, entity, "Toggle Surface Effector 2D", [Edit::SurfaceEffector2D(Some(value))]);
        }
        _ => {}
    }
    true
}

/// Use the live hierarchy in both views so editing a parent immediately updates the mount.
pub(super) fn mount(app: &App, state: &EditorState, entity: Entity) -> Result<Mount, &'static str> {
    let (matrix, active) = live_physics_transform_2d(&app.world, entity);
    if !active { return Err("Object or parent is inactive"); }
    let collider = app.world.get::<Collider2D>(entity).ok_or("Requires a solid Collider 2D on this object")?;
    if !collider.enabled { return Err("Collider 2D is disabled"); }
    if collider.is_sensor { return Err("Collider 2D is a trigger. Requires a solid collider."); }
    if !matches!(collider.shape, ColliderShape2D::Cuboid { .. } | ColliderShape2D::Ball { .. } | ColliderShape2D::CapsuleX { .. } | ColliderShape2D::CapsuleY { .. }) {
        return Err("Collider 2D shape is unsupported");
    }
    if app.world.get::<RigidBody2D>(entity).is_some_and(|body| body.enabled && body.kind != BodyKind::Fixed) {
        return Err("Requires a static platform");
    }
    if crate::composite_scene::frame(app, state).is_some_and(|frame| matches!(frame.composite_member_status(entity), Some(me_physics::CompositeMemberStatus2D::Consumed { .. }))) {
        return Err("Collider 2D is part of a Composite Collider");
    }
    let local = app.world.get::<LocalTransform>(entity).ok_or("Missing Transform")?;
    let world = WorldTransform { matrix: matrix.to_cols_array() };
    let geometry = effective_collider_2d(collider, local, &world).ok_or("Collider 2D geometry or transform is invalid")?;
    let direction = effective_surface_effector_direction_2d(&world).ok_or("Platform transform is invalid")?;
    Ok(Mount { center: geometry.center, z: matrix.w_axis.z, direction })
}

pub(super) struct Mount {
    pub(super) center: Vec2,
    pub(super) z: f32,
    pub(super) direction: Vec2,
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity) {
    let Some(value) = get(&form.app.world, entity) else { return; };
    let state = form.state;
    let open = !state.canvas_fields_folded.contains(FOLD);
    component_header_checkable(tree, state, parent, FOLD, ENABLE, value.enabled, None, TITLE, open, if state.is_playing { "" } else { MENU });
    if !open { return; }
    let section = form.section(tree, parent, "P2SurfaceEffectorSection");
    form.number(tree, section, Field::SurfaceSpeed, "Speed (units/s)");
    form.picker(tree, section, MASK, "Affect Layers", &super::popup::mask_label(value.affect_layers), true);
    let status = match mount(form.app, state, entity) {
        Err(reason) => Some((reason, pk::ERR)),
        Ok(_) if value.affect_layers == 0 => Some(("No affected layers", pk::MUTED)),
        Ok(_) if speed(value.speed) == 0.0 => Some(("Stationary", pk::MUTED)),
        _ => None,
    };
    if let Some((message, color)) = status { form.message(tree, section, "P2SurfaceEffectorStatus", message, color); }
}
