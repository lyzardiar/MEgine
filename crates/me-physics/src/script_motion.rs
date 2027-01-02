//! Shared Rapier operations for deferred linear forces and immediate impulses.

macro_rules! impl_script_motion {
    ($world:ty, $vector:ty, $available:expr) => {
        impl $world {
            /// Accumulate a world-space force for the next simulation step.
            pub fn apply_force(&mut self, entity: me_ecs::Entity, force: $vector) -> bool {
                if !force.is_finite() || !$available(self, entity) { return false; }
                let Some(handle) = self.body_handle(entity) else { return false; };
                if !self.rigid_body_set.get(handle).is_some_and(|body| body.is_dynamic()) { return false; }
                let total = self.script_forces.get(&handle).map_or(force, |(_, queued)| *queued + force);
                if !total.is_finite() { return false; }
                self.script_forces.insert(handle, (entity, total));
                true
            }

            /// Apply a world-space impulse to the body's center of mass.
            pub fn apply_impulse(&mut self, entity: me_ecs::Entity, impulse: $vector) -> bool {
                if !impulse.is_finite() || !$available(self, entity) { return false; }
                let Some(body) = self.body_handle(entity).and_then(|handle| self.rigid_body_set.get_mut(handle)) else { return false; };
                if !body.is_dynamic() || !(body.linvel() + body.mass_properties().effective_inv_mass * impulse).is_finite() { return false; }
                body.apply_impulse(impulse, true);
                true
            }

            fn begin_script_forces(&mut self, dt: f32) -> Vec<(RigidBodyHandle, $vector)> {
                let mut applied = Vec::new();
                if self.script_forces.is_empty() { return applied; }
                let mut pending: Vec<_> = std::mem::take(&mut self.script_forces).into_iter().collect();
                me_base::sort::sort_unstable_by_key(&mut pending, |&(handle, _)| handle.into_raw_parts());
                for (handle, (entity, force)) in pending {
                    if force == <$vector>::ZERO || !$available(self, entity) { continue; }
                    let Some(body) = self.rigid_body_set.get_mut(handle).filter(|body| body.is_dynamic()) else { continue; };
                    let previous = body.user_force();
                    let total = previous + force;
                    if !total.is_finite() || !(body.linvel() + total * body.mass_properties().effective_inv_mass * dt).is_finite() { continue; }
                    body.add_force(force, true);
                    applied.push((handle, previous));
                }
                applied
            }

            fn end_script_forces(&mut self, applied: Vec<(RigidBodyHandle, $vector)>) {
                for (handle, previous) in applied {
                    let Some(body) = self.rigid_body_set.get_mut(handle) else { continue; };
                    body.reset_forces(false);
                    body.add_force(previous, false);
                }
            }
        }
    };
}
pub(crate) use impl_script_motion;
