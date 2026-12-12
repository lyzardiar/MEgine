//! Hierarchy object locks for Inspector authoring. Inspector pinning only selects the owner.
use crate::state::EditorState;
use me_ecs::{Entity, ParentEntity, World};

pub(crate) fn object_locked(state: &EditorState, world: &World, mut entity: Entity) -> bool {
    if state.locked_entities.is_empty() { return false; }
    // Walk live parents so reparenting while a draft or popup is open takes effect.
    for _ in 0..=world.entities().len() {
        if state.locked_entities.contains(&entity.to_bits()) { return true; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return false; };
        entity = parent.0;
    }
    true // Malformed cyclic hierarchy.
}

#[cfg(test)]
mod tests;
