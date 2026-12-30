//! Headless 3D joint regression through the Editor's authoring and Play/Step/Stop paths.

use crate::{compositor::EditorCompositor, headless_physics_3d::evidence::output_directory_under, inspector_components::physics_3d as ui, state::{EditorState, GameAspect}};
use me_app::App;
use me_base::{EulerRot, Quat};
use me_ecs::{Entity, LocalTransform};
use me_physics::{FixedJoint3D, HingeJoint3D, PhysicsEventKind, PhysicsEvents3D, PhysicsWorld3D, RigidBody3D, RuntimeBodyBinding};
use me_scene::{SceneOp, TransactionBatch, TransactionLog, capture_scene_document, scene_record_id};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, sync::Arc};

#[path = "headless_joints_3d_checks.rs"]
mod checks;

type Result<T = ()> = std::result::Result<T, String>;
const FIXTURE: &str = "assets/physics-3d-joints";
const MAIN: &str = "assets/physics-3d-joints/scenes/Main.mscene.ron";
const BROKEN: &str = "assets/physics-3d-joints/scenes/BrokenRef.mscene.ron";
const PROOF: &str = "tmp/docs-artifacts/testing-batches/physics-3d-joints";

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-physics-3d-joints")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "3D joint verification requires --nographics")?;
        let output = args.get(index + 1).filter(|value| !value.starts_with("--")).ok_or("missing proof directory")?.clone();
        let capture = args.iter().any(|arg| arg == "--physics-3d-joints-capture");
        std::thread::Builder::new().name("physics-3d-joint-verify".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output), capture)).map_err(|error| error.to_string())?
            .join().map_err(|_| "3D joint verification thread panicked".to_owned())?
    })())
}

fn require(ok: bool, reason: impl Into<String>) -> Result { if ok { Ok(()) } else { Err(reason.into()) } }
fn io(error: impl std::fmt::Display) -> String { error.to_string() }

struct Scene { app: App, state: EditorState, entities: BTreeMap<u64, Entity> }

impl Scene {
    fn open(project: &Path, relative: &str) -> Result<Self> {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.project_root = project.to_path_buf();
        state.open_project_assets_dir(project.join("assets"));
        state.try_load_mscene_path_into_viewport(&project.join(relative), &mut app, None)?;
        state.game_aspect = GameAspect::Free;
        let entities = app.world.query::<(Entity, &LocalTransform)>().iter(&app.world)
            .filter_map(|(entity, _)| Some((scene_record_id(&app.world, entity)?, entity))).collect();
        Ok(Self { app, state, entities })
    }
    fn start(&mut self, count: usize) -> Result {
        self.state.enter_play_mode(&mut self.app);
        self.state.toggle_pause();
        require(self.state.is_playing && self.state.is_paused && self.state.play_step_count == 0 && self.physics().joint_count() == count,
            format!("F0 expected {count} joints, got {}", self.physics().joint_count()))
    }
    fn step(&mut self, frame: u32) -> Result {
        self.state.step_play_frame(&mut self.app);
        require(self.state.is_paused && self.state.play_step_count as u32 == frame, format!("Editor did not advance exactly to F{frame}"))
    }
    fn physics(&self) -> &PhysicsWorld3D { self.app.world.resource::<PhysicsWorld3D>() }
    fn pos(&self, id: u64) -> [f32; 3] { self.app.world.get::<LocalTransform>(self.entities[&id]).unwrap().translation }
    fn angle(&self, id: u64) -> f32 { self.physics().hinge_angle_deg(self.entities[&id]).unwrap_or(f32::NAN) }
    fn history(&self) -> (usize, usize) { let log = self.app.world.resource::<TransactionLog>(); (log.undo_len(), log.redo_len()) }
}

fn verify(path: &Path, capture: bool) -> Result {
    let output = output_directory_under(path, PROOF)?;
    let project = output.join("project");
    fs::create_dir(&project).map_err(io)?;
    crate::headless_canvas::copy_fixture(Path::new(FIXTURE), &project.join(FIXTURE)).map_err(io)?;
    fs::write(project.join(me_project::PROJECT_FILE), format!("(name: \"3D Joint Stations\", engine_version: \"{}\", startup_scene: \"{MAIN}\")\n", env!("CARGO_PKG_VERSION"))).map_err(io)?;
    let replay: Value = serde_json::from_slice(&fs::read(project.join(FIXTURE).join("replay.json")).map_err(io)?).map_err(io)?;
    let mut renderer = if capture {
        let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()).map_err(io)?;
        Some(EditorCompositor::new(Arc::clone(&gpu), me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb))
    } else { None };
    let mut checks = Vec::new();
    let mut case = |id: &str, result: Result<Value>| checks.push(match result {
        Ok(detail) => json!({"case": id, "status": "pass", "detail": detail}),
        Err(error) => json!({"case": id, "status": "fail", "error": error}),
    });
    case("J3D-01/02/03 · authoring and Undo reconnect", author(&project));
    case("J3DUE-01/09 · preset and narrow picker", checks::authoring_ui(&project));
    case("J3D-06 · hot contact filtering", checks::contact_exit());
    case("J3D-04 · RON/BIN round-trip", archive(&project, &output));
    case("J3D-05 · Main motor and lower limit", baseline(&project, &output, &replay["main"]["samples"], &mut renderer, false));
    case("J3D-05 · BrokenRef", baseline(&project, &output, &replay["broken_ref"]["samples"], &mut renderer, true));
    case("J3D-05/07 · F30 invalidation and Stop", invalidate(&project, &replay["invalidate_f30"]));
    case("J3D-05 · positive motor meets upper limit", upper_limit(&project, &replay["upper_limit"]));
    if capture { case("J3D-08 · capture color probes", checks::pixels(&output, &replay["capture"])); }
    let failed = checks.iter().filter(|check| check["status"] == "fail").count();
    for check in &checks { println!("{} {} {}", check["case"], check["status"], check.get("error").and_then(Value::as_str).unwrap_or("")); }
    fs::write(output.join("editor-receipt.json"), serde_json::to_vec_pretty(&json!({"checks": checks, "failed": failed, "capture": capture})).map_err(io)?).map_err(io)?;
    require(failed == 0, format!("{failed} 3D joint checks failed; see editor-receipt.json"))
}

fn author(project: &Path) -> Result<Value> {
    let mut scene = Scene::open(project, MAIN)?;
    let owner = scene.entities[&22];
    let g = me_physics::effective_joint_gizmo_3d(&scene.app.world, owner, me_physics::JointKind3D::Hinge).ok_or("missing F0 geometry")?;
    require(g.world_anchor_a.distance(g.world_anchor_b.ok_or("missing B")?) < 1e-5, "scaled anchor does not meet B")?;
    require(g.world_anchor_a.distance(me_base::Vec3::new(-3.0, 2.9, 0.0)) < 1e-5, "scaled anchor differs from fixture")?;
    let empty = scene.app.world.spawn(LocalTransform::IDENTITY).id();
    scene.state.select_entity(Some(empty), &scene.app);
    let old = scene.history().0;
    require(ui::command("AddComp_FixedJoint3D", &mut scene.state, &mut scene.app), "Fixed component action not dispatched")?;
    require(scene.app.world.get::<FixedJoint3D>(empty).is_some() && scene.app.world.get::<RigidBody3D>(empty).is_some() && scene.history().0 == old + 1, "Fixed and body must be attached in one transaction")?;
    scene.state.undo(&mut scene.app).ok_or("Undo attach failed")?;
    require(scene.app.world.get::<FixedJoint3D>(empty).is_none() && scene.app.world.get::<RigidBody3D>(empty).is_none(), "Undo retained added components")?;

    scene.state.select_entity(Some(scene.entities[&11]), &scene.app);
    require(ui::command("Btn_Fj3dEditTool", &mut scene.state, &mut scene.app), "Edit Joint command was not dispatched")?;
    ui::joint_tool::verify_anchor_drag(&mut scene.state, &mut scene.app)?;

    let target = scene.entities[&42];
    let follower = scene.entities[&43];
    scene.state.commit_tx(&mut scene.app, TransactionBatch { label: "Delete joint support".into(), ops: vec![SceneOp::Despawn { entity_bits: target.to_bits() }] }).ok_or("delete transaction failed")?;
    require(scene.app.world.get::<HingeJoint3D>(follower).is_some_and(|joint| joint.connected_body == RuntimeBodyBinding::Missing(42)), "delete did not preserve Missing(42)")?;
    scene.state.undo(&mut scene.app).ok_or("Undo support failed")?;
    require(matches!(scene.app.world.get::<HingeJoint3D>(follower).map(|joint| joint.connected_body), Some(RuntimeBodyBinding::Entity { entity, stable_id: 42 }) if scene_record_id(&scene.app.world, entity) == Some(42)), "Undo failed to reconnect by stable ID")?;
    scene.state.redo(&mut scene.app).ok_or("Redo support failed")?;
    require(scene.app.world.get::<HingeJoint3D>(follower).is_some_and(|joint| joint.connected_body == RuntimeBodyBinding::Missing(42)), "Redo did not preserve Missing(42)")?;
    Ok(json!({"scaled_anchor": g.world_anchor_a.to_array(), "undo_reconnect": 42, "attach_undo_delta": 1, "anchor_drag_undo_delta": 1}))
}

fn archive(project: &Path, out: &Path) -> Result<Value> {
    let mut scene = Scene::open(project, BROKEN)?;
    let original_source = fs::read(project.join(BROKEN)).map_err(io)?;
    let original_meta = fs::read(project.join(format!("{BROKEN}.meta"))).map_err(io)?;
    let before = capture_scene_document(&mut scene.app.world, "joint roundtrip");
    let ron = out.join("roundtrip.mscene.ron");
    let bin = out.join("roundtrip.mscene.bin");
    me_scene::save_scene_ron(&ron, &before).map_err(io)?;
    me_scene::save_scene_bin(&bin, &before).map_err(io)?;
    let scenes = [me_scene::load_scene_ron(&ron).map_err(io)?, me_scene::load_scene_bin(&bin).map_err(io)?];
    for after in scenes {
        let joints = |scene: &me_scene::SceneAsset| scene.entities.iter().map(|record| (record.stable_id, record.fixed_joint_3d, record.hinge_joint_3d)).collect::<Vec<_>>();
        require(joints(&before) == joints(&after), "serialized joint content changed")?;
    }
    let magic = std::str::from_utf8(me_scene::format::SCENE_BIN_MAGIC).expect("ASCII scene archive magic");
    require(fs::read(&bin).map_err(io)?.starts_with(magic.as_bytes()), format!("current binary should use {magic}"))?;
    require(fs::read(project.join(BROKEN)).map_err(io)? == original_source && fs::read(project.join(format!("{BROKEN}.meta"))).map_err(io)? == original_meta, "roundtrip modified staged source or sidecar")?;
    Ok(json!({"schema": before.schema_version, "sidecar_unchanged": true}))
}

fn sample(scene: &Scene, frame: u32, angle: f32) -> Value {
    let q = Quat::from_array(scene.app.world.get::<LocalTransform>(scene.entities[&11]).unwrap().rotation);
    let (yaw, _, _) = q.to_euler(EulerRot::YXZ);
    json!({"frame":frame,"joint_count":scene.physics().joint_count(),"11":scene.pos(11),"11_yaw":yaw.to_degrees(),
        "22":scene.pos(22),"22_angle":angle,"22_speed":scene.physics().hinge_angular_speed_deg(scene.entities[&22]),
        "31":scene.pos(31),"31_angle":scene.angle(31),"crate_y_m":[scene.pos(41)[1],scene.pos(43)[1]]})
}

fn baseline(project: &Path, out: &Path, expected: &Value, renderer: &mut Option<EditorCompositor>, broken: bool) -> Result<Value> {
    let mut scene = Scene::open(project, if broken { BROKEN } else { MAIN })?;
    scene.start(if broken { 3 } else { 5 })?;
    if renderer.is_some() {
        let mut pipeline = scene.app.world.get_resource::<me_render::RenderPipelineAsset>().copied().unwrap_or_default();
        pipeline.render_scale = 1.0;
        scene.app.world.insert_resource(pipeline);
    }
    let expected = expected.as_array().ok_or("missing baseline samples in replay.json")?;
    let end = expected.last().and_then(|sample| sample["frame"].as_u64()).ok_or("missing last baseline frame")? as u32;
    let mut angular = 0.0;
    let mut previous = scene.angle(22);
    let mut samples = Vec::new();
    let mut mismatches = Vec::new();
    for frame in 0..=end {
        if frame != 0 {
            scene.step(frame)?;
            let next = scene.angle(22);
            angular += (next - previous + 180.0).rem_euclid(360.0) - 180.0;
            previous = next;
        }
        let Some(check) = expected.iter().find(|row| row["frame"].as_u64() == Some(u64::from(frame))) else { continue };
        let actual = sample(&scene, frame, angular);
        let bound = |value: f32, bounds: &Value| bounds.as_array().is_none_or(|b| (b[0].as_f64().unwrap() - 0.0001..=b[1].as_f64().unwrap() + 0.0001).contains(&f64::from(value)));
        if actual["joint_count"] != check["joint_count"] || !bound(angular, &check["22"]["unwrapped_x_deg"]) || !bound(scene.angle(31), &check["31"]["angle_z_deg"])
            || !bound(scene.pos(41)[1], &check["crate_y_m"]["bounds"]) || !bound(scene.pos(43)[1], &check["crate_y_m"]["bounds"]) {
            mismatches.push(format!("F{frame}: joint count, hinge angle or crate height differs"));
        }
        if let Some(center) = check["11"]["center_xyz_m"].as_array() {
            let expected = center.iter().map(|v| v.as_f64().unwrap() as f32);
            let tol = check["11"]["center_xyz_abs_tol_m"].as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap() as f32).collect::<Vec<_>>()).unwrap_or(vec![0.0001; 3]);
            if scene.pos(11).into_iter().zip(expected).zip(tol).any(|((actual, expected), tolerance)| (actual - expected).abs() > tolerance) {
                mismatches.push(format!("F{frame}: Station A center differs"));
            }
        }
        if let Some(renderer) = renderer {
            let tag = format!("{}-f{frame}", if broken { "broken" } else { "main" });
            for [w,h] in [[1280,720],[1024,768]] {
                let img = renderer.capture_game(&mut scene.app, &mut scene.state, me_ui::UiRect { x:0.0, y:0.0, width:w as f32, height:h as f32 }).map_err(io)?;
                require(img.dimensions() == (w, h), format!("expected capture {w}x{h}, got {:?}", img.dimensions()))?;
                img.save(out.join(format!("editor-{tag}-{h}p.png"))).map_err(io)?;
            }
        }
        samples.push(actual);
    }
    let branch = if broken { "broken" } else { "main" };
    fs::write(out.join(format!("{branch}-steps.json")), serde_json::to_vec_pretty(&json!({"samples":samples,"mismatches":mismatches})).map_err(io)?).map_err(io)?;
    require(mismatches.is_empty(), mismatches.join(" · "))?;
    Ok(json!({"samples":samples}))
}

fn invalidate(project: &Path, plan: &Value) -> Result<Value> {
    let mut scene = Scene::open(project, MAIN)?;
    let disabled = scene.entities[&41];
    scene.state.select_entity(Some(disabled), &scene.app);
    require(ui::command("Chk_Fj3dCollide", &mut scene.state, &mut scene.app), "authoring field was not dispatched")?;
    let history = scene.history();
    require(history.0 == 1 && scene.state.scene_dirty, "expected one author edit before Play")?;
    scene.state.scene_dirty = false; // The current document is the saved baseline for the replay.
    let before = capture_scene_document(&mut scene.app.world, "stop");
    scene.start(5)?;
    let after_step = plan["after_step"].as_u64().ok_or("missing invalidation step")? as u32;
    let mut entries = BTreeMap::<u64, Vec<u32>>::new();
    let mut release = [0.0; 2];
    let anchor = scene.entities[&42];
    let orphan = scene.entities[&43];
    for frame in 1..=90 {
        scene.step(frame)?;
        if frame == after_step {
            let mut physics = scene.app.world.resource_mut::<PhysicsWorld3D>();
            for entity in [disabled, orphan] { let handle = physics.body_handle(entity).ok_or("crate body absent")?; physics.rigid_body_set[handle].sleep(); }
            scene.app.world.get_mut::<FixedJoint3D>(disabled).ok_or("fixed joint absent")?.enabled = false;
            require(scene.app.world.despawn(anchor), "failed to remove support")?;
        }
        if frame == after_step + 1 {
            require(scene.physics().joint_count() == 3 && scene.physics().fixed_joint_handle(disabled).is_none() && scene.physics().hinge_joint_handle(orphan).is_none() && scene.physics().body_handle(anchor).is_none(), "F31 leaked joint or body handles")?;
            require(scene.app.world.get::<HingeJoint3D>(orphan).unwrap().connected_body == RuntimeBodyBinding::Missing(42), "F31 lost Missing(42)")?;
            for (i, entity) in [disabled, orphan].into_iter().enumerate() {
                let body = &scene.physics().rigid_body_set[scene.physics().body_handle(entity).unwrap()];
                release[i] = body.linvel().y;
                require(release[i] < -0.15 && !body.is_sleeping(), format!("F31 crate {i} did not wake and fall: {}", release[i]))?;
            }
        }
        if frame > after_step {
            for event in &scene.app.world.resource::<PhysicsEvents3D>().triggers {
                if event.kind != PhysicsEventKind::Enter { continue; }
                let sensor = scene.entities[&44];
                for (id, body) in [(41, disabled), (43, orphan)] {
                    if (event.sensor, event.other) == (sensor, body) || (event.sensor, event.other) == (body, sensor) { entries.entry(id).or_default().push(frame); }
                }
            }
        }
    }
    let y = [scene.pos(41)[1], scene.pos(43)[1]];
    scene.state.exit_play_mode(&mut scene.app);
    require(capture_scene_document(&mut scene.app.world, "stop") == before && scene.history() == history && !scene.state.scene_dirty
        && scene.state.selected.and_then(|e| scene_record_id(&scene.app.world, e)) == Some(41), "Stop failed to restore author scene, selection, dirty flag or history")?;
    require(scene.physics().joint_count() == 0 && scene.physics().rigid_body_set.is_empty() && scene.physics().collider_set.is_empty(), "Stop left runtime handles")?;
    require([41,43].into_iter().all(|id| matches!(entries.get(&id).map(Vec::as_slice), Some([frame]) if *frame <= 60)), format!("F60 sensor entries differ: {entries:?}"))?;
    require(y.iter().all(|y| (0.38..=0.42).contains(y)), format!("F90 crate heights {y:?}"))?;
    Ok(json!({"f31_joint_count":3,"f31_fall_speed":release,"sensor_entries":entries,"f90_y":y,"stop_restored":true}))
}

fn upper_limit(project: &Path, plan: &Value) -> Result<Value> {
    let mut scene = Scene::open(project, MAIN)?;
    let owner = scene.entities[&31];
    let speed = plan["operations"][0]["target_speed_deg_s"].as_f64().ok_or("missing upper limit motor speed")? as f32;
    let mut joint = scene.app.world.get_mut::<HingeJoint3D>(owner).ok_or("missing limit joint")?;
    joint.use_motor = true;
    joint.motor.target_speed_deg = speed;
    scene.start(5)?;
    for frame in 1..=60 { scene.step(frame)?; }
    let angle = scene.angle(31);
    require((44.0..=47.0).contains(&angle), format!("F60 upper limit angle {angle}"))?;
    Ok(json!({"angle_deg":angle,"speed_deg_s":speed}))
}
