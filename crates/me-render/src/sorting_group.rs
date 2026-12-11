use std::collections::{HashMap, HashSet};

use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, ParentEntity, Query, SceneHierarchy, WorldTransform};
use serde::{Deserialize, Serialize};

use crate::{World2dDrawKind, World2dOrder, World2dSortKey, world_sort_key};

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SortingGroup {
    pub enabled: bool,
    pub sorting_layer: String,
    pub order_in_layer: i32,
    pub sort_at_root: bool,
}

impl Default for SortingGroup {
    fn default() -> Self { Self { enabled: true, sorting_layer: "Default".into(), order_in_layer: 0, sort_at_root: false } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum World2dStepKind { Group, Tilemap, Sprite, SpriteShape, Particle, Trail, LineRenderer2D }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct World2dSortStep {
    pub key: World2dSortKey,
    pub entity_bits: u64,
    pub kind: World2dStepKind,
}

#[derive(Clone, Debug, Default)]
pub struct SortingGroups2D {
    prefixes: HashMap<Entity, Vec<World2dSortStep>>,
    invalid: HashSet<Entity>,
}

impl SortingGroups2D {
    pub fn is_empty(&self) -> bool { self.prefixes.is_empty() && self.invalid.is_empty() }

    pub fn path(&self, order: World2dOrder) -> impl Iterator<Item = World2dSortStep> + '_ {
        let entity_bits = order.entity_bits();
        let kind = match order.kind() {
            World2dDrawKind::Tilemap => World2dStepKind::Tilemap,
            World2dDrawKind::Sprite => World2dStepKind::Sprite,
            World2dDrawKind::SpriteShape => World2dStepKind::SpriteShape,
            World2dDrawKind::Particle => World2dStepKind::Particle,
            World2dDrawKind::Trail => World2dStepKind::Trail,
            World2dDrawKind::LineRenderer2D => World2dStepKind::LineRenderer2D,
        };
        self.prefixes.get(&Entity::from_bits(entity_bits)).into_iter().flatten().copied()
            .chain(std::iter::once(World2dSortStep { key: order.key, entity_bits, kind }))
    }

    pub fn compare(&self, a: World2dOrder, b: World2dOrder) -> std::cmp::Ordering {
        if self.is_empty() { a.cmp(&b) } else { self.path(a).cmp(self.path(b)) }
    }

    pub fn root_layer_rank(&self, order: World2dOrder) -> i32 { self.path(order).next().unwrap().key.0 }

    pub(crate) fn includes(&self, entity: Entity) -> bool { !self.invalid.contains(&entity) }
}

type GroupQuery<'w, 's> = Query<'w, 's, (Entity, &'static SortingGroup, &'static WorldTransform, Option<&'static HierarchyOrder>)>;

#[derive(me_ecs::bevy_ecs::system::SystemParam)]
pub(crate) struct SortingGroupQueries<'w, 's> {
    groups: GroupQuery<'w, 's>,
    nodes: Query<'w, 's, (Entity, Option<&'static ParentEntity>)>,
}

impl SortingGroupQueries<'_, '_> {
    pub(crate) fn extract(&self, out: &mut SortingGroups2D, hierarchy: &SceneHierarchy) {
        out.prefixes.clear();
        out.invalid.clear();
        let groups: HashMap<_, _> = self.groups.iter().filter(|(id, config, _, _)| config.enabled && hierarchy.is_active(*id))
            .map(|(id, config, world, order)| {
                let model = world.to_mat4();
                let step = model.is_finite().then(|| World2dSortStep {
                    key: world_sort_key(&config.sorting_layer, config.order_in_layer, model.w_axis.z, id, order),
                    entity_bits: id.to_bits(), kind: World2dStepKind::Group,
                });
                (id, (step, config.sort_at_root))
            }).collect();
        if groups.is_empty() { return; }
        let mut visited = HashSet::new();
        for (entity, _) in &self.nodes {
            visited.clear();
            let mut cursor = Some(entity);
            let mut prefix = Vec::new();
            while let Some(id) = cursor.filter(|id| visited.insert(*id)) {
                if let Some((step, root)) = groups.get(&id) {
                    let Some(step) = step else { out.invalid.insert(entity); break; };
                    prefix.push(*step);
                    if *root { break; }
                }
                cursor = self.nodes.get(id).ok().and_then(|(_, parent)| parent.map(|p| p.0));
            }
            if !prefix.is_empty() {
                prefix.reverse();
                out.prefixes.insert(entity, prefix);
            }
        }
    }
}
