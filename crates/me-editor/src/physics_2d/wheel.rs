//! Wheel joint author binding and editor commands.

use super::{Edit, EditorState, edit_components, relative};
use crate::{menu_engine::{MenuEntry, item_ex}, state::OpenMenu};
use me_app::App;
use me_ecs::{Entity, LocalTransform, World};
use me_physics::{PhysicsWorld2D, RigidBody2D, RuntimeBodyBinding as Binding, WheelJoint2D as Joint, WheelJointFrame2D, wheel_joint_frame_2d};

pub(crate) const ADD: &str = "P2Add_WheelJoint2D";
pub(super) const FOLD: &str = "P2FoldWheelJoint";
pub(super) const PICK: &str = "P2WheelBodyPick";
pub(super) const MENU: &str = "P2WheelMenu";
pub(super) const CLEAR: &str = "P2WheelClear";
pub(super) const ENABLE: &str = "P2WheelEnabled";
pub(super) const AUTO: &str = "P2WheelAutoConfigureAnchor";
pub(super) const COLLIDE: &str = "P2WheelCollideConnected";
pub(super) const MOTOR: &str = "P2WheelUseMotor";
pub(super) const REMOVE: &str = "P2WheelRemove";
const TITLE: &str = "Wheel Joint 2D";

pub(super) fn is_control(name: &str) -> bool { matches!(name, FOLD | PICK | MENU | CLEAR | ENABLE | AUTO | COLLIDE | MOTOR) }

pub(super) fn menu_entry(state: &EditorState, app: &App, owner: Option<Entity>) -> MenuEntry {
    let owner = owner.filter(|&entity| app.world.get::<LocalTransform>(entity).is_some());
    let hint = if state.is_playing { "Read-only while playing" } else if owner.is_none() { "Select one object" }
        else if owner.is_some_and(|entity| app.world.get::<Joint>(entity).is_some()) { "Already added" } else { "" };
    item_ex(ADD, Some(me_ui::icons::lucide::LINK), TITLE, hint, hint.is_empty(), false)
}

pub(super) fn handle(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == FOLD {
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    if !is_control(name) && !matches!(name, ADD | REMOVE) { return false; }
    if state.is_playing { return true; }
    let owner = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    if name == ADD { state.close_menus(); }
    let Some(owner) = owner.filter(|&entity| app.world.get::<LocalTransform>(entity).is_some()) else { return true; };
    let current = app.world.get::<Joint>(owner).copied();
    if name == ADD {
        if current.is_none() {
            let body = app.world.get::<RigidBody2D>(owner).is_none().then(|| Edit::RigidBody2D(Some(RigidBody2D::default())));
            edit_components(state, app, owner, "Add Wheel Joint 2D", body.into_iter().chain([Edit::WheelJoint2D(Some(Joint::default()))]));
            if app.world.get::<Joint>(owner).is_some() {
                state.scene_is_2d = true;
                state.canvas_fields_folded.remove(FOLD);
                relative::focus(state, FOLD);
            }
        }
        return true;
    }
    let Some(mut joint) = current else { return true; };
    match name {
        PICK => super::joints_picker::open_wheel(state, owner),
        CLEAR => bind(state, app, owner, None),
        MENU => { state.open_menu = OpenMenu::CanvasPicker; state.canvas_picker = Some(MENU.into()); }
        REMOVE => edit_components(state, app, owner, "Remove Wheel Joint 2D", [Edit::WheelJoint2D(None)]),
        _ => {
            match name {
                ENABLE => joint.enabled = !joint.enabled,
                COLLIDE => joint.collide_connected = !joint.collide_connected,
                AUTO => joint.auto_configure_connected_anchor = !joint.auto_configure_connected_anchor,
                MOTOR => joint.motor_enabled = !joint.motor_enabled,
                _ => return true,
            }
            edit_components(state, app, owner, "Edit Wheel Joint 2D", [Edit::WheelJoint2D(Some(joint))]);
        }
    }
    true
}

pub(super) fn bind(state: &mut EditorState, app: &mut App, owner: Entity, target: Option<(Entity, u64)>) {
    if state.is_playing || state.inspected_entity() != Some(owner) { return; }
    let Some(mut joint) = app.world.get::<Joint>(owner).copied() else { return; };
    let next = if let Some((entity, id)) = target {
        let allowed = (relative::stable_id(&app.world, entity) == id).then_some(()).ok_or("Connected body was removed or changed.")
            .and_then(|()| target_allowed(&app.world, owner, entity));
        if let Err(error) = allowed {
            state.physics_ui.wheel_binding_error = Some((owner, error));
            return;
        }
        if resolve(&app.world, joint.connected_body) == Ok(Some(entity)) {
            state.physics_ui.wheel_binding_error = None;
            return;
        }
        let stable_id = me_scene::ensure_relative_joint_target_id(&mut app.world, entity);
        Binding::Entity { entity, stable_id }
    } else { Binding::Unassigned };
    state.physics_ui.wheel_binding_error = None;
    if joint.connected_body != next {
        joint.connected_body = next;
        edit_components(state, app, owner, "Connect Wheel Joint 2D", [Edit::WheelJoint2D(Some(joint))]);
    }
}

pub(super) fn resolve(world: &World, binding: Binding) -> Result<Option<Entity>, u64> {
    use me_physics::RelativeBodyBinding2D as Relative;
    relative::resolve(world, match binding {
        Binding::Unassigned => Relative::World,
        Binding::Entity { entity, stable_id } => Relative::Entity { entity, stable_id },
        Binding::Missing(id) => Relative::Missing(id),
    })
}

pub(super) fn target_allowed(world: &World, owner: Entity, target: Entity) -> Result<(), &'static str> {
    relative::target_allowed(world, owner, target)?;
    wheel_joint_frame_2d(world, target).map(|_| ()).ok_or("Target pose unavailable")
}

pub(super) fn host_frame(world: &World, owner: Entity) -> Result<WheelJointFrame2D, &'static str> {
    let body = world.get::<RigidBody2D>(owner).ok_or("Host has no Rigidbody 2D")?;
    if !body.enabled { return Err("Host Rigidbody 2D disabled"); }
    relative::eligibility(world, owner, true)?;
    wheel_joint_frame_2d(world, owner).ok_or("Host pose unavailable")
}

pub(super) fn frames(world: &World, owner: Entity, joint: Joint) -> Option<(WheelJointFrame2D, WheelJointFrame2D)> {
    let target = resolve(world, joint.connected_body).ok()??;
    target_allowed(world, owner, target).ok()?;
    Some((host_frame(world, owner).ok()?, wheel_joint_frame_2d(world, target)?))
}

pub(super) fn authored_joint(state: &EditorState, world: &World, owner: Entity) -> Option<Joint> {
    if !state.is_playing { return world.get::<Joint>(owner).copied(); }
    let (snapshot, ids) = state.edit_snapshot.as_ref()?;
    let id = *ids.get(&owner.to_bits())?;
    let saved = snapshot.entities.iter().find(|record| record.stable_id == id)?.wheel_joint_2d?;
    let mut connected_body = Binding::from(saved.connected_body);
    if let Binding::Missing(stable_id) = connected_body && let Ok(Some(entity)) = resolve(world, connected_body) {
        connected_body = Binding::Entity { entity, stable_id };
    }
    Some(Joint { enabled: saved.enabled, connected_body, collide_connected: saved.collide_connected,
        auto_configure_connected_anchor: saved.auto_configure_connected_anchor, local_anchor_a: saved.local_anchor_a, local_anchor_b: saved.local_anchor_b,
        suspension_axis_deg: saved.suspension_axis_deg, frequency_hz: saved.frequency_hz, damping_ratio: saved.damping_ratio,
        motor_enabled: saved.motor_enabled, target_speed_deg_per_sec: saved.target_speed_deg_per_sec, max_motor_torque: saved.max_motor_torque })
}

pub(super) fn runtime_status(world: &World, owner: Entity) -> Option<me_physics::WheelJointStatus2D> {
    Some(world.get_resource::<PhysicsWorld2D>()?.wheel_joint_report(owner)?.status)
}
