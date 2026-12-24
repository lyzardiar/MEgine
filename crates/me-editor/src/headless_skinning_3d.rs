//! Production Editor replay for the 3D GPU skinning acceptance fixture.

mod gpu;
mod ui;

use crate::{compositor::EditorCompositor, state::EditorState};
use me_anim::{AnimatorStateMachine, SkinMatrices};
use me_app::App;
use me_asset::{CookedMesh, ModelSource, gltf_skin::CookedSkin};
use me_base::{Mat4, Vec3};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::{ExtractedScene, SkinnedMesh3D};
use me_scene::{SceneOp, SerializedSkinnedMesh3D, TransactionBatch, TransactionLog, format::{load_scene_ron, save_scene_ron}, scene_record_id, skinning_3d};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, sync::Arc};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const PACK: &str = "assets/gpu-skinning-3d";
const GOOD: &str = "assets/gpu-skinning-3d/scenes/MultiInstance.mscene.ron";
const BAD: &str = "assets/gpu-skinning-3d/scenes/InvalidWeights.mscene.ron";
const MODEL: &str = "assets/gpu-skinning-3d/Models/TwoJointBar.glb";
const SIZE: [u32; 2] = [640, 360];

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == "--verify-gpu-skinning-3d") else { return false };
    let run = || -> Result {
        if !args.iter().any(|arg| arg == "--nographics") { return Err("--verify-gpu-skinning-3d requires --nographics".into()); }
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("missing verification output path")?.clone();
        std::thread::Builder::new().name("verify-gpu-skinning-3d".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output)).map_err(|error| error.to_string()))?.join().map_err(|_| "GPU skinning verification panicked")??;
        Ok(())
    };
    if let Err(error) = run() { eprintln!("GPU Skinning 3D: {error}"); std::process::exit(1); }
    true
}

#[derive(Default)]
struct Report {
    checks: Vec<Value>,
    evidence: serde_json::Map<String, Value>,
}

impl Report {
    fn check(&mut self, id: &str, pass: bool, detail: Value) { self.checks.push(json!({"id": id, "pass": pass, "detail": detail})); }
}

struct Replay {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
    gpu: Arc<GpuDevice>,
    project: PathBuf,
}

impl Replay {
    fn open(&mut self, path: &Path) -> Result {
        self.state.try_load_mscene_path_into_viewport(path, &mut self.app, Some(&mut self.compositor.scene_renderer))?;
        Ok(())
    }

    fn select(&mut self, name: &str) -> Result<Entity> {
        self.state.focus_panel = crate::state::FocusPanel::Hierarchy;
        self.state.select_by_name(&mut self.app, name);
        self.state.insp_scroll = 0.0;
        self.state.selected.ok_or_else(|| format!("missing entity {name}").into())
    }

    fn binding(&self, entity: Entity) -> Result<SerializedSkinnedMesh3D> {
        self.app.world.get::<SkinnedMesh3D>(entity).map(Into::into).ok_or_else(|| format!("missing SkinnedMesh3D on {entity:?}").into())
    }

    fn sync(&mut self) {
        self.state.sync_skinning_3d(&mut self.app, Some(&mut self.compositor.scene_renderer));
        self.app.tick_edit_only();
    }

    fn extracted(&mut self) -> Result<ExtractedScene> {
        let mut paint = me_ui::paint::PaintOutput::default();
        paint.viewports.push(me_ui::paint::ViewportSlotRect { view_id: 2, rect: me_ui::UiRect { x: 0.0, y: 0.0, width: SIZE[0] as f32, height: SIZE[1] as f32 } });
        self.compositor.prepare_views(&mut self.app, &mut self.state, &paint).2.map(|(scene, _, _)| scene).ok_or("Game camera unavailable".into())
    }
}

fn verify(output: &Path) -> Result {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let mut report = Report::default();
    let result = replay(&output, &mut report);
    if let Err(error) = &result { report.check("replay", false, json!(error.to_string())); }
    let passed = report.checks.iter().filter(|row| row["pass"] == true).count();
    let failed = report.checks.len() - passed;
    let receipt = output.join("editor-receipt.json");
    fs::write(&receipt, serde_json::to_vec_pretty(&json!({"command": ["--nographics", "--verify-gpu-skinning-3d", output],
        "passed": passed, "failed": failed, "checks": report.checks, "evidence": report.evidence}))?)?;
    for row in &report.checks {
        if row["pass"] == false { eprintln!("GPU Skinning 3D FAIL {} {}", row["id"], row["detail"]); }
    }
    println!("GPU Skinning 3D Editor: {passed} passed, {failed} failed; {}", receipt.display());
    result?;
    if failed != 0 { return Err(format!("{failed} acceptance assertions failed").into()); }
    Ok(())
}

fn replay(output: &Path, report: &mut Report) -> Result {
    let project = output.join("project");
    crate::headless_canvas::copy_fixture(&std::env::current_dir()?.join(PACK), &project.join(PACK))?;
    fs::write(project.join(me_project::PROJECT_FILE), format!("(name: \"GPU Skinning 3D\", engine_version: \"{}\", startup_scene: \"{GOOD}\")\n", env!("CARGO_PKG_VERSION")))?;
    report.evidence.insert("project".into(), json!(project));
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let adapter = gpu.adapter.get_info();
    report.evidence.insert("adapter".into(), json!({"name": adapter.name, "backend": format!("{:?}", adapter.backend), "vendor": adapter.vendor, "device": adapter.device}));
    let mut state = EditorState::default();
    state.project_root = project.clone();
    state.open_project_assets_dir(project.join("assets"));
    state.apply_layout(crate::state::EditorLayout::Default);
    state.game_maximize_on_play = false;
    let mut editor = Replay { app: crate::build_editor_app(true), state, compositor: EditorCompositor::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb), gpu, project };
    let source = ModelSource::from_file(&editor.project, &editor.project.join(MODEL))?;
    let model = skinning_3d::load_gltf_import(&mut editor.app.world, &editor.project, &source, 0)?;
    let skin = model.skin.as_ref().ok_or("missing fixture skin")?.as_ref().map_err(ToString::to_string)?;
    report.check("cooked-fixture", model.mesh.vertices.len() == 32 && model.mesh.indices.len() == 60 && skin.joints.len() == 2
        && skin.clips.iter().map(|clip| (&*clip.name, clip.duration)).eq([("Rest", 1.0), ("Bend90", 1.0)]), json!(source.guid));
    let observer = gpu::Readback::new(&editor.gpu);
    author_and_reopen(&mut editor, &observer, report)?;
    let good = editor.project.join(GOOD);
    editor.open(&good)?;
    playback(&mut editor, &observer, &model.mesh, skin, output, report)?;
    ui::animator(&mut editor, output, report)?;
    bad_weights(&mut editor, &observer, &model.mesh, output, report)?;
    ui::importer(&mut editor, &source.path, output, report)?;
    Ok(())
}

fn author_and_reopen(editor: &mut Replay, gpu: &gpu::Readback, report: &mut Report) -> Result {
    let mut stage = load_scene_ron(&editor.project.join(GOOD))?;
    let expected = stage.entities.split_off(3);
    let authoring = editor.project.join(PACK).join("scenes/Authoring.mscene.ron");
    let static_scene = editor.project.join(PACK).join("scenes/Static.mscene.ron");
    save_scene_ron(&static_scene, &stage)?;
    crate::scene_document::save_scene_document(&authoring, &editor.state.rel_path(&authoring), &stage)?;
    let meta_path = me_asset::AssetMeta::sidecar_path(&authoring);
    let meta = fs::read(&meta_path)?;
    editor.open(&authoring)?;
    let model = editor.project.join(MODEL);
    editor.state.instantiate_model_3d(&mut editor.app, &mut editor.compositor.scene_renderer, &model, None);
    let a = editor.state.selected.ok_or("import did not select its entity")?;
    report.check("import-focus", editor.state.cam_target.abs_diff_eq(Vec3::X, 1e-4), json!(editor.state.cam_target.to_array()));
    let undo_before_copy = editor.app.world.resource::<TransactionLog>().undo_len();
    editor.state.duplicate_selected(&mut editor.app);
    let copy = editor.state.selected.filter(|&entity| entity != a).ok_or("duplicate not created")?;
    let duplicate_label = editor.state.undo(&mut editor.app);
    let removed = editor.app.world.get_entity(copy).is_err();
    let redo_label = editor.state.redo(&mut editor.app);
    let b = editor.app.world.query::<(Entity, &SkinnedMesh3D)>().iter(&editor.app.world).map(|(entity, _)| entity).find(|&entity| entity != a).ok_or("duplicate not restored")?;
    report.check("import-duplicate-undo-redo", removed && duplicate_label.as_deref() == Some("Duplicate Skinned Mesh 3D") && duplicate_label == redo_label
        && editor.app.world.resource::<TransactionLog>().undo_len() == undo_before_copy + 1, json!({"import_undo": undo_before_copy, "duplicate": duplicate_label}));
    for (entity, record) in [a, b].into_iter().zip(&expected) {
        let entity_bits = entity.to_bits();
        let material = record.mesh.as_ref().ok_or("missing fixture material")?;
        let ops = vec![SceneOp::SetName { entity_bits, name: record.name.clone() },
            SceneOp::SetTransform { entity_bits, translation: record.translation, rotation: record.rotation, scale: record.scale },
            SceneOp::SetMeshColor { entity_bits, base_color: material.base_color, metallic: Some(material.metallic), roughness: Some(material.roughness) }];
        editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Set fixture instance".into(), ops }).ok_or("fixture transaction rejected")?;
        let mut binding = record.skinned_mesh_3d.clone().ok_or("missing authored fixture binding")?;
        if entity == b { binding.initial_time = 0.5; }
        editor.state.edit_skinned_mesh_3d(&mut editor.app, Some(&mut editor.compositor.scene_renderer), entity, binding, "Assign fixture clip")?;
    }
    let before = [editor.binding(a)?, editor.binding(b)?];
    let imported_guid = ModelSource::from_file(&editor.project, &model)?.guid;
    report.check("imported-model-guid", imported_guid.is_some() && before.iter().all(|binding| binding.model_guid == imported_guid), json!(imported_guid));
    editor.state.save_current_scene(&mut editor.app);
    let saved = load_scene_ron(&authoring)?;
    let saved_bindings = saved.entities.iter().filter_map(|record| record.skinned_mesh_3d.as_ref()).cloned().collect::<Vec<_>>();
    editor.open(&static_scene)?;
    let cleared = editor.compositor.scene_renderer.skin_vertex_bytes_used();
    editor.open(&authoring)?;
    let a = editor.select("Arm_Rest")?;
    let b = editor.select("Arm_Bent")?;
    let scene = editor.extracted()?;
    let reopened = gpu.capture(editor, &scene)?;
    let shared = gpu::shared_mesh(editor, [a, b], report, "reopened-shared-mesh");
    let initial_times = [time(editor, a)?, time(editor, b)?];
    report.check("save-reopen-switch", shared && cleared == 0 && fs::read(meta_path)? == meta && saved_bindings.len() == 2
        && before.iter().all(|binding| saved_bindings.contains(binding)) && before == [editor.binding(a)?, editor.binding(b)?] && initial_times == [0.0, 0.5],
        json!({"scene": authoring, "static_scene": static_scene, "skin_bytes_after_switch": cleared, "reopened_initial_times": initial_times}));
    if !crate::skinning_3d::command("Chk_Skin3dEnabled", &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer)) {
        return Err("Inspector skin toggle did not dispatch".into());
    }
    let scene = editor.extracted()?;
    let disabled = gpu.capture(editor, &scene)?;
    let slot0 = editor.compositor.scene_renderer.skin_instance_telemetry(b).is_some_and(|draw| draw.skin_info == [0; 4] && draw.skin_stream_offset_bytes.is_none());
    let reenables = crate::skinning_3d::command("Chk_Skin3dEnabled", &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    let scene = editor.extracted()?;
    let enabled = gpu.capture(editor, &scene)?;
    report.check("inspector-enable-static-recovery", slot0 && reenables && enabled == reopened && disabled != reopened && editor.binding(b)? == before[1],
        json!({"slot0": slot0, "disabled_color_delta": gpu::changed(&reopened.color, &disabled.color, 0), "enabled_color_delta": gpu::changed(&reopened.color, &enabled.color, 0)}));
    Ok(())
}

fn playback(editor: &mut Replay, gpu: &gpu::Readback, mesh: &CookedMesh, skin: &CookedSkin, output: &Path, report: &mut Report) -> Result {
    let a = editor.select("Arm_Rest")?;
    let b = editor.select("Arm_Bent")?;
    let selected = scene_record_id(&editor.app.world, b);
    let bindings = [editor.binding(a)?, editor.binding(b)?];
    let local = *editor.app.world.get::<LocalTransform>(b).ok_or("missing arm transform")?;
    for name in ["Arm_Bent_Draft", "Arm_Bent"] {
        let ops = vec![SceneOp::SetName { entity_bits: b.to_bits(), name: name.into() }];
        editor.state.commit_tx(&mut editor.app, TransactionBatch { label: format!("Rename to {name}"), ops }).ok_or("rename transaction rejected")?;
    }
    let history = editor.app.world.resource::<TransactionLog>().undo_len();
    let dirty = editor.state.scene_dirty;
    let scene_path = editor.project.join(GOOD);
    let on_disk = fs::read(&scene_path)?;
    editor.state.enter_play_mode(&mut editor.app);
    let rest = editor.extracted()?;
    let f0 = gpu.capture(editor, &rest)?;
    gpu::shared_mesh(editor, [a, b], report, "f0-shared-mesh");
    report.check("fixed-f0", time(editor, a)? == 0.0 && time(editor, b)? == 0.0, json!([time(editor, a)?, time(editor, b)?]));
    for _ in 0..29 { editor.app.tick_fixed_once(); }
    editor.state.toggle_pause();
    let scene = editor.extracted()?;
    let f29 = gpu.capture(editor, &scene)?;
    let paused_time = time(editor, b)?;
    editor.app.tick_edit_only();
    let scene = editor.extracted()?;
    let paused = gpu.capture(editor, &scene)?;
    report.check("pause-freeze", f29 == paused && time(editor, b)? == paused_time && editor.state.is_paused, json!(paused_time));
    editor.state.step_play_frame(&mut editor.app);
    let bent = editor.extracted()?;
    let f30 = gpu.capture(editor, &bent)?;
    gpu::shared_mesh(editor, [a, b], report, "f30-shared-mesh");
    editor.state.skin_ui.telemetry = [a, b].into_iter().filter_map(|entity| {
        editor.compositor.scene_renderer.skin_instance_telemetry(entity).map(|draw| (entity, draw))
    }).collect();
    let t = time(editor, b)?;
    let root = editor.app.world.get::<LocalTransform>(b).ok_or("missing live arm transform")?;
    report.check("fixed-f29-step-f30", (paused_time - 29.0 / 60.0).abs() <= 1e-6 && (t - 0.5).abs() <= 1e-6
        && editor.state.play_step_count == 1 && root.translation == local.translation && root.rotation == local.rotation, json!({"f29": paused_time, "f30": t}));
    vertices(editor, [a, b], mesh, skin, report)?;
    gpu::compare_frames(editor, gpu, &rest, &bent, &f0, &f30, b, mesh, output, report)?;
    ui::play(editor, output, report)?;
    editor.state.save_current_scene(&mut editor.app);
    report.check("play-save-blocked", fs::read(&scene_path)? == on_disk && editor.state.console_logs.iter().any(|entry| entry.message.contains("Cannot save scene during Play Mode")), json!(scene_path));
    editor.state.exit_play_mode(&mut editor.app);
    let restored_selection = editor.state.selected.and_then(|entity| scene_record_id(&editor.app.world, entity));
    let restored_a = editor.select("Arm_Rest")?;
    let restored_b = editor.select("Arm_Bent")?;
    let scene = editor.extracted()?;
    let stop = gpu.capture(editor, &scene)?;
    report.check("stop-restore", restored_selection == selected && dirty && editor.state.scene_dirty == dirty && history == 2
        && editor.app.world.resource::<TransactionLog>().undo_len() == history && [editor.binding(restored_a)?, editor.binding(restored_b)?] == bindings
        && stop == f0, json!({"selected": restored_selection, "undo": history, "dirty": dirty, "frame_equals_f0": stop == f0}));
    let undone = editor.state.undo(&mut editor.app);
    let draft = editor.app.world.get::<me_scene::SceneName>(restored_b).is_some_and(|name| name.0 == "Arm_Bent_Draft");
    let redone = editor.state.redo(&mut editor.app);
    report.check("stop-history-undo-redo", draft && undone.as_deref() == Some("Rename to Arm_Bent") && undone == redone
        && editor.app.world.get::<me_scene::SceneName>(restored_b).is_some_and(|name| name.0 == "Arm_Bent"), json!(undone));
    Ok(())
}

fn time(editor: &Replay, entity: Entity) -> Result<f32> {
    Ok(editor.app.world.get::<AnimatorStateMachine>(entity).ok_or("missing AnimatorStateMachine")?.current_time)
}

fn vertices(editor: &Replay, arms: [Entity; 2], mesh: &CookedMesh, skin: &CookedSkin, report: &mut Report) -> Result {
    // The last sample is v_elbow_top on z=-0.2. Both shadow z coordinates translate by -0.4.
    let specs = [
        ("v_root_top", [0., 0.2, 0.2], [-2.5, 0.4, 0.2], [-2.5, -1., -0.850], [0.5, 0.4, 0.2], [0.5, -1., -0.850]),
        ("v_elbow_top", [1., 0.2, 0.2], [-1.5, 0.4, 0.2], [-1.5, -1., -0.850], [1.4, 0.3, 0.2], [1.4, -1., -0.775]),
        ("v_elbow_bot", [1., -0.2, 0.2], [-1.5, 0., 0.2], [-1.5, -1., -0.550], [1.6, 0.1, 0.2], [1.6, -1., -0.625]),
        ("v_tip_top", [2., 0.2, 0.2], [-0.5, 0.4, 0.2], [-0.5, -1., -0.850], [1.3, 1.2, 0.2], [1.3, -1., -1.450]),
        ("v_tip_bot", [2., -0.2, 0.2], [-0.5, 0., 0.2], [-0.5, -1., -0.550], [1.7, 1.2, 0.2], [1.7, -1., -1.450]),
        ("v_elbow_top_back", [1., 0.2, -0.2], [-1.5, 0.4, -0.2], [-1.5, -1., -1.250], [1.4, 0.3, -0.2], [1.4, -1., -1.175]),
    ];
    for (name, local, a, a_shadow, b, b_shadow) in specs {
        let i = mesh.vertices.iter().position(|v| v.position == local).ok_or_else(|| format!("missing cooked vertex {name} at {local:?}"))?;
        let weights = &skin.vertices[i];
        let tip = local[0] * 0.5;
        let mut passed = weights.weights == [1.0 - tip, tip, 0.0, 0.0] && weights.joints.iter().zip(weights.weights).enumerate()
            .all(|(index, (&joint, weight))| weight == 0.0 || joint as usize == index);
        let mut samples = Vec::new();
        for (entity, world_expected, shadow_expected) in [(arms[0], a, a_shadow), (arms[1], b, b_shadow)] {
            let transform = editor.app.world.get::<WorldTransform>(entity).ok_or("missing WorldTransform")?.to_mat4();
            let palette = &editor.app.world.get::<SkinMatrices>(entity).ok_or("missing SkinMatrices")?.palette;
            let position = Vec3::from_array(local);
            let blended = weights.joints.iter().zip(weights.weights).fold(Vec3::ZERO, |sum, (&joint, weight)| {
                sum + Mat4::from_cols_array_2d(&palette[joint as usize].cols).transform_point3(position) * weight
            });
            let world = transform.transform_point3(blended);
            let shadow = world + Vec3::new(0.0, -0.8, -0.6) * ((world.y + 1.0) / 0.8);
            passed &= world.distance(Vec3::from_array(world_expected)) <= 1e-3 && shadow.distance(Vec3::from_array(shadow_expected)) <= 1e-3;
            samples.push(json!({"world": world.to_array(), "expected_world": world_expected, "shadow": shadow.to_array(), "expected_shadow": shadow_expected}));
        }
        report.check(name, passed, json!({"index": i, "weights": weights.weights, "instances": samples, "tolerance": 1e-3}));
    }
    Ok(())
}

fn bad_weights(editor: &mut Replay, gpu: &gpu::Readback, mesh: &CookedMesh, output: &Path, report: &mut Report) -> Result {
    editor.open(&editor.project.join(BAD))?;
    let entity = editor.select("Arm_Invalid")?;
    editor.sync();
    editor.sync();
    let issues = skinning_3d::skinning_issues(&editor.app.world, entity);
    let logged = editor.state.console_logs.iter().filter(|entry| entry.level == "ERR" && entry.message.contains("UnnormalizedWeights")).count();
    let fallback = issues.len() == 1 && issues[0].fatal && issues[0].code == "UnnormalizedWeights"
        && editor.app.world.get::<SkinMatrices>(entity).is_none() && editor.compositor.scene_renderer.skin_vertex_bytes_used() == 0;
    report.check("invalid-weights-editor", fallback && logged == 1, json!({"issues": issues.iter().map(ToString::to_string).collect::<Vec<_>>(), "diagnostic_count": logged}));
    let scene = editor.extracted()?;
    let actual = gpu.capture(editor, &scene)?;
    let mut reference = scene;
    gpu::static_reference(editor, &mut reference, entity, mesh, false)?;
    let expected = gpu.capture(editor, &reference)?;
    actual.color.save(output.join("InvalidWeights-editor.png"))?;
    report.check("invalid-static-slot0-pixels", actual == expected && editor.compositor.scene_renderer.skin_vertex_bytes_used() == 0,
        json!({"changed_color": gpu::changed(&actual.color, &expected.color, 0), "changed_depth": gpu::changed(&actual.depth, &expected.depth, 0), "changed_csm": gpu::changed(&actual.csm, &expected.csm, 0)}));
    ui::invalid(editor, output, report)
}
