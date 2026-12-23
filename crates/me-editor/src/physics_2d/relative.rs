//! Relative joint authoring and committed-pose capture.

use super::{Edit, EditorState, edit_components};
use crate::{canvas_ops::edit_op, menu_engine::{MenuEntry, item_ex}, state::{FocusPanel, OpenMenu}};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, World, WorldTransform, bevy_ecs::system::RunSystemOnce};
use me_physics::{BodyKind, PhysicsWorld2D, RelativeBodyBinding2D as Binding, RelativeJoint2D as Joint, RelativeJointPose2D as Pose, RigidBody2D, capture_relative_joint_offset_2d};
use me_scene::{SceneOp, TransactionBatch, scene_record_id, scene_switch::SceneInstance, transaction::{TransactionLog, TxError}};

pub(crate) const ADD: &str = "P2Add_RelativeJoint2D";
pub(super) const FOLD: &str = "P2FoldRelativeJoint";
pub(super) const PICK: &str = "P2RelativeBodyPick";
pub(super) const MENU: &str = "P2RelativeMenu";
pub(super) const WORLD: &str = "P2RelativeConnectWorld";
pub(super) const ENABLE: &str = "P2RelativeEnabled";
pub(super) const AUTO: &str = "P2RelativeAutoConfigureOffset";
pub(super) const COLLIDE: &str = "P2RelativeCollideConnected";
pub(super) const REMOVE: &str = "P2RelativeRemove";
const TITLE: &str = "Relative Joint 2D";

pub(super) fn is_control(name: &str) -> bool {
    matches!(name, FOLD | PICK | MENU | WORLD | ENABLE | AUTO | COLLIDE)
}

pub(super) fn menu_entry(state: &EditorState, app: &App, owner: Option<Entity>) -> MenuEntry {
    let owner = owner.filter(|&e| app.world.get::<LocalTransform>(e).is_some());
    let hint = if state.is_playing { "Read-only while playing" } else if owner.is_none() { "Select one object" }
        else if owner.is_some_and(|e| app.world.get::<Joint>(e).is_some()) { "Already added" }
        else if owner.is_some_and(|e| app.world.get::<me_physics::CompositeCollider2D>(e).is_some()) { super::composite::GROUP_CONFLICT }
        else { "" };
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
        if current.is_some() { return true; }
        if app.world.get::<me_physics::CompositeCollider2D>(owner).is_some() {
            super::composite::reject(state, owner, super::composite::GROUP_CONFLICT);
            return true;
        }
        let body = app.world.get::<RigidBody2D>(owner).is_none().then(|| Edit::RigidBody2D(Some(RigidBody2D::default())));
        edit_components(state, app, owner, "Add Relative Joint 2D", body.into_iter().chain([Edit::RelativeJoint2D(Some(Joint::default()))]));
        if app.world.get::<Joint>(owner).is_some() {
            state.scene_is_2d = true;
            state.canvas_fields_folded.remove(FOLD);
            focus(state, FOLD);
        }
        return true;
    }
    let Some(mut joint) = current else { return true; };
    match name {
        PICK => super::joints_picker::open_relative(state, owner),
        WORLD => bind(state, app, owner, None),
        MENU => { state.open_menu = OpenMenu::CanvasPicker; state.canvas_picker = Some(MENU.into()); }
        REMOVE => edit_components(state, app, owner, "Remove Relative Joint 2D", [Edit::RelativeJoint2D(None)]),
        _ => {
            match name {
                ENABLE => joint.enabled = !joint.enabled,
                COLLIDE if joint.connected_body != Binding::World => joint.collide_connected = !joint.collide_connected,
                AUTO => joint.auto_configure_offset = !joint.auto_configure_offset,
                _ => return true,
            }
            edit_components(state, app, owner, "Edit Relative Joint 2D", [Edit::RelativeJoint2D(Some(joint))]);
        }
    }
    true
}

pub(super) fn focus(state: &mut EditorState, control: &str) {
    state.focus_panel = FocusPanel::Inspector;
    state.physics_ui.keyboard_target = Some(control.into());
    state.physics_ui.reveal.replace(Some(control.into()));
}

pub(super) fn bind(state: &mut EditorState, app: &mut App, owner: Entity, target: Option<(Entity, u64)>) {
    if state.is_playing || state.inspected_entity() != Some(owner) { return; }
    let Some(mut joint) = app.world.get::<Joint>(owner).copied() else { return; };
    let next = if let Some((entity, id)) = target {
        let result = target_allowed(&app.world, owner, entity).and_then(|()|
            (stable_id(&app.world, entity) == id).then_some(()).ok_or("Connected body was removed or changed."));
        if let Err(error) = result {
            state.physics_ui.relative_binding_error = Some((owner, error));
            return;
        }
        if resolve(&app.world, joint.connected_body) == Ok(Some(entity)) {
            state.physics_ui.relative_binding_error = None;
            return;
        }
        let stable_id = me_scene::ensure_relative_joint_target_id(&mut app.world, entity);
        Binding::Entity { entity, stable_id }
    } else { Binding::World };
    state.physics_ui.relative_binding_error = None;
    if joint.connected_body == next { return; }
    joint.connected_body = next;
    edit_components(state, app, owner, "Connect Relative Joint 2D", [Edit::RelativeJoint2D(Some(joint))]);
}

pub(crate) fn stable_id(world: &World, entity: Entity) -> u64 { scene_record_id(world, entity).unwrap_or_else(|| entity.to_bits()) }

pub(super) fn authored_joint(state: &EditorState, world: &World, owner: Entity) -> Option<Joint> {
    use me_scene::SerializedRelativeBodyBinding2D as Saved;
    if !state.is_playing { return world.get::<Joint>(owner).copied(); }
    let (snapshot, ids) = state.edit_snapshot.as_ref()?;
    let id = *ids.get(&owner.to_bits())?;
    let saved = snapshot.entities.iter().find(|record| record.stable_id == id)?.relative_joint_2d?;
    let connected_body = match saved.connected_body {
        Saved::World => Binding::World,
        Saved::Entity(id) | Saved::Missing(id) => resolve(world, Binding::Missing(id)).ok().flatten()
            .map_or(Binding::Missing(id), |entity| Binding::Entity { entity, stable_id: id }),
    };
    Some(Joint { enabled: saved.enabled, connected_body, auto_configure_offset: saved.auto_configure_offset,
        linear_offset: saved.linear_offset, angular_offset_deg: saved.angular_offset_deg, max_force: saved.max_force,
        max_torque: saved.max_torque, correction_factor: saved.correction_factor, collide_connected: saved.collide_connected })
}

pub(super) fn resolve(world: &World, binding: Binding) -> Result<Option<Entity>, u64> {
    let id = match binding {
        Binding::World => return Ok(None),
        Binding::Entity { entity, stable_id: id } if world.get_entity(entity).is_ok() && stable_id(world, entity) == id => return Ok(Some(entity)),
        Binding::Entity { stable_id, .. } | Binding::Missing(stable_id) => stable_id,
    };
    let mut query = world.try_query::<(Entity, &me_ecs::SceneRecordId)>().ok_or(id)?;
    let mut candidates = query.iter(world).filter(|(_, stable)| stable.0 == id);
    let (entity, _) = candidates.next().ok_or(id)?;
    if candidates.next().is_some() { Err(id) } else { Ok(Some(entity)) }
}

pub(super) fn target_allowed(world: &World, owner: Entity, target: Entity) -> Result<(), &'static str> {
    if target == owner { return Err("Cannot connect to this object"); }
    if world.get_entity(target).is_err() { return Err("Connected body was removed or changed."); }
    let generation = |entity| world.get::<SceneInstance>(entity).map(|instance| instance.generation);
    if world.get::<LocalTransform>(target).is_none() || world.get::<me_scene::TransientSceneEntity>(target).is_some()
        || generation(owner) != generation(target)
        || world.get_resource::<me_physics::RelativeJointSceneFilter2D>().is_some_and(|filter| !(filter.0)(world, owner, target)) {
        return Err("Connected body belongs to another scene");
    }
    eligibility(world, target, false)
}

fn eligibility(world: &World, entity: Entity, host: bool) -> Result<(), &'static str> {
    let mut ancestor = Some(entity);
    let mut active = false;
    for _ in 0..=world.entities().len() {
        let Some(current) = ancestor else { active = true; break; };
        if world.get::<SceneActive>(current).is_some_and(|state| !state.0) { break; }
        ancestor = world.get::<ParentEntity>(current).map(|parent| parent.0);
    }
    if host && !active { return Err("Host inactive"); }
    let Some(body) = world.get::<RigidBody2D>(entity) else { return Err(if host { "Host has no Rigidbody 2D" } else { "Target has no Rigidbody 2D" }); };
    if !body.enabled { return Err(if host { "Host Rigidbody 2D disabled" } else { "Target Rigidbody 2D disabled" }); }
    if !active { return Err("Target inactive"); }
    if world.get_resource::<PhysicsWorld2D>().is_some_and(|physics| physics.body_is_frozen(entity)) {
        return Err(if host { "Host frozen" } else { "Target frozen" });
    }
    if host && body.kind != BodyKind::Dynamic { return Err("Host must be a dynamic Rigidbody 2D."); }
    Ok(())
}

pub(super) fn pose(world: &World, entity: Entity, playing: bool) -> Option<Pose> {
    if playing { return world.get_resource::<PhysicsWorld2D>()?.relative_joint_body_pose(entity); }
    let position = world.get::<WorldTransform>(entity)?.to_mat4().w_axis.truncate().truncate();
    if !position.is_finite() { return None; }
    // The propagated origin includes parent scale. The rigid heading uses rotations only.
    let mut orientation = me_base::Quat::IDENTITY;
    let mut ancestor = entity;
    for _ in 0..world.entities().len() {
        let local = world.get::<LocalTransform>(ancestor)?;
        orientation = me_base::Quat::from_array(local.rotation) * orientation;
        let Some(parent) = world.get::<ParentEntity>(ancestor) else {
            let direction = (orientation * me_base::Vec3::X).truncate().try_normalize()?;
            return Some(Pose { position, angle_rad: direction.y.atan2(direction.x) });
        };
        ancestor = parent.0;
    }
    None
}

pub(super) fn host_pose(world: &World, owner: Entity, playing: bool) -> Result<Pose, &'static str> {
    eligibility(world, owner, true)?;
    pose(world, owner, playing).ok_or(if playing { "Host physics body unavailable" } else { "Host pose unavailable" })
}

pub(super) fn connected_pose(world: &World, owner: Entity, target: Option<Entity>, playing: bool) -> Result<Pose, &'static str> {
    let Some(target) = target else { return Ok(Pose::WORLD); };
    target_allowed(world, owner, target)?;
    pose(world, target, playing).ok_or(if playing { "Target physics body unavailable" } else { "Target pose unavailable" })
}

fn endpoints(world: &World, owner: Entity, joint: Joint) -> Option<(Pose, Pose)> {
    let target = resolve(world, joint.connected_body).ok()?;
    Some((host_pose(world, owner, false).ok()?, connected_pose(world, owner, target, false).ok()?))
}

pub(crate) fn apply(log: &mut TransactionLog, world: &mut World, batch: TransactionBatch, playing: bool) -> Result<(u64, Vec<Entity>), TxError> {
    let transform = !playing && batch.ops.iter().any(|op| matches!(op, SceneOp::SetTransform { .. } | SceneOp::SetParent { .. }
        | SceneOp::ReparentEntity { .. } | SceneOp::ReparentToSpawned { .. }
        | SceneOp::SetPrefabField { .. } | SceneOp::RevertPrefabField { .. } | SceneOp::RevertPrefabComponent { .. } | SceneOp::RevertPrefabInstance { .. } | SceneOp::RevertPrefabInstanceWithOrigin { .. }));
    let authored: Vec<Entity> = batch.ops.iter().filter_map(|op| match op {
        SceneOp::SetCanvasComponent { entity_bits, component } if matches!(component.as_ref(), Edit::RelativeJoint2D(Some(_))) => Entity::try_from_bits(*entity_bits),
        _ => None,
    }).collect();
    if playing || (!transform && authored.is_empty()) { return log.apply(world, batch); }
    let mut query = world.query::<(Entity, &Joint)>();
    if authored.is_empty() && query.iter(world).next().is_none() { return log.apply(world, batch); }
    // Gizmo drags restore the original local transform immediately before committing.
    world.run_system_once(me_ecs::propagate_transforms_system).expect("propagate original joint poses");
    let before: Vec<_> = query.iter(world).filter(|(owner, joint)| authored.contains(owner) || transform && joint.auto_configure_offset)
        .map(|(owner, &joint)| (owner, Some(joint), endpoints(world, owner, joint))).collect();
    let added: Vec<_> = authored.iter().filter(|entity| world.get::<Joint>(**entity).is_none()).map(|&owner| (owner, None, None)).collect();
    log.apply_with_follow_up(world, batch, |world| {
        world.run_system_once(me_ecs::propagate_transforms_system).expect("propagate committed joint poses");
        before.into_iter().chain(added).filter_map(|(owner, old, old_poses)| {
            let joint = *world.get::<Joint>(owner)?;
            if !joint.auto_configure_offset { return None; }
            let (a, b) = endpoints(world, owner, joint)?;
            let requested = authored.contains(&owner) && old.is_none_or(|old| !old.auto_configure_offset || old.connected_body != joint.connected_body);
            if !requested && !(transform && old_poses.is_some_and(|poses| poses != (a, b))) { return None; }
            let (linear_offset, angular_offset_deg) = capture_relative_joint_offset_2d(a, b)?;
            let captured = Joint { linear_offset, angular_offset_deg, ..joint };
            (captured != joint).then(|| edit_op(owner, Edit::RelativeJoint2D(Some(captured))))
        }).collect()
    })
}
