use bevy_ecs::prelude::{Component, Entity};

/// Position among an entity's siblings, including the scene roots.
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SiblingIndex(pub u32);

/// Scene record position used to preserve the order of equal sibling indices on reload.
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub struct SiblingOrdinal(pub usize);

/// A sort key for roots or children of the same parent. Unordered live entities use their ECS index.
pub fn sibling_sort_key(entity: Entity, index: Option<&SiblingIndex>, ordinal: Option<&SiblingOrdinal>) -> (u32, usize, u32) {
    let entity_index = entity.index_u32();
    (index.map_or(entity_index, |i| i.0), ordinal.map_or(usize::MAX, |i| i.0), entity_index)
}
