//! Shared change-tick and archetype-stamp helpers for O(changed) steady-state physics sync.

use me_ecs::{
    Entity, Resource, World,
    bevy_ecs::{
        archetype::{ArchetypeGeneration, ArchetypeId},
        change_detection::{MAX_CHANGE_AGE, Tick},
        component::{ComponentId, StorageType},
        storage::TableId,
        world::WorldId,
    },
};

#[derive(Clone, Copy, Default)]
pub(crate) struct ResourceStamp {
    id: Option<ComponentId>,
    present: bool,
}

impl ResourceStamp {
    pub(crate) fn capture<R: Resource>(world: &World) -> Self {
        Self {
            id: world.component_id::<R>(),
            present: world.contains_resource::<R>(),
        }
    }

    pub(crate) fn is_clean<R: Resource>(self, world: &World, compare_tick: Tick, this_tick: Tick) -> bool {
        let now_present = world.contains_resource::<R>();
        if now_present != self.present || world.component_id::<R>() != self.id {
            return false;
        }
        !now_present
            || world
                .get_resource_change_ticks::<R>()
                .is_some_and(|ticks| !ticks.is_changed(compare_tick, this_tick))
    }
}

#[derive(Default)]
pub(crate) struct SyncEpoch {
    pub initialized: bool,
    pub world_id: Option<WorldId>,
    pub archetype_gen: Option<ArchetypeGeneration>,
    pub last_run_tick: Tick,
    pub compare_tick: Tick,
}

impl SyncEpoch {
    /// Returns `(compare_tick, this_tick)` only when incremental change detection is safe.
    /// Returns `None` on first run, different world, archetype generation change,
    /// same-tick consecutive calls, or tick wraparound horizon.
    pub(crate) fn check(&self, world: &World) -> Option<(Tick, Tick)> {
        if !self.initialized
            || self.world_id != Some(world.id())
            || self.archetype_gen != Some(world.archetypes().generation())
        {
            return None;
        }
        let this_tick = world.read_change_tick();
        let run_age = this_tick.get().wrapping_sub(self.last_run_tick.get());
        let cmp_age = this_tick.get().wrapping_sub(self.compare_tick.get());
        if run_age == 0 || cmp_age == 0 || cmp_age >= MAX_CHANGE_AGE / 2 {
            return None;
        }
        Some((self.compare_tick, this_tick))
    }

    pub(crate) fn record(&mut self, world: &World, this_tick: Tick) {
        self.initialized = true;
        self.world_id = Some(world.id());
        self.archetype_gen = Some(world.archetypes().generation());
        self.last_run_tick = this_tick;
        // Compare against `this_tick - 1` so direct `world.get_mut` calls made after
        // this step returns (which still carry `this_tick`) are seen as dirty on the
        // next tick (`this_tick + 1`).
        self.compare_tick = Tick::new(this_tick.get().wrapping_sub(1));
    }
}

pub(crate) fn collect_matching_archetypes(
    world: &World,
    marker_ids: &[Option<ComponentId>],
    out: &mut Vec<(ArchetypeId, usize)>,
) {
    out.clear();
    let archetypes = world.archetypes();
    let index = archetypes.component_index();
    for id in marker_ids.iter().copied().flatten() {
        if let Some(matching) = index.get(&id) {
            for &arch_id in matching.keys() {
                out.push((arch_id, archetypes[arch_id].entities().len()));
            }
        }
    }
    me_base::sort::sort_unstable_by_key(out, |&(arch_id, _)| arch_id.index());
    out.dedup();
}

pub(crate) fn matching_archetypes_unchanged(
    world: &World,
    arch_counts: &[(ArchetypeId, usize)],
) -> bool {
    let archetypes = world.archetypes();
    arch_counts
        .iter()
        .all(|&(arch_id, count)| archetypes[arch_id].entities().len() == count)
}

#[inline]
pub(crate) fn table_column_dirty(
    world: &World,
    table_id: TableId,
    comp_id: ComponentId,
    compare_tick: Tick,
    this_tick: Tick,
) -> bool {
    let Some(table) = world.storages().tables.get(table_id) else {
        return true;
    };
    if table.entity_count() == 0 {
        return false;
    }
    let Some(slice) = table.get_changed_ticks_slice_for(comp_id) else {
        return true;
    };
    for cell in slice {
        // SAFETY: shared `&World` reference; no mutable access exists.
        if (unsafe { *cell.get() }).is_newer_than(compare_tick, this_tick) {
            return true;
        }
    }
    false
}

/// Check whether a component column is completely clean across a single archetype.
pub(crate) fn archetype_component_dirty(
    world: &World,
    arch_id: ArchetypeId,
    comp_id: ComponentId,
    compare_tick: Tick,
    this_tick: Tick,
) -> bool {
    let arch = &world.archetypes()[arch_id];
    if !arch.contains(comp_id) || arch.entities().is_empty() {
        return false;
    }
    match arch.get_storage_type(comp_id) {
        Some(StorageType::SparseSet) => {
            let Some(set) = world.storages().sparse_sets.get(comp_id) else {
                return true;
            };
            arch.entities().iter().any(|row| {
                set.get_ticks(row.id())
                    .is_none_or(|ticks| ticks.is_changed(compare_tick, this_tick))
            })
        }
        Some(StorageType::Table) | None => {
            table_column_dirty(world, arch.table_id(), comp_id, compare_tick, this_tick)
        }
    }
}

/// Check whether an external ancestor despawned, changed archetype, or has a dirty watched component.
pub(crate) fn ancestor_changed_or_dirty(
    world: &World,
    entity: Entity,
    cached_arch: ArchetypeId,
    comp_ids: &[Option<ComponentId>],
    compare_tick: Tick,
    this_tick: Tick,
) -> bool {
    let Ok(er) = world.get_entity(entity) else {
        return true;
    };
    if er.archetype().id() != cached_arch {
        return true;
    }
    comp_ids.iter().copied().flatten().any(|comp_id| {
        er.get_change_ticks_by_id(comp_id)
            .is_some_and(|ticks| ticks.is_changed(compare_tick, this_tick))
    })
}

/// Collect entities in `arch_id` whose `watch_ids` have any change newer than `compare_tick`.
/// Returns `false` if any `added_guard_ids` component was added (requiring full sync).
pub(crate) fn collect_dirty_entities_in_archetype(
    world: &World,
    arch_id: ArchetypeId,
    watch_ids: &[Option<ComponentId>],
    added_guard_ids: &[Option<ComponentId>],
    compare_tick: Tick,
    this_tick: Tick,
    out: &mut Vec<Entity>,
) -> bool {
    let arch = &world.archetypes()[arch_id];
    if arch.entities().is_empty() {
        return true;
    }
    let mut any_dirty = false;
    for comp_id in watch_ids.iter().copied().flatten() {
        if archetype_component_dirty(world, arch_id, comp_id, compare_tick, this_tick) {
            any_dirty = true;
            break;
        }
    }
    if !any_dirty {
        return true;
    }
    for row in arch.entities() {
        let entity = row.id();
        let Ok(er) = world.get_entity(entity) else {
            return false;
        };
        if added_guard_ids.iter().copied().flatten().any(|comp_id| {
            er.get_change_ticks_by_id(comp_id)
                .is_some_and(|ticks| ticks.is_added(compare_tick, this_tick))
        }) {
            return false;
        }
        let dirty = watch_ids.iter().copied().flatten().any(|comp_id| {
            er.get_change_ticks_by_id(comp_id)
                .is_some_and(|ticks| ticks.is_changed(compare_tick, this_tick))
        });
        if dirty {
            out.push(entity);
        }
    }
    true
}
