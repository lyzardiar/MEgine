use super::component_op::{apply_component, restore_component};
use super::{InverseOp, TxError, entity_from_bits};
use crate::{NavAgent3D, NavAgentRuntime3D, NavMeshLink3D, NavMeshObstacle3D, NavMeshSurface3D, record_keys::{assign_document_ids, scene_record_id}};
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

pub(super) fn apply_link(world: &mut World, bits: u64, link: Option<NavMeshLink3D>) -> Result<InverseOp, TxError> {
    apply_component(
        world,
        bits,
        link.as_ref(),
        |prev, next| Ok(prev != next && prev.copied().map(crate::prefab_diff::nav_link_bits) != next.copied().map(crate::prefab_diff::nav_link_bits)),
        restore_link,
        InverseOp::RestoreNavMeshLink3D,
    )
}

pub(super) fn obstacle_changed(previous: Option<NavMeshObstacle3D>, next: Option<NavMeshObstacle3D>) -> Result<bool, TxError> {
    let bits = crate::prefab_diff::nav_obstacle::bits;
    if previous.map(bits) == next.map(bits) { return Ok(false); }
    if next.is_some_and(|value| !value.is_valid()) { return Err(TxError::InvalidNavObstacle3D); }
    Ok(true)
}

pub(super) fn apply_obstacle(world: &mut World, bits: u64, obstacle: Option<NavMeshObstacle3D>) -> Result<InverseOp, TxError> {
    apply_component(world, bits, obstacle.as_ref(), |p, n| obstacle_changed(p.copied(), n.copied()), restore_obstacle, InverseOp::RestoreNavMeshObstacle3D)
}

pub(super) fn restore_obstacle(world: &mut World, entity: Entity, obstacle: Option<NavMeshObstacle3D>) {
    restore_component(world, entity, obstacle);
}

pub(super) fn assign_link_ids(world: &mut World, inverse_ops: &[InverseOp]) {
    // A failed batch must roll back before the document allocator changes IDs.
    if inverse_ops.iter().any(|op| matches!(op, InverseOp::RestoreNavMeshLink3D(entity, _)
        if world.get::<NavMeshLink3D>(*entity).is_some() && scene_record_id(world, *entity).is_none()))
    {
        assign_document_ids(world);
    }
}

pub(super) fn restore_link(world: &mut World, entity: Entity, link: Option<NavMeshLink3D>) {
    restore_component(world, entity, link);
}

pub(super) fn agent_changed(previous: Option<NavAgent3D>, agent: Option<NavAgent3D>) -> Result<bool, TxError> {
    if let Some(key) = agent.and_then(|value| value.invalid_edit(previous)) { return Err(TxError::InvalidNavAgentField(key)); }
    Ok(previous != agent && previous.map(crate::prefab_diff::nav_agent::bits) != agent.map(crate::prefab_diff::nav_agent::bits))
}

pub(super) fn apply_agent(world: &mut World, bits: u64, agent: Option<NavAgent3D>) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    let owner = world.get_entity(entity).map_err(|_| TxError::UnknownEntity(bits))?;
    let previous = owner.get::<NavAgent3D>().copied();
    if !agent_changed(previous, agent)? { return Ok(InverseOp::Noop); }
    restore_agent(world, entity, agent);
    Ok(InverseOp::RestoreNavAgent3D(entity, previous))
}

pub(super) fn restore_surface(world: &mut World, entity: Entity, surface: Option<NavMeshSurface3D>) {
    restore_component(world, entity, surface);
}

pub(super) fn restore_agent(world: &mut World, entity: Entity, agent: Option<NavAgent3D>) {
    if agent.is_some() {
        restore_component(world, entity, agent);
    } else if let Ok(mut owner) = world.get_entity_mut(entity) {
        owner.remove::<(NavAgent3D, NavAgentRuntime3D)>();
    }
}
