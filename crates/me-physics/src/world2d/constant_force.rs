use super::{Diagnostic, PhysicsWorld2D};
use crate::ConstantForce2D;
use me_base::Vec2;
use me_ecs::{Entity, World};
use rapier2d::prelude::RigidBody;

#[cfg(test)]
mod tests;

impl PhysicsWorld2D {
    pub(super) fn apply_constant_forces(&mut self, world: &mut World, dt: f32) {
        if !crate::has_live_component::<ConstantForce2D>(world) { return; }
        let mut query = world.query::<(Entity, &ConstantForce2D)>();
        for (entity, config) in query.iter(world) {
            if !config.enabled { continue; }
            let Some((handle, lock_rotation)) = self.entity_to_body.get(&entity)
                .filter(|binding| binding.frozen.is_none())
                .map(|binding| (binding.handle, binding.config.lock_rotation)) else { continue; };
            let Some((angle, translation_finite)) = self.rigid_body_set.get(handle)
                .filter(|body| body.is_enabled() && body.is_dynamic())
                .map(|body| (f64::from(body.rotation().angle()), body.translation().is_finite())) else { continue; };
            if !angle.is_finite() || !translation_finite { continue; }
            let config = config.normalized();
            self.ensure_mass_properties(entity);
            let body = &mut self.rigid_body_set[handle];

            let linear = linear_impulse(body, config, angle, f64::from(dt));
            if let Ok(impulse) = linear && impulse != Vec2::ZERO { body.apply_impulse(impulse, true); }
            let angular = if lock_rotation {
                Ok(0.0)
            } else {
                checked_impulse(f64::from(config.torque) * f64::from(dt), body.mass_properties().effective_world_inv_inertia, body.angvel(), false)
            };
            if let Ok(impulse) = angular && impulse != 0.0 { body.apply_torque_impulse(impulse, true); }

            self.constant_force_diagnostic(entity, Diagnostic::ConstantForceLinearOverflow, linear.is_err(), "ConstantForce2D: linear impulse or velocity out of range");
            self.constant_force_diagnostic(entity, Diagnostic::ConstantForceAngularOverflow, angular.is_err(), "ConstantForce2D: angular impulse or velocity out of range");
        }
    }

    fn constant_force_diagnostic(&mut self, entity: Entity, code: Diagnostic, overflow: bool, message: &'static str) {
        if overflow {
            self.warn_once(entity, code, message);
        } else {
            self.diagnostics.remove(&(entity, code));
        }
    }
}

fn linear_impulse(body: &RigidBody, config: ConstantForce2D, angle: f64, dt: f64) -> Result<Vec2, ()> {
    let inverse = body.mass_properties().effective_inv_mass;
    if !inverse.is_finite() { return Ok(Vec2::ZERO); }
    if !responds(inverse.x) && !responds(inverse.y) { return Ok(Vec2::ZERO); }
    let [wx, wy] = config.world_force.map(f64::from);
    let [lx, ly] = config.local_force.map(f64::from);
    let (sin, cos) = angle.sin_cos();
    let tolerance = 8.0 * f64::EPSILON * (wx.abs().max(wy.abs()) + lx.abs().max(ly.abs()));
    let impulse = |force: f64| if force.abs() <= tolerance { 0.0 } else { force * dt };
    let velocity = body.linvel();
    Ok(Vec2::new(checked_impulse(impulse(wx + (cos * lx - sin * ly)), inverse.x, velocity.x, false)?,
        checked_impulse(impulse(wy + (sin * lx + cos * ly)), inverse.y, velocity.y, false)?))
}

fn responds(inverse: f32) -> bool { inverse.is_finite() && inverse > 0.0 }

pub(super) fn checked_impulse(impulse: f64, inverse: f32, velocity: f32, clamp_drag: bool) -> Result<f32, ()> {
    if impulse == 0.0 || !responds(inverse) { return Ok(0.0); }
    let limit = f64::from(f32::MAX);
    if !impulse.is_finite() || impulse.abs() > limit { return Err(()); }
    let delta = impulse * f64::from(inverse);
    let result = f64::from(velocity) + delta;
    if !result.is_finite() || delta.abs() > limit || result.abs() > limit { return Err(()); }
    let impulse = if clamp_drag {
        // Rounded mass and inverse mass may not multiply to exactly one in the solver.
        let stop = -f64::from(velocity) / f64::from(inverse);
        let mut limited = impulse.clamp(stop.min(0.0), stop.max(0.0)) as f32;
        if f64::from(limited).abs() > stop.abs() { limited = f32::from_bits(limited.to_bits() - 1); }
        limited
    } else {
        impulse as f32
    };
    let applied_delta = impulse * inverse;
    if !(velocity + applied_delta).is_finite() { return Err(()); }
    Ok(if applied_delta == 0.0 || velocity + applied_delta == velocity && clamp_drag { 0.0 } else { impulse })
}
