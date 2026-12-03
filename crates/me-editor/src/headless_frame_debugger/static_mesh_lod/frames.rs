pub(super) mod evidence;

use super::{Editor, Result, fixture, plan::{Archive, Plan, Sample, View}, require, trapped};
use crate::{lod_viewport::LodViewportPlans, tool_state::frame_debugger_actions::{Attachment, Status}};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, SceneRecordId};
use me_render::{Camera3D, CameraProjection, MeshRenderer, PointLight, RenderPipelineAsset, ShadowResolution};
use me_render::lod_draw_evidence::LodFrameDrawEvidence;
use me_ui::{PaintOutput, UiRect, ViewportSlotRect};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn run(editor: &mut Editor, output: &Path, path: &Path, fixture_info: &Value, author_ok: bool) -> Result {
    let mut samples = Vec::new();
    let mut reopen = Vec::new();
    let mut plan_blake3 = None;
    let result = trapped(|| {
        let bytes = fs::read(path)?;
        plan_blake3 = Some(blake3::hash(&bytes).to_hex().to_string());
        let plan = Plan::parse(&bytes)?;
        let legacy_root = std::path::absolute(fixture::LEGACY_ROOT)?;
        write_manifest(output, editor, &legacy_root, fixture_info)?;
        let mesh_ids = [0, 1, 2].map(|index| fixture_info["assets"][index]["mesh_id"].as_u64().unwrap_or(u64::MAX) as u32);
        let index_sha256 = [0, 1, 2].map(|index| fixture_info["assets"][index]["index_sha256"].as_str().unwrap_or_default());
        require(mesh_ids.iter().all(|&id| editor.compositor.scene_renderer.mesh_metadata(id).is_some()), "counting fixture mesh registry is incomplete")?;
        let captures = output.join("editor-captures");
        fs::create_dir_all(&captures)?;
        let mut previous = None;
        for frame in plan.frames() {
            let sample = &frame[0];
            let run = (&sample.case, sample.archive, &sample.sequence);
            if previous != Some(run) || frame.iter().any(|sample| sample.reset) {
                let archive = sample.archive;
                if archive.legacy() { editor.load(legacy_root.join(archive.path()).to_str().ok_or("non-Unicode legacy path")?)?; }
                else { editor.load(archive.path())?; }
                configure(editor, archive);
                if plan.presentation && !archive.legacy() {
                    let group = entity(editor, fixture::GROUP)?;
                    editor.state.select_entity(Some(group), &editor.app);
                }
            }
            previous = Some(run);
            let first = samples.len();
            let result = capture_frame(editor, frame, &captures, mesh_ids, index_sha256, plan.presentation, &mut samples);
            if let Err(error) = result {
                return Err(format!("{} frame {} {:?}, samples starting at {first}: {error}", sample.case, sample.frame, sample.archive).into());
            }
        }
        evidence::check_sequences(&plan, &samples, &mut reopen)?;
        require(author_ok, "LD-07 authoring failed; see ld-07-editor-report.json")
    });
    let saved = output.join("editor-frames.json");
    fs::write(&saved, serde_json::to_vec_pretty(&json!({"schema_version": 1, "plan_blake3": plan_blake3,
        "adapter": editor.gpu.caps.adapter_name, "backend": format!("{:?}", editor.gpu.caps.backend),
        "exit_code": u8::from(result.is_err()), "error": result.as_ref().err().map(ToString::to_string),
        "author_report": "ld-07-editor-report.json", "project_manifest": "project-manifest.json", "reopens": reopen, "frames": samples}))?)?;
    println!("LODGroup Editor frames: {} recorded; {}", samples.len(), saved.display());
    result
}

fn write_manifest(output: &Path, editor: &Editor, legacy_root: &Path, fixture_info: &Value) -> Result {
    use fixture::*;
    let project = &editor.state.project_root;
    let scene = me_scene::load_scene_ron(&project.join(COUNT_SOURCE))?;
    for path in [COUNT_RON, COUNT_BIN] { crate::scene_document::save_scene_document(&project.join(path), path, &scene)?; }
    require(fs::File::open(legacy_root.join(LEGACY_BIN)).and_then(|mut file| {
        use std::io::Read;
        let mut magic = [0; 8];
        file.read_exact(&mut magic)?;
        Ok(&magic == b"MSCENE41")
    })?, "legacy BIN must be the original MSCENE41 fixture")?;
    let paths = [(project.as_path(), COUNT_SOURCE), (project, COUNT_RON), (project, COUNT_BIN), (project, AUTHOR_RON), (project, AUTHOR_BIN),
        (legacy_root, LEGACY_RON), (legacy_root, LEGACY_BIN)];
    let archives = paths.into_iter().map(|(root, path)| Ok(json!({"path": path, "blake3": fingerprint(&root.join(path))?}))).collect::<Result<Vec<_>>>()?;
    let members = fixture_info["assets"].as_array().ok_or("missing fixture assets")?.iter().map(|asset| json!({
        "stable_id": asset["stable_id"], "mesh": asset["path"], "mesh_id": asset["mesh_id"], "index_blake3": asset["index_blake3"], "index_sha256": asset["index_sha256"],
        "index_count": asset["index_count"], "blake3": asset["blake3"], "meta_blake3": asset["meta_blake3"]})).collect::<Vec<_>>();
    crate::scene_document::atomic_write(&output.join("project-manifest.json"), &serde_json::to_vec_pretty(&json!({
        "schema_version": 1, "project": "project", "counting_scene": COUNT_SOURCE, "reopened_ron": COUNT_RON, "reopened_bin": COUNT_BIN,
        "authored_ron": AUTHOR_RON, "authored_bin": AUTHOR_BIN, "legacy_project": legacy_root, "legacy_ron": LEGACY_RON, "legacy_bin": LEGACY_BIN,
        "group": GROUP, "camera": CAMERA, "members": members, "archives": archives, "camera_script_blake3": fixture_info["camera_script_blake3"]}))?)?;
    Ok(())
}

fn configure(editor: &mut Editor, archive: Archive) {
    editor.state.select_entity(None, &editor.app);
    editor.state.show_grid = false;
    editor.state.show_gizmos = false;
    editor.state.game_show_gizmos = false;
    editor.state.scene_is_2d = false;
    editor.state.cam_yaw = 0.0;
    editor.state.cam_pitch = 0.0;
    let mut pipeline = if archive.legacy() { RenderPipelineAsset::default() }
        else { RenderPipelineAsset { additional_light_shadows: false, main_light_shadow_resolution: ShadowResolution::Res1024, ..Default::default() } };
    // Plan dimensions are physical target pixels, independent of the Editor's default render scale.
    pipeline.render_scale = 1.0;
    editor.app.world.insert_resource(pipeline);
}

fn entity(editor: &mut Editor, id: u64) -> Result<Entity> {
    let world = &mut editor.app.world;
    world.query::<(Entity, &SceneRecordId)>().iter(world).find_map(|(entity, stable)| (stable.0 == id).then_some(entity))
        .ok_or_else(|| format!("scene omitted stable entity #{id}").into())
}

fn changes(editor: &mut Editor, sample: &Sample, mesh_ids: [u32; 3]) -> Result {
    if sample.archive.legacy() { return Ok(()); }
    let changes = &sample.changes;
    let group = entity(editor, fixture::GROUP)?;
    {
        let mut transform = editor.app.world.get_mut::<LocalTransform>(group).ok_or("LOD group is missing its transform")?;
        if let Some(translation) = changes.group_translation.or(sample.group_translation) { transform.translation = translation; }
        if let Some(scale) = changes.scale.or(sample.scale) { transform.scale = scale; }
        if let Some(rotation) = changes.rotation { transform.rotation = rotation; }
    }
    for change in &changes.members {
        let member = entity(editor, fixture::FINE + change.level as u64)?;
        let mut mesh = editor.app.world.get_mut::<MeshRenderer>(member).ok_or("fixture member lost its MeshRenderer")?;
        if let Some(resident) = change.resident { mesh.mesh_id = if resident { mesh_ids[change.level] } else { u32::MAX - 1 }; }
        if let Some(enabled) = change.enabled { mesh.enabled = enabled; }
        if let Some(cast_shadows) = change.cast_shadows { mesh.cast_shadows = cast_shadows.into(); }
    }
    if let Some(enabled) = changes.local_light {
        let light = entity(editor, fixture::LOCAL_LIGHT)?;
        if enabled { editor.app.world.entity_mut(light).insert(PointLight { color: [1.0; 3], intensity: 8.0, range: 16.0 }); }
        else { editor.app.world.entity_mut(light).remove::<PointLight>(); }
        editor.app.world.resource_mut::<RenderPipelineAsset>().additional_light_shadows = enabled;
    }
    Ok(())
}

fn camera(editor: &mut Editor, archive: Archive, view: View, depth: Option<f64>, half_height: Option<f64>) -> Result {
    let origin_z = if archive.legacy() { 0.0 } else {
        let group = entity(editor, fixture::GROUP)?;
        editor.app.world.get::<LocalTransform>(group).ok_or("missing group transform")?.translation[2]
    };
    let position_z = depth.unwrap_or(8.0) as f32 + origin_z;
    match view {
        View::Game if depth.is_some() => {
            let camera = entity(editor, if archive.legacy() { 1 } else { fixture::CAMERA })?;
            editor.app.world.get_mut::<LocalTransform>(camera).ok_or("missing camera transform")?.translation = [0.0, 0.0, position_z];
            let mut camera = editor.app.world.get_mut::<Camera3D>(camera).ok_or("missing camera component")?;
            camera.projection = if half_height.is_some() { CameraProjection::Orthographic } else { CameraProjection::Perspective };
            if let Some(height) = half_height { camera.orthographic_size = height as f32; }
        }
        View::Scene => {
            editor.state.scene_is_iso = true;
            editor.state.cam_distance = half_height.unwrap_or(4.0) as f32 / 0.45;
            editor.state.cam_target = Vec3::Z * (position_z - editor.state.cam_distance);
        }
        View::Game => {}
    }
    Ok(())
}

struct Presentation {
    paint: PaintOutput,
    views: Vec<(u32, crate::ViewportSceneSlot)>,
    plans: LodViewportPlans,
}

impl Presentation {
    fn prepare(editor: &mut Editor, sizes: impl IntoIterator<Item = (View, [u32; 2])>) -> Result<Self> {
        let mut paint = PaintOutput::default();
        let mut offset = 0_u32;
        let mut height = 1_u32;
        for (view, size) in sizes {
            paint.viewports.push(ViewportSlotRect { view_id: view.target().id(), rect: UiRect { x: offset as f32, y: 0.0, width: size[0] as f32, height: size[1] as f32 } });
            offset = offset.checked_add(size[0]).ok_or("LOD viewport dimensions overflow")?;
            height = height.max(size[1]);
        }
        let size = [offset.max(1), height];
        if [editor.target.width, editor.target.height] != size { editor.target = me_gpu::OffscreenCaptureTarget::try_new(&editor.gpu, size[0], size[1])?; }
        let (mut scene, _, mut game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
        let views = paint.viewports.iter().map(|slot| (slot.view_id, if slot.view_id == 0 { scene.take() } else { game.take() })).collect();
        let mut presentation = Self { paint, views, plans: [None, None] };
        presentation.plans = editor.compositor.plan_lod_views(&presentation.inputs(), &mut editor.state);
        Ok(presentation)
    }

    fn inputs(&self) -> Vec<(u32, &me_render::ExtractedScene, u32, u32)> {
        self.views.iter().filter_map(|(id, slot)| slot.as_ref().map(|(scene, w, h)| (*id, scene, *w, *h))).collect()
    }

    fn draw(&self, editor: &mut Editor, observe: bool) -> Result<Vec<LodFrameDrawEvidence>> {
        editor.compositor.lod_draws = observe.then(Vec::new);
        let overlay = crate::overlay_cfg(&editor.app, &editor.state);
        editor.compositor.render_frame_with_view_plans(&self.inputs(), overlay, &mut editor.state, &self.paint,
            &editor.target.view, [editor.target.width, editor.target.height], &self.plans);
        let evidence = editor.compositor.lod_draws.take().unwrap_or_default();
        if let Some(error) = &editor.state.tools.frame_dbg.error { return Err(error.clone().into()); }
        Ok(evidence)
    }
}

fn capture_frame(editor: &mut Editor, frame: &[Sample], captures: &Path, mesh_ids: [u32; 3], index_sha256: [&str; 3], present: bool, samples: &mut Vec<evidence::SampleEvidence>) -> Result {
    for sample in frame { changes(editor, sample, mesh_ids)?; }
    for sample in frame { camera(editor, sample.archive, sample.target, sample.depth, sample.half_height)?; }
    editor.app.tick(1.0 / 60.0);
    let simulation_frame = editor.app.world.resource::<me_app::Time>().frame_count;
    let presentation = Presentation::prepare(editor, frame.iter().map(|sample| (sample.target, sample.viewport)))?;
    editor.compositor.lod_hud_paint = present.then(Vec::new);
    let ordinary = presentation.draw(editor, true)?;
    let mut hud = editor.compositor.lod_hud_paint.take().unwrap_or_default();
    let expected_order: Vec<_> = frame.iter().filter(|sample| !sample.viewport.contains(&0)).map(|sample| sample.target.debug_target()).collect();
    require(ordinary.iter().map(|draw| draw.target).eq(expected_order), "ordinary encoder did not submit the requested viewport order")?;

    // Save both live buffers from the same compositor call before arming either debugger target.
    let mut live = Vec::new();
    let first = samples.len();
    let workspace = if present {
        Some(evidence::save_workspace(editor, captures, &format!("{first:03}-{}-{}-workspace.png", frame[0].case, frame[0].frame))?)
    } else { None };
    for (order, sample) in frame.iter().enumerate() {
        let mut row = evidence::SampleEvidence::new(sample, simulation_frame, order);
        if let Some(workspace) = &workspace {
            let slot = presentation.paint.viewports[order].rect;
            let id = sample.target.target().id();
            let painted = hud.iter().position(|entry| entry.view_id == id).map(|index| hud.remove(index));
            if !sample.viewport.contains(&0) && !sample.archive.legacy() {
                require(painted.is_some(), format!("{} did not paint its same-frame LOD HUD", sample.target.name()))?;
            }
            row.workspace = Some(evidence::WorkspaceView { image: workspace.clone(), view_id: id, viewport_rect: [slot.x, slot.y, slot.width, slot.height], hud: painted });
        }
        let prefix = format!("{:03}-{}-{}", first + order, sample.case, sample.target.name());
        let image = if let Some(draw) = ordinary.iter().find(|draw| draw.target == sample.target.debug_target()) {
            let image = super::super::read_preview(&editor.gpu, editor.compositor.viewport_color(sample.target.target().id()).ok_or("missing normal viewport texture")?)?;
            row.ordinary_counts = evidence::count(draw);
            row.ordinary = Some(draw.clone());
            row.ordinary_frame = Some(evidence::save_image(captures, &format!("{prefix}-ordinary.png"), &image)?);
            Some(image)
        } else { None };
        samples.push(row);
        live.push((prefix, image));
    }

    // Keep the extracted scenes and view plans fixed across both target-specific captures.
    for (order, (prefix, image)) in live.into_iter().enumerate() {
        let sample = &frame[order];
        let row = &mut samples[first + order];
        editor.state.tools.frame_dbg.target = sample.target.target();
        editor.state.arm_frame_debugger();
        if let Some(image) = image {
            presentation.draw(editor, false)?;
            let report = editor.state.tools.frame_dbg.session.as_ref().and_then(|session| session.shared_report()).ok_or("missing frozen viewport report")?;
            let capture = format!("{prefix}-debug.ron");
            super::super::write_ron(&captures.join(&capture), report)?;
            row.debug_report = Some(format!("editor-captures/{capture}"));
            let debug = LodFrameDrawEvidence::from_frozen(report);
            row.debug_counts = evidence::count(&debug);
            row.debug = Some(debug);
            let last = report.events.len().checked_sub(1).ok_or("frozen viewport contains no encoder events")?;
            if let Some(replay) = sample.replay_camera {
                camera(editor, sample.archive, replay.target, Some(replay.depth), replay.half_height)?;
                editor.app.tick_edit_only();
                let other = Presentation::prepare(editor, [(sample.target, sample.viewport), (replay.target, sample.viewport)])?;
                let draws = other.draw(editor, true)?;
                require(draws.len() == 1 && draws[0].target == replay.target.debug_target(), "retained viewport was submitted live or the other viewport did not render")?;
                let view = draws.into_iter().next().unwrap();
                evidence::require_other_lod0(&view)?;
                row.replay_other_view = Some(view);
                editor.state.tools.frame_dbg.set_step(0);
                other.draw(editor, false)?;
                editor.state.tools.frame_dbg.set_step(last);
                other.draw(editor, false)?;
                let retained = editor.state.tools.frame_dbg.session.as_ref().and_then(|session| session.shared_report()).ok_or("frozen report lost after moving the other view")?;
                let retained = LodFrameDrawEvidence::from_frozen(retained);
                require(row.debug.as_ref() == Some(&retained), "frozen draw sequence changed after moving the other view")?;
                row.retained_forward_indices = Some(evidence::lod_forward_indices(&retained));
                require(row.retained_forward_indices == Some(144), "retained Forward Draw did not use 144 indices")?;
            } else {
                editor.state.tools.frame_dbg.set_step(last);
                presentation.draw(editor, false)?;
            }
            let debug = &editor.state.tools.frame_dbg;
            require(debug.status == Status::Frozen && debug.selected == last && debug.options.attachment == Attachment::Color && !debug.preview_dirty,
                "last event did not produce a frozen Color replay")?;
            let replay = super::super::read_preview(&editor.gpu, debug.preview.as_ref().ok_or("missing frozen Color preview")?)?;
            row.replay = Some(evidence::replay(captures, &prefix, last, &image, &replay)?);
        } else {
            require(sample.viewport.contains(&0), "nonzero viewport did not produce a normal frame")?;
            for _ in 0..3 { require(presentation.draw(editor, true)?.iter().all(|draw| draw.target != sample.target.debug_target()), "zero-area viewport encoded a draw")?; }
            let fd = &editor.state.tools.frame_dbg;
            require(fd.status == Status::Unavailable && fd.session.is_none() && fd.preview.is_none(), "zero-area viewport produced a debugger session")?;
            row.suspended = true;
        }
        editor.state.close_frame_debugger(None);
        require(editor.app.world.resource::<me_app::Time>().frame_count == simulation_frame, "viewport capture or replay advanced the simulation frame")?;
        evidence::check_sample(sample, row, index_sha256)?;
    }
    Ok(())
}
