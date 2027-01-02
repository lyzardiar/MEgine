use super::PhysicsWorld2D;
use crate::{RelativeBodyBinding2D, RelativeJoint2D, RelativeJointPose2D, RelativeJointSceneFilter2D, RigidBody2D,
    events2d::{SolidEntityPair, solid_entity_pair}, transforms2d::hierarchy_transform};
use me_base::Vec2;
use me_ecs::{Entity, SceneRecordId, World};
use rapier2d::prelude::*;
use std::collections::{HashMap, HashSet, hash_map::Entry};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelativeJointBindingIssue2D {
    HostInactive, HostNoRigidBody, HostBodyDisabled, HostNotDynamic, HostFrozen, HostBodyUnavailable,
    MissingTarget, SelfConnection, CrossScene, TargetInactive, TargetNoRigidBody, TargetBodyDisabled, TargetFrozen, TargetBodyUnavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelativeJointStatus2D {
    Disabled,
    Invalid(RelativeJointBindingIssue2D),
    World,
    Entity { entity: Entity, stable_id: u64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelativeJointDiagnostic2D {
    Binding(RelativeJointBindingIssue2D),
    NormalizedInput,
    InvalidLinearDrive,
    InvalidAngularDrive,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RelativeJointBodySample2D {
    pub pose: RelativeJointPose2D,
    pub linear_velocity: Vec2,
    pub angular_velocity: f32,
    pub mass: f32,
    pub inertia: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RelativeJointReport2D {
    pub fixed_step: u64,
    pub fixed_dt: f32,
    pub owner: Entity,
    pub stable_id: Option<u64>,
    pub settings: RelativeJoint2D,
    pub status: RelativeJointStatus2D,
    pub linear_impulse: Vec2,
    pub angular_impulse: f32,
    pub diagnostics: Vec<RelativeJointDiagnostic2D>,
    pub diagnostic_count: u64,
    pub owner_body: Option<RelativeJointBodySample2D>,
    pub connected_body: Option<RelativeJointBodySample2D>,
}

#[derive(Default)]
pub(super) struct RelativeJointState {
    reports: HashMap<Entity, RelativeJointReport2D>,
    pub(super) blocked_contacts: HashSet<SolidEntityPair>,
    pub(super) contact_owners: HashSet<Entity>,
}

impl PhysicsWorld2D {
    /// Latest completed fixed step, or the initial synchronization sample at step zero.
    pub fn relative_joint_report(&self, owner: Entity) -> Option<&RelativeJointReport2D> { self.relative_joints.reports.get(&owner) }

    pub(super) fn sync_relative_joints(&mut self, world: &mut World, dt: Option<f32>) -> Vec<(RigidBodyHandle, usize)> {
        if dt.is_none() && self.fixed_steps != 0 { return Vec::new(); }
        if self.relative_joints.reports.is_empty()
            && self.relative_joints.blocked_contacts.is_empty()
            && self.relative_joints.contact_owners.is_empty()
            && !crate::has_live_component::<RelativeJoint2D>(world)
        {
            return Vec::new();
        }
        let mut query = world.query::<(Entity, Option<&SceneRecordId>, &RelativeJoint2D)>();
        let mut owners: Vec<_> = query.iter(world).map(|(entity, id, joint)| (entity, id.map(|id| id.0), *joint)).collect();
        me_base::sort::sort_unstable_by_key(&mut owners, |&(entity, id, _)| (id.is_none(), id.unwrap_or_default(), entity.to_bits()));
        let previous = std::mem::take(&mut self.relative_joints.reports);
        let mut ids = None;
        let mut hierarchy = HashMap::new();
        let mut refreshed = HashSet::new();
        let mut blocked = HashSet::new();
        let mut angular_driven = HashSet::new();
        for (owner, stable_id, mut settings) in owners {
            let mut reported = Vec::new();
            let normalized = settings.normalized();
            if settings.needs_normalization(normalized) { reported.push(RelativeJointDiagnostic2D::NormalizedInput); }
            let binding = resolve_binding(world, owner, settings.connected_body, &mut ids);
            if binding != settings.connected_body {
                settings.connected_body = binding;
                world.get_mut::<RelativeJoint2D>(owner).unwrap().connected_body = binding;
            }
            let mut resolve = |physics: &Self, entity, host| {
                let active = hierarchy_transform(world, entity, &mut hierarchy).active;
                physics.relative_body_handle(world, entity, active, host)
            };
            let mut report = RelativeJointReport2D {
                fixed_step: self.fixed_steps + u64::from(dt.is_some()), fixed_dt: dt.unwrap_or(0.0), owner, stable_id, settings,
                status: RelativeJointStatus2D::Disabled, linear_impulse: Vec2::ZERO, angular_impulse: 0.0, diagnostics: reported,
                diagnostic_count: previous.get(&owner).map_or(0, |report| report.diagnostic_count), owner_body: None, connected_body: None,
            };
            if settings.enabled {
                let host = resolve(self, owner, true);
                let target = match settings.connected_body {
                    RelativeBodyBinding2D::World => Ok((None, RelativeJointStatus2D::World)),
                    RelativeBodyBinding2D::Missing(_) => Err(RelativeJointBindingIssue2D::MissingTarget),
                    RelativeBodyBinding2D::Entity { entity, .. } if entity == owner => Err(RelativeJointBindingIssue2D::SelfConnection),
                    RelativeBodyBinding2D::Entity { entity, .. } if !same_scene(world, owner, entity) => Err(RelativeJointBindingIssue2D::CrossScene),
                    RelativeBodyBinding2D::Entity { entity, stable_id } => resolve(self, entity, false)
                        .map(|b| (Some(b), RelativeJointStatus2D::Entity { entity, stable_id })),
                };
                if let (Ok(a), Ok((b, status))) = (host, target) {
                    report.status = status;
                    if !settings.collide_connected && let RelativeJointStatus2D::Entity { entity, .. } = status {
                        blocked.insert(solid_entity_pair(owner, entity));
                    }
                    if let Some(dt) = dt {
                        for handle in [Some(a), b].into_iter().flatten().filter(|&handle| refreshed.insert(handle)) {
                            self.rigid_body_set[handle].recompute_mass_properties_from_colliders(&self.collider_set);
                        }
                        angular_driven.extend(self.drive_relative_joint(a, b,
                            RelativeJoint2D { connected_body: settings.connected_body, ..normalized }, dt, &mut report).into_iter().flatten());
                    }
                } else {
                    let mut issues = [host.err(), target.err()].into_iter().flatten();
                    let primary = issues.next().expect("invalid binding has a reason");
                    report.status = RelativeJointStatus2D::Invalid(primary);
                    report.diagnostics.extend(std::iter::once(primary).chain(issues).map(RelativeJointDiagnostic2D::Binding));
                }
            }
            for diagnostic in &report.diagnostics {
                let already_reported = previous.get(&owner).is_some_and(|previous| previous.diagnostics.contains(diagnostic)
                    && (!matches!(diagnostic, RelativeJointDiagnostic2D::Binding(_)) || binding_id(previous.settings.connected_body) == binding_id(settings.connected_body)));
                if !already_reported {
                    report.diagnostic_count += 1;
                    tracing::warn!(?owner, ?stable_id, ?diagnostic, "RelativeJoint2D");
                }
            }
            self.relative_joints.reports.insert(owner, report);
        }
        self.sync_relative_contact_hooks(blocked);
        dt.map_or_else(Vec::new, |dt| self.refine_relative_angular_integration(angular_driven, dt))
    }

    fn refine_relative_angular_integration(&mut self, angular_driven: HashSet<RigidBodyHandle>, dt: f32) -> Vec<(RigidBodyHandle, usize)> {
        // Rapier advances by atan(omega * substep), with an error bounded by angle^3 / (3 * n^2)
        // at constant speed over n substeps. Refine the affected solve groups for this step only.
        const ANGULAR_ERROR_RAD: f64 = 2e-6;
        const MAX_SUBSTEPS: usize = 256;
        let base = self.integration_parameters.num_solver_iterations;
        let mut saved = Vec::new();
        let mut handles: Vec<_> = angular_driven.into_iter().collect();
        me_base::sort::sort_unstable_by_key(&mut handles, |handle| handle.into_raw_parts());
        for handle in handles {
            let body = &self.rigid_body_set[handle];
            let angle = f64::from(body.angvel().abs()) * f64::from(dt);
            let required = (angle.powi(3) / (3.0 * ANGULAR_ERROR_RAD)).sqrt().ceil() as usize;
            let substeps = required.min(MAX_SUBSTEPS).next_power_of_two();
            let extra = substeps.saturating_sub(base);
            let previous = body.additional_solver_iterations();
            if extra > previous {
                self.rigid_body_set[handle].set_additional_solver_iterations(extra);
                saved.push((handle, previous));
            }
        }
        saved
    }

    fn relative_body_handle(&self, world: &World, entity: Entity, active: bool, host: bool) -> Result<RigidBodyHandle, RelativeJointBindingIssue2D> {
        use RelativeJointBindingIssue2D::*;
        if !active { return Err(if host { HostInactive } else { TargetInactive }); }
        let config = world.get::<RigidBody2D>(entity).ok_or(if host { HostNoRigidBody } else { TargetNoRigidBody })?;
        if !config.enabled { return Err(if host { HostBodyDisabled } else { TargetBodyDisabled }); }
        if host && config.kind != crate::BodyKind::Dynamic { return Err(HostNotDynamic); }
        let binding = self.entity_to_body.get(&entity).filter(|binding| self.rigid_body_set.contains(binding.handle))
            .ok_or(if host { HostBodyUnavailable } else { TargetBodyUnavailable })?;
        if binding.frozen.is_some() { return Err(if host { HostFrozen } else { TargetFrozen }); }
        Ok(binding.handle)
    }

    fn sync_relative_contact_hooks(&mut self, blocked: HashSet<SolidEntityPair>) {
        if blocked == self.relative_joints.blocked_contacts { return; }
        let owners: HashSet<_> = blocked.iter().flat_map(|&(a, b)| [a, b]).collect();
        let previous = std::mem::replace(&mut self.relative_joints.contact_owners, owners);
        let mut handles: Vec<_> = previous.symmetric_difference(&self.relative_joints.contact_owners)
            .flat_map(|&owner| self.collider_handles(owner)).collect();
        me_base::sort::sort_unstable_by_key(&mut handles, |handle| handle.into_raw_parts());
        for handle in handles { self.sync_contact_hooks(handle); }
        self.relative_joints.blocked_contacts = blocked;
    }

    pub(super) fn finish_relative_joint_reports(&mut self) {
        let body = |entity| {
            let binding = self.entity_to_body.get(&entity)?;
            let body = self.rigid_body_set.get(binding.handle)?;
            Some(RelativeJointBodySample2D { pose: pose(body), linear_velocity: body.linvel(), angular_velocity: body.angvel(),
                mass: body.mass(), inertia: body.mass_properties().local_mprops.principal_inertia() })
        };
        for report in self.relative_joints.reports.values_mut() {
            report.owner_body = body(report.owner);
            report.connected_body = match report.settings.connected_body {
                RelativeBodyBinding2D::Entity { entity, .. } => body(entity),
                _ => None,
            };
        }
    }
}

fn binding_id(binding: RelativeBodyBinding2D) -> Option<u64> {
    match binding {
        RelativeBodyBinding2D::World => None,
        RelativeBodyBinding2D::Entity { stable_id, .. } | RelativeBodyBinding2D::Missing(stable_id) => Some(stable_id),
    }
}

fn same_scene(world: &World, owner: Entity, target: Entity) -> bool {
    world.get_resource::<RelativeJointSceneFilter2D>().is_none_or(|filter| (filter.0)(world, owner, target))
}

fn resolve_binding(world: &mut World, owner: Entity, binding: RelativeBodyBinding2D, ids: &mut Option<HashMap<u64, Option<Entity>>>) -> RelativeBodyBinding2D {
    let Some(stable_id) = binding_id(binding) else { return binding; };
    if let RelativeBodyBinding2D::Entity { entity, .. } = binding
        && world.get_entity(entity).is_ok()
        && world.get::<SceneRecordId>(entity).map_or(entity.to_bits(), |id| id.0) == stable_id
    {
        return binding;
    }
    let ids = ids.get_or_insert_with(|| {
        let mut ids = HashMap::new();
        for (entity, id) in world.query::<(Entity, &SceneRecordId)>().iter(world) {
            match ids.entry(id.0) {
                Entry::Vacant(entry) => { entry.insert(Some(entity)); }
                Entry::Occupied(mut entry) => { entry.insert(None); }
            }
        }
        ids
    });
    ids.get(&stable_id).copied().flatten().filter(|&entity| same_scene(world, owner, entity))
        .map_or(RelativeBodyBinding2D::Missing(stable_id), |entity| RelativeBodyBinding2D::Entity { entity, stable_id })
}

fn pose(body: &RigidBody) -> RelativeJointPose2D {
    RelativeJointPose2D { position: body.translation(), angle_rad: body.rotation().angle() }
}

mod drive;
#[cfg(test)]
mod tests;
