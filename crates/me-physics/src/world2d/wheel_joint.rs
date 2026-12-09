use super::{PhysicsWorld2D, RelativeJointBindingIssue2D, RelativeJointBodySample2D, relative_joint::{pose, resolve_binding, same_scene}};
use crate::{BodyKind, RelativeBodyBinding2D, RigidBody2D, RuntimeBodyBinding, WheelJoint2D, WheelJointFrame2D, WheelJointGeometry2D, WheelJointSceneFilter2D, wheel_joint_geometry_2d,
    events2d::{SolidEntityPair, solid_entity_pair}, transforms2d::{HierarchyTransform, TransformFrame, hierarchy_transform}};
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, SceneRecordId, World};
use rapier2d::prelude::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WheelJointStatus2D {
    Disabled,
    Unassigned,
    Invalid(RelativeJointBindingIssue2D),
    InvalidPose { host: bool },
    Active { entity: Entity, stable_id: u64 },
    SolveUnavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WheelJointDiagnostic2D { Binding(RelativeJointBindingIssue2D), InvalidPose { host: bool }, NormalizedInput, SolveUnavailable }

#[derive(Clone, Debug, PartialEq)]
pub struct WheelJointReport2D {
    pub fixed_step: u64,
    pub fixed_dt: f32,
    pub owner: Entity,
    pub stable_id: Option<u64>,
    pub settings: WheelJoint2D,
    pub status: WheelJointStatus2D,
    pub endpoint_issues: [Option<WheelJointStatus2D>; 2],
    pub anchor_a: Option<Vec2>,
    pub geometry: Option<WheelJointGeometry2D>,
    /// Net signed impulses in transverse, suspension and motor row order.
    pub impulses: [f32; 3],
    pub diagnostics: Vec<WheelJointDiagnostic2D>,
    pub diagnostic_count: u64,
    pub owner_body: Option<RelativeJointBodySample2D>,
    pub connected_body: Option<RelativeJointBodySample2D>,
    frames: Option<[WheelJointFrame2D; 2]>,
    owner_frame: Option<WheelJointFrame2D>,
}

#[derive(Default)]
pub(super) struct WheelJointState {
    reports: HashMap<Entity, WheelJointReport2D>,
    pub(super) blocked_contacts: HashSet<SolidEntityPair>,
    pub(super) contact_owners: HashSet<Entity>,
}

impl PhysicsWorld2D {
    pub fn wheel_joint_report(&self, owner: Entity) -> Option<&WheelJointReport2D> { self.wheel_joints.reports.get(&owner) }

    pub fn active_wheel_joint_count(&self) -> usize {
        self.wheel_joints.reports.values().filter(|report| matches!(report.status, WheelJointStatus2D::Active { .. })).count()
    }

    pub(super) fn sync_wheel_joints(&mut self, world: &mut World, dt: Option<f32>) -> Vec<drive::StagedBodyForces> {
        if dt.is_none() && self.fixed_steps != 0 { return Vec::new(); }
        let mut query = world.query::<(Entity, Option<&SceneRecordId>, &WheelJoint2D)>();
        let mut owners: Vec<_> = query.iter(world).map(|(owner, id, joint)| (owner, id.map(|id| id.0), *joint)).collect();
        owners.sort_unstable_by_key(|&(owner, id, _)| (id.is_none(), id.unwrap_or_default(), owner.to_bits()));
        let previous = std::mem::take(&mut self.wheel_joints.reports);
        let mut ids = None;
        let mut hierarchy = HashMap::new();
        let mut rows = Vec::new();
        let mut free_owners = Vec::new();
        let mut reports = Vec::with_capacity(owners.len());
        for (owner, stable_id, raw) in owners {
            let mut settings = raw.normalized();
            let binding = refresh_binding(world, owner, settings.connected_body, &mut ids);
            let mut diagnostics = Vec::new();
            if raw.needs_normalization(settings) { diagnostics.push(WheelJointDiagnostic2D::NormalizedInput); }
            if binding != settings.connected_body {
                settings.connected_body = binding;
                world.get_mut::<WheelJoint2D>(owner).unwrap().connected_body = binding;
            }
            let owner_frame = frame(world, &mut hierarchy, owner);
            let mut report = WheelJointReport2D { fixed_step: self.fixed_steps + u64::from(dt.is_some()), fixed_dt: dt.unwrap_or(0.0),
                owner, stable_id, settings, status: WheelJointStatus2D::Disabled, endpoint_issues: [None; 2], anchor_a: None, geometry: None, impulses: [0.0; 3], diagnostics,
                diagnostic_count: 0, owner_body: None, connected_body: None, frames: None, owner_frame };
            let a = self.wheel_joint_endpoint(world, &mut hierarchy, owner, true);
            let b = self.wheel_joint_target(world, &mut hierarchy, owner, binding);
            if let (Ok((handle_a, frame_a)), Ok(((handle_b, frame_b), entity, stable_id))) = (a, b) {
                let frames = [frame_a, frame_b];
                report.frames = Some(frames);
                if settings.enabled {
                    report.status = WheelJointStatus2D::Active { entity, stable_id };
                    if wheel_joint_geometry_2d(frame_a, frame_b, settings).is_none() {
                        report.status = WheelJointStatus2D::SolveUnavailable;
                        report.diagnostics.push(WheelJointDiagnostic2D::SolveUnavailable);
                    } else if dt.is_some() {
                        rows.push(drive::Rows::new(self, reports.len(), [handle_a, handle_b], frames, settings));
                    }
                }
            } else if settings.enabled {
                if let (Some(_), Ok((handle, _))) = (dt, a) { free_owners.push(handle); }
                report.endpoint_issues = [a.err(), b.err()];
                report.status = report.endpoint_issues[0].or(report.endpoint_issues[1]).unwrap();
                report.diagnostics.extend(report.endpoint_issues.into_iter().flatten().filter_map(|status| match status {
                    WheelJointStatus2D::Invalid(reason) => Some(WheelJointDiagnostic2D::Binding(reason)),
                    WheelJointStatus2D::InvalidPose { host } => Some(WheelJointDiagnostic2D::InvalidPose { host }),
                    _ => None,
                }));
            }
            reports.push(report);
        }
        let staged = dt.map_or_else(Vec::new, |dt| self.solve_wheel_rows(&mut rows, &mut reports, free_owners, dt));
        let mut blocked = HashSet::new();
        for mut report in reports {
            if let WheelJointStatus2D::Active { entity, .. } = report.status && !report.settings.collide_connected {
                blocked.insert(solid_entity_pair(report.owner, entity));
            }
            let last = previous.get(&report.owner);
            report.diagnostic_count = last.map_or(0, |report| report.diagnostic_count);
            for &reason in &report.diagnostics {
                if !last.is_some_and(|last| last.diagnostics.contains(&reason) && (!matches!(reason, WheelJointDiagnostic2D::Binding(_))
                    || binding_id(last.settings.connected_body) == binding_id(report.settings.connected_body))) {
                    report.diagnostic_count += 1;
                    tracing::warn!(owner = ?report.owner, stable_id = ?report.stable_id, ?reason, "WheelJoint2D");
                }
            }
            self.wheel_joints.reports.insert(report.owner, report);
        }
        if blocked != self.wheel_joints.blocked_contacts {
            let owners = blocked.iter().flat_map(|&(a, b)| [a, b]).collect();
            let old = std::mem::replace(&mut self.wheel_joints.contact_owners, owners);
            let mut handles: Vec<_> = old.symmetric_difference(&self.wheel_joints.contact_owners).flat_map(|&owner| self.collider_handles(owner)).collect();
            handles.sort_unstable_by_key(|handle| handle.into_raw_parts());
            for handle in handles { self.sync_contact_hooks(handle); }
            self.wheel_joints.blocked_contacts = blocked;
        }
        staged
    }

    fn wheel_joint_endpoint(&self, world: &World, hierarchy: &mut HashMap<Entity, HierarchyTransform>, entity: Entity, host: bool)
        -> Result<(RigidBodyHandle, WheelJointFrame2D), WheelJointStatus2D> {
        use RelativeJointBindingIssue2D::*;
        use WheelJointStatus2D::Invalid;
        let body = world.get::<RigidBody2D>(entity).ok_or(Invalid(if host { HostNoRigidBody } else { TargetNoRigidBody }))?;
        if !body.enabled { return Err(Invalid(if host { HostBodyDisabled } else { TargetBodyDisabled })); }
        if !hierarchy_transform(world, entity, hierarchy).active { return Err(Invalid(if host { HostInactive } else { TargetInactive })); }
        if self.body_is_frozen(entity) { return Err(Invalid(if host { HostFrozen } else { TargetFrozen })); }
        if host && body.kind != BodyKind::Dynamic { return Err(Invalid(HostNotDynamic)); }
        let mut frame = frame(world, hierarchy, entity).ok_or(WheelJointStatus2D::InvalidPose { host })?;
        let unavailable = Invalid(if host { HostBodyUnavailable } else { TargetBodyUnavailable });
        let handle = self.body_handle(entity).ok_or(unavailable)?;
        let current = pose(self.rigid_body_set.get(handle).ok_or(unavailable)?);
        frame.position = current.position;
        frame.angle_rad = current.angle_rad;
        Ok((handle, frame))
    }

    fn wheel_joint_target(&self, world: &World, hierarchy: &mut HashMap<Entity, HierarchyTransform>, owner: Entity, binding: RuntimeBodyBinding)
        -> Result<((RigidBodyHandle, WheelJointFrame2D), Entity, u64), WheelJointStatus2D> {
        use RelativeJointBindingIssue2D::*;
        use WheelJointStatus2D::{Invalid, Unassigned};
        let (entity, stable_id) = match binding {
            RuntimeBodyBinding::Unassigned => return Err(Unassigned),
            RuntimeBodyBinding::Missing(_) => return Err(Invalid(MissingTarget)),
            RuntimeBodyBinding::Entity { entity, stable_id } => (entity, stable_id),
        };
        if entity == owner { return Err(Invalid(SelfConnection)); }
        if !same_wheel_scene(world, owner, entity) { return Err(Invalid(CrossScene)); }
        Ok((self.wheel_joint_endpoint(world, hierarchy, entity, false)?, entity, stable_id))
    }

    pub(super) fn finish_wheel_joint_reports(&mut self) {
        let body = |entity| {
            let body = self.rigid_body_set.get(self.entity_to_body.get(&entity)?.handle)?;
            Some(RelativeJointBodySample2D { pose: pose(body), linear_velocity: body.linvel(), angular_velocity: body.angvel(),
                mass: body.mass(), inertia: body.mass_properties().local_mprops.principal_inertia() })
        };
        for report in self.wheel_joints.reports.values_mut() {
            report.owner_body = body(report.owner);
            report.anchor_a = report.owner_frame.and_then(|mut frame| {
                if let Some(sample) = report.owner_body {
                    frame.position = sample.pose.position;
                    frame.angle_rad = sample.pose.angle_rad;
                }
                frame.world_anchor(report.settings.local_anchor_a)
            });
            report.connected_body = match report.settings.connected_body {
                RuntimeBodyBinding::Entity { entity, .. } => body(entity),
                _ => None,
            };
            if let (Some(mut frames), Some(a), Some(b)) = (report.frames, report.owner_body, report.connected_body) {
                for (frame, sample) in frames.iter_mut().zip([a, b]) {
                    frame.position = sample.pose.position;
                    frame.angle_rad = sample.pose.angle_rad;
                }
                report.geometry = wheel_joint_geometry_2d(frames[0], frames[1], report.settings);
            }
        }
    }
}

fn frame(world: &World, hierarchy: &mut HashMap<Entity, HierarchyTransform>, entity: Entity) -> Option<WheelJointFrame2D> {
    let local = world.get::<LocalTransform>(entity)?;
    let node = hierarchy_transform(world, entity, hierarchy);
    if !node.complete { return None; }
    WheelJointFrame2D::from_transform(TransformFrame::new(node.matrix, local))
}

fn binding_id(binding: RuntimeBodyBinding) -> Option<u64> {
    match binding {
        RuntimeBodyBinding::Unassigned => None,
        RuntimeBodyBinding::Entity { stable_id, .. } | RuntimeBodyBinding::Missing(stable_id) => Some(stable_id),
    }
}

fn refresh_binding(world: &mut World, owner: Entity, binding: RuntimeBodyBinding, ids: &mut Option<HashMap<u64, Option<Entity>>>) -> RuntimeBodyBinding {
    let relative = match binding {
        RuntimeBodyBinding::Unassigned => return binding,
        RuntimeBodyBinding::Entity { entity, stable_id } => RelativeBodyBinding2D::Entity { entity, stable_id },
        RuntimeBodyBinding::Missing(stable_id) => RelativeBodyBinding2D::Missing(stable_id),
    };
    match resolve_binding(world, owner, relative, ids) {
        RelativeBodyBinding2D::World => RuntimeBodyBinding::Unassigned,
        RelativeBodyBinding2D::Entity { entity, stable_id } => {
            let resolved = RuntimeBodyBinding::Entity { entity, stable_id };
            if resolved == binding || same_wheel_scene(world, owner, entity) { resolved } else { RuntimeBodyBinding::Missing(stable_id) }
        }
        RelativeBodyBinding2D::Missing(stable_id) => RuntimeBodyBinding::Missing(stable_id),
    }
}

fn same_wheel_scene(world: &World, owner: Entity, target: Entity) -> bool {
    same_scene(world, owner, target) && world.get_resource::<WheelJointSceneFilter2D>().is_none_or(|filter| (filter.0)(world, owner, target))
}

mod drive;
#[cfg(test)]
mod tests;
