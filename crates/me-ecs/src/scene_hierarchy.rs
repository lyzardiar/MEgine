use crate::ParentEntity;
use bevy_ecs::{prelude::*, system::SystemParam};

/// Local GameObject active flag. Missing components default to active.
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneActive(pub bool);

impl Default for SceneActive {
    fn default() -> Self { Self(true) }
}

/// Local GameObject static flag. Missing components describe dynamic objects.
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneStatic(pub bool);

/// Shared scene layer index. Layer masks clamp indices above 31 to layer 31.
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneLayer(pub u8);

impl SceneLayer {
    pub fn mask(self) -> u32 { 1 << self.0.min(31) }
}

/// Scene-wide DFS preorder index, supplied by the scene hierarchy owner.
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub struct HierarchyOrder(pub u32);

/// Stable authored scene identity, separate from the current ECS entity handle.
#[derive(Component, Clone, Copy, Debug)]
pub struct SceneRecordId(pub u64);

#[derive(SystemParam)]
pub struct SceneHierarchy<'w, 's> {
    nodes: Query<'w, 's, (Option<&'static SceneActive>, Option<&'static ParentEntity>)>,
}

impl SceneHierarchy<'_, '_> {
    pub fn is_active(&self, mut entity: Entity) -> bool {
        let Ok((active, mut parent)) = self.nodes.get(entity) else { return false };
        if active.is_some_and(|flag| !flag.0) { return false; }
        let Some(link) = parent else { return true };
        // Floyd's tortoise-and-hare cycle detection: O(depth) time, O(1) memory, zero allocations.
        let mut hare = Some(link.0);
        loop {
            if let Some(h) = hare {
                hare = match self.nodes.get(h) {
                    Ok((a, Some(p))) if a.is_none_or(|flag| flag.0) => match self.nodes.get(p.0) {
                        Ok((a2, next)) if a2.is_none_or(|flag| flag.0) => next.map(|n| n.0),
                        Ok(_) => return false,
                        Err(_) => None,
                    },
                    Ok((Some(flag), _)) if !flag.0 => return false,
                    _ => None,
                };
                if hare == Some(entity) { return false; }
            }
            let Some(link) = parent else { return true };
            entity = link.0;
            let Ok((next_active, next_parent)) = self.nodes.get(entity) else { return true };
            if next_active.is_some_and(|flag| !flag.0) { return false; }
            parent = next_parent;
        }
    }
}
