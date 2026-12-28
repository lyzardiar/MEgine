use super::{ColliderSlot, PhysicsWorld2D};
use crate::{BuoyancyEffector2D, BuoyancyStatus2D, buoyancy_effector2d::resolve_buoyancy_surface_2d};
use me_base::Vec2;
use me_ecs::{Entity, HierarchyOrder, SceneRecordId, World};
use rapier2d::{glamx::glam::DVec2, prelude::*};
use std::collections::HashMap;

mod geometry;
use geometry::ImmersionShape;
#[cfg(test)]
mod tests;

/// Per-liquid, per-body measurements from the latest fixed step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuoyancyImmersionSample2D {
    pub liquid: Entity,
    pub liquid_id: Option<u64>,
    pub body: Entity,
    pub body_id: Option<u64>,
    pub shape_count: u32,
    pub total_area: f64,
    pub submerged_area: f64,
    pub centroid: Option<[f64; 2]>,
    pub fraction: f64,
    pub force_y: f64,
    pub torque: f64,
}

/// Mass properties, net liquid impulses, and solver velocities for a target body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuoyancyBodySample2D {
    pub body: Entity,
    pub body_id: Option<u64>,
    pub mass: f64,
    pub inertia: f64,
    pub center: [f32; 2],
    pub linear_impulse: [f32; 2],
    pub angular_impulse: f32,
    pub linear_before: [f32; 2],
    pub linear_after: [f32; 2],
    pub angular_before: f32,
    pub angular_after: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuoyancyStepReport2D {
    pub step: u64,
    pub immersions: Vec<BuoyancyImmersionSample2D>,
    pub bodies: Vec<BuoyancyBodySample2D>,
}

struct Liquid {
    entity: Entity,
    id: Option<u64>,
    config: BuoyancyEffector2D,
    height: f64,
}

struct TargetShape {
    entity: Entity,
    slot: ColliderSlot,
    group: u32,
    geometry: ImmersionShape,
}

#[derive(Default)]
struct Loads {
    force_y: f64,
    torque: f64,
    linear_rate: f64,
    angular_rate: f64,
}

impl PhysicsWorld2D {
    /// Capture subsequent fixed-step measurements until capture is disabled.
    pub fn set_buoyancy_step_capture(&mut self, enabled: bool) {
        self.buoyancy_capture_enabled = enabled;
        if !enabled { self.buoyancy_reports.clear(); }
    }

    pub fn buoyancy_step_report(&self) -> Option<&BuoyancyStepReport2D> { self.buoyancy_reports.last() }

    /// Drain the captured measurements in fixed-step order, including intermediate substeps.
    pub fn take_buoyancy_step_reports(&mut self) -> Vec<BuoyancyStepReport2D> { std::mem::take(&mut self.buoyancy_reports) }

    pub(super) fn apply_buoyancy_effectors(&mut self, world: &mut World, dt: f32) {
        if self.buoyancy_capture_enabled {
            self.buoyancy_reports.push(BuoyancyStepReport2D { step: self.fixed_steps + 1, ..Default::default() });
        }
        if !dt.is_finite() || dt <= 0.0 { return; }
        if !self.buoyancy_capture_enabled && !super::has_live_component::<BuoyancyEffector2D>(world) { return; }

        let mut hierarchy = std::mem::take(&mut self.scratch.buoyancy_hierarchy);
        hierarchy.clear();
        let mut query = world.query::<(Entity, &BuoyancyEffector2D)>();
        let mut liquids: Vec<_> = query.iter(world).filter_map(|(entity, config)| {
            let config = config.normalized();
            let source = resolve_buoyancy_surface_2d(world, entity, config, &mut hierarchy);
            if source.status != BuoyancyStatus2D::Configured { return None; }
            let id = self.buoyancy_capture_enabled.then(|| stable_id(world, entity)).flatten();
            Some(Liquid { entity, id, config, height: f64::from(source.height?) })
        }).collect();
        self.scratch.buoyancy_hierarchy = hierarchy;
        if liquids.is_empty() && !self.buoyancy_capture_enabled { return; }
        me_base::sort::sort_unstable_by_key(&mut liquids, |liquid| order(world, liquid.entity));

        let mut shapes_by_body = if liquids.is_empty() { HashMap::new() } else { self.buoyancy_shapes(world) };
        let mut bodies: Vec<_> = self.entity_to_body.iter().filter_map(|(&entity, binding)| {
            let body = self.rigid_body_set.get(binding.handle)?;
            (binding.frozen.is_none() && body.is_enabled() && body.is_dynamic()
                && (self.buoyancy_capture_enabled || shapes_by_body.contains_key(&binding.handle))).then_some((entity, binding.handle))
        }).collect();
        me_base::sort::sort_unstable_by_key(&mut bodies, |(entity, _)| order(world, *entity));

        let gravity_down = f64::from((-self.gravity.y).max(0.0));
        for (entity, handle) in bodies {
            self.ensure_mass_properties(entity);
            let body = &mut self.rigid_body_set[handle];
            let mass = f64::from(body.mass());
            let center = body.center_of_mass();
            let linear = body.linvel();
            let angular = body.angvel();
            let inverse_mass = body.mass_properties().effective_inv_mass;
            let inverse_inertia = body.mass_properties().effective_world_inv_inertia;
            if !mass.is_finite() || mass <= 0.0 || !center.is_finite() || !linear.is_finite() || !angular.is_finite()
                || !inverse_mass.is_finite() || !inverse_inertia.is_finite() { continue; }

            let mut loads = Loads::default();
            let body_id = self.buoyancy_capture_enabled.then(|| stable_id(world, entity)).flatten();
            let shapes = shapes_by_body.remove(&handle).unwrap_or_default();
            for liquid in liquids.iter().filter(|liquid| liquid.entity != entity) {
                let sample = liquid.sample(entity, body_id, center.as_dvec2(), &shapes, gravity_down);
                if sample.shape_count == 0 { continue; }
                loads.force_y += sample.force_y;
                loads.torque += sample.torque;
                loads.linear_rate += f64::from(liquid.config.linear_drag) * sample.fraction;
                loads.angular_rate += f64::from(liquid.config.angular_drag) * sample.fraction;
                if let Some(report) = self.buoyancy_reports.last_mut() { report.immersions.push(sample); }
            }

            let (linear_impulse, angular_impulse) = loads.impulses(f64::from(dt), mass, linear, angular, inverse_mass, inverse_inertia).unwrap_or_default();
            if linear_impulse != Vec2::ZERO { body.apply_impulse(linear_impulse, true); }
            if angular_impulse != 0.0 { body.apply_torque_impulse(angular_impulse, true); }
            if let Some(report) = self.buoyancy_reports.last_mut() {
                report.bodies.push(BuoyancyBodySample2D {
                    body: entity, body_id, mass,
                    inertia: f64::from(body.mass_properties().local_mprops.principal_inertia()), center: center.to_array(),
                    linear_impulse: linear_impulse.to_array(), angular_impulse, linear_before: linear.to_array(), angular_before: angular,
                    linear_after: body.linvel().to_array(), angular_after: body.angvel(),
                });
            }
        }
    }

    pub(super) fn finish_buoyancy_step_capture(&mut self) {
        let Some(report) = self.buoyancy_reports.last_mut() else { return; };
        for sample in &mut report.bodies {
            let Some(binding) = self.entity_to_body.get(&sample.body) else { continue; };
            let Some(body) = self.rigid_body_set.get(binding.handle) else { continue; };
            sample.linear_after = body.linvel().to_array();
            sample.angular_after = body.angvel();
        }
    }

    fn buoyancy_shapes(&self, world: &World) -> HashMap<RigidBodyHandle, Vec<TargetShape>> {
        let mut targets = HashMap::<_, Vec<_>>::new();
        for (&handle, owner) in &self.collider_to_entity {
            if owner.slot != ColliderSlot::Single || owner.is_sensor || self.composites.consumes(owner.entity) || self.composite_colliders.contains_key(&handle) { continue; }
            let Some(collider) = self.collider_set.get(handle).filter(|collider| collider.is_enabled() && !collider.is_sensor()) else { continue; };
            let Some((parent, offset)) = collider.parent().zip(collider.position_wrt_parent()) else { continue; };
            let Some(body) = self.rigid_body_set.get(parent).filter(|body| body.is_enabled() && body.is_dynamic()) else { continue; };
            let Some(geometry) = ImmersionShape::from_shape(collider.shape(), *body.position() * *offset) else { continue; };
            targets.entry(parent).or_default().push(TargetShape { entity: owner.entity, slot: owner.slot, group: owner.group, geometry });
        }
        for shapes in targets.values_mut() {
            me_base::sort::sort_unstable_by_key(shapes, |shape| (order(world, shape.entity), shape.slot));
        }
        targets
    }
}

impl Liquid {
    fn sample(&self, body: Entity, body_id: Option<u64>, center: DVec2, shapes: &[TargetShape], gravity_down: f64) -> BuoyancyImmersionSample2D {
        let mut total_area = 0.0;
        let mut submerged_area = 0.0;
        let mut moment = DVec2::ZERO;
        let mut shape_count = 0;
        for shape in shapes.iter().filter(|shape| self.config.affected_layers & shape.group != 0) {
            let sample = shape.geometry.sample(self.height);
            total_area += sample.total_area;
            submerged_area += sample.area;
            if let Some(centroid) = sample.centroid { moment += centroid * sample.area; }
            shape_count += 1;
        }
        let (centroid, fraction, force_y, torque) = if submerged_area > 0.0 {
            let centroid = moment / submerged_area;
            let force_y = f64::from(self.config.density) * gravity_down * submerged_area;
            (Some(centroid.to_array()), (submerged_area / total_area).clamp(0.0, 1.0), force_y, (centroid.x - center.x) * force_y)
        } else {
            (None, 0.0, 0.0, 0.0)
        };
        BuoyancyImmersionSample2D {
            liquid: self.entity, liquid_id: self.id, body, body_id,
            shape_count, total_area, submerged_area, centroid, fraction, force_y, torque,
        }
    }
}

impl Loads {
    fn impulses(&self, dt: f64, mass: f64, linear: Vec2, angular: f32, inverse_mass: Vec2, inverse_inertia: f32) -> Option<(Vec2, f32)> {
        let linear_drag = linear.as_dvec2() * -drag_fraction(dt * self.linear_rate);
        let net_linear = linear_drag * mass + DVec2::new(0.0, dt * self.force_y);
        let net_x = checked_axis(net_linear.x, linear.x, inverse_mass.x, true)?;
        let net_y = checked_axis(net_linear.y, linear.y, inverse_mass.y, self.force_y == 0.0)?;
        let net_angular = if inverse_inertia > 0.0 {
            let angular_drag = -f64::from(angular) * drag_fraction(dt * self.angular_rate);
            checked_axis(dt * self.torque + angular_drag / f64::from(inverse_inertia), angular, inverse_inertia, self.torque == 0.0)?
        } else {
            0.0
        };
        Some((Vec2::new(net_x, net_y), net_angular))
    }
}

fn drag_fraction(scaled_rate: f64) -> f64 { scaled_rate / (1.0 + scaled_rate) }

fn checked_axis(impulse: f64, velocity: f32, inverse: f32, drag_only: bool) -> Option<f32> {
    if inverse <= 0.0 || impulse == 0.0 { return Some(0.0); }
    let limit = f64::from(f32::MAX);
    let predicted = f64::from(velocity) + impulse * f64::from(inverse);
    if !impulse.is_finite() || impulse.abs() > limit || !predicted.is_finite() || predicted.abs() > limit { return None; }
    let mut impulse = if drag_only {
        // The rounded mass and inverse mass may not multiply to exactly one in the solver.
        let stop = -f64::from(velocity) / f64::from(inverse);
        let mut limited = impulse.clamp(stop.min(0.0), stop.max(0.0)) as f32;
        if f64::from(limited).abs() > stop.abs() { limited = f32::from_bits(limited.to_bits() - 1); }
        limited
    } else {
        impulse as f32
    };
    let result = velocity + impulse * inverse;
    if result == velocity { impulse = 0.0; }
    result.is_finite().then_some(impulse)
}

fn order(world: &World, entity: Entity) -> (u32, u64) {
    (world.get::<HierarchyOrder>(entity).map_or(u32::MAX, |order| order.0), entity.to_bits())
}

fn stable_id(world: &World, entity: Entity) -> Option<u64> { world.get::<SceneRecordId>(entity).map(|id| id.0) }
