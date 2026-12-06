use super::{InverseOp, TxError, entity_from_bits};
use crate::{NavAgent3D, NavAgentRuntime3D, NavMeshSurface3D};
use me_ecs::{Entity, World};

pub(super) fn apply_surface(world: &mut World, bits: u64, surface: &Option<NavMeshSurface3D>) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    let owner = world.get_entity(entity).map_err(|_| TxError::UnknownEntity(bits))?;
    let previous = owner.get::<NavMeshSurface3D>();
    if previous == surface.as_ref() { return Ok(InverseOp::Noop); }
    let previous = previous.cloned();
    restore_surface(world, entity, surface.clone());
    Ok(InverseOp::RestoreNavMeshSurface3D(entity, previous))
}

pub(super) fn apply_agent(world: &mut World, bits: u64, agent: Option<NavAgent3D>) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    let owner = world.get_entity(entity).map_err(|_| TxError::UnknownEntity(bits))?;
    let previous = owner.get::<NavAgent3D>().copied();
    if previous == agent { return Ok(InverseOp::Noop); }
    restore_agent(world, entity, agent);
    Ok(InverseOp::RestoreNavAgent3D(entity, previous))
}

pub(super) fn restore_surface(world: &mut World, entity: Entity, surface: Option<NavMeshSurface3D>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(surface) = surface { owner.insert(surface); } else { owner.remove::<NavMeshSurface3D>(); }
    }
}

pub(super) fn restore_agent(world: &mut World, entity: Entity, agent: Option<NavAgent3D>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(agent) = agent { owner.insert(agent); } else { owner.remove::<(NavAgent3D, NavAgentRuntime3D)>(); }
    }
}
