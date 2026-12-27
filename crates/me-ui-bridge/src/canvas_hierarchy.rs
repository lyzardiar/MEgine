//! Share hierarchy order across Game, Scene and authoring layouts in one world.

use super::*;
use bevy_ecs::{entity_disabling::DefaultQueryFilters, query::QueryState};
use std::sync::Arc;

type Node = (Entity, Option<Entity>, Option<SiblingIndex>, Option<SiblingOrdinal>, bool, bool);
type NodeQuery = (Entity, Option<&'static ParentEntity>, Option<&'static SiblingIndex>, Option<&'static SiblingOrdinal>, Option<&'static SceneActive>, Has<UiCanvas>);

fn key((entity, parent, index, ordinal, active, canvas): (Entity, Option<&ParentEntity>, Option<&SiblingIndex>, Option<&SiblingOrdinal>, Option<&SceneActive>, bool)) -> Node {
    (entity, parent.map(|p| p.0), index.copied(), ordinal.copied(), active.is_none_or(|flag| flag.0), canvas)
}

#[derive(Resource)]
struct LayoutHierarchy {
    query: QueryState<NodeQuery>,
    nodes: Vec<Node>,
    tree: Arc<CanvasHierarchy>,
}

impl FromWorld for LayoutHierarchy {
    fn from_world(world: &mut World) -> Self {
        // Match iter_entities() in extract, including disabled nodes and their parents.
        let query = world.try_resource_scope(|world, _: Mut<DefaultQueryFilters>| world.query()).unwrap_or_else(|| world.query());
        Self { query, nodes: Vec::new(), tree: Default::default() }
    }
}

pub(super) fn current(world: &mut World) -> Option<Arc<CanvasHierarchy>> {
    if world.try_query::<&UiCanvas>().is_none_or(|mut query| query.iter(world).next().is_none()) {
        world.remove_resource::<LayoutHierarchy>();
        return None;
    }
    // Edits can reorder, remove or reparent nodes several times in a single ECS tick.
    // Compare the actual inputs. Rects, camera bindings, group state and text stay live.
    world.init_resource::<LayoutHierarchy>();
    Some(world.resource_scope(|world, mut cache: Mut<LayoutHierarchy>| {
        let LayoutHierarchy { query, nodes, tree } = &mut *cache;
        if !query.iter(world).map(key).eq(nodes.iter().copied()) {
            nodes.clear();
            nodes.extend(query.iter(world).map(key));
            *tree = Arc::new(CanvasHierarchy::extract(world));
        }
        Arc::clone(tree)
    }))
}

pub(super) fn entities_with<T: Component>(world: &World) -> impl Iterator<Item = Entity> + '_ {
    let component = world.component_id::<T>();
    world.archetypes().iter().filter(move |a| component.is_some_and(|id| a.contains(id))).flat_map(|a| a.entities().iter().map(|row| row.id()))
}

/// Compare only Overlay ancestors. Lexicographic sibling paths give the same DFS order as the full tree.
pub(super) fn first_overlay(world: &mut World) -> Option<Entity> {
    let mut path = Vec::new();
    let mut visited = HashSet::new();
    let mut first = None;
    let mut best = Vec::new();
    'canvas: for entity in entities_with::<UiCanvas>(world) {
        if world.get::<UiCanvas>(entity)?.render_mode != CanvasRenderMode::ScreenSpaceOverlay { continue; }
        path.clear();
        visited.clear();
        let mut node = entity;
        loop {
            if !visited.insert(node) || world.get::<SceneActive>(node).is_some_and(|a| !a.0) { continue 'canvas; }
            path.push(sibling_sort_key(node, world.get::<SiblingIndex>(node), world.get::<SiblingOrdinal>(node)));
            let Some(parent) = world.get::<ParentEntity>(node).filter(|p| world.get_entity(p.0).is_ok()) else { break };
            node = parent.0;
        }
        path.reverse();
        if first.is_none() || path < best {
            std::mem::swap(&mut best, &mut path);
            first = Some(entity);
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_hierarchy_uses_scene_activation_even_on_ecs_disabled_nodes() {
        let mut world = World::new();
        let a = world.spawn((UiCanvas::default(), SiblingIndex(2))).id();
        let b = world.spawn((UiCanvas::default(), SiblingIndex(1), bevy_ecs::entity_disabling::Disabled)).id();
        assert_eq!(first_overlay(&mut world), Some(b));
        assert_eq!(current(&mut world).unwrap().canvases, [b, a]);
        world.entity_mut(b).insert(ParentEntity(a));
        assert_eq!(current(&mut world).unwrap().canvases, [a, b]);
        world.entity_mut(b).insert(SceneActive(false));
        assert_eq!(current(&mut world).unwrap().canvases, [a]);
        world.despawn(a);
        world.entity_mut(b).remove::<SceneActive>();
        assert_eq!(first_overlay(&mut world), Some(b));
    }

    #[test]
    fn canvas_hierarchy_tracks_same_tick_edits_and_reuses_layout_order() {
        let mut world = World::new();
        let a = world.spawn(SiblingIndex(3)).id();
        let b = world.spawn((UiCanvas::default(), SiblingIndex(4))).id();
        let c = world.spawn((UiCanvas::default(), ParentEntity(a), SiblingIndex(5))).id();
        let tree = current(&mut world).unwrap();
        assert_eq!(tree.canvases, [c, b]);
        assert_eq!(first_overlay(&mut world), Some(c));
        world.get_mut::<UiCanvas>(b).unwrap().sorting_order = 1;
        assert!(Arc::ptr_eq(&tree, &current(&mut world).unwrap()));
        world.entity_mut(a).insert(SceneActive(false));
        assert_eq!(current(&mut world).unwrap().canvases, [b]);
        assert_eq!(first_overlay(&mut world), Some(b));
        world.entity_mut(a).remove::<SceneActive>().insert(SiblingIndex(4));
        world.entity_mut(b).insert(SiblingOrdinal(1));
        assert_eq!(current(&mut world).unwrap().canvases, [b, c]);
        world.entity_mut(a).insert(SiblingOrdinal(0));
        assert_eq!(current(&mut world).unwrap().canvases, [c, b]);
        world.entity_mut(c).insert(ParentEntity(b));
        assert_eq!(current(&mut world).unwrap().canvases, [b, c]);
        assert_eq!(first_overlay(&mut world), Some(b));
        world.entity_mut(b).insert(ParentEntity(c));
        assert!(current(&mut world).unwrap().canvases.is_empty());
        assert_eq!(first_overlay(&mut world), None);
        world.despawn(b);
        assert_eq!(first_overlay(&mut world), Some(c));
        assert_eq!(current(&mut world).unwrap().canvases, [c]);
        world.entity_mut(c).remove::<UiCanvas>();
        assert!(current(&mut world).is_none());
        assert!(!world.contains_resource::<LayoutHierarchy>());
    }
}
