use super::{PhysicsWorld2D, PolygonColliderDiagnostic2D};
use crate::{PhysicsEvents2D, PhysicsRayHit2D, QueryFilter2D, events2d::order_key};
use me_app::Time;
use me_base::Vec2;
use me_ecs::{Entity, World};

#[derive(Clone, Copy, Debug)]
pub struct PhysicsRayProbe2D {
    pub origin: Vec2,
    pub direction: Vec2,
    pub max_toi: f32,
    pub solid: bool,
    pub filter: QueryFilter2D,
}

#[derive(Clone, Copy, Debug)]
pub struct PhysicsBodySample2D {
    pub position: Vec2,
    pub center_of_mass: Vec2,
    pub angle: f32,
    pub linear_velocity: Vec2,
    pub angular_velocity: f32,
    pub mass: f32,
    pub angular_inertia: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct PhysicsContactSample2D {
    pub entity_a: Entity,
    pub entity_b: Entity,
    pub point: Vec2,
    pub normal_a_to_b: Vec2,
    pub separation: f32,
}

#[derive(Clone, Debug)]
pub struct PhysicsStepSample2D {
    pub fixed_step: u64,
    pub fixed_dt: f32,
    pub rays: Vec<Vec<PhysicsRayHit2D>>,
    pub points: Vec<Vec<Entity>>,
    pub bodies: Vec<Option<PhysicsBodySample2D>>,
    pub contacts: Vec<PhysicsContactSample2D>,
    pub polygon_diagnostics: Vec<(Entity, PolygonColliderDiagnostic2D)>,
    pub events: PhysicsEvents2D,
}

impl PhysicsWorld2D {
    /// Drive the velocity or sleep boundary of a live dynamic body in a physics probe.
    /// Pose changes still go through the normal fixed-step transform or queued reset entry.
    #[doc(hidden)]
    pub fn set_probe_body_motion(&mut self, entity: Entity, linear: Vec2, angular: f32, sleep: bool) -> bool {
        let Some(handle) = self.body_handle(entity) else { return false; };
        let body = &mut self.rigid_body_set[handle];
        if !body.is_dynamic() || !linear.is_finite() || !angular.is_finite() { return false; }
        if sleep { body.sleep(); }
        else {
            body.set_linvel(linear, true);
            body.set_angvel(angular, true);
            body.wake_up(true);
        }
        true
    }
}

/// Read F0 after `sync_bodies_and_colliders_2d`, then sample after each `App::tick_fixed_once`.
/// Probes retain input order. Events use the host's frame buffer, so use one fixed step per frame for step-level event reports.
pub fn sample_physics_2d(
    world: &World, rays: &[PhysicsRayProbe2D], points: &[(Vec2, QueryFilter2D)], bodies: &[Entity],
) -> PhysicsStepSample2D {
    let physics = world.resource::<PhysicsWorld2D>();
    let mut contacts = Vec::new();
    for pair in physics.narrow_phase.contact_pairs() {
        let (Some(a), Some(b)) = (physics.collider_entity(pair.collider1), physics.collider_entity(pair.collider2)) else { continue };
        let swap = order_key(&physics.orders, a) > order_key(&physics.orders, b);
        let (entity_a, entity_b) = if swap { (b, a) } else { (a, b) };
        for manifold in pair.solver_manifolds() {
            let normal_a_to_b = if swap { -manifold.data.normal } else { manifold.data.normal };
            for contact in &manifold.data.solver_contacts {
                let (a, b) = manifold.data.solver_contact_world_points(contact, &physics.rigid_body_set);
                contacts.push(PhysicsContactSample2D { entity_a, entity_b, point: a * 0.5 + b * 0.5, normal_a_to_b, separation: contact.dist });
            }
        }
    }
    me_base::sort::sort_by(&mut contacts, |a, b| {
        let key = |contact: &PhysicsContactSample2D| (order_key(&physics.orders, contact.entity_a), order_key(&physics.orders, contact.entity_b));
        key(a).cmp(&key(b)).then_with(|| a.point.x.total_cmp(&b.point.x)).then_with(|| a.point.y.total_cmp(&b.point.y))
            .then_with(|| a.normal_a_to_b.x.total_cmp(&b.normal_a_to_b.x)).then_with(|| a.normal_a_to_b.y.total_cmp(&b.normal_a_to_b.y))
            .then_with(|| a.separation.total_cmp(&b.separation))
    });
    let mut polygon_diagnostics: Vec<_> = physics.polygon_cache.keys().filter_map(|&entity| {
        physics.polygon_collider_diagnostic(entity).map(|diagnostic| (entity, diagnostic))
    }).collect();
    me_base::sort::sort_by_key(&mut polygon_diagnostics, |&(entity, _)| order_key(&physics.orders, entity));
    PhysicsStepSample2D {
        fixed_step: physics.fixed_steps,
        fixed_dt: world.get_resource::<Time>().map_or(physics.integration_parameters.dt, |time| time.fixed_dt.max(1e-4)),
        rays: rays.iter().map(|p| physics.raycast_all(p.origin, p.direction, p.max_toi, p.solid, p.filter)).collect(),
        points: points.iter().map(|&(point, filter)| physics.intersect_point(point, filter)).collect(),
        bodies: bodies.iter().map(|&entity| {
            let body = physics.rigid_body_set.get(physics.body_handle(entity)?)?;
            Some(PhysicsBodySample2D { position: body.translation(), center_of_mass: body.center_of_mass(), angle: body.rotation().angle(),
                linear_velocity: body.linvel(), angular_velocity: body.angvel(), mass: body.mass(),
                angular_inertia: body.mass_properties().local_mprops.principal_inertia() })
        }).collect(),
        contacts,
        polygon_diagnostics,
        events: world.resource::<PhysicsEvents2D>().clone(),
    }
}
/// Solver mass properties committed together at a physics publication.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyMassProperties2D {
    pub mass: f32,
    pub local_center_of_mass: Vec2,
    pub world_center_of_mass: Vec2,
    pub inertia: f32,
}

impl BodyMassProperties2D {
    fn is_valid(self) -> bool {
        self.mass.is_finite() && self.mass >= 0.0 && self.inertia.is_finite() && self.inertia >= 0.0
            && self.local_center_of_mass.is_finite() && self.world_center_of_mass.is_finite()
    }
}

#[cfg(test)]
#[test]
fn mp2_invalid_values_reject_the_entire_record() {
    let valid = BodyMassProperties2D { mass: 0.0, local_center_of_mass: Vec2::ZERO, world_center_of_mass: Vec2::new(2.0, -3.0), inertia: 0.0 };
    assert!(valid.is_valid());
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(!BodyMassProperties2D { mass: bad, ..valid }.is_valid());
        assert!(!BodyMassProperties2D { inertia: bad, ..valid }.is_valid());
        for center in [Vec2::new(bad, 0.0), Vec2::new(0.0, bad)] {
            assert!(!BodyMassProperties2D { local_center_of_mass: center, ..valid }.is_valid());
            assert!(!BodyMassProperties2D { world_center_of_mass: center, ..valid }.is_valid());
        }
    }
    assert!(!BodyMassProperties2D { mass: -1.0, ..valid }.is_valid());
    assert!(!BodyMassProperties2D { inertia: -1.0, ..valid }.is_valid());
}

impl PhysicsWorld2D {
    /// Check whether the last physics publication contains any mass records.
    pub fn has_published_body_mass_properties(&self) -> bool { !self.body_mass_properties.is_empty() }

    /// Read the last published record for this binding. The caller checks ECS liveness.
    pub fn body_mass_properties(&self, entity: Entity) -> Option<BodyMassProperties2D> {
        self.body_mass_properties.get(&entity).copied()
    }

    pub(super) fn publish_body_mass_properties(&mut self) {
        self.body_mass_properties.clear();
        self.body_mass_properties.extend(self.entity_to_body.iter().filter_map(|(&entity, binding)| {
            let body = self.rigid_body_set.get(binding.handle)?;
            let properties = BodyMassProperties2D { mass: body.mass(), local_center_of_mass: body.local_center_of_mass(),
                world_center_of_mass: body.center_of_mass(), inertia: body.mass_properties().local_mprops.principal_inertia() };
            properties.is_valid().then_some((entity, properties))
        }));
    }
}

impl PhysicsWorld2D {
    /// Inspect the deferred 2D writes used by the script replay without consuming them.
    #[doc(hidden)]
    pub fn probe_pending_writes(&self) -> [usize; 2] {
        [self.ignored_collisions.pending_count(), self.entity_to_body.values().filter(|binding| binding.display.pending_reset.is_some()).count()]
    }

    /// Drive the mass publication validator with an authored test sample.
    #[doc(hidden)]
    pub fn set_probe_mass_sample(&mut self, entity: Entity, sample: BodyMassProperties2D) {
        self.body_mass_properties.remove(&entity);
        if sample.is_valid() && self.body_handle(entity).is_some() { self.body_mass_properties.insert(entity, sample); }
    }

    #[doc(hidden)]
    pub fn probe_chunk_bounds(&self, entity: Entity, key: [i32; 2]) -> Option<[Vec2; 2]> {
        let bounds = self.collider_set.get(self.chunk_collider_handle(entity, key)?)?.compute_aabb();
        Some([bounds.mins, bounds.maxs])
    }
}
