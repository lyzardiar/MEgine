//! Shared fixed-step fixture and evidence serialization for the Game view and Player.
use std::{collections::{BTreeMap, HashMap, VecDeque}, path::Path};

use bevy_ecs::prelude::*;
use me_app::{App, PhysicsFixedUpdate, Stage, Time};
use me_ecs::LocalTransform;
use me_render::{FrameCaptureReport, FrozenFrameSession, TrailRuntime2D, trail_2d::{TrailStep, sample_trails_fixed}};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{SceneAsset, format::decode_scene_ron};

pub const SIZE: [u32; 2] = [128, 96];
pub const PROJECT: &str = "assets/sprite-mask-2d";
pub const STEP_SECONDS: f32 = 0.125;
const TRAIL: u64 = 3;
const GROUP: u64 = 2;

type Result<T = ()> = std::result::Result<T, String>;

pub trait TrailEvidenceHost {
    fn load(&mut self, scene: &SceneAsset) -> Result<HashMap<u64, Entity>>;
    fn app(&mut self) -> &mut App;
    fn advance(&mut self, substeps: u32) -> Result;
    fn refresh(&mut self) -> Result;
    fn capture(&mut self) -> Result<Vec<u8>>;
    fn freeze(&mut self) -> Result<FrozenFrameSession>;
    fn replay(&mut self, frame: &mut FrozenFrameSession, event_id: u32) -> Result<Vec<u8>>;
    fn begin_freeze_check(&mut self) -> Result { Ok(()) }
    fn end_freeze_check(&mut self) -> Result { Ok(()) }
}

#[derive(Resource)]
struct Drive {
    trail: Entity,
    target: Entity,
    positions: VecDeque<[f32; 2]>,
    steps: Vec<ObservedStep>,
}

struct ObservedStep {
    trail: TrailStep,
    child_local_xy: [f32; 2],
    render_frame_id: u64,
}

fn drive_position(mut drive: ResMut<Drive>, mut transforms: Query<&mut LocalTransform>) {
    if let Some([x, y]) = drive.positions.pop_front() {
        let mut transform = transforms.get_mut(drive.target).expect("fixture drive target");
        transform.translation[0] = x;
        transform.translation[1] = y;
    }
}

fn observe_step(runtime: Res<TrailRuntime2D>, time: Res<Time>, mut drive: ResMut<Drive>, trails: Query<(&me_render::TrailRenderer2D, &LocalTransform)>) {
    let (config, transform) = trails.get(drive.trail).expect("fixture trail");
    if let Some(trail) = runtime.last_step(drive.trail, config) {
        let [x, y, _] = transform.translation;
        drive.steps.push(ObservedStep { trail, child_local_xy: [x, y], render_frame_id: time.frame_count });
    }
}

fn drive(host: &mut impl TrailEvidenceHost, ids: &HashMap<u64, Entity>, case: &Case) {
    let app = host.app();
    app.world.resource_mut::<Time>().fixed_dt = STEP_SECONDS;
    app.insert_resource(Drive { trail: ids[&TRAIL], target: ids[&if case.parent { GROUP } else { TRAIL }],
        positions: case.xy.iter().copied().collect(), steps: Vec::new() });
    app.add_systems(Stage::FixedUpdate, drive_position.before(me_script::ScriptFixedUpdate).before(PhysicsFixedUpdate).before(sample_trails_fixed));
    app.add_systems(Stage::FixedUpdate, observe_step.after(sample_trails_fixed));
}

#[derive(Default, Serialize)]
pub struct EvidenceCase {
    pub steps: Vec<TrailStep>,
    pub frames: BTreeMap<String, EvidenceFrame>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub checks: BTreeMap<String, serde_json::Value>,
}

#[derive(Serialize)]
pub struct EvidenceFrame {
    pub draws: Vec<EvidenceDraw>,
    pub probes: Vec<[u32; 6]>,
    pub image: String,
    pub sha256: String,
}

#[derive(Serialize)]
pub struct EvidenceDraw {
    event_id: u32,
    sources: Vec<EvidenceSource>,
}

#[derive(Serialize)]
struct EvidenceSource {
    object: u64,
    #[serde(rename = "type")]
    kind: me_render::World2dStepKind,
    sort_path: Vec<EvidenceSortStep>,
    geometry_range: [u32; 2],
}

#[derive(Serialize)]
struct EvidenceSortStep {
    object: u64,
    key: me_render::World2dSortKey,
    kind: me_render::World2dStepKind,
}

fn display(error: impl std::fmt::Display) -> String { error.to_string() }

pub fn write_report(out: &Path, cases: &BTreeMap<String, EvidenceCase>) -> Result {
    let report = serde_json::json!({ "schema_version": 1, "cases": cases });
    let bytes = serde_json::to_vec_pretty(&report).map_err(display)?;
    std::fs::write(out.join("report.json"), bytes).map_err(display)
}

fn pixel(rgba: &[u8], x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * SIZE[0] + x) * 4) as usize;
    rgba[offset..offset + 4].try_into().unwrap()
}

pub fn write_frame(out: &Path, name: &str, rgba: &[u8], report: &FrameCaptureReport, through: u32, ids: &HashMap<u64, Entity>) -> Result<EvidenceFrame> {
    if rgba.len() != (SIZE[0] * SIZE[1] * 4) as usize { return Err(format!("{name}: invalid size")); }
    let stable: HashMap<_, _> = ids.iter().map(|(&id, &entity)| (entity.to_bits(), id)).collect();
    let draws = report.events.iter().take(through as usize + 1).filter(|event| !event.quad_sources.is_empty()).map(|event| {
        let sources = event.quad_sources.iter().map(|span| {
            let object = stable[&span.entity_bits];
            let mut sort_path = span.world_sort_path.iter().map(|step| EvidenceSortStep {
                object: stable[&step.entity_bits], key: step.key, kind: step.kind,
            }).collect::<Vec<_>>();
            if sort_path.is_empty() && let Some(key) = span.sprite_sort_key {
                sort_path.push(EvidenceSortStep { object, key, kind: me_render::World2dStepKind::Sprite });
            }
            let kind = sort_path.last().map_or(me_render::World2dStepKind::Sprite, |last| last.kind);
            EvidenceSource { object, kind, sort_path, geometry_range: [span.instances.0, span.instances.1] }
        }).collect();
        EvidenceDraw { event_id: event.event_id, sources }
    }).collect();
    let probes = [[16,47], [17,47], [18,47], [19,47], [20,45], [21,48], [22,48], [18,48], [18,46], [22,46],
        [22,47], [25,47], [26,47], [30,47], [34,47]].into_iter().map(|[x, y]| {
        let [r, g, b, a] = pixel(rgba, x, y).map(u32::from);
        [x, y, r, g, b, a]
    }).collect();
    let image = format!("{name}.png");
    let path = out.join(&image);
    image::save_buffer_with_format(&path, rgba, SIZE[0], SIZE[1], image::ColorType::Rgba8, image::ImageFormat::Png).map_err(display)?;
    let sha256 = format!("{:x}", Sha256::digest(std::fs::read(path).map_err(display)?));
    Ok(EvidenceFrame { draws, probes, image, sha256 })
}

struct Case {
    name: &'static str,
    xy: Vec<[f32; 2]>,
    width: [f32; 2],
    colors: [[f32; 4]; 2],
    lifetime: f32,
    budget: u32,
    parent: bool,
    batched: bool,
    mixed: bool,
    disabled_group: bool,
    same_entity: bool,
}

fn straight(x: &[f32]) -> Vec<[f32; 2]> { x.iter().map(|&x| [x, 0.0]).collect() }

fn line_case(name: &'static str) -> Case {
    Case { name, xy: straight(&[0.0, 1.0, 4.0, 8.0]), width: [2.0, 4.0], colors: [[0.0, 0.0, 0.0, 1.0], [1.0; 4]],
        lifetime: 2.0, budget: 8, parent: false, batched: false, mixed: false, disabled_group: false, same_entity: false }
}

pub fn line_fixture() -> Result<(SceneAsset, u64)> { Ok((fixture(&line_case("TR-01"))?, TRAIL)) }

fn cases() -> Vec<Case> {
    let w = [1.0; 4];
    let m = [1.0, 0.0, 1.0, 1.0];
    let solid = |name, xy, color| Case { name, xy, width: [2.0; 2], colors: [color; 2], lifetime: 2.0, budget: 8,
        parent: false, batched: false, mixed: false, disabled_group: false, same_entity: false };
    let line = line_case;
    let turn = |name, c| Case { width: [4.0; 2], ..solid(name, vec![[0.0, 0.0], [4.0, 0.0], c], [0.0, 1.0, 0.0, 1.0]) };
    let jump = |name| solid(name, straight(&[0.0, 4.0, 16.0, 20.0]), m);
    let mixed = |name| Case { mixed: true, ..jump(name) };
    vec![
        line("TR-01"), Case { parent: true, ..line("TR-01.parent") }, Case { batched: true, ..line("TR-01.multi_step") },
        Case { colors: [[1.0, 1.0, 1.0, 0.0], w], ..line("TR-01.alpha") },
        turn("TR-02", [4.0, 4.0]), turn("TR-02.acute", [1.0, 1.0]), turn("TR-02.reversal", [0.0, 0.0]),
        jump("TR-03"), solid("TR-03.threshold", straight(&[0.0, 2.0, 10.0]), m),
        Case { lifetime: 0.25, ..solid("TR-04", straight(&[0.0, 4.0, 4.0, 4.0, 4.0, 8.0, 12.0]), w) },
        Case { lifetime: 0.25, ..solid("TR-04.same_step", straight(&[0.0, 4.0, 8.0]), w) },
        Case { budget: 3, ..solid("TR-05", straight(&[0.0, 4.0, 8.0, 12.0, 16.0]), [0.0, 0.0, 1.0, 1.0]) },
        mixed("TR-06"), Case { disabled_group: true, ..mixed("TR-06.disabled_group") },
        Case { same_entity: true, ..mixed("TR-06.same_entity") }, mixed("TR-07"),
    ]
}

fn fixture(case: &Case) -> Result<SceneAsset> {
    let mut scene = decode_scene_ron(include_str!("format/fixtures/trail-renderer-2d.ron")).map_err(display)?;
    let sprite = case.same_entity.then(|| scene.entities[3].sprite.clone()).flatten();
    if !case.mixed { scene.entities.truncate(3); }
    scene.entities[1].sorting_group.as_mut().unwrap().enabled = case.mixed && !case.disabled_group;
    let trail = &mut scene.entities[2];
    let config = trail.trail_renderer_2d.as_mut().unwrap();
    [config.tail_width, config.head_width] = case.width;
    [config.tail_color, config.head_color] = case.colors;
    config.max_samples = case.budget;
    config.lifetime_seconds = case.lifetime;
    if case.mixed {
        config.sorting_layer = "Foreground".into();
        config.order_in_layer = 50;
    }
    if let Some(mut sprite) = sprite {
        sprite.sorting_layer.clone_from(&config.sorting_layer);
        sprite.order_in_layer = config.order_in_layer;
        trail.sprite = Some(sprite);
    }
    Ok(scene)
}

pub fn run(host: &mut impl TrailEvidenceHost, out: &Path) -> Result<BTreeMap<String, EvidenceCase>> {
    std::fs::create_dir_all(out).map_err(display)?;
    let mut results = BTreeMap::new();
    for case in cases() {
        let ids = host.load(&fixture(&case)?)?;
        drive(host, &ids, &case);
        let mut result = EvidenceCase::default();
        let mut completed = 0;
        while completed < case.xy.len() {
            let substeps = if case.batched && completed == 2 { 2 } else { 1 };
            host.advance(substeps)?;
            completed += substeps as usize;
            let rgba = host.capture()?;
            if completed == 3 && case.name.starts_with("TR-02") {
                let geometry = observe_corner(host.app(), ids[&TRAIL], case.name, &mut result);
                record_check(&mut result, "corner_geometry", geometry);
            }
            let frozen = host.freeze()?;
            let state = format!("s{}", completed - 1);
            result.frames.insert(state.clone(), write_frame(out, &format!("{}-{state}", case.name), &rgba, frozen.report(), frozen.last_step(), &ids)?);
        }
        let observed = std::mem::take(&mut host.app().world.resource_mut::<Drive>().steps);
        if case.parent {
            let child_local_xy = observed.iter().map(|step| step.child_local_xy).collect::<Vec<_>>();
            result.checks.insert("child_local_xy".into(), serde_json::json!(child_local_xy));
        }
        if case.batched {
            let render_frame_ids = observed.iter().map(|step| step.render_frame_id).collect::<Vec<_>>();
            result.checks.insert("render_frame_ids".into(), serde_json::json!(render_frame_ids));
        }
        result.steps = observed.into_iter().map(|step| step.trail).collect();
        if result.steps.len() != case.xy.len() || result.steps.iter().zip(&case.xy).any(|(step, xy)| step.observed_xy != *xy) {
            return Err(format!("{}: fixed trace diverged from observations", case.name));
        }
        let trace = check_trace(case.name, &result);
        let probes = check_probes(case.name, &result);
        record_check(&mut result, "step_and_draw_truth", trace);
        record_check(&mut result, "pixel_truth", probes);
        if case.name == "TR-07" {
            let isolation = host.begin_freeze_check().and_then(|()| {
                let frozen = freeze_checks(host, out, &ids, &mut result);
                let release = host.end_freeze_check();
                let changed = frozen?;
                release?;
                let live = host.capture()?;
                if live != changed { return Err("TR-07: releasing the debugger did not restore the changed live frame".into()); }
                let live_frame = host.freeze()?;
                result.frames.insert("live_after_release".into(), write_frame(out, "TR-07-live-after-release", &live, live_frame.report(), live_frame.last_step(), &ids)?);
                Ok(())
            });
            record_check(&mut result, "frozen_snapshot_isolation", isolation);
        }
        results.insert(case.name.into(), result);
    }
    Ok(results)
}

fn observe_corner(app: &App, entity: Entity, case: &str, result: &mut EvidenceCase) -> Result {
    use me_base::Vec2;
    let scene = app.world.resource::<me_render::ExtractedScene>();
    let trail = scene.trails_2d.iter().find(|trail| trail.entity() == entity).ok_or("TR-02: missing extracted geometry")?;
    let triangles: Vec<_> = trail.world_triangles().collect();
    // The fixture has two edges, each emitted as a two-triangle quad.
    const EDGE_TRIANGLES: usize = 4;
    let sections = match triangles.as_slice() {
        [first, second, third, ..] => Some(([first[2], second[1]], [third[0], third[1]])),
        _ => None,
    };
    let raw = triangles.iter().map(|triangle| triangle.map(|point| point.to_array())).collect::<Vec<_>>();
    result.checks.insert("join".into(), serde_json::json!({
        "incoming": sections.map(|(incoming, _)| incoming.map(|point| point.to_array())),
        "outgoing": sections.map(|(_, outgoing)| outgoing.map(|point| point.to_array())),
        "triangles": raw,
        "connector_triangles": triangles.len().saturating_sub(EDGE_TRIANGLES),
    }));
    if triangles.len() != EDGE_TRIANGLES || triangles.iter().flatten().any(|p| !p.is_finite()) {
        return Err(format!("{case}: expected two finite triangles per edge"));
    }
    let (incoming, outgoing) = sections.expect("two edge quads");
    let center = Vec2::new(4.0, 0.0);
    let valid = match case {
        "TR-02" => incoming[0].abs_diff_eq(Vec2::new(2.0, 2.0), 1e-6)
            && incoming[1].abs_diff_eq(Vec2::new(6.0, -2.0), 1e-6) && incoming == outgoing,
        "TR-02.acute" => incoming == outgoing && incoming.iter().all(|p| p.distance(center) <= 4.0 + 1e-6),
        "TR-02.reversal" => incoming == [Vec2::new(4.0, 2.0), Vec2::new(4.0, -2.0)]
            && outgoing == [incoming[1], incoming[0]],
        _ => false,
    };
    if valid { Ok(()) } else { Err(format!("{case}: invalid incoming {incoming:?} or outgoing {outgoing:?} cross section")) }
}

fn record_check(case: &mut EvidenceCase, name: &str, result: Result) {
    let value = match result {
        Ok(()) => serde_json::json!({ "passed": true }),
        Err(error) => serde_json::json!({ "passed": false, "error": error }),
    };
    case.checks.insert(name.into(), value);
}

pub fn ensure_passed(cases: &BTreeMap<String, EvidenceCase>) -> Result {
    let errors: Vec<_> = cases.values().flat_map(|case| case.checks.values())
        .filter_map(|check| check.get("error").and_then(serde_json::Value::as_str)).collect();
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

fn freeze_checks(host: &mut impl TrailEvidenceHost, out: &Path, ids: &HashMap<u64, Entity>, result: &mut EvidenceCase) -> Result<Vec<u8>> {
    let live = host.capture()?;
    let mut frozen = host.freeze()?;
    let event = frozen.report().events.iter().find(|event| event.quad_sources.iter().any(|source| source.kind == "Trail"))
        .map(|event| event.event_id).filter(|id| *id > 0).ok_or("TR-07: missing trail Draw")?;
    let last = frozen.last_step();
    let blue = [0, 0, 255, 255];
    let magenta = [255, 0, 255, 255];
    let green = [0, 255, 0, 255];
    for (name, step, x, expected) in [("before_trail", event - 1, 16, blue), ("through_trail", event, 16, magenta), ("last", last, 18, green)] {
        let rgba = host.replay(&mut frozen, step)?;
        if pixel(&rgba, x, 47) != expected || (name == "through_trail" && pixel(&rgba, 18, 47) != magenta) || (step == last && rgba != live) {
            return Err(format!("TR-07 {name}: frozen color differs from expected"));
        }
        result.frames.insert(name.into(), write_frame(out, &format!("TR-07-{name}"), &rgba, frozen.report(), step, ids)?);
    }
    {
        let mut cfg = host.app().world.get_mut::<me_render::TrailRenderer2D>(ids[&TRAIL]).unwrap();
        cfg.head_color = [1.0; 4];
        cfg.tail_color = [1.0; 4];
    }
    host.refresh()?;
    let changed = host.capture()?;
    if changed == live || pixel(&changed, 16, 47) != [255; 4] { return Err("TR-07: live geometry did not change".into()); }
    host.replay(&mut frozen, event - 1)?;
    let isolated = host.replay(&mut frozen, last)?;
    if isolated != live { return Err("TR-07: frozen geometry changed".into()); }
    result.frames.insert("last_after_live_change".into(), write_frame(out, "TR-07-last-after-live-change", &isolated, frozen.report(), last, ids)?);

    // Remove the live component and change the enclosing group's ordering in the
    // same presentation. A frozen frame must keep its old geometry and order.
    host.app().world.entity_mut(ids[&TRAIL]).remove::<me_render::TrailRenderer2D>();
    host.app().world.get_mut::<me_render::SortingGroup>(ids[&GROUP]).unwrap().enabled = false;
    host.refresh()?;
    let reordered = host.capture()?;
    if pixel(&reordered, 16, 47) != blue || pixel(&reordered, 18, 47) != [255, 255, 0, 255] {
        return Err("TR-07: live component removal or group reordering was not reflected in pixels".into());
    }
    let live_frame = host.freeze()?;
    let order = live_frame.report().events.iter().flat_map(|event| event.quad_sources.iter())
        .map(|source| source.entity_bits).collect::<Vec<_>>();
    if order != [ids[&4].to_bits(), ids[&6].to_bits(), ids[&5].to_bits()] {
        return Err(format!("TR-07: live draw order after removal differs: {order:?}"));
    }
    result.frames.insert("live_removed_reordered".into(), write_frame(out, "TR-07-live-removed-reordered", &reordered, live_frame.report(), live_frame.last_step(), ids)?);
    host.replay(&mut frozen, event - 1)?;
    let isolated = host.replay(&mut frozen, last)?;
    if isolated != live { return Err("TR-07: frozen frame changed after live removal or sorting change".into()); }
    result.frames.insert("last_after_live_removal".into(), write_frame(out, "TR-07-last-after-live-removal", &isolated, frozen.report(), last, ids)?);
    Ok(reordered)
}

fn check_trace(case: &str, result: &EvidenceCase) -> Result {
    let queues: &[&[&[u64]]] = match case {
        "TR-01" | "TR-01.parent" | "TR-01.multi_step" | "TR-01.alpha" => &[&[&[0]], &[&[0]], &[&[0, 2]], &[&[0, 2, 3]]],
        "TR-02" | "TR-02.acute" | "TR-02.reversal" | "TR-03.threshold" => &[&[&[0]], &[&[0, 1]], &[&[0, 1, 2]]],
        "TR-03" | "TR-06" | "TR-06.disabled_group" | "TR-06.same_entity" | "TR-07" => &[&[&[0]], &[&[0, 1]], &[&[0, 1], &[2]], &[&[0, 1], &[2, 3]]],
        "TR-04" => &[&[&[0]], &[&[0, 1]], &[&[1]], &[], &[], &[&[5]], &[&[5, 6]]],
        "TR-04.same_step" => &[&[&[0]], &[&[0, 1]], &[&[1, 2]]],
        "TR-05" => &[&[&[0]], &[&[0, 1]], &[&[0, 1, 2]], &[&[1, 2, 3]], &[&[2, 3, 4]]],
        _ => return Err(format!("{case}: missing queue truth")),
    };
    for (step, expected) in result.steps.iter().zip(queues) {
        let actual = step.strips.iter().map(|strip| strip.samples.iter().map(|sample| sample.birth_step).collect::<Vec<_>>()).collect::<Vec<_>>();
        if actual.len() != expected.len() || actual.iter().zip(*expected).any(|(actual, expected)| actual.as_slice() != *expected) {
            return Err(format!("{case} s{}: queue {actual:?} differs from {expected:?}", step.step));
        }
    }
    let samples = &result.steps.last().unwrap().strips[0].samples;
    let valid = match case {
        "TR-01" => result.steps[1].decision == "skip" && samples.iter().map(|sample| sample.width).eq([2.0, 3.0, 4.0]),
        "TR-01.alpha" => samples.iter().map(|sample| sample.rgba_linear[3]).eq([0.0, 0.5, 1.0]),
        "TR-03.threshold" => result.steps[1..].iter().all(|step| step.decision == "sample"),
        "TR-04" => result.steps[2].expired_steps == [0] && result.steps[3].expired_steps == [1] && result.steps[5].strips[0].id == 1,
        "TR-04.same_step" => result.steps[2].expired_steps == [0] && result.steps[2].decision == "sample",
        "TR-05" => result.steps[3].evicted_steps == [0] && result.steps[4].evicted_steps == [1],
        _ => true,
    };
    if !valid { return Err(format!("{case}: step decision, width, or color diverged")); }
    if case == "TR-06" || case == "TR-06.disabled_group" {
        let expected = if case == "TR-06" { [4, 3, 5, 6] } else { [4, 6, 3, 5] };
        let actual = result.frames["s3"].draws.iter().flat_map(|draw| draw.sources.iter().map(|source| source.object)).collect::<Vec<_>>();
        if actual != expected { return Err(format!("{case}: world order {actual:?} differs from {expected:?}")); }
    }
    if case == "TR-06.same_entity" {
        let frame = &result.frames["s3"];
        let actual = frame.draws.iter().flat_map(|draw| draw.sources.iter()).filter(|source| source.object == TRAIL).map(|source| source.kind).collect::<Vec<_>>();
        if actual != [me_render::World2dStepKind::Sprite, me_render::World2dStepKind::Trail] { return Err(format!("{case}: same-entity tie {actual:?}")); }
    }
    Ok(())
}

fn check_probes(case: &str, result: &EvidenceCase) -> Result {
    const K: [u32; 4] = [0, 0, 0, 255];
    const M: [u32; 4] = [255, 0, 255, 255];
    const B: [u32; 4] = [0, 0, 255, 255];
    const G: [u32; 4] = [0, 255, 0, 255];
    const Y: [u32; 4] = [255, 255, 0, 255];
    const W: [u32; 4] = [255; 4];
    let probes: &[(&str, u32, u32, [u32; 4], u32)] = match case {
        "TR-01" | "TR-01.parent" | "TR-01.multi_step" => &[
            ("s0", 18, 47, K, 0), ("s1", 18, 47, K, 0), ("s2", 18, 47, [207, 207, 207, 255], 1),
            ("s3", 18, 47, [152, 152, 152, 255], 1), ("s3", 22, 47, [233, 233, 233, 255], 1),
            ("s3", 18, 46, K, 0), ("s3", 22, 46, [233, 233, 233, 255], 1),
        ],
        "TR-01.alpha" => &[("s3", 18, 47, [152, 152, 152, 255], 1), ("s3", 22, 47, [233, 233, 233, 255], 1)],
        "TR-02" => &[("s1", 21, 48, K, 0), ("s2", 18, 48, G, 0), ("s2", 21, 48, G, 0),
            ("s2", 20, 45, G, 0), ("s2", 22, 48, K, 0)],
        "TR-03" => &[("s2", 18, 47, M, 0), ("s2", 25, 47, K, 0), ("s2", 34, 47, K, 0),
            ("s3", 18, 47, M, 0), ("s3", 25, 47, K, 0), ("s3", 34, 47, M, 0)],
        "TR-04" => &[("s1", 18, 47, W, 0), ("s2", 18, 47, K, 0), ("s3", 18, 47, K, 0),
            ("s4", 18, 47, K, 0), ("s5", 26, 47, K, 0), ("s6", 26, 47, W, 0)],
        "TR-04.same_step" => &[("s2", 18, 47, K, 0), ("s2", 22, 47, W, 0)],
        "TR-05" => &[("s2", 18, 47, B, 0), ("s3", 18, 47, K, 0), ("s3", 22, 47, B, 0),
            ("s4", 22, 47, K, 0), ("s4", 26, 47, B, 0), ("s4", 30, 47, B, 0)],
        "TR-06" | "TR-06.same_entity" => &[("s3", 16, 47, M, 0), ("s3", 17, 47, Y, 0), ("s3", 18, 47, G, 0), ("s3", 19, 47, M, 0)],
        "TR-06.disabled_group" => &[("s3", 16, 47, M, 0), ("s3", 17, 47, Y, 0), ("s3", 18, 47, Y, 0), ("s3", 19, 47, M, 0)],
        _ => &[],
    };
    for &(state, x, y, rgba, tolerance) in probes {
        if let Some(frame) = result.frames.get(state) {
            let probe = frame.probes.iter().find(|probe| probe[..2] == [x, y]).ok_or_else(|| format!("{case} {state}: missing ({x},{y})"))?;
            if probe[2..5].iter().zip(rgba).any(|(&a, b)| a.abs_diff(b) > tolerance) || probe[5] != rgba[3] {
                return Err(format!("{case} {state} ({x},{y}): got {:?}, expected {rgba:?}", &probe[2..]));
            }
        } else if (case, state) != ("TR-01.multi_step", "s2") {
            return Err(format!("{case}: missing {state}"));
        }
    }
    Ok(())
}
