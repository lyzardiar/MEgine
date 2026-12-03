//! Fixed-step observations of the production tilemap provider and Rapier slots.

use super::{Replay, VerifyResult, Value, json};
use me_ecs::{ParentEntity, tilemap::{CellCoord, Grid2D, Tilemap, layer_grid_geometry}};
use me_physics::{ComputedTileColliderChunks2D, PhysicsWorld2D, QueryFilter2D, TileChunkCollisionShape2D, TileColliderChunk2D,
    TileColliderGeometryMode, TileColliderProvider2D, TilemapCollider2D, sample_physics_2d};
use std::collections::{BTreeMap, BTreeSet};

type Coord = [i32; 2];

#[derive(Clone, Debug, PartialEq)]
pub(in crate::headless_canvas::rule_tile_variant) struct Chunk {
    pub revision_and_shape: TileColliderChunk2D,
    handle: (u32, u32),
}

#[derive(Clone, Debug)]
pub(in crate::headless_canvas::rule_tile_variant) struct PhysicsFrame {
    pub chunks: BTreeMap<Coord, Chunk>,
    cells: BTreeMap<Coord, (bool, bool)>,
    evidence: Value,
    errors: Vec<String>,
}

impl PhysicsFrame {
    pub fn cell(&self, cell: Coord) -> Option<(bool, bool)> { self.cells.get(&cell).copied() }

    pub fn receipt(&self) -> &Value { &self.evidence }

    pub fn check_cell(&mut self, cell: Coord, solid: bool) -> (bool, bool) {
        let actual = self.cell(cell).expect("requested physics probe");
        if actual != (solid, solid) {
            let error = format!("cell {cell:?}: expected physical coverage {solid}, got {actual:?}");
            self.errors.push(error.clone());
            self.evidence["errors"].as_array_mut().expect("physics errors").push(json!(error));
            if solid && let Some((coord, _)) = CellCoord::new(cell[0], cell[1]).split()
                && let Some(row) = self.evidence["chunks"].as_array_mut().expect("physics chunks").iter_mut().find(|row| row["coord"] == json!(coord))
            {
                row["status"] = json!("missing_evidence");
            }
        }
        actual
    }

    pub fn validate(&self, name: &str) -> VerifyResult {
        if !self.errors.is_empty() { return Err(format!("{name}: {}", self.errors.join("; ")).into()); }
        Ok(())
    }
}

impl Replay {
    pub(in crate::headless_canvas::rule_tile_variant) fn observe_physics(&mut self, cells: &[Coord]) -> Result<PhysicsFrame, Box<dyn std::error::Error>> {
        let layer = self.driver.entity_layer();
        let editor = &mut self.driver.editor;
        let world = &mut editor.app.world;
        if !world.contains_resource::<PhysicsWorld2D>() || !world.contains_resource::<TileColliderProvider2D>() {
            return Err("missing physics world or tilemap collider provider".into());
        }
        let config = world.get::<TilemapCollider2D>(layer).ok_or("missing WallLayer TilemapCollider2D")?;
        if !config.enabled || config.geometry_mode != TileColliderGeometryMode::MergedRects {
            return Err("WallLayer requires an enabled MergedRects collider".into());
        }
        me_scene::tilemap_physics::set_tilemap_physics_project(world, &editor.state.project_root, editor.state.asset_index_revision);
        let before = sample_physics_2d(world, &[], &[], &[]).fixed_step;
        editor.app.tick_fixed_once();
        let world = &editor.app.world;
        let step = sample_physics_2d(world, &[], &[], &[]).fixed_step;
        if step != before + 1 { return Err(format!("physics did not publish one fixed step: {before} -> {step}").into()); }

        let map = world.get::<Tilemap>(layer).ok_or("missing WallLayer Tilemap")?;
        let geometry = layer_grid_geometry(world, layer)?;
        let parent = world.get::<ParentEntity>(layer).ok_or("missing WallLayer grid parent")?.0;
        let local = world.get::<Grid2D>(parent).ok_or("missing WallLayer Grid2D")?.geometry(me_base::Mat4::IDENTITY)?;
        let computed = world.get::<ComputedTileColliderChunks2D>(layer);
        let physics = world.resource::<PhysicsWorld2D>();
        let previous = self.physics.as_ref();
        let mut coords: BTreeSet<_> = map.chunks().map(|(coord, _)| coord).collect();
        coords.extend(computed.into_iter().flat_map(|data| data.chunks.keys().copied()));
        coords.extend(previous.into_iter().flat_map(|data| data.chunks.keys().copied()));
        coords.extend(cells.iter().filter_map(|&[x, y]| CellCoord::new(x, y).split().map(|(coord, _)| coord)));
        let mut chunks = BTreeMap::new();
        let mut errors = Vec::new();
        let mut rows = Vec::new();
        for coord in coords {
            let shape = computed.and_then(|data| data.chunks.get(&coord));
            let handle = physics.chunk_collider_handle(layer, coord);
            let live = handle.is_some_and(|handle| physics.collider_handle_is_live(handle) && physics.collider_entity(handle) == Some(layer));
            let rectangles = match shape.map(|chunk| &chunk.shape) {
                Some(TileChunkCollisionShape2D::Rectangles(parts)) if !parts.is_empty() && parts.iter().all(|(center, half)|
                    center.iter().all(|value| value.is_finite()) && half.iter().all(|value| value.is_finite() && *value > 0.0)) => Some(parts),
                _ => None,
            };
            let status = match (shape, handle) {
                (Some(chunk), Some(handle)) if live && rectangles.is_some() && chunk.revision > 0 => {
                    chunks.insert(coord, Chunk { revision_and_shape: chunk.clone(), handle: handle.into_raw_parts() });
                    "present"
                }
                (None, None) if previous.is_some_and(|prior| prior.chunks.contains_key(&coord)) => "removed",
                (None, None) => "absent",
                _ => {
                    errors.push(format!("incomplete computed geometry or Rapier slot for chunk {coord:?}"));
                    "missing_evidence"
                }
            };
            rows.push(json!({"coord":coord, "status":status, "computed_present":shape.is_some(), "published_present":handle.is_some(),
                "published_live":live, "handle":handle.map(|handle| handle.into_raw_parts()), "revision":shape.map(|chunk| chunk.revision),
                "shape":rectangles.map(|parts| json!({"kind":"MergedRects","rectangles":parts}))}));
        }
        if physics.collider_handles(layer).count() != chunks.len() { errors.push("unmatched WallLayer Rapier slots".into()); }
        if rows.is_empty() { errors.push("no tilemap chunk coordinates to observe".into()); }

        let mut observations = BTreeMap::new();
        let mut points = Vec::new();
        for &coord in cells {
            let cell = CellCoord::new(coord[0], coord[1]);
            let (chunk, _) = cell.split().ok_or("invalid physics probe cell")?;
            let position = geometry.cell_world_center(cell).ok_or("invalid world physics probe")?.truncate();
            let center = local.cell_world_center(cell).ok_or("invalid local physics probe")?.truncate().to_array();
            let calculated = chunks.get(&chunk).is_some_and(|chunk| match &chunk.revision_and_shape.shape {
                TileChunkCollisionShape2D::Rectangles(parts) => parts.iter().any(|(pos, half)| (0..2).all(|axis| (pos[axis] - center[axis]).abs() < half[axis])),
                TileChunkCollisionShape2D::Polylines(_) => false,
            });
            let published = physics.intersect_point(position, QueryFilter2D::default()).contains(&layer);
            if calculated != published { errors.push(format!("computed and published coverage differ at {coord:?}")); }
            observations.insert(coord, (calculated, published));
            points.push(json!({"cell":coord, "chunk":chunk, "world_xy":position.to_array(), "computed_contains":calculated, "published_contains":published}));
        }
        let evidence = json!({"fixed_step":step, "computed_component_present":computed.is_some(), "chunks":rows, "cells":points, "errors":errors});
        Ok(PhysicsFrame { chunks, cells: observations, evidence, errors })
    }
}
