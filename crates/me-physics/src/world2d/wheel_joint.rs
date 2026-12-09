use super::{PhysicsWorld2D, RelativeJointBindingIssue2D, RelativeJointBodySample2D, relative_joint::{pose, resolve_binding, same_scene}};
use crate::{RelativeBodyBinding2D, RuntimeBodyBinding, WheelJoint2D, WheelJointFrame2D, WheelJointGeometry2D, wheel_joint_geometry_2d,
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
    Active { entity: Entity, stable_id: u64 },
    SolveUnavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WheelJointDiagnostic2D { Binding(RelativeJointBindingIssue2D), NormalizedInput, SolveUnavailable }

#[derive(Clone, Debug, PartialEq)]
pub struct WheelJointReport2D {
    pub fixed_step: u64,
    pub fixed_dt: f32,
    pub owner: Entity,
    pub stable_id: Option<u64>,
    pub settings: WheelJoint2D,
    pub status: WheelJointStatus2D,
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

    pub(super) fn sync_wheel_joints(&mut self, world: &mut World, dt: Option<f32>) {
        if dt.is_none() && self.fixed_steps != 0 { return; }
        let mut query = world.query::<(Entity, Option<&SceneRecordId>, &WheelJoint2D)>();
        let mut owners: Vec<_> = query.iter(world).map(|(owner, id, joint)| (owner, id.map(|id| id.0), *joint)).collect();
        owners.sort_unstable_by_key(|&(owner, id, _)| (id.is_none(), id.unwrap_or_default(), owner.to_bits()));
        let previous = std::mem::take(&mut self.wheel_joints.reports);
        let mut ids = None;
        let mut hierarchy = HashMap::new();
        let mut rows = Vec::new();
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
                owner, stable_id, settings, status: WheelJointStatus2D::Disabled, anchor_a: None, geometry: None, impulses: [0.0; 3], diagnostics,
                diagnostic_count: 0, owner_body: None, connected_body: None, frames: None, owner_frame };
            if settings.enabled {
                match self.wheel_joint_endpoints(world, &mut hierarchy, owner, binding) {
                    Ok((handles, frames, entity, stable_id)) => {
                        report.frames = Some(frames);
                        report.status = WheelJointStatus2D::Active { entity, stable_id };
                        if wheel_joint_geometry_2d(frames[0], frames[1], settings).is_none() {
                            report.status = WheelJointStatus2D::SolveUnavailable;
                            report.diagnostics.push(WheelJointDiagnostic2D::SolveUnavailable);
                        } else if dt.is_some() {
                            rows.push(drive::Rows::new(self, reports.len(), handles, frames, settings));
                        }
                    }
                    Err(status) => {
                        report.status = status;
                        if let WheelJointStatus2D::Invalid(reason) = status { report.diagnostics.push(WheelJointDiagnostic2D::Binding(reason)); }
                    }
                }
            } else if let Ok((_, frames, _, _)) = self.wheel_joint_endpoints(world, &mut hierarchy, owner, binding) { report.frames = Some(frames); }
            reports.push(report);
        }
        if let Some(dt) = dt { self.solve_wheel_rows(&mut rows, &mut reports, dt); }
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
    }

    fn wheel_joint_endpoints(&self, world: &World, hierarchy: &mut HashMap<Entity, HierarchyTransform>, owner: Entity, binding: RuntimeBodyBinding)
        -> Result<([RigidBodyHandle; 2], [WheelJointFrame2D; 2], Entity, u64), WheelJointStatus2D> {
        use RelativeJointBindingIssue2D::*;
        use WheelJointStatus2D::{Invalid, Unassigned};
        let mut endpoint = |entity, host| {
            let node = hierarchy_transform(world, entity, hierarchy);
            let handle = self.relative_body_handle(world, entity, node.active, host).map_err(Invalid)?;
            let unavailable = Invalid(if host { HostBodyUnavailable } else { TargetBodyUnavailable });
            let mut frame = frame(world, hierarchy, entity).ok_or(unavailable)?;
            let current = pose(&self.rigid_body_set[handle]);
            frame.position = current.position;
            frame.angle_rad = current.angle_rad;
            Ok((handle, frame))
        };
        let a = endpoint(owner, true)?;
        let (entity, stable_id) = match binding {
            RuntimeBodyBinding::Unassigned => return Err(Unassigned),
            RuntimeBodyBinding::Missing(_) => return Err(Invalid(MissingTarget)),
            RuntimeBodyBinding::Entity { entity, stable_id } => (entity, stable_id),
        };
        if entity == owner { return Err(Invalid(SelfConnection)); }
        if !same_scene(world, owner, entity) { return Err(Invalid(CrossScene)); }
        let b = endpoint(entity, false)?;
        Ok(([a.0, b.0], [a.1, b.1], entity, stable_id))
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
    WheelJointFrame2D::from_transform(TransformFrame::new(hierarchy_transform(world, entity, hierarchy).matrix, local))
}

fn binding_id(binding: RuntimeBodyBinding) -> Option<u64> {
    match binding {
        RuntimeBodyBinding::Unassigned => None,
        RuntimeBodyBinding::Entity { stable_id, .. } | RuntimeBodyBinding::Missing(stable_id) => Some(stable_id),
    }
}

fn refresh_binding(world: &mut World, owner: Entity, binding: RuntimeBodyBinding, ids: &mut Option<HashMap<u64, Option<Entity>>>) -> RuntimeBodyBinding {
    let binding = match binding {
        RuntimeBodyBinding::Unassigned => return binding,
        RuntimeBodyBinding::Entity { entity, stable_id } => RelativeBodyBinding2D::Entity { entity, stable_id },
        RuntimeBodyBinding::Missing(stable_id) => RelativeBodyBinding2D::Missing(stable_id),
    };
    match resolve_binding(world, owner, binding, ids) {
        RelativeBodyBinding2D::World => RuntimeBodyBinding::Unassigned,
        RelativeBodyBinding2D::Entity { entity, stable_id } => RuntimeBodyBinding::Entity { entity, stable_id },
        RelativeBodyBinding2D::Missing(stable_id) => RuntimeBodyBinding::Missing(stable_id),
    }
}

mod drive;
#[cfg(test)]
mod tests;
