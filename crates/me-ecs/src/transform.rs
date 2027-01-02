//! Cache-friendly `#[repr(C)] + Pod` Transform components and level-bucketed parallel
//! hierarchy propagation with true `bevy_ecs` Change Detection and parallel writeback.

use bevy_ecs::prelude::*;
use bytemuck::{Pod, Zeroable};
use me_base::{
    Affine3A, FieldConstraints, FieldKind, FieldMeta, FxHashMap, Mat4, Quat, ReflectedType,
    SchemaVersion, TypeMeta, TypeUuid, Vec3,
};
use me_jobs::par_chunks_mut;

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

const NO_SLOT: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct BucketEntry {
    entity: Entity,
    parent_idx: u32,   // NO_SLOT for roots
    first_child: u32,  // NO_SLOT if leaf
    next_sibling: u32, // NO_SLOT if last child
    depth: u32,
    local: LocalTransform,
    world: Affine3A,
    dirty: bool,
}

#[derive(Default)]
struct RebuildScratch {
    raw: Vec<(Entity, LocalTransform, Option<Entity>)>,
    entity_to_raw: Vec<u32>,
    parent_raw: Vec<u32>,
    depths: Vec<u32>,
    visit_stamps: Vec<u32>,
    visit_stamp: u32,
    chain: Vec<u32>,
    by_depth: Vec<Vec<u32>>,
    prev_entries: Vec<(Entity, Option<Entity>, LocalTransform, Affine3A)>,
    prev_map: FxHashMap<Entity, u32>,
}

/// Cached depth-bucketed flat hierarchy buffer for zero-recursion parallel propagation.
#[derive(Resource, Default)]
pub struct HierarchyBuckets {
    topology_dirty: bool,
    levels: Vec<(usize, usize)>,
    entries: Vec<BucketEntry>,
    /// Fast dense lookup indexed by `entity.index_u32()` -> flat slot in `entries` (`u32::MAX` = absent).
    entity_index_to_slot: Vec<u32>,
    dirty_queue: Vec<u32>,
    dirty_slots: Vec<u32>,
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
        if slot == NO_SLOT {
            return None;
        }
        let slot = slot as usize;
        (self.entries.get(slot)?.entity == entity).then_some(slot)
    }
}

#[inline]
fn local_bits_eq(a: &LocalTransform, b: &LocalTransform) -> bool {
    a.translation[0].to_bits() == b.translation[0].to_bits()
        && a.translation[1].to_bits() == b.translation[1].to_bits()
        && a.translation[2].to_bits() == b.translation[2].to_bits()
        && a.rotation[0].to_bits() == b.rotation[0].to_bits()
        && a.rotation[1].to_bits() == b.rotation[1].to_bits()
        && a.rotation[2].to_bits() == b.rotation[2].to_bits()
        && a.rotation[3].to_bits() == b.rotation[3].to_bits()
        && a.scale[0].to_bits() == b.scale[0].to_bits()
        && a.scale[1].to_bits() == b.scale[1].to_bits()
        && a.scale[2].to_bits() == b.scale[2].to_bits()
}

/// Idiomatic `bevy_ecs` parallel hierarchical transform propagation system.
///
/// - Uses persistent `bevy_ecs` `Query` Change Detection so completely static 100k-entity
///   scenes exit in microseconds.
/// - On sparse updates, traverses intrusive child lists and writes back only dirty entities
///   with zero compute-pool wakeups and zero heap allocations.
/// - Propagates large batches level-by-level in parallel across `me_jobs::compute_pool()`.
#[allow(clippy::type_complexity)]
pub fn propagate_transforms_system(
    mut buckets: ResMut<HierarchyBuckets>,
    q_parent_changed: Query<(), Changed<ParentEntity>>,
    q_changed: Query<(Entity, Ref<LocalTransform>), Changed<LocalTransform>>,
    q_all: Query<(Entity, &LocalTransform, Option<&ParentEntity>)>,
    mut world_queries: ParamSet<(
        Query<(Entity, &LocalTransform), Added<WorldTransform>>,
        Query<(Entity, &mut WorldTransform)>,
    )>,
    mut removed_parents: RemovedComponents<ParentEntity>,
    mut removed_locals: RemovedComponents<LocalTransform>,
) {
    me_base::profile_function!();

    let parents_removed = removed_parents.read().count() != 0;
    let locals_removed = removed_locals.read().count() != 0;
    let mut need_rebuild = buckets.topology_dirty
        || buckets.entries.is_empty()
        || parents_removed
        || locals_removed
        || !q_parent_changed.is_empty();
    let has_added_world = !world_queries.p0().is_empty();

    let mut dirty_queue = std::mem::take(&mut buckets.dirty_queue);
    let mut dirty_slots = std::mem::take(&mut buckets.dirty_slots);
    dirty_queue.clear();
    dirty_slots.clear();

    if !need_rebuild {
        for (entity, local) in q_changed.iter() {
            if local.is_added() {
                need_rebuild = true;
                break;
            }
            let Some(slot) = buckets.slot_of(entity) else {
                need_rebuild = true;
                break;
            };
            let entry = &mut buckets.entries[slot];
            entry.local = *local;
            if !entry.dirty {
                entry.dirty = true;
                dirty_queue.push(slot as u32);
            }
        }
    }

    if need_rebuild {
        buckets.dirty_queue = dirty_queue;
        buckets.dirty_slots = dirty_slots;
        let force_dirty = buckets.topology_dirty;
        rebuild_hierarchy_buckets(&q_all, &mut buckets, force_dirty);
        if has_added_world {
            for (entity, local) in world_queries.p0().iter() {
                if let Some(slot) = buckets.slot_of(entity) {
                    buckets.entries[slot].local = *local;
                    buckets.entries[slot].dirty = true;
                }
            }
        }
        propagate_levels_parallel(&mut buckets);
        let mut q_world = world_queries.p1();
        write_back_all(&buckets, &mut q_world);
        for entry in &mut buckets.entries {
            entry.dirty = false;
        }
        buckets.topology_dirty = false;
        return;
    }

    if dirty_queue.is_empty() && !has_added_world {
        buckets.dirty_queue = dirty_queue;
        buckets.dirty_slots = dirty_slots;
        return;
    }

    if has_added_world {
        for (entity, local) in world_queries.p0().iter() {
            if let Some(slot) = buckets.slot_of(entity) {
                let entry = &mut buckets.entries[slot];
                entry.local = *local;
                if !entry.dirty {
                    entry.dirty = true;
                    dirty_queue.push(slot as u32);
                }
            }
        }
    }

    let mut head = 0usize;
    while head < dirty_queue.len() {
        let slot = dirty_queue[head];
        head += 1;
        dirty_slots.push(slot);
        let mut child = buckets.entries[slot as usize].first_child;
        while child != NO_SLOT {
            let child_entry = &mut buckets.entries[child as usize];
            if !child_entry.dirty {
                child_entry.dirty = true;
                dirty_queue.push(child);
            }
            child = child_entry.next_sibling;
        }
    }

    if !dirty_slots.is_empty() {
        if dirty_slots.len() * 8 < buckets.entries.len() && dirty_slots.len() <= 1024 {
            let mut needs_sort = false;
            let mut prev_depth = buckets.entries[dirty_slots[0] as usize].depth;
            for &slot in &dirty_slots[1..] {
                let d = buckets.entries[slot as usize].depth;
                if d < prev_depth {
                    needs_sort = true;
                    break;
                }
                prev_depth = d;
            }
            if needs_sort {
                let entries = &buckets.entries;
                dirty_slots.sort_unstable_by_key(|&s| entries[s as usize].depth);
            }
            for &slot in &dirty_slots {
                let entry = buckets.entries[slot as usize];
                let world = if entry.parent_idx != NO_SLOT {
                    buckets.entries[entry.parent_idx as usize].world * entry.local.to_affine()
                } else {
                    entry.local.to_affine()
                };
                buckets.entries[slot as usize].world = world;
            }
            let mut q_world = world_queries.p1();
            for slot in dirty_slots.drain(..) {
                let entry = &mut buckets.entries[slot as usize];
                entry.dirty = false;
                if let Ok((_, mut wt)) = q_world.get_mut(entry.entity) {
                    *wt = WorldTransform::from_affine(entry.world);
                }
            }
        } else {
            propagate_levels_parallel(&mut buckets);
            let mut q_world = world_queries.p1();
            write_back_all(&buckets, &mut q_world);
            for slot in dirty_slots.drain(..) {
                buckets.entries[slot as usize].dirty = false;
            }
        }
    }

    dirty_queue.clear();
    buckets.dirty_queue = dirty_queue;
    buckets.dirty_slots = dirty_slots;
    buckets.topology_dirty = false;
}

fn propagate_levels_parallel(buckets: &mut HierarchyBuckets) {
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
                    if entry.parent_idx != NO_SLOT {
                        let parent_idx = entry.parent_idx as usize;
                        if parent_idx < parents_slice.len() {
                            let parent = &parents_slice[parent_idx];
                            if entry.dirty || parent.dirty {
                                entry.world = parent.world * entry.local.to_affine();
                                entry.dirty = true;
                            }
                            continue;
                        }
                    }
                    if entry.dirty {
                        entry.world = entry.local.to_affine();
                    }
                }
            });
        }
    }
}

fn write_back_all(buckets: &HierarchyBuckets, q_world: &mut Query<(Entity, &mut WorldTransform)>) {
    let write_back = |(entity, mut wt): (Entity, Mut<'_, WorldTransform>)| {
        if let Some(slot) = buckets.slot_of(entity) {
            let entry = &buckets.entries[slot];
            if entry.dirty {
                *wt = WorldTransform::from_affine(entry.world);
            }
        }
    };
    // Scene transactions can run directly on a World, before an App exists.
    // Small levels never touch the pool in par_chunks_mut, even in a deep tree.
    if buckets.entries.len() <= 2048 {
        q_world.iter_mut().for_each(write_back);
    } else {
        let _ = me_jobs::compute_pool();
        q_world.par_iter_mut().for_each(write_back);
    }
}

fn rebuild_hierarchy_buckets(
    q_all: &Query<(Entity, &LocalTransform, Option<&ParentEntity>)>,
    buckets: &mut HierarchyBuckets,
    force_dirty: bool,
) {
    let mut scratch = std::mem::take(&mut buckets.scratch);
    scratch.prev_entries.clear();
    scratch.prev_map.clear();
    if !force_dirty && !buckets.entries.is_empty() {
        scratch.prev_entries.reserve(buckets.entries.len());
        scratch.prev_map.reserve(buckets.entries.len());
        for entry in buckets.entries.iter() {
            if entry.dirty {
                continue;
            }
            let parent_entity = (entry.parent_idx != NO_SLOT)
                .then(|| buckets.entries[entry.parent_idx as usize].entity);
            let prev_idx = scratch.prev_entries.len() as u32;
            scratch.prev_entries.push((entry.entity, parent_entity, entry.local, entry.world));
            scratch.prev_map.insert(entry.entity, prev_idx);
        }
    }

    buckets.entries.clear();
    buckets.levels.clear();
    buckets.entity_index_to_slot.clear();

    scratch.raw.clear();
    scratch.entity_to_raw.clear();
    scratch.parent_raw.clear();
    scratch.depths.clear();
    scratch.chain.clear();
    for level_nodes in &mut scratch.by_depth {
        level_nodes.clear();
    }

    scratch.raw.extend(q_all.iter().map(|(e, l, p)| (e, *l, p.map(|x| x.0))));
    let count = scratch.raw.len();
    if count == 0 {
        scratch.prev_entries.clear();
        scratch.prev_map.clear();
        buckets.scratch = scratch;
        return;
    }

    let mut max_index = 0usize;
    for &(e, _, _) in &scratch.raw {
        max_index = max_index.max(e.index_u32() as usize);
    }
    scratch.entity_to_raw.resize(max_index + 1, NO_SLOT);
    buckets.entity_index_to_slot.resize(max_index + 1, NO_SLOT);
    for (i, &(e, _, _)) in scratch.raw.iter().enumerate() {
        scratch.entity_to_raw[e.index_u32() as usize] = i as u32;
    }

    scratch.parent_raw.resize(count, NO_SLOT);
    for (i, &(_, _, parent)) in scratch.raw.iter().enumerate() {
        if let Some(p) = parent {
            let idx = p.index_u32() as usize;
            if let Some(&raw_idx) = scratch.entity_to_raw.get(idx) {
                if raw_idx != NO_SLOT && scratch.raw[raw_idx as usize].0 == p {
                    scratch.parent_raw[i] = raw_idx;
                }
            }
        }
    }

    scratch.depths.resize(count, NO_SLOT);
    if scratch.visit_stamps.len() < count {
        scratch.visit_stamps.resize(count, 0);
    }

    let mut warned_cycle = false;
    for i in 0..count {
        let depth = compute_depth(
            i as u32,
            &scratch.parent_raw,
            &mut scratch.depths,
            &mut scratch.visit_stamps,
            &mut scratch.visit_stamp,
            &mut scratch.chain,
            &mut warned_cycle,
        );
        let d = depth as usize;
        if scratch.by_depth.len() <= d {
            scratch.by_depth.resize_with(d + 1, Vec::new);
        }
        scratch.by_depth[d].push(i as u32);
    }

    buckets.entries.reserve(count);
    for (depth_idx, level_nodes) in scratch.by_depth.iter_mut().enumerate() {
        if level_nodes.is_empty() {
            continue;
        }
        let d = depth_idx as u32;
        let start = buckets.entries.len();
        for &raw_idx in level_nodes.iter() {
            let (entity, local, _) = scratch.raw[raw_idx as usize];
            let p_raw = scratch.parent_raw[raw_idx as usize];
            let (parent_idx, linked_parent_entity, parent_dirty) = if p_raw != NO_SLOT {
                let p_entity = scratch.raw[p_raw as usize].0;
                if let Some(p_slot) = buckets.slot_of(p_entity) {
                    let p_entry = &buckets.entries[p_slot];
                    if p_entry.depth < d {
                        (p_slot as u32, Some(p_entity), p_entry.dirty)
                    } else {
                        (NO_SLOT, None, false)
                    }
                } else {
                    (NO_SLOT, None, false)
                }
            } else {
                (NO_SLOT, None, false)
            };

            let (world, dirty) = if let Some(&pi) = scratch.prev_map.get(&entity) {
                let (_, prev_parent, prev_local, prev_world) = scratch.prev_entries[pi as usize];
                if !parent_dirty && prev_parent == linked_parent_entity && local_bits_eq(&prev_local, &local) {
                    (prev_world, false)
                } else {
                    (prev_world, true)
                }
            } else {
                (Affine3A::IDENTITY, true)
            };

            let slot = buckets.entries.len();
            buckets.entity_index_to_slot[entity.index_u32() as usize] =
                u32::try_from(slot).expect("hierarchy slot overflow");
            buckets.entries.push(BucketEntry {
                entity,
                parent_idx,
                first_child: NO_SLOT,
                next_sibling: NO_SLOT,
                depth: d,
                local,
                world,
                dirty,
            });
        }
        let end = buckets.entries.len();
        if end > start {
            buckets.levels.push((start, end));
        }
        level_nodes.clear();
    }

    for slot in 0..buckets.entries.len() {
        let parent_idx = buckets.entries[slot].parent_idx;
        if parent_idx != NO_SLOT {
            let p = parent_idx as usize;
            let prev_first = buckets.entries[p].first_child;
            buckets.entries[slot].next_sibling = prev_first;
            buckets.entries[p].first_child = slot as u32;
        }
    }

    scratch.raw.clear();
    scratch.entity_to_raw.clear();
    scratch.parent_raw.clear();
    scratch.depths.clear();
    scratch.chain.clear();
    scratch.prev_entries.clear();
    scratch.prev_map.clear();
    buckets.scratch = scratch;
}

fn compute_depth(
    raw_idx: u32,
    parent_raw: &[u32],
    depths: &mut [u32],
    visit_stamps: &mut [u32],
    visit_stamp: &mut u32,
    chain: &mut Vec<u32>,
    warned_cycle: &mut bool,
) -> u32 {
    let cached = depths[raw_idx as usize];
    if cached != NO_SLOT {
        return cached;
    }
    *visit_stamp = visit_stamp.wrapping_add(1);
    if *visit_stamp == 0 {
        visit_stamps.fill(0);
        *visit_stamp = 1;
    }
    let stamp = *visit_stamp;
    chain.clear();
    let mut cur = raw_idx;
    let start_depth = loop {
        let d = depths[cur as usize];
        if d != NO_SLOT {
            break d.saturating_add(1);
        }
        chain.push(cur);
        visit_stamps[cur as usize] = stamp;
        let parent = parent_raw[cur as usize];
        if parent == NO_SLOT {
            break 0;
        }
        if parent == cur || visit_stamps[parent as usize] == stamp {
            if !*warned_cycle {
                *warned_cycle = true;
                tracing::warn!(
                    raw_idx = cur,
                    parent_raw = parent,
                    "cycle detected in transform hierarchy; breaking cycle at depth 0"
                );
            }
            break 0;
        }
        cur = parent;
    };

    let mut d = start_depth;
    for node in chain.drain(..).rev() {
        depths[node as usize] = d;
        d = d.saturating_add(1);
    }
    depths[raw_idx as usize]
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

    #[test]
    fn sparse_10k_static_plus_50_dynamic_matches_full_recompute() {
        let mut world = World::new();
        world.insert_resource(HierarchyBuckets::default());
        let mut schedule = Schedule::default();
        schedule.add_systems(propagate_transforms_system);

        let mut static_entities = Vec::with_capacity(10_000);
        for i in 0..10_000usize {
            let parent = (i % 5 != 0).then(|| static_entities[i - 1]);
            let mut ec = world.spawn((
                LocalTransform::from_translation(Vec3::new(1.0, (i % 3) as f32, 0.0)),
                WorldTransform::IDENTITY,
            ));
            if let Some(p) = parent {
                ec.insert(ParentEntity(p));
            }
            static_entities.push(ec.id());
        }
        let mut dyn_roots = Vec::with_capacity(50);
        let mut dyn_children = Vec::with_capacity(50);
        let mut dyn_leaves = Vec::with_capacity(50);
        for i in 0..50usize {
            let r = world.spawn((LocalTransform::from_translation(Vec3::new(i as f32, 0.0, 0.0)), WorldTransform::IDENTITY)).id();
            let c = world.spawn((LocalTransform::from_translation(Vec3::Y), WorldTransform::IDENTITY, ParentEntity(r))).id();
            let l = world.spawn((LocalTransform::from_translation(Vec3::Z), WorldTransform::IDENTITY, ParentEntity(c))).id();
            dyn_roots.push(r);
            dyn_children.push(c);
            dyn_leaves.push(l);
        }

        schedule.run(&mut world);
        let sample_static = static_entities[9_999];
        let static_before = *world.get::<WorldTransform>(sample_static).unwrap();

        for i in 0..50usize {
            world.get_mut::<LocalTransform>(dyn_roots[i]).unwrap().translation[0] += 10.0;
            if i % 2 == 0 {
                world.get_mut::<LocalTransform>(dyn_children[i]).unwrap().translation[1] += 3.0;
            }
        }
        schedule.run(&mut world);

        assert_eq!(*world.get::<WorldTransform>(sample_static).unwrap(), static_before);
        for i in 0..50usize {
            let r = *world.get::<LocalTransform>(dyn_roots[i]).unwrap();
            let c = *world.get::<LocalTransform>(dyn_children[i]).unwrap();
            let l = *world.get::<LocalTransform>(dyn_leaves[i]).unwrap();
            let expected = WorldTransform::from_affine(r.to_affine() * c.to_affine() * l.to_affine());
            assert_eq!(*world.get::<WorldTransform>(dyn_leaves[i]).unwrap(), expected);
        }
    }

    #[test]
    fn simultaneous_parent_and_child_change_computes_exact_world() {
        let mut world = World::new();
        world.insert_resource(HierarchyBuckets::default());
        let mut schedule = Schedule::default();
        schedule.add_systems(propagate_transforms_system);

        let root = world.spawn((LocalTransform::from_translation(Vec3::new(1.0, 0.0, 0.0)), WorldTransform::IDENTITY)).id();
        let child = world.spawn((LocalTransform::from_translation(Vec3::new(0.0, 2.0, 0.0)), WorldTransform::IDENTITY, ParentEntity(root))).id();
        let grand = world.spawn((LocalTransform::from_translation(Vec3::new(0.0, 0.0, 3.0)), WorldTransform::IDENTITY, ParentEntity(child))).id();
        schedule.run(&mut world);

        // Mutate child first so q_changed likely yields child before parent.
        world.get_mut::<LocalTransform>(child).unwrap().translation = [0.0, 10.0, 0.0];
        world.get_mut::<LocalTransform>(grand).unwrap().translation = [0.0, 0.0, 7.0];
        world.get_mut::<LocalTransform>(root).unwrap().translation = [5.0, 0.0, 0.0];
        schedule.run(&mut world);

        assert!((world.get::<WorldTransform>(grand).unwrap().translation() - Vec3::new(5.0, 10.0, 7.0)).length() < 1e-4);
    }

    #[test]
    fn added_world_transform_populates_existing_local_transform() {
        let mut world = World::new();
        world.insert_resource(HierarchyBuckets::default());
        let mut schedule = Schedule::default();
        schedule.add_systems(propagate_transforms_system);

        let parent = world.spawn((LocalTransform::from_translation(Vec3::new(3.0, 0.0, 0.0)), WorldTransform::IDENTITY)).id();
        let child = world.spawn((LocalTransform::from_translation(Vec3::new(0.0, 4.0, 0.0)), ParentEntity(parent))).id();
        schedule.run(&mut world);
        assert!(world.get::<WorldTransform>(child).is_none());

        world.entity_mut(child).insert(WorldTransform::IDENTITY);
        schedule.run(&mut world);
        assert!((world.get::<WorldTransform>(child).unwrap().translation() - Vec3::new(3.0, 4.0, 0.0)).length() < 1e-4);
    }

    #[test]
    fn parent_despawn_and_reparenting_update_world_and_preserve_static() {
        let mut world = World::new();
        world.insert_resource(HierarchyBuckets::default());
        let mut schedule = Schedule::default();
        schedule.add_systems(propagate_transforms_system);

        let static_node = world.spawn((LocalTransform::from_translation(Vec3::new(9.0, 0.0, 0.0)), WorldTransform::IDENTITY)).id();
        let p1 = world.spawn((LocalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0)), WorldTransform::IDENTITY)).id();
        let p2 = world.spawn((LocalTransform::from_translation(Vec3::new(20.0, 0.0, 0.0)), WorldTransform::IDENTITY)).id();
        let child = world.spawn((LocalTransform::from_translation(Vec3::new(1.0, 2.0, 0.0)), WorldTransform::IDENTITY, ParentEntity(p1))).id();
        schedule.run(&mut world);
        assert!((world.get::<WorldTransform>(child).unwrap().translation() - Vec3::new(11.0, 2.0, 0.0)).length() < 1e-4);

        world.entity_mut(child).insert(ParentEntity(p2));
        schedule.run(&mut world);
        assert!((world.get::<WorldTransform>(child).unwrap().translation() - Vec3::new(21.0, 2.0, 0.0)).length() < 1e-4);

        world.despawn(p2);
        schedule.run(&mut world);
        assert!((world.get::<WorldTransform>(child).unwrap().translation() - Vec3::new(1.0, 2.0, 0.0)).length() < 1e-4);
        assert!((world.get::<WorldTransform>(static_node).unwrap().translation() - Vec3::new(9.0, 0.0, 0.0)).length() < 1e-4);
    }
}
