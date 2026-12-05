//! Shared scenario parser and live evidence for native virtual camera validation.

use crate::{CanvasOwner, CanvasRuntime, CanvasScreenPresentation, canvas_text_overflow_report::TextOverflowEventTrace};
use me_app::{App, Time};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, SceneActive, SceneRecordId, World, WorldTransform};
use me_render::{Camera3D, CameraProjection, CameraStack2D, CameraStackColor2D, CameraStackMode2D, CameraStackTarget2D, ExtractedScene, PixelPerfectCamera2D, RuntimeEntityBinding, ScreenCameraTarget2D, ScreenCameraTargets2D, VirtualCamera2D, VirtualCameraOutput2D, VirtualCameraRig2D};
use me_scene::{SceneOp, TransactionBatch, TransactionLog, scene_record_id, virtual_camera_2d::VirtualCameraDiagnostics2D};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, fs, path::{Path, PathBuf}};

pub const FLAG: &str = "--verify-virtual-camera-2d";

#[derive(Deserialize)]
pub struct Scenario {
    pub case_id: String,
    pub scene: PathBuf,
    pub extent: [u32; 2],
    pub frames: Vec<Frame>,
}

#[derive(Deserialize)]
pub struct Frame {
    pub fixed_steps: u32,
    pub actions: Vec<Action>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Priority { id: u64, value: i32 },
    Slots { id: u64, ids: [u64; 2] },
    Active { id: u64, value: bool },
    Move { id: u64, xy: [f32; 2] },
    Delete { id: u64 },
    SpawnReusingSlot { removed_id: u64, id: u64, xy: [f32; 2] },
    UndoDelete { id: u64 },
    Resize { extent: [u32; 2] },
    PixelPerfect { id: u64, value: bool, reference_resolution: Option<[u32; 2]>, assets_pixels_per_unit: Option<u32> },
    OverlayOrder { id: u64, ids: Vec<u64> },
    OverlayMask { id: u64, value: u32 },
    CameraTarget { id: u64, value: Target },
    Session { value: Session },
    Pointer { phase: Phase, xy: [f32; 2] },
    Inspector { operation: String },
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Target { Screen, AuxiliaryPresented, AuxiliaryUnavailable }

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Session { Pause, Step, Stop }

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Phase { Down, Up }

#[derive(Default)]
pub struct Edits {
    journal: TransactionLog,
    deleted: Vec<(u64, Entity)>,
    slot_reuse: Option<Value>,
}

pub fn load(path: &Path) -> Result<(Scenario, PathBuf), String> {
    let source = fs::read(path).map_err(|error| error.to_string())?;
    let scenario: Scenario = serde_json::from_slice(&source).map_err(|error| error.to_string())?;
    let scene = path.parent().unwrap_or_else(|| Path::new(".")).join(&scenario.scene);
    Ok((scenario, scene))
}

pub fn entity(world: &mut World, id: u64) -> Result<Entity, String> {
    world.query::<(Entity, &SceneRecordId)>().iter(world).find_map(|(entity, record)| (record.0 == id).then_some(entity))
        .ok_or_else(|| format!("missing scene record {id}"))
}

fn component<T: bevy_ecs::component::Component<Mutability = bevy_ecs::component::Mutable>>(world: &mut World, entity: Entity) -> Result<bevy_ecs::change_detection::Mut<'_, T>, String> {
    world.get_mut::<T>(entity).ok_or_else(|| format!("missing {} on {entity:?}", std::any::type_name::<T>()))
}

fn binding(world: &mut World, id: u64) -> Result<RuntimeEntityBinding, String> {
    Ok(RuntimeEntityBinding::Entity { entity: entity(world, id)?, stable_id: id })
}

impl Edits {
    pub fn take_slot_reuse(&mut self) -> Option<Value> { self.slot_reuse.take() }

    pub fn apply(&mut self, world: &mut World, action: &Action) -> Result<(), String> {
        match *action {
            Action::Priority { id, value } => { let owner = entity(world, id)?; component::<VirtualCamera2D>(world, owner)?.priority = value; }
            Action::Slots { id, ids } => {
                let owner = entity(world, id)?;
                let slots = [binding(world, ids[0])?, binding(world, ids[1])?];
                component::<VirtualCameraRig2D>(world, owner)?.cameras = slots;
            }
            Action::Active { id, value } => { let owner = entity(world, id)?; world.entity_mut(owner).insert(SceneActive(value)); }
            Action::Move { id, xy } => {
                let owner = entity(world, id)?;
                component::<LocalTransform>(world, owner)?.translation[..2].copy_from_slice(&xy);
            }
            Action::Delete { id } => {
                let owner = entity(world, id)?;
                self.journal.apply(world, TransactionBatch { label: format!("Delete {id}"), ops: vec![SceneOp::Despawn { entity_bits: owner.to_bits() }] }).map_err(|error| error.to_string())?;
                self.deleted.push((id, owner));
            }
            Action::UndoDelete { id } => {
                if self.deleted.last().map(|entry| entry.0) != Some(id) { return Err(format!("record {id} is not the last deletion")); }
                self.journal.undo(world).map_err(|error| error.to_string())?;
                self.deleted.pop();
                entity(world, id)?;
            }
            Action::SpawnReusingSlot { removed_id, id, xy } => {
                let &(_, removed) = self.deleted.iter().find(|entry| entry.0 == removed_id).ok_or("no matching deleted record")?;
                // Bevy batches recycled indices. Release enough scratch entities to publish the deletion to its allocator.
                let scratch: Vec<_> = (0..129).map(|_| world.spawn_empty().id()).collect();
                for entity in scratch { world.despawn(entity); }
                let mut held = Vec::new();
                let replacement = (0..4096).find_map(|_| {
                    let entity = world.entity_allocator().alloc();
                    if entity.index() == removed.index() { return Some(entity); }
                    held.push(entity);
                    None
                });
                world.entity_allocator_mut().free_many(&held);
                let replacement = replacement.filter(|entity| entity.generation() != removed.generation())
                    .ok_or("replacement did not reuse the deleted ECS index with a new generation")?;
                world.spawn_at(replacement, (SceneRecordId(id), SceneActive(true), WorldTransform::IDENTITY,
                    LocalTransform::from_translation(Vec3::new(xy[0], xy[1], 0.0)))).map_err(|error| error.to_string())?;
                self.slot_reuse = Some(json!({"removed_id": removed_id, "replacement_id": id,
                    "removed_index": removed.index_u32(), "replacement_index": replacement.index_u32(),
                    "removed_generation": removed.generation().to_bits(), "replacement_generation": replacement.generation().to_bits()}));
            }
            Action::PixelPerfect { id, value, reference_resolution, assets_pixels_per_unit } => {
                let owner = entity(world, id)?;
                let defaults = PixelPerfectCamera2D::default();
                component::<Camera3D>(world, owner)?.pixel_perfect_2d = value.then_some(PixelPerfectCamera2D {
                    reference_resolution: reference_resolution.unwrap_or(defaults.reference_resolution),
                    assets_pixels_per_unit: assets_pixels_per_unit.unwrap_or(defaults.assets_pixels_per_unit),
                });
            }
            Action::OverlayOrder { id, ref ids } => {
                let owner = entity(world, id)?;
                let mut stack = component::<CameraStack2D>(world, owner)?;
                let ordered: Result<Vec<_>, _> = ids.iter().map(|&id| stack.overlays.iter().find(|entry| matches!(entry.camera, RuntimeEntityBinding::Entity { stable_id, .. } if stable_id == id))
                    .copied().ok_or_else(|| format!("unknown overlay {id}"))).collect();
                stack.overlays = ordered?;
            }
            Action::OverlayMask { id, value } => {
                let mut query = world.query::<&mut CameraStack2D>();
                for mut stack in query.iter_mut(world) {
                    for entry in &mut stack.overlays {
                        if matches!(entry.camera, RuntimeEntityBinding::Entity { stable_id, .. } if stable_id == id) { entry.layer_mask = value; }
                    }
                }
            }
            Action::CameraTarget { id, value } => {
                let owner = entity(world, id)?;
                world.get_resource_or_insert_with(ScreenCameraTargets2D::default).set(owner, match value {
                    Target::Screen => ScreenCameraTarget2D::Screen,
                    Target::AuxiliaryPresented => ScreenCameraTarget2D::AuxiliaryPresented,
                    Target::AuxiliaryUnavailable => ScreenCameraTarget2D::AuxiliaryUnavailable,
                });
            }
            Action::Resize { .. } | Action::Session { .. } | Action::Pointer { .. } | Action::Inspector { .. } => {}
        }
        Ok(())
    }
}

pub fn tick(app: &mut App, steps: u32) -> Result<(), String> {
    let time = app.world.resource::<Time>();
    if steps > time.max_fixed_substeps { return Err(format!("requested {steps} fixed steps exceeds the engine limit")); }
    let delta = (time.effective_fixed_step_seconds() * f64::from(steps)) as f32;
    app.tick(if steps == 0 { 0.0 } else { delta.next_up() });
    let executed = app.world.resource::<Time>().fixed_steps_this_frame;
    if executed != steps { return Err(format!("executed {executed} fixed steps, requested {steps}")); }
    Ok(())
}

#[derive(Default)]
pub struct Evidence {
    owners: HashMap<u64, u64>,
}

impl Evidence {
    pub fn sample(&mut self, world: &mut World, index: usize, steps: u32, extent: [u32; 2], last_extent: [u32; 2], limit: u32,
        presented: Option<&CanvasScreenPresentation>) -> Value
    {
        let suspended = if extent.contains(&0) {
            world.resource_scope(|world, scene: me_ecs::Mut<ExtractedScene>| CanvasScreenPresentation::build(world, &scene,
                CameraStackTarget2D { size: last_extent, max_texture_side: limit, has_depth: true }))
        } else { None };
        let plan = if extent.contains(&0) { suspended.as_deref() } else { presented };
        let active_plan = plan.filter(|presentation| presentation.plan.mode() == CameraStackMode2D::Stacked);
        let member = plan.and_then(|presentation| presentation.plan.members().first())
            .filter(|member| member.entity().is_some_and(|entity| world.get::<CameraStack2D>(entity).is_some()));
        let camera = member.and_then(|member| member.frame);
        let base = member.and_then(|member| member.identity);
        let output = world.get_resource::<VirtualCameraOutput2D>().filter(|output| base.is_some_and(|base| output.base == base.entity));
        let diagnostics: Vec<_> = world.get_resource::<VirtualCameraDiagnostics2D>().and_then(|diagnostics| diagnostics.paused).into_iter().collect();
        let half_height = output.filter(|output| output.overrides_base).map(|output| output.view[2]).or_else(|| {
            let camera = world.get::<Camera3D>(base?.entity)?;
            (camera.projection == CameraProjection::Orthographic).then_some(f64::from(camera.orthographic_size))
        });
        let probe = camera.map(|camera| {
            let clip = camera.target_view_proj() * Vec3::new(8.0, 3.0, 0.0).extend(1.0);
            [(1.0 + clip.x / clip.w) * 0.5 * last_extent[0] as f32, (1.0 - clip.y / clip.w) * 0.5 * last_extent[1] as f32]
        });
        let mut passes = Vec::new();
        if !extent.contains(&0) {
            if let Some(presentation) = active_plan {
                passes.extend(presentation.plan.members().iter().map(|member| json!({"kind": "world", "camera_id": member.identity.and_then(|identity| identity.stable_id),
                    "color_load": match member.color { CameraStackColor2D::Clear(_) => "clear", CameraStackColor2D::Load => "load", CameraStackColor2D::Legacy => "legacy" }})));
                passes.push(json!({"kind": "global_canvas", "camera_id": null, "color_load": null}));
            }
        }
        let frame = world.resource::<CanvasRuntime>().frame();
        let owners: HashMap<_, _> = frame.roots.iter().filter_map(|root| {
            let CanvasOwner::Camera(camera) = root.owner else { return None; };
            (root.mode == me_scene::CanvasRenderMode::WorldSpace).then_some((scene_record_id(world, root.entity)?, scene_record_id(world, camera)?))
        }).collect();
        let mut next_owners = HashMap::new();
        for (&entity, &root) in &frame.owners {
            if let (Some(id), Some(CanvasOwner::Camera(camera))) = (scene_record_id(world, entity), frame.owner(root))
                && let Some(camera_id) = scene_record_id(world, camera) { next_owners.insert(id, camera_id); }
        }
        let mut row = json!({"frame": index, "fixed_steps": steps, "extent": extent, "base_id": base.and_then(|id| id.stable_id),
            "winner_id": output.and_then(|output| output.winner.map(|(_, id)| id)), "elapsed_ticks": output.map_or(0, |output| output.elapsed_ticks),
            "duration_ticks": output.map_or(0, |output| output.duration_ticks), "world_xyz": camera.map(|camera| camera.position.to_array()),
            "rotation": camera.map(|camera| camera.view.inverse().to_scale_rotation_translation().1.to_array()),
            "ortho_half_height": half_height, "probes_px": {"world_8_3": probe}, "passes": passes, "canvas_owners": owners, "diagnostics": diagnostics});
        let inputs: Vec<_> = TextOverflowEventTrace::take(world).iter().filter_map(|event| {
            let (kind, id) = if let Some(id) = event["button_click"]["entity"]["id"].as_u64() { ("click", id) }
                else if !event["cancel_reason"].is_null() { ("cancel", event["receiver"]["id"].as_u64().or_else(|| event["capture"]["id"].as_u64())?) }
                else { return None; };
            let camera = if kind == "cancel" { self.owners.get(&id) } else { next_owners.get(&id) };
            Some(json!({"kind": kind, "target_id": id, "camera_id": camera}))
        }).collect();
        row["input_events"] = json!(inputs);
        self.owners = next_owners;
        row
    }
}

pub fn digest(path: &Path) -> Result<String, String> {
    fs::read(path).map(|bytes| me_scene::virtual_camera_2d::evidence_digest(&bytes)).map_err(|error| error.to_string())
}

pub fn write(output: &Path, host: &str, case_id: &str, scenario: &Path, scene_sha256: String, frames: Vec<Value>) -> Result<(), String> {
    let mut report = json!({"case_id": case_id, "host": host, "scenario_sha256": digest(scenario)?, "scene_sha256": scene_sha256, "frames": frames});
    let saved = output.join("author-saved.mscene.ron");
    if saved.is_file() { report["saved_scene_sha256"] = json!(digest(&saved)?); }
    let bytes = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    fs::write(output.join("frames.json"), bytes).map_err(|error| error.to_string())
}
