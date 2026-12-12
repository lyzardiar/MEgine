//! Per-step simulation and encoded 2D particle draw evidence shared by both headless drivers.

use me_ecs::{Entity, World};
use me_render::frame_debugger::{EventSourceSummary, FrameCaptureReport};
use me_vfx::ParticleRuntime2D;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize)]
pub struct Frame {
    retained: usize,
    dropped: u64,
    emitters: Vec<Emitter>,
    quads: u32,
    segments: u32,
    ribbon_upload_instances: u32,
    draws: Vec<Draw>,
    adapter: String,
    backend: String,
    rgba_blake3: String,
    probes: Vec<[u8; 4]>,
}

#[derive(Serialize)]
struct Emitter {
    id: u64,
    step: u64,
    seed: Option<u32>,
    prewarm_steps: u64,
    histories: Vec<History>,
}

#[derive(Serialize)]
struct History {
    ordinal: u64,
    points: Vec<Point>,
}

#[derive(Serialize)]
struct Point {
    step: u64,
    center: [f32; 3],
    world: [f32; 3],
}

#[derive(Serialize)]
struct Draw {
    id: u64,
    ordinal: u64,
    kind: String,
    instances: u32,
    frame_index: Option<u8>,
    sprite_guid: Option<me_base::AssetGuid>,
    sprite_slice: u32,
    texture_page: usize,
}

fn identity(world: &World, bits: u64) -> u64 { crate::scene_record_id(world, Entity::from_bits(bits)).unwrap_or(bits) }

pub fn sample(world: &World, render: &FrameCaptureReport, rgba: &[u8]) -> Result<Frame, String> {
    let sim = world.get_resource::<ParticleRuntime2D>().ok_or("missing ParticleRuntime2D")?.simulation();
    let stats = sim.trail_stats();
    let mut emitters: Vec<_> = sim.emitters().map(|emitter| {
        let histories = sim.trails(emitter.key).map_or_else(Vec::new, |trails| trails.particles().map(|history| History {
            ordinal: history.ordinal,
            points: history.points.map(|point| Point { step: point.completed_step, center: point.center.to_array(),
                world: trails.simulation_to_world.transform_point3(point.center).to_array() }).collect(),
        }).collect());
        Emitter { id: identity(world, emitter.key), step: emitter.frame, seed: emitter.actual_seed, prewarm_steps: emitter.prewarm_steps, histories }
    }).collect();
    emitters.sort_by_key(|emitter| emitter.id);

    let events: HashMap<_, _> = render.events.iter().map(|event| (event.event_id, event)).collect();
    let mut quads = 0;
    let mut triangles = 0;
    let mut draws = Vec::with_capacity(render.particle_2d_order.len());
    for row in &render.particle_2d_order {
        let event = events.get(&row.event_id).ok_or("particle draw has no event")?;
        let source = event.quad_sources.binary_search_by_key(&row.instances, |span| span.instances)
            .ok().map(|index| &event.quad_sources[index]).ok_or("particle draw has no source span")?;
        let EventSourceSummary::QuadBatch { texture_page, .. } = event.source else { return Err("particle draw has no texture page".into()) };
        let instances = row.instances.1 - row.instances.0;
        if source.kind == "Trail" { triangles += instances; } else { quads += instances; }
        draws.push(Draw { id: identity(world, row.emitter_entity_bits), ordinal: row.ordinal, kind: source.kind.clone(), instances,
            frame_index: row.frame_index, sprite_guid: source.sprite_guid, sprite_slice: source.sprite_slice_id, texture_page });
    }
    let [width, height] = render.target_size;
    if rgba.len() != width as usize * height as usize * 4 || triangles % 2 != 0 { return Err("invalid particle readback or ribbon triangle count".into()); }
    let probes = if [width, height] == [320, 180] {
        [(169, 90), (179, 90), (199, 90), (169, 96)].into_iter().map(|(x, y)| {
            let start = (y * 320 + x) * 4;
            rgba[start..start + 4].try_into().unwrap()
        }).collect()
    } else { Vec::new() };
    // Each traced projected ribbon instance comes from the instance buffer uploaded by the ordered draw encoder.
    Ok(Frame { retained: stats.retained_points, dropped: stats.points_dropped_budget, emitters,
        quads, segments: triangles / 2, ribbon_upload_instances: triangles, draws,
        adapter: render.adapter_name.clone(), backend: render.backend.clone(), rgba_blake3: blake3::hash(rgba).to_hex().to_string(), probes })
}
