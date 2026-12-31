//! Scene serialization helpers for `Ragdoll3D`.

pub use crate::ragdoll_3d::Ragdoll3D;
use super::EntityRecord;
use bevy_ecs::prelude::*;

pub(super) fn capture(world: &World, entity: Entity) -> Option<Ragdoll3D> {
    world.get::<Ragdoll3D>(entity).cloned()
}

pub(super) fn insert(record: &EntityRecord, cmd: &mut EntityWorldMut<'_>) {
    if let Some(ragdoll) = &record.ragdoll_3d {
        cmd.insert(ragdoll.clone());
    }
}
