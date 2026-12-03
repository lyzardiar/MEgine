use super::{InverseOp, TxError, entity_from_bits};
use crate::SerializedSpriteSkin2D;
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_render::sprite_skin::{SharedSpriteSkeleton2D, SpriteSkin2D};

pub(super) fn target(world: &World, entity_bits: u64) -> Result<Entity, TxError> {
    let entity = entity_from_bits(entity_bits)?;
    world.get::<LocalTransform>(entity).map(|_| entity).ok_or(TxError::UnknownEntity(entity_bits))
}

pub(super) fn apply(world: &mut World, entity_bits: u64, value: Option<&SerializedSpriteSkin2D>) -> Result<InverseOp, TxError> {
    let entity = target(world, entity_bits)?;
    let before = world.get::<SpriteSkin2D>(entity).map(SerializedSpriteSkin2D::from);
    if before.as_ref() == value { return Ok(InverseOp::Noop); }
    restore(world, entity, value);
    Ok(InverseOp::RestoreSpriteSkin2D(entity, before))
}

pub(super) fn apply_shared(world: &mut World, entity_bits: u64, value: Option<&SharedSpriteSkeleton2D>) -> Result<InverseOp, TxError> {
    let entity = target(world, entity_bits)?;
    let before = world.get::<SharedSpriteSkeleton2D>(entity).cloned();
    if before.as_ref() == value { return Ok(InverseOp::Noop); }
    restore_shared(world, entity, value);
    Ok(InverseOp::RestoreSharedSpriteSkeleton2D(entity, before))
}

pub(super) fn restore_shared(world: &mut World, entity: Entity, value: Option<&SharedSpriteSkeleton2D>) {
    if let Ok(mut live) = world.get_entity_mut(entity) {
        if let Some(root) = value { live.insert(root.clone()); }
        else { live.remove::<SharedSpriteSkeleton2D>(); }
    }
}

pub(super) fn restore(world: &mut World, entity: Entity, value: Option<&SerializedSpriteSkin2D>) {
    if let Ok(mut live) = world.get_entity_mut(entity) {
        if let Some(skin) = value { live.insert(SpriteSkin2D::from(skin)); }
        else { live.remove::<SpriteSkin2D>(); }
    }
}
