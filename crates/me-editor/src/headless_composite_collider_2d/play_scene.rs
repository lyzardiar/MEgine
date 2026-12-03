//! CO-06 fixed-step Play evidence using the production Scene pane and offscreen compositor.

use super::{Editor, Probe, Result, message, require, sha256, write_json};
use super::input::{node_rect, rect_json, scene_strokes};
use super::runtime::{remaining::fallback_fixture, sample::publication};
use image::RgbaImage;
use me_app::Time;
use me_base::{Vec2, Vec3};
use me_ecs::World;
use me_physics::{Collider2D, ColliderShape2D, CompositeCollider2D, PhysicsWorld2D, QueryFilter2D, sample_physics_2d};
use me_ui::UiRect;
use serde_json::{Value, json};
use std::{fs, path::Path};

const GROUP: u64 = 100;
const BOX: u64 = 102;
const CURVE: u64 = 103;
const SIZE: [u32; 2] = [1280, 720];
const BOX_CENTER: Vec2 = Vec2::new(3.5, 0.5);
const CURVE_CENTER: Vec2 = Vec2::new(100.0, 0.0);

pub(super) fn verify(output: &Path, args: &[String]) -> Result {
    let project = output.join("play-project");
    fs::create_dir(&project).map_err(message)?;
    fs::create_dir(project.join("assets")).map_err(message)?;
    let fixture = fallback_fixture().write(&project)?;
    let fixture_hash = hash(&fixture)?;
    let mut frames = Vec::new();
    let result = (|| {
        let mut probe = Probe::with_layout(Editor::new(&project, output, SIZE, true)?, true, SIZE[0], 320.0);
        probe.open(&fixture)?;
        probe.editor.state.enter_play_mode(&mut probe.editor.app);
        probe.editor.state.open_dock_panel("scene_view", "Scene", &["game_view"]);
        crate::controls_ctx::sync_focus_panel_from_tab(&mut probe.editor.state, "scene_view");
        replay(&mut probe.editor, output, &mut frames)
    })();
    let report = output.join("editor-play-fallback-receipt.json");
    let executable = std::env::current_exe().map_err(message)?;
    write_json(&report, &json!({"case": "CO-06.play-fallback", "passed": result.is_ok(), "error": result.as_ref().err(),
        "exit_code": u8::from(result.is_err()), "repro": {"executable": executable, "args": args}, "executable_sha256": hash(&executable)?,
        "fixture": {"path": fixture.strip_prefix(output).map_err(message)?, "sha256": fixture_hash}, "frames": frames}))?;
    println!("CO-06 Play Scene: {} passed, {} failed; {}", frames.iter().filter(|row| row["passed"] == true).count(), usize::from(result.is_err()), report.display());
    result
}

fn replay(editor: &mut Editor, output: &Path, frames: &mut Vec<Value>) -> Result {
    let group = editor.entity(GROUP)?;
    let source = editor.entity(BOX)?;
    let curve = editor.entity(CURVE)?;
    let ids = [(group, GROUP), (source, BOX), (curve, CURVE)].into_iter().collect();
    editor.state.selected = Some(source);
    editor.state.show_gizmos = false;
    let mut prior = Vec::new();
    for (index, (id, reason)) in [("active", None), ("disabled", Some("DisabledGroup")), ("reenabled", None),
        ("build-failed", Some("BuildFailed")), ("recovered", None), ("deleted", Some("MissingGroup"))].into_iter().enumerate() {
        let world = &mut editor.app.world;
        match id {
            "disabled" | "reenabled" => world.get_mut::<CompositeCollider2D>(group).ok_or("missing group")?.enabled = reason.is_none(),
            "build-failed" => world.get_mut::<Collider2D>(curve).ok_or("missing curve")?.enabled = true,
            "recovered" => require(world.despawn(curve), || "could not remove curve".into())?,
            "deleted" => require(world.despawn(group), || "could not delete group".into())?,
            _ => {}
        }
        editor.app.tick_fixed_once();
        let world = &editor.app.world;
        let physics = world.resource::<PhysicsWorld2D>();
        let (groups, members) = publication(world, physics, &ids, &[group]);
        let retired: Vec<_> = prior.drain(..).map(|(owner, handle)| {
            let live = physics.collider_handle_is_live(handle);
            let reverse = physics.collider_entity(handle);
            let listed = physics.collider_handles(owner).any(|h| h == handle);
            let (index, generation) = handle.into_raw_parts();
            json!({"owner": ids[&owner], "handle": [index, generation], "live": live, "reverse_resolves": reverse.is_some(), "listed": listed})
        }).collect();
        let retired_ok = (index == 0 || !retired.is_empty()) && retired.iter().all(|h| h["live"] == false && h["reverse_resolves"] == false && h["listed"] == false);
        let active = reason.is_none();
        let snapshot = physics.composite_snapshot(group);
        let group_ok = if active { snapshot.is_some_and(|row| row.rings.len() == 1 && !row.rings[0].is_hole) }
            else { snapshot.is_none() && physics.collider_handles(group).next().is_none() };
        let mut independent_shapes = Vec::new();
        let mut registered_ok = true;
        for (entity, expected) in [(group, active), (source, !active), (curve, id == "build-failed")] {
            let handles = physics.collider_handles(entity).collect::<Vec<_>>();
            registered_ok &= if expected { !handles.is_empty() && (entity == group || handles.len() == 1) } else { handles.is_empty() };
            registered_ok &= handles.iter().all(|&h| physics.collider_handle_is_live(h) && physics.collider_entity(h) == Some(entity));
            prior.extend(handles.into_iter().map(|handle| (entity, handle)));
            if entity != group && let Some(collider) = physics.independent_collider_2d(entity) {
                let (center, shape) = fixture_shape(ids[&entity]);
                registered_ok &= expected && collider.center.distance(center) < 1e-4 && collider.angle.abs() < 1e-4 && collider.shape == shape;
                independent_shapes.push(json!({"stable_id": ids[&entity], "center": collider.center.to_array(), "angle": collider.angle, "shape": collider.shape}));
            } else if entity != group { registered_ok &= !expected; }
        }
        let (step, display, substeps, sequence) = frame_clock(world);
        let member = members.iter().find(|row| row["stable_id"] == BOX).ok_or("missing source publication")?;
        let status_ok = match reason {
            Some(kind) => member["status"] == "Fallback" && member["issue"]["kind"] == kind,
            None => member["status"] == "Consumed" && member["group_stable_id"] == GROUP,
        };
        let curve_ok = id != "build-failed" || (member["issue"]["code"] == "curve_limit" && members.iter().any(|row|
            row["stable_id"] == CURVE && row["status"] == "Fallback" && row["issue"]["code"] == "curve_limit"));
        let hits = physics.intersect_point(BOX_CENTER, QueryFilter2D { include_sensors: false, ..QueryFilter2D::default() });
        let physics_ok = retired_ok && group_ok && registered_ok && status_ok && curve_ok && hits == [if active { group } else { source }];
        let mut row = json!({"frame_id": format!("play-f{display}-{id}"), "play": editor.state.is_playing, "paused": editor.state.is_paused,
            "display_frame": display, "fixed_step": step, "substeps": substeps, "publication": sequence, "groups": groups, "members": members,
            "rapier_independent_shapes": independent_shapes, "retired_handles": retired,
            "box_center_query_owners": hits.iter().map(|entity| ids.get(entity)).collect::<Vec<_>>(), "physics_passed": physics_ok});
        let check = (|| {
            let stem = row["frame_id"].as_str().unwrap().to_owned();
            row["near_scene"] = capture(editor, output, &stem, BOX, active)?;
            if id == "build-failed" { row["far_scene"] = capture(editor, output, &format!("{stem}-curve"), CURVE, false)?; }
            require(row["near_scene"]["passed"] == true && (id != "build-failed" || row["far_scene"]["passed"] == true), || format!("{id}: Scene pixel or stroke assertion failed"))?;
            require(physics_ok, || format!("{id}: Rapier geometry, ownership, or retirement assertion failed"))?;
            require(editor.state.is_playing && !editor.state.is_paused && step == index as u64 + 1 && display == step && substeps == 1
                && frame_clock(&editor.app.world) == (step, display, substeps, sequence), || format!("{id}: capture did not retain the Play fixed frame"))
        })();
        row["passed"] = json!(check.is_ok());
        frames.push(row);
        check?;
    }
    Ok(())
}

fn frame_clock(world: &World) -> (u64, u64, u32, u64) {
    let time = world.resource::<Time>();
    (sample_physics_2d(world, &[], &[], &[]).fixed_step, time.frame_count, time.fixed_steps_this_frame, world.resource::<PhysicsWorld2D>().composite_publication())
}

fn fixture_shape(id: u64) -> (Vec2, ColliderShape2D) {
    if id == CURVE { (CURVE_CENTER, ColliderShape2D::Ball { radius: 20.0 }) }
    else { (BOX_CENTER, ColliderShape2D::Cuboid { half_extents: [1.5, 0.5] }) }
}

fn capture(editor: &mut Editor, output: &Path, stem: &str, owner: u64, active: bool) -> Result<Value> {
    let (center, shape) = fixture_shape(owner);
    editor.state.cam_target = center.extend(0.0);
    editor.state.cam_distance = if owner == CURVE { 63.0 } else { 9.0 };
    let tree = editor.tree();
    let rect = node_rect(&tree, "scene_view")?;
    let strokes = scene_strokes(&tree);
    let kind = if active { "Outer" } else { "Fallback" };
    let (camera, [original, without_expected, baseline]) = editor.capture_scene_strokes(tree, &format!("{}{kind}", crate::composite_scene::STROKE_PREFIX))?;
    let outline: Vec<_> = match shape {
        ColliderShape2D::Ball { radius } => (0..64).map(|i| center + Vec2::from_angle(std::f32::consts::TAU * i as f32 / 64.0) * radius).collect(),
        _ => [[2.0, 0.0], [5.0, 0.0], [5.0, 1.0], [2.0, 1.0]].map(Vec2::from_array).to_vec(),
    };
    let projected: Vec<_> = outline.iter().map(|p| {
        let clip = camera.proj * camera.view * Vec3::new(p.x, p.y, 0.0).extend(1.0);
        Vec2::new(rect.x, rect.y) + Vec2::new(1.0 + clip.x / clip.w, 1.0 - clip.y / clip.w) * Vec2::new(rect.width, rect.height) * 0.5
    }).collect();
    let pixels = audit_pixels(rect, &projected, &original, &without_expected, &baseline);
    let mut images = Vec::new();
    for (suffix, image) in [("scene", original), ("without-expected", without_expected), ("without-strokes", baseline)] {
        let file = format!("{stem}-{suffix}.png");
        let path = output.join(&file);
        image.save(&path).map_err(message)?;
        images.push(json!({"pass": suffix, "file": file, "sha256": hash(&path)?, "size": SIZE}));
    }
    let passed = pixels["passed"] == true && strokes.len() == 1 && strokes.contains_key(kind);
    Ok(json!({"passed": passed, "images": images, "viewport": rect_json(rect), "strokes": strokes,
        "expected": {"kind": kind, "owner": if active { GROUP } else { owner }, "shape": shape, "center": center.to_array(),
            "world_outline": outline.into_iter().map(|p| p.to_array()).collect::<Vec<_>>(),
            "pixel_outline": projected.into_iter().map(|p| p.to_array()).collect::<Vec<_>>()}, "pixels": pixels}))
}

fn audit_pixels(rect: UiRect, outline: &[Vec2], original: &RgbaImage, without_expected: &RgbaImage, baseline: &RgbaImage) -> Value {
    const TOLERANCE: f32 = 2.0;
    const MIN_RGB_DELTA: u8 = 12;
    let changed = |a: &[u8; 4], b: &[u8; 4]| (0..3).any(|i| a[i].abs_diff(b[i]) >= MIN_RGB_DELTA);
    let segments: Vec<_> = outline.iter().copied().zip(outline.iter().copied().cycle().skip(1)).collect();
    let mut bands = [0; 4];
    let mut off_outline = 0;
    let mut unexpected = 0;
    for ((x, y, pixel), (masked, clear)) in original.enumerate_pixels().zip(without_expected.pixels().zip(baseline.pixels())) {
        let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
        if p.x < rect.x || p.x >= rect.x + rect.width || p.y < rect.y || p.y >= rect.y + rect.height { continue; }
        unexpected += usize::from(changed(&masked.0, &clear.0));
        if !changed(&pixel.0, &masked.0) { continue; }
        let (edge, distance) = segments.iter().enumerate().map(|(index, &(a, b))| {
            let d = b - a;
            let t = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
            (index, p.distance(a + d * t))
        }).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        if distance <= TOLERANCE { bands[edge * 4 / segments.len()] += 1; } else { off_outline += 1; }
    }
    json!({"passed": bands.iter().all(|&count| count >= 8) && off_outline == 0 && unexpected == 0,
        "by_contour_quarter": bands, "off_outline": off_outline, "unexpected_stroke": unexpected,
        "min_rgb_delta": MIN_RGB_DELTA, "tolerance_px": TOLERANCE})
}

fn hash(path: &Path) -> Result<String> { sha256(fs::File::open(path).map_err(message)?) }
