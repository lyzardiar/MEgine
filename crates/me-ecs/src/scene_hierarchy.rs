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
        let Ok((mut active, mut parent)) = self.nodes.get(entity) else { return false };
        if parent.is_none() {
            return active.is_none_or(|flag| flag.0);
        }
        // A valid chain cannot visit more nodes than there are entities.
        for _ in 0..self.nodes.iter().len() {
            if active.is_some_and(|flag| !flag.0) { return false; }
            let Some(link) = parent else { return true };
            entity = link.0;
            let Ok(node) = self.nodes.get(entity) else { return true };
            (active, parent) = node;
        }
        false
    }
}
