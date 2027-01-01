//! Share hierarchy order across Game, Scene and authoring layouts in one world.
//! Uses tick-epoch component stamps so steady-state frames return the cached `Arc` in O(tables).

use super::*;
use crate::canvas_dirty::{ComponentStamp, has_component_entities};
use bevy_ecs::change_detection::{MAX_CHANGE_AGE, Tick};
use bevy_ecs::component::ComponentId;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_HIERARCHY_EPOCH: AtomicU64 = AtomicU64::new(1);

type HierarchyProbe = (fn(&World) -> Option<ComponentId>, bool);

/// `UiCanvas` tracks membership (`added_ticks` + count) so mutating `sorting_order` keeps the tree cached.
const HIERARCHY_PROBES: [HierarchyProbe; 5] = [
    (|w| w.component_id::<UiCanvas>(), true),
    (|w| w.component_id::<ParentEntity>(), false),
    (|w| w.component_id::<SiblingIndex>(), false),
    (|w| w.component_id::<SiblingOrdinal>(), false),
    (|w| w.component_id::<SceneActive>(), false),
];

#[derive(Resource, Default)]
struct LayoutHierarchy {
    initialized: bool,
    built_tick: Tick,
    archetype_gen: Option<bevy_ecs::archetype::ArchetypeGeneration>,
    ids: [Option<ComponentId>; 5],
    stamps: Vec<ComponentStamp>,
    ancestors: Vec<Entity>,
    epoch: u64,
    tree: Arc<CanvasHierarchy>,
}

impl LayoutHierarchy {
    fn refresh(&mut self, world: &mut World, tree: Arc<CanvasHierarchy>) {
        self.ids = [None; 5];
        self.stamps.clear();
        for (i, &(probe, added_only)) in HIERARCHY_PROBES.iter().enumerate() {
            let id = probe(world);
            self.ids[i] = id;
            if let Some(id) = id {
                self.stamps.push(ComponentStamp::capture(world, id, added_only));
            }
        }
        self.ancestors.clear();
        let mut seen = HashSet::new();
        for &canvas in &tree.canvases {
            let mut cur = canvas;
            while let Some(parent) = world.get::<ParentEntity>(cur).filter(|p| world.get_entity(p.0).is_ok()) {
                if !seen.insert(parent.0) { break; }
                self.ancestors.push(parent.0);
                cur = parent.0;
            }
        }
        self.archetype_gen = Some(world.archetypes().generation());
        self.built_tick = world.increment_change_tick();
        self.epoch = NEXT_HIERARCHY_EPOCH.fetch_add(1, Ordering::Relaxed);
        self.tree = tree;
        self.initialized = true;
    }

    fn is_clean(&self, world: &World) -> bool {
        if !self.initialized || Some(world.archetypes().generation()) != self.archetype_gen {
            return false;
        }
        let this_tick = world.read_change_tick();
        if this_tick.get().wrapping_sub(self.built_tick.get()) >= MAX_CHANGE_AGE {
            return false;
        }
        for (i, &(probe, _)) in HIERARCHY_PROBES.iter().enumerate() {
            if probe(world) != self.ids[i] {
                return false;
            }
        }
        if !self.ancestors.iter().all(|&e| world.get_entity(e).is_ok()) {
            return false;
        }
        self.stamps.iter().all(|stamp| stamp.is_clean(world, self.built_tick, this_tick))
    }
}

pub(super) fn current_with_epoch(world: &mut World) -> Option<(Arc<CanvasHierarchy>, u64)> {
    if !has_component_entities::<UiCanvas>(world) {
        world.remove_resource::<LayoutHierarchy>();
        return None;
    }
    world.init_resource::<LayoutHierarchy>();
    Some(world.resource_scope(|world, mut cache: Mut<LayoutHierarchy>| {
        if !cache.is_clean(world) {
            let tree = Arc::new(CanvasHierarchy::extract(world));
            cache.refresh(world, tree);
        }
        (Arc::clone(&cache.tree), cache.epoch)
    }))
}

#[cfg(test)]
pub(super) fn current(world: &mut World) -> Option<Arc<CanvasHierarchy>> {
    current_with_epoch(world).map(|(tree, _)| tree)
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