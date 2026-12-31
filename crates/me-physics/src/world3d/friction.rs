use super::ColliderOwner3D;
use me_base::Vec3;
use rapier3d::prelude::{CoefficientCombineRule, ColliderHandle, ContactModificationContext, ModifiableContacts, PhysicsHooks};
use std::collections::HashMap;

const STATIC_SLIP_SPEED: f32 = 0.01;

pub(super) struct FrictionHooks3D<'a>(pub(super) &'a HashMap<ColliderHandle, ColliderOwner3D>);

impl PhysicsHooks for FrictionHooks3D<'_> {
    fn modify_solver_contacts(&self, context: &mut ContactModificationContext) {
        let static1 = self.0.get(&context.collider1).and_then(|owner| owner.static_friction);
        let static2 = self.0.get(&context.collider2).and_then(|owner| owner.static_friction);
        if static1.is_none() && static2.is_none() { return; }

        let ModifiableContacts::Rigid(manifold) = &mut context.contacts else { return; };
        let body1 = context.rigid_body1.and_then(|handle| context.bodies.get(handle));
        let body2 = context.rigid_body2.and_then(|handle| context.bodies.get(handle));
        if [body1, body2].into_iter().flatten().any(|body| body.is_soft_frame()) { return; }
        let normal = *manifold.normal;
        // Rapier uses one coefficient per manifold. Any sliding point keeps dynamic friction for the manifold.
        let is_resting = manifold.solver_contacts.iter().all(|contact| {
            let v1 = body1.map_or(Vec3::ZERO, |body| body.velocity_at_point(contact.anchor1));
            let v2 = body2.map_or(Vec3::ZERO, |body| body.velocity_at_point(contact.anchor2));
            let relative = v2 - v1;
            let tangent = relative - normal * relative.dot(normal);
            tangent.length_squared() <= STATIC_SLIP_SPEED * STATIC_SLIP_SPEED
        });
        if !is_resting { return; }

        let collider1 = &context.colliders[context.collider1];
        let collider2 = &context.colliders[context.collider2];
        *manifold.friction = CoefficientCombineRule::combine(static1.unwrap_or_else(|| collider1.friction()), static2.unwrap_or_else(|| collider2.friction()),
            collider1.friction_combine_rule(), collider2.friction_combine_rule());
    }
}
