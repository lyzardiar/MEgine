//! Cache-friendly `#[repr(C)] + Pod` Transform components and level-bucketed parallel
//! hierarchy propagation with true `bevy_ecs` Change Detection and parallel writeback.

use bevy_ecs::prelude::*;
use bytemuck::{Pod, Zeroable};
use me_base::{
    Affine3A, FieldConstraints, FieldKind, FieldMeta, Mat4, Quat, ReflectedType, SchemaVersion,
    TypeMeta, TypeUuid, Vec3,
};
use me_jobs::par_chunks_mut;
use std::collections::{HashMap, HashSet};

mod display;
pub use display::{RuntimeDisplayBody2D, RuntimeDisplayTransforms};

/// Strictly 48-byte, 16-byte/4-byte aligned POD local transform component.
#[repr(C)]
#[derive(Component, Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct LocalTransform {
    pub translation: [f32; 3],
    pub _pad0: f32,
    pub rotation: [f32; 4], // xyzw unit quaternion
    pub scale: [f32; 3],
    pub _pad1: f32,
}

impl Default for LocalTransform {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl LocalTransform {
    pub const IDENTITY: Self = Self {
        translation: [0.0, 0.0, 0.0],
        _pad0: 0.0,
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
        _pad1: 0.0,
    };

    #[inline]
    pub fn from_trs(translation: Vec3, rotation: Quat, scale: Vec3) -> Self {
        Self {
            translation: translation.to_array(),
            _pad0: 0.0,
            rotation: rotation.to_array(),
            scale: scale.to_array(),
            _pad1: 0.0,
        }
    }

    #[inline]
    pub fn from_translation(t: Vec3) -> Self {
        Self::from_trs(t, Quat::IDENTITY, Vec3::ONE)
    }

    #[inline]
    pub fn translation_vec(&self) -> Vec3 {
        Vec3::from_array(self.translation)
    }

    #[inline]
    pub fn rotation_quat(&self) -> Quat {
        Quat::from_array(self.rotation)
    }

    #[inline]
    pub fn scale_vec(&self) -> Vec3 {
        Vec3::from_array(self.scale)
    }

    #[inline]
    pub fn to_affine(&self) -> Affine3A {
        Affine3A::from_scale_rotation_translation(
            self.scale_vec(),
            self.rotation_quat(),
            self.translation_vec(),
        )
    }
}

impl ReflectedType for LocalTransform {
    fn type_meta() -> TypeMeta {
        static FIELDS: [FieldMeta; 3] = [
            FieldMeta {
                name: "translation",
                kind: FieldKind::Vec3,
                offset: 0,
                size: 12,
                constraints: FieldConstraints {
                    range: None,
                    step: Some(0.05),
                    read_only: false,
                },
            },
            FieldMeta {
                name: "rotation",
                kind: FieldKind::Quat,
                offset: 16,
                size: 16,
                constraints: FieldConstraints {
                    range: None,
                    step: Some(0.01),
                    read_only: false,
                },
            },
            FieldMeta {
                name: "scale",
                kind: FieldKind::Vec3,
                offset: 32,
                size: 12,
                constraints: FieldConstraints {
                    range: None,
                    step: Some(0.05),
                    read_only: false,
                },
            },
        ];
        TypeMeta {
            uuid: TypeUuid::from_name("me.ecs.LocalTransform"),
            name: "me.ecs.LocalTransform",
            version: SchemaVersion(1),
            size: std::mem::size_of::<Self>(),
            align: std::mem::align_of::<Self>(),
            is_pod: true,
            fields: &FIELDS,
        }
    }
}

/// Strictly 64-byte POD world-space transform matrix (`Mat4` column-major).
#[repr(C)]
#[derive(Component, Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct WorldTransform {
    pub matrix: [f32; 16],
}

impl Default for WorldTransform {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl WorldTransform {
    pub const IDENTITY: Self = Self {
        matrix: [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ],
    };

    #[inline]
    pub fn from_affine(affine: Affine3A) -> Self {
        Self {
            matrix: Mat4::from(affine).to_cols_array(),
        }
    }

    #[inline]
    pub fn to_mat4(&self) -> Mat4 {
        Mat4::from_cols_array(&self.matrix)
    }

    #[inline]
    pub fn translation(&self) -> Vec3 {
        Vec3::new(self.matrix[12], self.matrix[13], self.matrix[14])
    }
}

/// Optional parent link for hierarchical transforms.
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ParentEntity(pub Entity);

/// Precomputed hierarchy depth (0 = root, 1 = child of root, ...).
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub struct HierarchyDepth(pub u16);

#[derive(Clone, Copy)]
struct BucketEntry {
    entity: Entity,
    parent_idx: usize, // usize::MAX for roots
    local: LocalTransform,
    world: Affine3A,
    dirty: bool,
}

#[derive(Default)]
struct RebuildScratch {
    raw: Vec<(Entity, LocalTransform, Option<Entity>)>,
    parent_map: HashMap<Entity, Option<Entity>>,
    depth_cache: HashMap<Entity, u32>,
    chain: Vec<Entity>,
    visiting: HashSet<Entity>,
    by_depth: Vec<Vec<(Entity, LocalTransform, Option<Entity>)>>,
}

/// Cached depth-bucketed flat hierarchy buffer for zero-recursion parallel propagation.
#[derive(Resource, Default)]
pub struct HierarchyBuckets {
    topology_dirty: bool,
    levels: Vec<(usize, usize)>,
    entries: Vec<BucketEntry>,
    /// Fast dense lookup indexed by `entity.index_u32()` -> flat slot in `entries` (`u32::MAX` = absent).
    entity_index_to_slot: Vec<u32>,
    scratch: RebuildScratch,
}

impl HierarchyBuckets {
    pub fn mark_topology_dirty(&mut self) {
        self.topology_dirty = true;
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[inline]
    fn slot_of(&self, entity: Entity) -> Option<usize> {
        let idx = entity.index_u32() as usize;
        let slot = *self.entity_index_to_slot.get(idx)?;
        if slot == u32::MAX {
            return None;
        }
        let slot = slot as usize;
        (self.entries.get(slot)?.entity == entity).then_some(slot)
    }
}

/// Idiomatic `bevy_ecs` parallel hierarchical transform propagation system.
///
/// - Uses persistent `bevy_ecs` `Query` Change Detection so completely static 100k-entity
///   scenes exit in microseconds.
/// - Propagates dirty subtrees level-by-level in parallel across `me_jobs::compute_pool()`.
/// - Writes back `WorldTransform` in parallel via `par_iter_mut()` + O(1) dense slot table.
#[allow(clippy::type_complexity)]
pub fn propagate_transforms_system(
    mut buckets: ResMut<HierarchyBuckets>,
    q_topo: Query<Entity, Or<(Added<LocalTransform>, Changed<ParentEntity>)>>,
    q_changed: Query<(Entity, &LocalTransform), Changed<LocalTransform>>,
    q_all: Query<(Entity, &LocalTransform, Option<&ParentEntity>)>,
    mut q_world: Query<(Entity, &mut WorldTransform)>,
    mut removed_parents: RemovedComponents<ParentEntity>,
    mut removed_locals: RemovedComponents<LocalTransform>,
) {
    me_base::profile_function!();

    let parents_removed = removed_parents.read().count() != 0;
    let locals_removed = removed_locals.read().count() != 0;
    let need_rebuild = buckets.topology_dirty || buckets.entries.is_empty() || !q_topo.is_empty() || parents_removed || locals_removed;

    if !need_rebuild && q_changed.is_empty() {
        return;
    }

    if need_rebuild {
        rebuild_hierarchy_buckets(&q_all, &mut buckets);
    } else {
        for entry in &mut buckets.entries {
            entry.dirty = false;
        }
        for (entity, local) in q_changed.iter() {
            if let Some(slot) = buckets.slot_of(entity) {
                buckets.entries[slot].local = *local;
                buckets.entries[slot].dirty = true;
            }
        }
    }

    let levels_len = buckets.levels.len();
    for lvl in 0..levels_len {
        let (start, end) = buckets.levels[lvl];
        if lvl == 0 {
            let roots = &mut buckets.entries[start..end];
            par_chunks_mut(roots, 2048, |chunk| {
                for entry in chunk.iter_mut() {
                    if entry.dirty {
                        entry.world = entry.local.to_affine();
                    }
                }
            });
        } else {
            let (parents_slice, rest) = buckets.entries.split_at_mut(start);
            let children = &mut rest[..(end - start)];
            par_chunks_mut(children, 2048, |chunk| {
                for entry in chunk.iter_mut() {
                    if entry.parent_idx != usize::MAX && entry.parent_idx < parents_slice.len() {
                        let parent = &parents_slice[entry.parent_idx];
                        if entry.dirty || parent.dirty {
                            entry.world = parent.world * entry.local.to_affine();
                            entry.dirty = true;
                        }
                    } else if entry.dirty {
                        entry.world = entry.local.to_affine();
                    }
                }
            });
        }
    }

    let buckets_ref: &HierarchyBuckets = &buckets;
    let write_back = |(entity, mut wt): (Entity, Mut<'_, WorldTransform>)| {
        if let Some(slot) = buckets_ref.slot_of(entity) {
            let entry = &buckets_ref.entries[slot];
            if entry.dirty {
                *wt = WorldTransform::from_affine(entry.world);
            }
        }
    };
    // Scene transactions can run directly on a World, before an App exists.
    // Small levels never touch the pool in par_chunks_mut, even in a deep tree.
    if buckets_ref.entries.len() <= 2048 {
        q_world.iter_mut().for_each(write_back);
    } else {
        let _ = me_jobs::compute_pool();
        q_world.par_iter_mut().for_each(write_back);
    }

    buckets.topology_dirty = false;
}

fn rebuild_hierarchy_buckets(
    q_all: &Query<(Entity, &LocalTransform, Option<&ParentEntity>)>,
    buckets: &mut HierarchyBuckets,
) {
    buckets.entries.clear();
    buckets.levels.clear();
    buckets.entity_index_to_slot.clear();

    let mut scratch = std::mem::take(&mut buckets.scratch);
    scratch.raw.clear();
    scratch.parent_map.clear();
    scratch.depth_cache.clear();
    scratch.chain.clear();
    scratch.visiting.clear();
    for level_nodes in &mut scratch.by_depth {
        level_nodes.clear();
    }

    scratch.raw.extend(q_all.iter().map(|(e, l, p)| (e, *l, p.map(|x| x.0))));

    let mut max_index = 0usize;
    scratch.parent_map.reserve(scratch.raw.len());
    scratch.depth_cache.reserve(scratch.raw.len());
    for &(e, _, p) in &scratch.raw {
        max_index = max_index.max(e.index_u32() as usize);
        scratch.parent_map.insert(e, p);
    }

    if !scratch.raw.is_empty() {
        buckets.entity_index_to_slot.resize(max_index + 1, u32::MAX);
    }

    let mut warned_cycle = false;
    for &(e, local, parent) in &scratch.raw {
        let depth = compute_depth(
            e,
            &scratch.parent_map,
            &mut scratch.depth_cache,
            &mut scratch.chain,
            &mut scratch.visiting,
            &mut warned_cycle,
        );
        let d = depth as usize;
        if scratch.by_depth.len() <= d {
            scratch.by_depth.resize_with(d + 1, Vec::new);
        }
        scratch.by_depth[d].push((e, local, parent));
    }

    buckets.entries.reserve(scratch.parent_map.len());
    for level_nodes in &mut scratch.by_depth {
        if level_nodes.is_empty() {
            continue;
        }
        let start = buckets.entries.len();
        for &(entity, local, parent) in level_nodes.iter() {
            let parent_idx = parent
                .and_then(|p| buckets.slot_of(p))
                .unwrap_or(usize::MAX);
            let slot = buckets.entries.len();
            buckets.entity_index_to_slot[entity.index_u32() as usize] =
                u32::try_from(slot).expect("hierarchy slot overflow");
            buckets.entries.push(BucketEntry {
                entity,
                parent_idx,
                local,
                world: Affine3A::IDENTITY,
                dirty: true,
            });
        }
        let end = buckets.entries.len();
        if end > start {
            buckets.levels.push((start, end));
        }
        level_nodes.clear();
    }

    scratch.raw.clear();
    scratch.parent_map.clear();
    scratch.depth_cache.clear();
    scratch.chain.clear();
    scratch.visiting.clear();
    buckets.scratch = scratch;
}

fn compute_depth(
    entity: Entity,
    parent_map: &HashMap<Entity, Option<Entity>>,
    cache: &mut HashMap<Entity, u32>,
    chain: &mut Vec<Entity>,
    visiting: &mut HashSet<Entity>,
    warned_cycle: &mut bool,
) -> u32 {
    if let Some(&d) = cache.get(&entity) {
        return d;
    }
    chain.clear();
    visiting.clear();
    let mut cur = entity;
    let start_depth = loop {
        if let Some(&cached) = cache.get(&cur) {
            // `cur` is already cached and NOT pushed to `chain`, so the deepest item in `chain`
            // is a direct child of `cur` and starts at `cached + 1`.
            break cached.saturating_add(1);
        }
        chain.push(cur);
        visiting.insert(cur);
        match parent_map.get(&cur).copied().flatten() {
            Some(parent) if parent == cur || visiting.contains(&parent) => {
                if !*warned_cycle {
                    *warned_cycle = true;
                    tracing::warn!(
                        entity = ?cur,
                        parent = ?parent,
                        "cycle detected in transform hierarchy; breaking cycle at depth 0"
                    );
                }
                break 0;
            }
            Some(parent) if parent_map.contains_key(&parent) => {
                cur = parent;
            }
            _ => {
                break 0;
            }
        }
    };

    visiting.clear();
    let mut d = start_depth;
    for node in chain.drain(..).rev() {
        cache.insert(node, d);
        d = d.saturating_add(1);
    }
    cache.get(&entity).copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_world_propagates_across_small_levels() {
        let mut world = World::new();
        world.insert_resource(HierarchyBuckets::default());
        let mut last = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        for _ in 0..16 {
            let parent = last;
            for _ in 0..130 {
                last = world.spawn((
                    LocalTransform::from_translation(Vec3::X),
                    WorldTransform::IDENTITY,
                    ParentEntity(parent),
                )).id();
            }
        }
        use bevy_ecs::system::RunSystemOnce;
        world.run_system_once(propagate_transforms_system).unwrap();
        assert_eq!(world.get::<WorldTransform>(last).unwrap().translation(), 16.0 * Vec3::X);
    }

    #[test]
    fn hierarchical_transform_propagates_parent_to_child() {
        let mut world = World::new();
        world.insert_resource(HierarchyBuckets::default());

        let mut schedule = Schedule::default();
        schedule.add_systems(propagate_transforms_system);

        let parent = world
            .spawn((
                LocalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0)),
                WorldTransform::IDENTITY,
            ))
            .id();
        let child = world
            .spawn((
                LocalTransform::from_translation(Vec3::new(0.0, 5.0, 0.0)),
                WorldTransform::IDENTITY,
                ParentEntity(parent),
            ))
            .id();

        schedule.run(&mut world);
        let child_world = world.get::<WorldTransform>(child).unwrap().translation();
        assert!((child_world - Vec3::new(10.0, 5.0, 0.0)).length() < 1e-4);

        // Move parent and verify incremental change propagation
        world.get_mut::<LocalTransform>(parent).unwrap().translation = [20.0, 1.0, 0.0];
        schedule.run(&mut world);
        let child_world2 = world.get::<WorldTransform>(child).unwrap().translation();
        assert!((child_world2 - Vec3::new(20.0, 6.0, 0.0)).length() < 1e-4);
    }

    #[test]
    fn cycles_break_cleanly_without_corrupting_unrelated_entities() {
        use bevy_ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.insert_resource(HierarchyBuckets::default());

        // 2-node cycle: a <-> b
        let a = world
            .spawn((LocalTransform::from_translation(Vec3::X), WorldTransform::IDENTITY))
            .id();
        let b = world
            .spawn((
                LocalTransform::from_translation(Vec3::Y),
                WorldTransform::IDENTITY,
                ParentEntity(a),
            ))
            .id();
        world.entity_mut(a).insert(ParentEntity(b));

        // 3-node cycle: c -> d -> e -> c
        let c = world
            .spawn((LocalTransform::from_translation(Vec3::Z), WorldTransform::IDENTITY))
            .id();
        let d = world
            .spawn((
                LocalTransform::from_translation(Vec3::X),
                WorldTransform::IDENTITY,
                ParentEntity(c),
            ))
            .id();
        let e = world
            .spawn((
                LocalTransform::from_translation(Vec3::Y),
                WorldTransform::IDENTITY,
                ParentEntity(d),
            ))
            .id();
        world.entity_mut(c).insert(ParentEntity(e));

        // Unrelated valid hierarchy
        let root = world
            .spawn((
                LocalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0)),
                WorldTransform::IDENTITY,
            ))
            .id();
        let child = world
            .spawn((
                LocalTransform::from_translation(Vec3::new(0.0, 5.0, 0.0)),
                WorldTransform::IDENTITY,
                ParentEntity(root),
            ))
            .id();

        world.run_system_once(propagate_transforms_system).unwrap();

        for entity in [a, b, c, d, e] {
            let t = world.get::<WorldTransform>(entity).unwrap().translation();
            assert!(t.is_finite());
        }
        let child_world = world.get::<WorldTransform>(child).unwrap().translation();
        assert!((child_world - Vec3::new(10.0, 5.0, 0.0)).length() < 1e-4);
    }

    #[test]
    fn deep_hierarchy_beyond_128_propagates_to_leaf() {
        use bevy_ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.insert_resource(HierarchyBuckets::default());

        let mut last = world
            .spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY))
            .id();
        for _ in 0..160 {
            last = world
                .spawn((
                    LocalTransform::from_translation(Vec3::X),
                    WorldTransform::IDENTITY,
                    ParentEntity(last),
                ))
                .id();
        }

        world.run_system_once(propagate_transforms_system).unwrap();

        assert_eq!(world.resource::<HierarchyBuckets>().levels.len(), 161);
        let leaf_world = world.get::<WorldTransform>(last).unwrap().translation();
        assert!((leaf_world - 160.0 * Vec3::X).length() < 1e-4);
    }
}
