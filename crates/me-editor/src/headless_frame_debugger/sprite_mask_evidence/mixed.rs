//! Mixed fixed-step acceptance shared by the two native hosts.

use super::{Host, Result, SOURCE_GUID, compare, display, require};
use me_app::Time;
use me_ecs::{Entity, SceneActive, SceneRecordId, World, WorldTransform, tilemap::Tilemap};
use me_gpu::{LIGHTMAP_2D_PASS, LightMap2DEventKind};
use me_render::{
    SpriteMaskInteraction,
    frame_debugger::{EventSourceSummary, FrameCaptureReport, FrameDebugEvent, FrameEventKind, QuadSourceSpan},
};
use me_scene::SceneName;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, path::Path};

const REPLAY_SOURCES: [(u64, &str, &str); 2] = [(52, "ReplayTiles", "Tilemap"), (53, "ReplayParticles", "Particle")];

#[derive(Deserialize)]
struct MixedCase {
    scene: String,
    steps: [Truth; 1],
}

#[derive(Deserialize)]
pub(super) struct Truth {
    checkpoint: String,
    actions: ((String, u64), [String; 1], [String; 1]),
    pixels: [PixelTruth; 3],
    replay_full_frame_max_lsb: u8,
    required_streams: [String; 5],
    lit_receiver: u64,
    control_receiver: u64,
    control_xy: [u32; 2],
    control_nonzero: bool,
    control_max_lsb: u8,
    same_tick_control_actions: [(String, u64, bool); 2],
    unchanged_control_fields: [String; 3],
    require_normal: bool,
    minimum_shadow_count: usize,
}

#[derive(Deserialize)]
struct PixelTruth {
    xy: [u32; 2],
    rgba: [u8; 4],
}

pub(super) fn load_truth(fixture: &Path) -> Result<Truth> {
    let path = fixture.join("repros/sm-truth.json");
    let data: Value = serde_json::from_slice(&fs::read(&path).map_err(display)?).map_err(display)?;
    let node = data.pointer("/cases/SM-06").ok_or("missing SM-06 in sm-truth.json")?;
    let MixedCase { scene, steps: [truth] } = serde_json::from_value(node.clone()).map_err(display)?;
    let ((command, tick), freeze, replay) = &truth.actions;
    require(
        scene == "Mixed" && command == "fixed_tick" && *tick == 2 && freeze == &["freeze_capture"] && replay == &["replay_final"],
        "unexpected SM-06 replay truth",
    )?;
    require(truth.required_streams == ["WorldSpriteMask", "Sprite", "Tilemap", "Particle", "Canvas"], "unexpected SM-06 required streams")?;
    require(
        truth.lit_receiver == 21
            && truth.control_receiver == 22
            && truth.same_tick_control_actions == [("active".to_owned(), 21, false), ("active".to_owned(), 22, true)]
            && truth.control_nonzero
            && truth.control_max_lsb == 1
            && truth.replay_full_frame_max_lsb == 0
            && truth.require_normal
            && truth.minimum_shadow_count > 0
            && truth.unchanged_control_fields == ["light_sorting_layer_rank", "normal_binding", "hard_shadow_count"],
        "unexpected SM-06 control truth",
    )?;
    Ok(truth)
}

#[derive(Serialize)]
struct Receiver {
    stable_id: u64,
    entity_bits: u64,
    active: bool,
    position: [f32; 3],
    world_matrix: [f32; 16],
}

#[derive(Serialize)]
struct Session {
    world_id: String,
    fixed_tick: u64,
    fixed_steps_this_frame: u32,
    elapsed_seconds: f64,
    receivers: [Receiver; 2],
}

fn fixture_entity(world: &mut World, stable_id: u64) -> Result<Entity> {
    let mut query = world.query::<(Entity, &SceneRecordId)>();
    let mut matches = query.iter(world).filter(|(_, id)| id.0 == stable_id);
    match (matches.next(), matches.next()) {
        (Some((entity, _)), None) => Ok(entity),
        _ => Err(format!("expected a unique Mixed entity #{stable_id}")),
    }
}

fn session(host: &mut impl Host, ids: [u64; 2]) -> Result<Session> {
    let (app, _) = host.frame_resources();
    let world = &mut app.world;
    let mut receiver = |stable_id| -> Result<Receiver> {
        let entity = fixture_entity(world, stable_id)?;
        let active = world.get::<SceneActive>(entity).ok_or("missing Mixed receiver active flag")?.0;
        let transform = world.get::<WorldTransform>(entity).ok_or("missing Mixed receiver world transform")?;
        Ok(Receiver { stable_id, entity_bits: entity.to_bits(), active, position: transform.translation().to_array(), world_matrix: transform.matrix })
    };
    let receivers = [receiver(ids[0])?, receiver(ids[1])?];
    let clock = world.resource::<Time>();
    Ok(Session {
        world_id: format!("{:?}", world.id()),
        fixed_tick: clock.frame_count,
        fixed_steps_this_frame: clock.fixed_steps_this_frame,
        elapsed_seconds: clock.elapsed_seconds,
        receivers,
    })
}

fn check_session(before: &Session, after: &Session) -> Result {
    require(
        before.world_id == after.world_id
            && before.fixed_tick == after.fixed_tick
            && before.elapsed_seconds == after.elapsed_seconds
            && before.fixed_steps_this_frame == 1
            && after.fixed_steps_this_frame == 1,
        "Mixed control did not retain the original session and fixed tick",
    )?;
    require(
        before.receivers.each_ref().map(|receiver| receiver.active) == [true, false]
            && after.receivers.each_ref().map(|receiver| receiver.active) == [false, true],
        "Mixed receiver active flags did not swap",
    )?;
    let transform = before.receivers[0].world_matrix;
    require(
        before
            .receivers
            .iter()
            .zip(&after.receivers)
            .all(|(a, b)| a.entity_bits == b.entity_bits && a.stable_id == b.stable_id && a.world_matrix == transform && b.world_matrix == transform),
        "Mixed receivers did not retain the same transform and entity identity",
    )
}

struct Source<'a> {
    event: &'a FrameDebugEvent,
    span: &'a QuadSourceSpan,
}

fn world_sources(report: &FrameCaptureReport, entity_bits: u64) -> impl Iterator<Item = Source<'_>> {
    report.events.iter().filter(|event| event.stage_tag == "world_sprite_batch").flat_map(move |event| {
        event
            .quad_sources
            .iter()
            .filter(move |span| {
                if span.entity_bits != entity_bits || span.instances.0 >= span.instances.1 {
                    return false;
                }
                matches!(event.kind, FrameEventKind::Draw { vertices: (first, end), instances: (start, stop) }
                if first < end && start <= span.instances.0 && span.instances.1 <= stop)
            })
            .map(move |span| Source { event, span })
    })
}

fn submit_source(source: &Source<'_>) -> Value {
    json!({ "event_id": source.event.event_id, "pass_index": source.event.pass_index, "submit_index": source.event.submit_index,
        "stage_tag": source.event.stage_tag, "pipeline": source.event.pipeline_label, "source_span": source.span })
}

#[derive(Serialize)]
struct ReceiverDraw {
    submission: Value,
    sprite_slice_id: u32,
    lightmap_slice: u8,
    light_sorting_layer_rank: i32,
    normal_binding: Option<usize>,
    hard_shadow_count: usize,
    lightmap_passes: Vec<u32>,
    hard_shadow_events: Vec<u32>,
}

fn receiver_draw(
    report: &FrameCaptureReport,
    target: &Receiver,
    hidden: &Receiver,
    interaction: Option<SpriteMaskInteraction>,
    steps: &mut Vec<Value>,
) -> Result<ReceiverDraw> {
    let sources = world_sources(report, target.entity_bits).collect::<Vec<_>>();
    let hidden_draws = world_sources(report, hidden.entity_bits).map(|source| submit_source(&source)).collect::<Vec<_>>();
    steps.push(json!({ "checkpoint": "receiver-sources", "stable_id": target.stable_id, "hidden_stable_id": hidden.stable_id,
        "draws": sources.iter().map(submit_source).collect::<Vec<_>>(), "hidden_draws": hidden_draws }));
    require(sources.len() == 1 && hidden_draws.is_empty(), format!("expected only Mixed receiver #{} to draw once", target.stable_id))?;
    let source = &sources[0];
    let span = source.span;
    let event = source.event;
    let mode = event.state.world_sprite_mask.as_ref().and_then(|mask| mask.interaction);
    require(
        span.kind == "Sprite" && span.sprite_guid.is_some_and(|guid| guid.to_string() == SOURCE_GUID) && span.sprite_slice_id == 6 && mode == interaction,
        format!("incorrect Sprite source or mask mode for #{}", target.stable_id),
    )?;
    let lightmap_slice = span.lightmap_slice.ok_or_else(|| format!("receiver #{} is missing its submitted lightmap slice", target.stable_id))?;
    let (layer_rank, ..) = span.sprite_sort_key.ok_or("missing submitted Sprite sort key")?;
    let EventSourceSummary::QuadBatch { normal_texture_page, .. } = &event.source else {
        return Err("missing receiver quad binding".into());
    };
    let lightmap_passes = report
        .passes
        .iter()
        .filter(|pass| pass.pass_label == LIGHTMAP_2D_PASS && pass.pass_index < event.pass_index)
        .filter_map(|pass| {
            let color = pass.color_target.as_ref().filter(|color| color.name == "lightmap_2d")?;
            // Directional lighting stores four physical layers per logical slice.
            let stride = if pass.directional_targets.is_some() { 4 } else { 1 };
            (color.array_layer == Some(u32::from(lightmap_slice) * stride)).then_some(pass.pass_index)
        })
        .collect::<Vec<_>>();
    require(
        !lightmap_passes.is_empty()
            && report.passes.iter().any(|pass| pass.pass_index == event.pass_index && pass.reads.iter().any(|binding| binding == "lightmap_2d array")),
        format!("receiver #{} has no matching lightmap input", target.stable_id),
    )?;
    let hard_shadow_events = report
        .events
        .iter()
        .filter(|shadow| {
            lightmap_passes.contains(&shadow.pass_index)
                && shadow.stage_tag == LightMap2DEventKind::ShadowStencil.label()
                && matches!(shadow.kind, FrameEventKind::Draw { vertices: (first, last), instances: (start, stop) } if last > first && stop > start)
        })
        .map(|shadow| shadow.event_id)
        .collect::<Vec<_>>();
    Ok(ReceiverDraw {
        submission: submit_source(source),
        sprite_slice_id: span.sprite_slice_id,
        lightmap_slice,
        light_sorting_layer_rank: layer_rank,
        normal_binding: *normal_texture_page,
        hard_shadow_count: hard_shadow_events.len(),
        lightmap_passes,
        hard_shadow_events,
    })
}

fn verify_streams(host: &mut impl Host, report: &FrameCaptureReport, truth: &Truth, phase: &str, steps: &mut Vec<Value>) -> Result {
    let (app, _) = host.frame_resources();
    let mut streams = vec!["Sprite"];
    let mut submissions = Vec::new();
    for (stable_id, name, stream) in REPLAY_SOURCES {
        let entity = fixture_entity(&mut app.world, stable_id)?;
        let component = match stream {
            "Tilemap" => app.world.get::<Tilemap>(entity).is_some(),
            "Particle" => app.world.get::<me_vfx::ParticleSystem2D>(entity).is_some(),
            _ => false,
        };
        let identity = app.world.get::<SceneName>(entity).is_some_and(|found| found.0 == name) && component;
        let sources = world_sources(report, entity.to_bits()).collect::<Vec<_>>();
        let resolved = !sources.is_empty()
            && sources.iter().all(|source| match stream {
                "Tilemap" => source.span.kind == "Sprite" && source.span.sprite_guid.is_some() && source.span.sprite_slice_id == 6,
                "Particle" => source.span.kind == "Solid",
                _ => false,
            });
        if identity && resolved {
            streams.push(stream);
        }
        submissions.push(json!({ "stable_id": stable_id, "name": name, "stream": stream,
            "identity_matches": identity, "resolved": resolved, "draws": sources.iter().map(submit_source).collect::<Vec<_>>() }));
    }
    let mask = report
        .events
        .iter()
        .find(|event| event.stage_tag == "world_sprite_mask_establish" && event.state.world_sprite_mask.as_ref().is_some_and(|mask| !mask.samples.is_empty()));
    if mask.is_some() {
        streams.push("WorldSpriteMask");
    }
    let canvas = report.events.iter().find(|event| {
        matches!(event.stage_tag.as_str(), "canvas_quad_batch" | "canvas_masked_draw")
            && matches!(event.source, EventSourceSummary::QuadBatch { instance_count, .. } if instance_count > 0)
    });
    if canvas.is_some() {
        streams.push("Canvas");
    }
    steps.push(
        json!({ "checkpoint": "replay-streams", "phase": phase, "streams": streams, "required_streams": truth.required_streams, "submissions": submissions,
        "world_mask_event_id": mask.map(|event| event.event_id), "canvas_event_id": canvas.map(|event| event.event_id) }),
    );
    require(truth.required_streams.iter().all(|stream| streams.contains(&stream.as_str())), "Mixed frozen replay is missing a required submission stream")
}

fn pixel(bytes: &[u8], [width, height]: [u32; 2], logical: [u32; 2]) -> Result<([u32; 2], [u8; 4])> {
    let [x, y] = if width == 320 { logical } else { logical.map(|axis| 2 * axis + 1) };
    require(x < width && y < height && bytes.len() == (width * height * 4) as usize, "invalid Mixed probe or frame dimensions")?;
    let offset = ((y * width + x) * 4) as usize;
    Ok(([x, y], bytes[offset..offset + 4].try_into().map_err(display)?))
}

fn save_frame(project: &Path, name: &str, size: [u32; 2], rgba: &[u8]) -> Result<String> {
    let path = project.join(name);
    image::save_buffer(&path, rgba, size[0], size[1], image::ColorType::Rgba8).map_err(display)?;
    Ok(path.display().to_string())
}

pub(super) fn verify(host: &mut impl Host, project: &Path, size: [u32; 2], truth: &Truth, steps: &mut Vec<Value>) -> Result {
    let ids = [truth.lit_receiver, truth.control_receiver];
    let tick = (truth.actions.0).1;
    require(session(host, ids)?.fixed_tick == 0, "Mixed did not start at tick 0")?;
    for _ in 0..tick {
        host.tick_fixed()?;
    }
    let regular = host.capture()?;
    let mut frozen = host.freeze()?;
    require(
        frozen.report().target_size == size && frozen.retains_sprite_bindings() && !frozen.report().events.is_empty(),
        "missing Mixed frozen render evidence",
    )?;
    let last_step = frozen.last_step();
    require(frozen.report().events.last().is_some_and(|event| event.event_id == last_step), "missing Mixed final replay event")?;
    let replay = host.replay_last(&mut frozen)?;
    let before = session(host, ids)?;
    steps.push(json!({ "checkpoint": truth.checkpoint, "session": before, "last_step": last_step,
        "regular_png": save_frame(project, "masked.png", size, &regular)?, "replay_png": save_frame(project, "replay-last.png", size, &replay)? }));
    require(before.fixed_tick == tick, "masked Mixed render did not retain tick 2")?;
    compare(steps, "masked-lit", &regular, "frozen-replay-final", &replay)?;
    let masked_draw = receiver_draw(frozen.report(), &before.receivers[0], &before.receivers[1], Some(SpriteMaskInteraction::VisibleInside), steps)?;
    steps.push(json!({ "checkpoint": "masked-lighting", "receiver": truth.lit_receiver, "draw": masked_draw }));
    verify_streams(host, frozen.report(), truth, "masked", steps)?;

    let (app, _) = host.frame_resources();
    for (_, stable_id, active) in &truth.same_tick_control_actions {
        let entity = fixture_entity(&mut app.world, *stable_id)?;
        app.world.entity_mut(entity).insert(SceneActive(*active));
    }
    host.refresh();
    let control = host.capture()?;
    let control_frame = host.freeze()?;
    let after = session(host, ids)?;
    steps.push(json!({ "checkpoint": "same-tick-control", "session": after, "control_png": save_frame(project, "control.png", size, &control)? }));
    check_session(&before, &after)?;
    require(control_frame.report().target_size == size, "unexpected Mixed control frame size")?;
    let control_draw = receiver_draw(control_frame.report(), &after.receivers[1], &after.receivers[0], None, steps)?;
    steps.push(json!({ "checkpoint": "control-lighting", "receiver": truth.control_receiver, "draw": control_draw }));
    verify_streams(host, control_frame.report(), truth, "control", steps)?;
    require(
        masked_draw.sprite_slice_id == control_draw.sprite_slice_id
            && masked_draw.lightmap_slice == control_draw.lightmap_slice
            && masked_draw.light_sorting_layer_rank == control_draw.light_sorting_layer_rank
            && masked_draw.normal_binding.is_some()
            && masked_draw.normal_binding == control_draw.normal_binding
            && masked_draw.hard_shadow_count >= truth.minimum_shadow_count
            && masked_draw.hard_shadow_count == control_draw.hard_shadow_count,
        "Mixed receiver light slice, layer, normal or hard-shadow count diverged",
    )?;

    let (xy, masked_rgba) = pixel(&regular, size, truth.control_xy)?;
    let (_, control_rgba) = pixel(&control, size, truth.control_xy)?;
    let channel_lsb = std::array::from_fn::<_, 4, _>(|index| masked_rgba[index].abs_diff(control_rgba[index]));
    let mut probes = Vec::new();
    let mut pixels_match = true;
    for expected in &truth.pixels {
        let (xy, actual) = pixel(&regular, size, expected.xy)?;
        probes.push(json!({ "logical_xy": expected.xy, "pixel_xy": xy, "actual_rgba": actual, "expected_rgba": expected.rgba }));
        pixels_match &= actual == expected.rgba;
    }
    steps.push(json!({ "checkpoint": "mixed-pixels", "probes": probes, "control_logical_xy": truth.control_xy, "control_pixel_xy": xy,
        "masked_rgba": masked_rgba, "control_rgba": control_rgba, "channel_lsb": channel_lsb }));
    require(
        control_rgba[..3].iter().any(|&channel| channel != 0) && channel_lsb.iter().all(|&diff| diff <= truth.control_max_lsb) && pixels_match,
        "Mixed Lit or Unlit pixels differ from SM-06 truth",
    )
}
