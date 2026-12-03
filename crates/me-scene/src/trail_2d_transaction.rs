use super::{InverseOp, TxError, entity_from_bits};
use bevy_ecs::system::RunSystemOnce;
use me_ecs::{Entity, LocalTransform, World};
use me_render::{TrailRenderer2D, TrailRuntime2D, trail_2d::prune_trail_history};

#[derive(Clone, Debug)]
pub enum TrailEdit {
    Attach,
    Replace(Box<TrailRenderer2D>),
    Remove,
}

impl TrailEdit {
    pub(super) fn next(&self, entity: Entity, present: bool) -> Result<Option<TrailRenderer2D>, TxError> {
        let bits = entity.to_bits();
        match self {
            Self::Attach if present => Err(TxError::TrailAlreadyAttached(bits)),
            Self::Attach => Ok(Some(TrailRenderer2D::default())),
            Self::Replace(_) | Self::Remove if !present => Err(TxError::MissingTrailComponent(bits)),
            Self::Replace(value) => {
                value.validate().map_err(|field| TxError::InvalidTrailSettings { entity: bits, field })?;
                Ok(Some(value.as_ref().clone()))
            }
            Self::Remove => Ok(None),
        }
    }

    pub fn apply_runtime(&self, world: &mut World, entity: Entity) -> Result<(), TxError> {
        let before = current(world, entity)?;
        let next = self.next(entity, before.is_some())?;
        if before != next.as_ref() {
            let clear = next.as_ref().is_none_or(|value| !value.enabled);
            restore(world, entity, next);
            if clear && world.contains_resource::<TrailRuntime2D>() {
                world.run_system_once(prune_trail_history).expect("trail runtime is installed");
            }
        }
        Ok(())
    }
}

pub(super) fn current(world: &World, entity: Entity) -> Result<Option<&TrailRenderer2D>, TxError> {
    if world.get::<LocalTransform>(entity).is_none() { return Err(TxError::UnknownEntity(entity.to_bits())); }
    Ok(world.get::<TrailRenderer2D>(entity))
}

pub(super) fn apply(world: &mut World, bits: u64, edit: &TrailEdit) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    let previous = current(world, entity)?;
    let next = edit.next(entity, previous.is_some())?;
    if previous == next.as_ref() { return Ok(InverseOp::Noop); }
    let inverse = InverseOp::RestoreTrail(entity, previous.cloned().map(Box::new));
    restore(world, entity, next);
    Ok(inverse)
}

pub(super) fn restore(world: &mut World, entity: Entity, value: Option<TrailRenderer2D>) {
    if let Ok(mut target) = world.get_entity_mut(entity) {
        if let Some(value) = value { target.insert(value); } else { target.remove::<TrailRenderer2D>(); }
    }
}

#[cfg(test)]
#[path = "trail_2d_transaction_tests.rs"]
mod tests;
