use super::{InverseOp, TxError, entity_from_bits};
use crate::{SerializedAudioListener, SerializedAudioSource};
use bevy_ecs::prelude::*;
use me_audio::{AudioListener, AudioSource};
use me_ecs::LocalTransform;

pub(super) fn target(world: &World, entity_bits: u64) -> Result<Entity, TxError> {
    let entity = entity_from_bits(entity_bits)?;
    world.get::<LocalTransform>(entity).map(|_| entity).ok_or(TxError::UnknownEntity(entity_bits))
}

pub(super) fn apply_source(world: &mut World, entity_bits: u64, value: Option<&SerializedAudioSource>) -> Result<InverseOp, TxError> {
    let entity = target(world, entity_bits)?;
    let before = world.get::<AudioSource>(entity).map(SerializedAudioSource::from);
    if before.as_ref() == value { return Ok(InverseOp::Noop); }
    restore_source(world, entity, value);
    Ok(InverseOp::RestoreAudioSource(entity, before))
}

pub(super) fn apply_listener(world: &mut World, entity_bits: u64, present: bool) -> Result<InverseOp, TxError> {
    let entity = target(world, entity_bits)?;
    let before = world.get::<AudioListener>(entity).copied().map(SerializedAudioListener::from);
    if before.is_some() == present { return Ok(InverseOp::Noop); }
    restore_listener(world, entity, present.then(SerializedAudioListener::default));
    Ok(InverseOp::RestoreAudioListener(entity, before))
}

pub(super) fn apply_listener_state(world: &mut World, entity_bits: u64, value: Option<SerializedAudioListener>) -> Result<InverseOp, TxError> {
    let entity = target(world, entity_bits)?;
    let before = world.get::<AudioListener>(entity).copied().map(SerializedAudioListener::from);
    if before == value { return Ok(InverseOp::Noop); }
    restore_listener(world, entity, value);
    Ok(InverseOp::RestoreAudioListener(entity, before))
}

pub(super) fn restore_source(world: &mut World, entity: Entity, value: Option<&SerializedAudioSource>) {
    if let Ok(mut live) = world.get_entity_mut(entity) {
        if let Some(source) = value { live.insert(AudioSource::from(source)); }
        else { live.remove::<AudioSource>(); }
    }
}

pub(super) fn restore_listener(world: &mut World, entity: Entity, value: Option<SerializedAudioListener>) {
    if let Ok(mut live) = world.get_entity_mut(entity) {
        if let Some(listener) = value { live.insert(AudioListener::from(listener)); }
        else { live.remove::<AudioListener>(); }
    }
}
