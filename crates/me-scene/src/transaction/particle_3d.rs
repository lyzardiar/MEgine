//! Apply and reverse edits to a 3D emitter's author configuration.

use super::{InverseOp, TxError, entity_from_bits};
use me_ecs::{Entity, World};
use me_vfx::ParticleSystem3D;

pub(super) fn validate(world: &World, bits: u64, settings: Option<&ParticleSystem3D>) -> Result<Entity, TxError> {
    let entity = entity_from_bits(bits)?;
    if world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(bits)); }
    if let Some(settings) = settings { settings.validate().map_err(|source| TxError::InvalidParticle3DSettings { entity: bits, source })?; }
    Ok(entity)
}

pub(super) fn apply(world: &mut World, bits: u64, settings: Option<&ParticleSystem3D>) -> Result<InverseOp, TxError> {
    let entity = validate(world, bits, settings)?;
    let previous = world.get::<ParticleSystem3D>(entity);
    if previous == settings { return Ok(InverseOp::Noop); }
    let previous = previous.cloned().map(Box::new);
    restore(world, entity, settings.cloned());
    Ok(InverseOp::RestoreParticle3D(entity, previous))
}

pub(super) fn restore(world: &mut World, entity: Entity, settings: Option<ParticleSystem3D>) {
    if let Ok(mut target) = world.get_entity_mut(entity) {
        if let Some(settings) = settings { target.insert(settings); } else { target.remove::<ParticleSystem3D>(); }
    }
}
