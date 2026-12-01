//! Logical cells, physics and shadow evidence captured independently from Game upload telemetry.

use super::{MAIN, Replay, VerifyResult};
use super::frames::LAYERS;
use me_ecs::{DetectChanges, Entity, WorldTransform, tilemap::{TileRef, Tilemap}};
use me_physics::{ComputedTileColliderChunks2D, PhysicsEvents2D, PhysicsWorld2D};
use me_scene::tilemap_physics::solid_cell_outlines;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Debug, PartialEq)]
struct Derived {
    cells: Vec<(usize, [i32; 2], u64, Vec<(u8, TileRef)>)>,
    colliders: ComputedTileColliderChunks2D,
    collider_handles: Vec<([i32; 2], (u32, u32))>,
    body_handle: (u32, u32),
    outlines: Vec<([i32; 2], u64, Vec<Vec<[f32; 2]>>)>,
    shadow_publish_tick: u32,
}

pub(super) struct Stability {
    ids: [Entity; 2],
    body: Entity,
    baseline: Option<Derived>,
    contact_step: Option<u32>,
    max_abs_dy: f32,
    frames: usize,
}

impl Stability {
    pub(super) fn new(replay: &mut Replay) -> Self {
        let ids = LAYERS.map(|name| replay.editor.entity(name));
        let body = replay.editor.entity("CrateBox");
        Self { ids, body, baseline: None, contact_step: None, max_abs_dy: 0.0, frames: 0 }
    }

    pub(super) fn observe(&mut self, replay: &Replay, step: u32) -> VerifyResult {
        let world = &replay.editor.app.world;
        let actual = derived(replay, self.ids, self.body)?;
        if let Some(baseline) = &self.baseline {
            assert_eq!(actual, *baseline, "logical cells, collision, Rapier handles or shadow changed at F{step:02}");
        } else {
            assert_eq!(step, 0, "freeze derived state at F00");
            assert_eq!(actual.colliders.chunks.len(), 2, "missing cross-seam collision chunks");
            assert_eq!(actual.outlines.len(), 1, "the cross-seam shadow should have one owner chunk");
            let [ring] = actual.outlines[0].2.as_slice() else { return Err("missing merged Conveyor shadow ring".into()); };
            assert!(ring.contains(&[-2.0, -6.0]) && ring.contains(&[2.0, -5.0]), "shadow ring does not span the collision seam");
            self.baseline = Some(actual);
        }
        let y = world.get::<WorldTransform>(self.body).ok_or("missing CrateBox transform")?.to_mat4().w_axis.y;
        let dy = (y + 4.6).abs();
        self.max_abs_dy = self.max_abs_dy.max(dy);
        assert!(dy <= 0.005, "CrateBox displaced to {y} at F{step:02}");
        let events = world.resource::<PhysicsEvents2D>();
        assert!(events.triggers.is_empty(), "unexpected trigger at F{step:02}");
        let contacts = events.collisions.iter().filter(|event| [event.entity_a, event.entity_b].contains(&self.body));
        for event in contacts {
            assert_eq!(event.kind, me_physics::PhysicsEventKind::Enter, "CrateBox contact exited at F{step:02}");
            assert!(self.contact_step.is_none() && step <= 2, "extra CrateBox contact at F{step:02}");
            self.contact_step = Some(step);
        }
        self.frames += 1;
        Ok(())
    }

    pub(super) fn finish(self) -> Value {
        let baseline = self.baseline.expect("F00 must establish the geometry baseline");
        assert!(self.contact_step.is_some(), "CrateBox never contacted ConveyorLayer");
        json!({"checked_steps": self.frames, "collision_rebuilds": 0, "shadow_rebuilds": 0, "additional_crate_contact_events": 0,
            "contact_enter_step": self.contact_step, "crate_max_abs_dy": self.max_abs_dy,
            "logical_and_derived_blake3": blake3::hash(format!("{baseline:?}").as_bytes()).to_hex().to_string(),
            "initial_collider_handles": baseline.collider_handles, "initial_body_handle": baseline.body_handle, "shadow_publish_tick": baseline.shadow_publish_tick})
    }
}

fn derived(replay: &Replay, ids: [Entity; 2], body: Entity) -> Result<Derived, Box<dyn std::error::Error>> {
    let world = &replay.editor.app.world;
    let mut cells = Vec::new();
    for (layer, id) in ids.into_iter().enumerate() {
        let map = world.get::<Tilemap>(id).ok_or("missing logical Tilemap")?;
        cells.extend(map.chunks().map(|(coord, data)| (layer, coord, data.revision(), data.cells().map(|(index, cell)| (index, cell.clone())).collect())));
    }
    cells.sort_unstable_by_key(|(layer, coord, ..)| (*layer, *coord));
    let owner = ids[1];
    let colliders = world.get::<ComputedTileColliderChunks2D>(owner).ok_or("missing computed Conveyor collider chunks")?.clone();
    let outlines = solid_cell_outlines(world, owner).ok_or("missing Conveyor solid outlines")?.chunks().iter()
        .map(|(&key, data)| (key, data.revision, data.rings.clone())).collect();
    let shadow_publish_tick = world.entity(owner).get_ref::<me_render::TilemapShadowOutlines2D>().ok_or("missing published Conveyor shadows")?.last_changed().get();
    let physics = world.resource::<PhysicsWorld2D>();
    let mut collider_handles = Vec::new();
    for &coord in colliders.chunks.keys() {
        let handle = physics.chunk_collider_handle(owner, coord).ok_or("missing live Rapier chunk handle")?;
        collider_handles.push((coord, handle.into_raw_parts()));
    }
    let body_handle = physics.body_handle(body).ok_or("missing live CrateBox Rapier body")?.into_raw_parts();
    Ok(Derived { cells, colliders, collider_handles, body_handle, outlines, shadow_publish_tick })
}

pub(super) fn authored_fingerprints(project: &Path) -> Result<BTreeMap<String, String>, Box<dyn std::error::Error>> {
    let mut files = vec![project.join(MAIN), me_asset::AssetMeta::sidecar_path(&project.join(MAIN))];
    for item in fs::read_dir(project.join(super::PACK).join("Tiles"))? {
        let file = item?.path();
        if file.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(".tile.ron") || name.ends_with(".tile.ron.meta")) {
            files.push(file);
        }
    }
    let mut fingerprints = BTreeMap::new();
    for file in files {
        let relative = file.strip_prefix(project)?.to_string_lossy().replace('\\', "/");
        fingerprints.insert(relative, blake3::hash(&fs::read(file)?).to_hex().to_string());
    }
    Ok(fingerprints)
}
