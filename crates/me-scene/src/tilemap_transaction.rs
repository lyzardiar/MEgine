use super::{InverseOp, SceneOp, TxError};
use super::canvas_transaction::{CanvasSpawn, CanvasSpawnParent};
use crate::format::validate_tile_ref;
use crate::SceneActive;
use bevy_ecs::prelude::*;
use me_base::{Affine3A, Mat4};
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex};
use me_ecs::tilemap::{Grid2D, GridGeometry2D, GridLayout2D, TileCellEdit, Tilemap, TilemapChanges};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

pub(super) fn get_grid(world: &World, entity: Entity) -> Result<Grid2D, TxError> {
    let live = world.get_entity(entity).map_err(|_| TxError::UnknownEntity(entity.to_bits()))?;
    live.get::<Grid2D>().copied().ok_or_else(|| invalid(entity, "missing Grid2D"))
}

pub(super) fn get_tilemap(world: &World, entity: Entity) -> Result<&Tilemap, TxError> {
    let live = world.get_entity(entity).map_err(|_| TxError::UnknownEntity(entity.to_bits()))?;
    world.get::<Tilemap>(live.id()).ok_or_else(|| invalid(entity, "missing Tilemap"))
}

/// Emitted once per changed layer after a successful commit, undo, or redo.
#[derive(Event, Clone, Debug)]
pub struct TileCellsChanged {
    pub entity: Entity,
    pub changes: TilemapChanges,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TilemapStyle {
    pub enabled: bool,
    pub sorting_layer: String,
    pub order_in_layer: i32,
    pub color: [f32; 4],
}

impl Default for TilemapStyle {
    fn default() -> Self { Self::from(&Tilemap::default()) }
}

impl From<&Tilemap> for TilemapStyle {
    fn from(map: &Tilemap) -> Self {
        Self { enabled: map.enabled, sorting_layer: map.sorting_layer.clone(), order_in_layer: map.order_in_layer, color: map.color }
    }
}

impl TilemapStyle {
    pub(super) fn apply_to(&self, map: &mut Tilemap) {
        map.enabled = self.enabled;
        map.sorting_layer.clone_from(&self.sorting_layer);
        map.order_in_layer = self.order_in_layer;
        map.color = self.color;
    }
}

#[derive(Clone, Copy)]
pub(super) struct TileNode {
    pub parent: Option<Entity>,
    pub local: Option<LocalTransform>,
    pub active: bool,
    pub grid: Option<Grid2D>,
    pub enabled: Option<bool>,
}

impl TileNode {
    pub(super) fn get(world: &World, entity: Entity) -> Option<Self> {
        let node = world.get_entity(entity).ok()?;
        Some(Self {
            parent: node.get::<ParentEntity>().map(|link| link.0),
            local: node.get::<LocalTransform>().copied(),
            active: node.get::<SceneActive>().is_none_or(|active| active.0),
            grid: node.get::<Grid2D>().copied(),
            enabled: node.get::<Tilemap>().map(|map| map.enabled),
        })
    }
}

fn validate_grid(entity: Entity, require_active: bool, lookup: impl Fn(Entity) -> Option<TileNode>) -> Result<GridGeometry2D, TxError> {
    let node = lookup(entity).ok_or(TxError::UnknownEntity(entity.to_bits()))?;
    let grid = node.grid.ok_or_else(|| invalid(entity, "missing Grid2D"))?;
    let mut transforms = Vec::new();
    let mut visited = HashSet::new();
    let mut current = Some(entity);
    while let Some(id) = current {
        if !visited.insert(id) { return Err(invalid(entity, "cycle in Grid hierarchy")); }
        let node = lookup(id).ok_or_else(|| invalid(entity, "missing Grid ancestor"))?;
        if require_active && !node.active { return Err(invalid(entity, "Grid or ancestor is inactive")); }
        let local = node.local.ok_or_else(|| invalid(entity, "missing Grid hierarchy transform"))?;
        if !local.translation_vec().is_finite() || !local.scale_vec().is_finite() || !local.rotation_quat().is_normalized() {
            return Err(invalid(entity, "invalid Grid hierarchy transform"));
        }
        transforms.push(local.to_affine());
        current = node.parent;
    }
    // Recompose current local authoring data. The cached world matrix may predate this transaction.
    let world = transforms.into_iter().rev().fold(Affine3A::IDENTITY, |world, local| world * local);
    grid.geometry(Mat4::from(world)).map_err(|err| invalid(entity, err))
}

pub(super) fn validate_layer(entity: Entity, lookup: impl Fn(Entity) -> Option<TileNode>) -> Result<GridGeometry2D, TxError> {
    let node = lookup(entity).ok_or(TxError::UnknownEntity(entity.to_bits()))?;
    if !node.active || node.enabled != Some(true) { return Err(invalid(entity, "target Tilemap is missing, inactive or disabled")); }
    let local = node.local.ok_or_else(|| invalid(entity, "missing Tilemap transform"))?;
    validate_layer_transform(entity, local)?;
    let parent = node.parent.ok_or_else(|| invalid(entity, "Tilemap must be a direct child of a Grid2D"))?;
    validate_grid(parent, true, lookup)
}

fn validate_layer_transform(entity: Entity, local: LocalTransform) -> Result<(), TxError> {
    if local.translation != [0.0; 3] || (local.rotation != [0.0, 0.0, 0.0, 1.0] && local.rotation != [0.0, 0.0, 0.0, -1.0]) || local.scale != [1.0; 3] {
        return Err(invalid(entity, "Tilemap local transform must be identity"));
    }
    Ok(())
}

/// Resolve the current authoring geometry for an active paint target.
pub fn tilemap_target_geometry(world: &World, layer: Entity) -> Result<GridGeometry2D, TxError> {
    validate_layer(layer, |id| TileNode::get(world, id))
}

pub(super) fn validate_transform_edit(world: &World, entity: Entity, local: LocalTransform) -> Result<(), TxError> {
    if world.get::<Tilemap>(entity).is_some() { validate_layer_transform(entity, local)?; }
    if world.get::<Grid2D>(entity).is_some() {
        validate_grid(entity, false, |id| {
            let mut node = TileNode::get(world, id)?;
            if id == entity { node.local = Some(local); }
            Some(node)
        })?;
    }
    Ok(())
}

pub(super) fn validate_placement(entity: Entity, parent: Option<Entity>, local: LocalTransform, lookup: impl Fn(Entity) -> Option<TileNode>) -> Result<(), TxError> {
    let Some(node) = lookup(entity) else { return Err(TxError::UnknownEntity(entity.to_bits())); };
    if node.enabled.is_some() {
        validate_layer_transform(entity, local)?;
        let parent = parent.ok_or_else(|| invalid(entity, "Tilemap must be a direct child of a Grid2D"))?;
        validate_grid(parent, false, &lookup)?;
    }
    if node.grid.is_some() {
        validate_grid(entity, false, |id| {
            let mut node = lookup(id)?;
            if id == entity { node.local = Some(local); node.parent = parent; }
            Some(node)
        })?;
    }
    Ok(())
}

pub(super) fn validate_patch_refs(entity: Entity, edits: &[TileCellEdit]) -> Result<(), TxError> {
    for edit in edits {
        for tile in edit.before.iter().chain(&edit.after) {
            validate_tile_ref(tile.tile_guid, &tile.tile_path).map_err(|err| invalid(entity, err))?;
        }
    }
    Ok(())
}

fn replay_edits<'a>(map: &Tilemap, edits: &'a [TileCellEdit]) -> Cow<'a, [TileCellEdit]> {
    // Snapshot compression may change path hints for the same GUID. The history still
    // checks the expected tile identity and uses the original hint for the write.
    let mut resolved = Cow::Borrowed(edits);
    for (index, edit) in edits.iter().enumerate() {
        if let (Some(expected), Some(actual)) = (&edit.before, map.tile_at(edit.coord))
            && expected.tile_guid == actual.tile_guid && expected.tile_path != actual.tile_path
        {
            resolved.to_mut()[index].before = Some(actual.clone());
        }
    }
    resolved
}

pub(super) fn edit_grid(grid: Grid2D, entity: Entity, op: &SceneOp) -> Result<Grid2D, TxError> {
    let next = match op {
        SceneOp::SetGridCellSize { cell_size, .. } => Grid2D { cell_size: *cell_size, ..grid },
        SceneOp::SetGridLayout { layout, .. } => Grid2D { layout: *layout, ..grid },
        _ => unreachable!("Grid edit operation"),
    };
    next.validate().map_err(|err| invalid(entity, err))?;
    Ok(next)
}

pub(super) fn validate_style(entity: Entity, style: &TilemapStyle) -> Result<(), TxError> {
    if !style.color.into_iter().all(|channel| (0.0..=1.0).contains(&channel)) {
        return Err(invalid(entity, "Tilemap color must be finite and in [0, 1]"));
    }
    Ok(())
}

/// Validate a Grid as the parent of a newly authored Tilemap layer.
pub fn validate_tilemap_grid(world: &World, grid: Entity) -> Result<(), TxError> {
    validate_grid(grid, true, |id| TileNode::get(world, id)).map(|_| ())
}

pub(super) fn spawn(world: &mut World, grid: Option<Entity>, layout: GridLayout2D) -> Result<Vec<Entity>, TxError> {
    if let Some(grid) = grid { validate_tilemap_grid(world, grid)?; }
    let mut created = Vec::with_capacity(if grid.is_some() { 1 } else { 2 });
    let parent = match grid {
        Some(grid) => grid,
        None => {
            let root = CanvasSpawn { name: "Grid".into(), sibling_index: next_sibling(world, None), ..Default::default() }.spawn(world, &[]);
            world.entity_mut(root).insert(Grid2D { layout, cell_size: layout.preset_cell_size() });
            created.push(root);
            root
        }
    };
    let record = CanvasSpawn {
        name: "Tilemap".into(), parent: Some(CanvasSpawnParent::Existing(parent)),
        sibling_index: next_sibling(world, Some(parent)), ..Default::default()
    };
    let layer = record.spawn(world, &[]);
    world.entity_mut(layer).insert(Tilemap::default());
    created.push(layer);
    Ok(created)
}

fn next_sibling(world: &mut World, parent: Option<Entity>) -> u32 {
    world.query_filtered::<(Option<&ParentEntity>, Option<&SiblingIndex>), With<LocalTransform>>().iter(world)
        .filter(|(link, _)| link.map(|link| link.0) == parent)
        .map(|(_, index)| index.map_or(0, |index| index.0))
        .max().map_or(0, |index| index.saturating_add(1))
}

pub(super) fn invalid(entity: Entity, reason: impl std::fmt::Display) -> TxError {
    TxError::InvalidTileLayer { entity: entity.to_bits(), reason: reason.to_string() }
}

pub(super) fn entity_from_bits(bits: u64) -> Result<Entity, TxError> {
    Entity::try_from_bits(bits).ok_or(TxError::UnknownEntity(bits))
}

/// Verify a series of patches against earlier operations without touching the live ECS.
pub(super) struct PatchPreview<'a> {
    world: &'a World,
    nodes: HashMap<Entity, Option<TileNode>>,
    restored_maps: HashMap<Entity, &'a Tilemap>,
    draft_maps: HashMap<Entity, Tilemap>,
    repeated: HashSet<Entity>,
    replay: bool,
}

impl<'a> PatchPreview<'a> {
    fn new(world: &'a World, patches: impl Iterator<Item = Entity>, replay: bool) -> Self {
        let mut seen = HashSet::new();
        let repeated = patches.filter(|&entity| !seen.insert(entity)).collect();
        Self { world, nodes: HashMap::new(), restored_maps: HashMap::new(), draft_maps: HashMap::new(), repeated, replay }
    }

    pub(super) fn forward(world: &'a World, ops: &[SceneOp], replay: bool) -> Self {
        Self::new(world, ops.iter().filter_map(|op| match op {
            SceneOp::PatchTileCells { entity_bits, .. } => Entity::try_from_bits(*entity_bits),
            _ => None,
        }), replay)
    }

    pub(super) fn reverse(world: &'a World, ops: &[InverseOp]) -> Result<(), TxError> {
        let mut preview = Self::new(world, ops.iter().filter_map(|op| match op {
            InverseOp::PatchTileCells(entity, _) => Some(*entity),
            _ => None,
        }), true);
        let mut pending: Vec<_> = ops.iter().collect();
        while let Some(op) = pending.pop() {
            match op {
                InverseOp::RestorePrefabInstance(instance) => pending.extend(&instance.operations),
                InverseOp::PatchTileCells(entity, edits) => { preview.check(*entity, edits)?; }
                InverseOp::RestoreGrid2D(entity, grid) => preview.edit_node(*entity, |node| node.grid = Some(*grid)),
                InverseOp::RestoreTilemapStyle(entity, style) => preview.edit_node(*entity, |node| node.enabled = Some(style.enabled)),
                InverseOp::RestoreTransform(entity, local) => preview.edit_node(*entity, |node| node.local = Some(*local)),
                InverseOp::RestoreParent(entity, parent) => preview.edit_node(*entity, |node| node.parent = *parent),
                InverseOp::RestoreHierarchyPlacement { entity, old_parent, old_local, parent_changed, local_changed, .. } => preview.edit_node(*entity, |node| {
                    if *parent_changed { node.parent = *old_parent; }
                    if *local_changed { node.local = *old_local; }
                }),
                InverseOp::RespawnRemoved(removed) => {
                    let (entity, node, map, children) = removed.tile_state();
                    preview.nodes.insert(entity, Some(node));
                    if let Some(map) = map { preview.restored_maps.insert(entity, map); }
                    preview.draft_maps.remove(&entity);
                    for &child in children {
                        preview.edit_node(child, |node| {
                            if node.parent.is_none_or(|parent| parent == entity) { node.parent = Some(entity); }
                        });
                    }
                }
                InverseOp::DespawnCanvas(entities) => preview.nodes.extend(entities.iter().map(|&entity| (entity, None))),
                InverseOp::DespawnSpawned(entity) => { preview.nodes.insert(*entity, None); }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn step(&mut self, op: &SceneOp) -> Result<bool, TxError> {
        match op {
            SceneOp::PatchTileCells { entity_bits, edits } => return self.check(entity_from_bits(*entity_bits)?, edits),
            SceneOp::SpawnTilemap { grid: Some(grid), .. } => { validate_grid(*grid, true, |id| self.node(id))?; }
            SceneOp::SetTransform { entity_bits, translation, rotation, scale } => {
                let local = LocalTransform { translation: *translation, rotation: *rotation, scale: *scale, ..LocalTransform::IDENTITY };
                self.edit_node(entity_from_bits(*entity_bits)?, |node| node.local = Some(local));
            }
            SceneOp::ReparentEntity { entity_bits, new_parent_bits, new_local, .. } => {
                self.edit_node(entity_from_bits(*entity_bits)?, |node| {
                    node.parent = new_parent_bits.and_then(Entity::try_from_bits);
                    if node.local.is_some() { node.local = Some(*new_local); }
                });
            }
            SceneOp::SetParent { entity_bits, parent_bits } => {
                self.edit_node(entity_from_bits(*entity_bits)?, |node| node.parent = parent_bits.and_then(Entity::try_from_bits));
            }
            SceneOp::SetGridCellSize { entity_bits, .. } | SceneOp::SetGridLayout { entity_bits, .. } => {
                let entity = entity_from_bits(*entity_bits)?;
                let grid = self.node(entity).and_then(|node| node.grid).ok_or_else(|| invalid(entity, "missing Grid2D"))?;
                let next = edit_grid(grid, entity, op)?;
                self.edit_node(entity, |node| node.grid = Some(next));
                return Ok(next != grid);
            }
            SceneOp::SetTilemapStyle { entity_bits, style } => self.edit_node(entity_from_bits(*entity_bits)?, |node| {
                if node.enabled.is_some() { node.enabled = Some(style.enabled); }
            }),
            SceneOp::Despawn { entity_bits } => { self.nodes.insert(entity_from_bits(*entity_bits)?, None); }
            _ => {}
        }
        Ok(false)
    }

    fn node(&self, entity: Entity) -> Option<TileNode> {
        self.nodes.get(&entity).copied().unwrap_or_else(|| TileNode::get(self.world, entity))
    }

    fn edit_node(&mut self, entity: Entity, edit: impl FnOnce(&mut TileNode)) {
        if let Some(mut node) = self.node(entity) {
            edit(&mut node);
            self.nodes.insert(entity, Some(node));
        }
    }

    fn check(&mut self, entity: Entity, edits: &[TileCellEdit]) -> Result<bool, TxError> {
        validate_layer(entity, |id| self.node(id))?;
        validate_patch_refs(entity, edits)?;
        let map = self.restored_maps.get(&entity).copied().or_else(|| self.world.get::<Tilemap>(entity)).expect("validated Tilemap");
        if self.repeated.contains(&entity) {
            let draft = self.draft_maps.entry(entity).or_insert_with(|| map.clone());
            let edits = if self.replay { replay_edits(draft, edits) } else { Cow::Borrowed(edits) };
            Ok(!draft.apply_patch(&edits)?.cells.is_empty())
        } else {
            let edits = if self.replay { replay_edits(map, edits) } else { Cow::Borrowed(edits) };
            map.validate_patch(&edits)?;
            Ok(edits.iter().any(|edit| edit.before != edit.after))
        }
    }
}

/// Keep revision restoration and notifications outside the persistent undo journal.
#[derive(Default)]
pub(super) struct PatchEffects {
    preserve_rollback: bool,
    replay: bool,
    original: HashMap<Entity, Tilemap>,
    changes: HashMap<Entity, TilemapChanges>,
    removed_agents: HashMap<Entity, crate::NavAgentRuntime3D>,
    particle_invalidations: HashSet<Entity>,
    particle_detachments: HashSet<Entity>,
}

impl PatchEffects {
    // A failed edit must not cancel an in-flight path. Successful edits never put paths in history.
    pub(super) fn preserve_agent(&mut self, world: &World, entity: Entity) {
        if let Some(runtime) = world.get::<crate::NavAgentRuntime3D>(entity) {
            self.removed_agents.entry(entity).or_insert_with(|| runtime.clone());
        }
    }

    pub(super) fn track_prefab_particle_changes(&mut self, world: &mut World, (entity, particle, hierarchy): (Entity, bool, bool)) {
        if particle { self.track_particle_edit(world, entity); }
        if hierarchy { self.track_particle_hierarchy(world, entity); }
    }

    pub(super) fn track_particle_edit(&mut self, world: &World, entity: Entity) {
        use me_vfx::{ParticleRuntime2D, ParticleSystem2D};
        let Some(settings) = world.get::<ParticleSystem2D>(entity) else {
            self.particle_detachments.insert(entity);
            return;
        };
        if !settings.enabled || settings.trigger_only
            || world.get_resource::<ParticleRuntime2D>().is_some_and(|runtime| runtime.simulation().actual_seed(entity.to_bits()).is_some()) {
            self.particle_invalidations.insert(entity);
        }
    }

    pub(super) fn track_particle_hierarchy(&mut self, world: &mut World, root: Entity) {
        if !crate::camera_follow_2d::hierarchy_active(world, root) {
            self.particle_invalidations.extend(super::particle_2d_transaction::emitters_under(world, root));
        }
    }

    pub(super) fn removed_particle_emitters(&mut self, world: &World, emitters: Vec<Entity>) {
        self.particle_detachments.extend(emitters.into_iter().filter(|&entity| world.get::<me_vfx::ParticleSystem2D>(entity).is_none()));
    }

    pub(super) fn new(ops: usize, replay: bool) -> Self {
        Self { preserve_rollback: ops > 1, replay, ..Default::default() }
    }

    pub(super) fn apply(&mut self, world: &mut World, entity: Entity, edits: &[TileCellEdit]) -> Result<InverseOp, TxError> {
        tilemap_target_geometry(world, entity)?;
        validate_patch_refs(entity, edits)?;
        let map = world.get::<Tilemap>(entity).expect("validated Tilemap");
        let edits = if self.replay { replay_edits(map, edits) } else { Cow::Borrowed(edits) };
        map.validate_patch(&edits)?;
        let inverse: Vec<_> = edits.iter().filter(|edit| edit.before != edit.after).map(|edit| TileCellEdit {
            coord: edit.coord, before: edit.after.clone(), after: edit.before.clone(),
        }).collect();
        if inverse.is_empty() { return Ok(InverseOp::Noop); }
        if self.preserve_rollback { self.original.entry(entity).or_insert_with(|| map.clone()); }
        self.write_resolved(world, entity, &edits)?;
        Ok(InverseOp::PatchTileCells(entity, inverse))
    }

    pub(super) fn write_inverse(&mut self, world: &mut World, entity: Entity, edits: &[TileCellEdit]) -> Result<(), TxError> {
        let map = world.get::<Tilemap>(entity).ok_or_else(|| invalid(entity, "missing Tilemap"))?;
        let edits = replay_edits(map, edits);
        if edits.iter().all(|edit| edit.before == edit.after) { return Ok(()); }
        self.write_resolved(world, entity, &edits)
    }

    fn write_resolved(&mut self, world: &mut World, entity: Entity, edits: &[TileCellEdit]) -> Result<(), TxError> {
        let mut map = world.get_mut::<Tilemap>(entity).ok_or_else(|| invalid(entity, "missing Tilemap"))?;
        let changes = map.apply_patch(edits)?;
        self.changes.entry(entity).and_modify(|previous| {
            *previous = TilemapChanges::from_cells(previous.cells.iter().chain(&changes.cells).copied());
        }).or_insert(changes);
        Ok(())
    }

    pub(super) fn rollback(self, world: &mut World, remapped: &HashMap<u64, Entity>) {
        for (old, runtime) in self.removed_agents {
            let entity = remapped.get(&old.to_bits()).copied().unwrap_or(old);
            if world.get::<crate::NavAgent3D>(entity).is_some() { world.entity_mut(entity).insert(runtime); }
        }
        for (old, map) in self.original {
            let entity = remapped.get(&old.to_bits()).copied().unwrap_or(old);
            if let Some(mut live) = world.get_mut::<Tilemap>(entity) {
                let style = TilemapStyle::from(&*live);
                *live = map;
                style.apply_to(&mut live);
            }
        }
    }

    pub(super) fn publish(self, world: &mut World) {
        for &entity in self.particle_invalidations.difference(&self.particle_detachments) { me_vfx::invalidate_particle_script_emit_target_2d(world, entity); }
        for entity in self.particle_detachments { me_vfx::detach_particle_runtime_target_2d(world, entity); }
        let mut changes: Vec<_> = self.changes.into_iter().collect();
        me_base::sort::sort_unstable_by_key(&mut changes, |(entity, _)| entity.to_bits());
        for (entity, changes) in changes {
            world.trigger(TileCellsChanged { entity, changes });
        }
    }
}
