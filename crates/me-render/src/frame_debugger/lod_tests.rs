use super::*;
use crate::extract::{ExtractedDirLight, ExtractedPointLight};
use crate::lod_draw_evidence::{GeometryColorDecision, GeometryPassKind, LodFrameDrawEvidence};
use crate::{Camera3D, DebugViewMode, Lighting2DPreview, LodGroup, LodLevel, LodMemberRef, MeshRenderer, ShadowCastingMode};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneRecordId, WorldTransform};

const GROUP_ID: u64 = 1000;
const MEMBER_IDS: [u64; 3] = [1001, 1002, 1003];
const TRIANGLES: [u64; 3] = [120, 48, 12];

struct Fixture {
    gpu: Arc<GpuDevice>,
    renderer: SceneRenderer,
    app: me_app::App,
    group: Entity,
    camera: Entity,
    members: [Entity; 3],
    meshes: [u32; 3],
}

impl Fixture {
    fn new() -> Self {
        // Keep independent renderers, but avoid creating a Vulkan device per concurrent fixture.
        static DEVICE: std::sync::OnceLock<Arc<GpuDevice>> = std::sync::OnceLock::new();
        let gpu = DEVICE.get_or_init(|| {
            GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() }).unwrap()
        }).clone();
        let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
        let mut app = me_app::App::new();
        app.add_plugin(me_app::CorePlugin).add_plugin(crate::RenderPlugin);
        let group = app.world.spawn((SceneRecordId(GROUP_ID), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        let camera = app.world.spawn((SceneRecordId(2000), LocalTransform::IDENTITY, WorldTransform::IDENTITY, Camera3D {
            fov_y_degrees: 90.0, near: 0.1, far: 100.0, ..Default::default()
        })).id();
        let meshes = std::array::from_fn(|level| {
            let relative = format!("assets/meshes/CubeLOD{level}.glb");
            let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/static-mesh-lod-group").join(&relative);
            let cooked = me_asset::gltf_skin::cook_gltf_model(&source, 0).unwrap();
            renderer.upload_named_mesh(format!("CubeLOD{level}"), Some(relative), &cooked.mesh).unwrap()
        });
        let members = std::array::from_fn(|level| {
            let mut base_color = [0.05, 0.05, 0.05, 1.0];
            base_color[level] = 0.9;
            app.world.spawn((ParentEntity(group), SceneRecordId(MEMBER_IDS[level]), LocalTransform::IDENTITY, WorldTransform::IDENTITY,
                MeshRenderer { mesh_id: meshes[level], base_color, ..Default::default() })).id()
        });
        let levels = [0.5, 0.25, 0.0625].into_iter().enumerate().map(|(level, min_screen_height)| LodLevel {
            min_screen_height, fade_transition_width: 0.0, members: vec![LodMemberRef::Resolved { entity: members[level], stable_id: MEMBER_IDS[level] }],
        }).collect();
        app.world.entity_mut(group).insert(LodGroup { local_center: [0.0; 3], local_diameter: 2.0, fade_mode: crate::LodFadeMode::None, levels });
        Self { gpu, renderer, app, group, camera, members, meshes }
    }

    fn game(&mut self, depth: f32, aspect: f32) -> ExtractedScene {
        self.app.world.entity_mut(self.camera).insert(LocalTransform::from_translation(Vec3::new(0.0, 0.0, depth)));
        self.app.tick(0.0);
        let mut scene = self.app.world.resource::<ExtractedScene>().clone();
        assert_eq!(scene.active_camera, Some(self.camera));
        scene.camera.proj.y_axis.y = 1.0;
        scene.camera.proj.x_axis.x = 1.0 / aspect;
        scene.dir_light = Some(ExtractedDirLight { source: None, cast_shadows: true, direction: Vec3::new(-0.4, -0.8, -0.4).normalize(), color: Vec3::ONE, intensity: 3.0, ..Default::default() });
        scene
    }

    fn capture(&mut self, scene: &ExtractedScene, target: FrameDebugTarget, size: [u32; 2]) -> FrozenFrameSession {
        self.renderer.capture_frame_debug(FrameDebugCaptureInput { scene, target, size, ..capture_input(scene, CanvasDraw::default()) }, None).unwrap()
    }

    fn ordinary(&mut self, scene: &ExtractedScene, viewport: FrameDebugTarget, size: [u32; 2]) -> (me_gpu::OffscreenCaptureTarget, LodFrameDrawEvidence) {
        let target = me_gpu::OffscreenCaptureTarget::try_new(&self.gpu, size[0], size[1]).unwrap();
        let frame = FrameTarget { color: &target.view, depth: None, size, format: target.format };
        let (_, evidence) = self.renderer.render_frame_with_draw_evidence(scene, frame, CanvasDraw::default(), viewport, viewport.lighting_preview(), None);
        (target, evidence)
    }

    fn assert_pass(&self, report: &FrameCaptureReport, label: &str, level: Option<usize>) -> Option<u32> {
        let pass = report.passes.iter().find(|pass| pass.pass_label == label).unwrap_or_else(|| panic!("missing pass {label}"));
        let [begin, end] = [pass.event_range.0, pass.event_range.1].map(|value| value as usize);
        let draws: Vec<_> = report.events[begin..end].iter().filter(|event| event.lod_triangles() != 0).collect();
        assert_eq!(draws.len(), usize::from(level.is_some()), "LOD draws in {label}");
        let triangles = level.map_or(0, |level| TRIANGLES[level]);
        assert_eq!(report.lod_triangles_in_pass(pass.pass_index), triangles, "triangles in {label}");
        assert!(report.lod_view.as_ref().unwrap().pass_triangles.contains(&LodPassEvidence { pass_index: pass.pass_index, triangles }));
        let level = level?;
        let event = draws[0];
        assert_eq!(event.pass_index, pass.pass_index);
        assert_eq!(event.submit_index, pass.submit_index);
        let source = event.lod_source.unwrap();
        let selection = &report.lod_view.as_ref().unwrap().selections[0];
        assert_eq!((source.group_stable_id, source.member_stable_id), (Some(GROUP_ID), MEMBER_IDS[level]));
        assert_eq!((source.requested_level, source.effective_level, source.coverage), (selection.requested_level, level, selection.coverage));
        assert!(matches!(event.source, EventSourceSummary::MeshDraw { mesh_id, entity_bits, .. }
            if mesh_id == self.meshes[level] && entity_bits == self.members[level].to_bits()));
        assert!(matches!(event.kind, FrameEventKind::DrawIndexed { indices: (0, end), instances: (s0, s1), base_vertex: 0 }
            if u64::from(end) == TRIANGLES[level] * 3 && s1 == s0 + 1));
        Some(event.event_id)
    }

    fn assert_counts(&self, report: &FrameCaptureReport, forward: Option<usize>, shadow: Option<usize>) {
        assert_contiguous(report);
        self.assert_pass(report, "forward_pbr_pass", forward);
        self.assert_pass(report, "shadow_csm_pass", shadow);
        assert!(report.events.iter().filter(|event| event.stage_tag == "post_fullscreen")
            .all(|event| event.lod_source.is_none() && event.lod_triangles() == 0));
    }
}

fn assert_selection(report: &FrameCaptureReport, requested: Option<usize>, effective: Option<usize>, coverage: f64, status: &str, visible: Option<bool>) {
    let [selection] = report.lod_view.as_ref().unwrap().selections.as_slice() else { panic!("expected one LOD selection"); };
    assert_eq!(selection.group_stable_id, Some(GROUP_ID));
    assert_eq!((selection.requested_level, selection.effective_level, selection.status.as_str()), (requested, effective, status));
    assert!((selection.coverage.unwrap() - coverage).abs() <= 1e-6);
    if let Some(visible) = visible { assert_eq!(selection.color_visible, Some(visible)); }
    if effective.is_none() { assert!(report.events.iter().all(|event| event.lod_source.is_none())); }
}

fn orthographic(mut scene: ExtractedScene, half_height: f32) -> ExtractedScene {
    scene.active_camera = None;
    scene.camera.projection = CameraProjection::Orthographic;
    scene.camera.proj = glam::camera::rh::proj::directx::orthographic(-half_height, half_height, -half_height, half_height, 0.1, 100.0);
    scene
}

#[test]
fn frame_debug_lod_ld01_same_frame_target_isolation() {
    let mut f = Fixture::new();
    let game = f.game(3.0, 4.0 / 3.0);
    let scene = orthographic(game.clone(), 8.0);
    for [(view, target, level), (other_view, other_target, other_level)] in [
        [(&game, FrameDebugTarget::GameView, 1), (&scene, FrameDebugTarget::SceneView, 2)],
        [(&scene, FrameDebugTarget::SceneView, 2), (&game, FrameDebugTarget::GameView, 1)],
    ] {
        let (_, ordinary) = f.ordinary(view, target, SIZE);
        let (_, other_ordinary) = f.ordinary(other_view, other_target, SIZE);
        let frozen = f.capture(view, target, SIZE);
        let other = f.capture(other_view, other_target, SIZE);
        assert_eq!(ordinary, LodFrameDrawEvidence::from_frozen(frozen.report()));
        assert_eq!(other_ordinary, LodFrameDrawEvidence::from_frozen(other.report()));
        assert_eq!(frozen.report().target_viewport, target);
        assert_eq!(other.report().target_viewport, other_target);
        f.assert_counts(frozen.report(), Some(level), Some(level));
        f.assert_counts(other.report(), Some(other_level), Some(other_level));
        for report in [frozen.report(), other.report()] {
            let view = report.lod_view.as_ref().unwrap();
            if report.target_viewport == FrameDebugTarget::GameView {
                assert_eq!((view.camera_entity_bits, view.projection), (Some(f.camera.to_bits()), CameraProjection::Perspective));
                assert_selection(report, Some(1), Some(1), 1.0 / 3.0, "Selected", Some(true));
            } else {
                assert_eq!((view.camera_entity_bits, view.projection), (None, CameraProjection::Orthographic));
                assert_selection(report, Some(2), Some(2), 0.125, "Selected", Some(true));
            }
        }
    }
    let screen_entity = f.app.world.spawn_empty().id();
    let screen_camera = Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 2.0, ..Default::default() };
    let screen_pose = WorldTransform { matrix: Mat4::from_translation(Vec3::Z * 3.0).to_cols_array() };
    let candidate = crate::ScreenCameraCandidate2D { entity: screen_entity, stable_id: Some(2001), hierarchy_order: 0, hierarchy_active: true,
        target: crate::ScreenCameraTarget2D::Screen, camera: Some(&screen_camera), transform: Some(&screen_pose), follow: None, held_polygon_center: None, stack: None };
    let plan = f.renderer.plan_camera_stack_2d(&game, &[candidate], SIZE, false);
    assert_eq!(plan.mode(), CameraStackMode2D::Single);
    let input = CameraStackDrawInput2D { scene: &game, plan: &plan, entity_layers: &HashMap::new(), canvas: CameraStackCanvas2D::default() };
    let target = me_gpu::OffscreenCaptureTarget::try_new(&f.gpu, SIZE[0], SIZE[1]).unwrap();
    let (_, ordinary) = f.renderer.render_camera_stack_2d_with_draw_evidence(input,
        FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format }, None).unwrap();
    let frozen = f.renderer.capture_camera_stack_2d(input, FORMAT).unwrap();
    let report = frozen.report();
    assert_eq!(ordinary, LodFrameDrawEvidence::from_frozen(report));
    assert_eq!(report.lod_view.as_ref().unwrap().camera_entity_bits, Some(screen_entity.to_bits()));
    assert_selection(report, Some(0), Some(0), 0.5, "Selected", Some(true));
    f.assert_counts(report, Some(0), Some(0));
}

#[test]
fn frame_debug_lod_ld02_perspective_boundaries() {
    let mut f = Fixture::new();
    for (depth, level) in [(1.99, Some(0)), (2.0, Some(0)), (2.01, Some(1)), (3.99, Some(1)), (4.0, Some(1)),
        (4.01, Some(2)), (15.99, Some(2)), (16.0, Some(2)), (16.01, None)] {
        let scene = f.game(depth, 4.0 / 3.0);
        let frozen = f.capture(&scene, FrameDebugTarget::GameView, SIZE);
        f.assert_counts(frozen.report(), level, level);
        assert_selection(frozen.report(), level, level, 1.0 / f64::from(depth), if level.is_some() { "Selected" } else { "CulledByThreshold" }, None);
    }
}

#[test]
fn frame_debug_lod_ld03_orthographic_and_mirrored_transform() {
    let mut f = Fixture::new();
    let game = f.game(3.0, 4.0 / 3.0);
    for (half_height, level) in [(2.0, Some(0)), (2.01, Some(1)), (4.0, Some(1)), (4.01, Some(2)), (16.0, Some(2)), (16.01, None)] {
        let scene = orthographic(game.clone(), half_height);
        let frozen = f.capture(&scene, FrameDebugTarget::SceneView, SIZE);
        f.assert_counts(frozen.report(), level, level);
        assert_selection(frozen.report(), level, level, 1.0 / f64::from(half_height), if level.is_some() { "Selected" } else { "CulledByThreshold" }, None);
    }
    let farther = orthographic(f.game(12.0, 4.0 / 3.0), 4.0);
    let frozen = f.capture(&farther, FrameDebugTarget::SceneView, SIZE);
    f.assert_counts(frozen.report(), Some(1), Some(1));
    f.app.world.get_mut::<LocalTransform>(f.group).unwrap().scale = [-2.0, 1.0, 1.0];
    let mirrored = orthographic(f.game(3.0, 4.0 / 3.0), 4.0);
    let frozen = f.capture(&mirrored, FrameDebugTarget::SceneView, SIZE);
    f.assert_counts(frozen.report(), Some(0), Some(0));
    assert_selection(frozen.report(), Some(0), Some(0), 0.5, "Selected", Some(true));
}

#[test]
fn frame_debug_lod_ld04_resized_color_frustum_keeps_shadow() {
    let mut f = Fixture::new();
    f.app.world.entity_mut(f.group).insert(LocalTransform::from_translation(Vec3::new(6.0, 0.0, 0.0)));
    let receiver = LocalTransform { scale: [2.0, 0.1, 2.0], ..LocalTransform::from_translation(Vec3::new(4.0, -2.0, 0.0)) };
    f.app.world.spawn((SceneRecordId(20), receiver, WorldTransform::IDENTITY, MeshRenderer {
        mesh_id: 0, cast_shadows: ShadowCastingMode::Off, receive_shadows: true, ..Default::default()
    }));
    for (size, aspect, forward) in [([800, 400], 2.0, Some(1)), ([400, 400], 1.0, None), ([800, 400], 2.0, Some(1))] {
        let scene = f.game(4.0, aspect);
        let (_, ordinary) = f.ordinary(&scene, FrameDebugTarget::GameView, size);
        let frozen = f.capture(&scene, FrameDebugTarget::GameView, size);
        assert_eq!(ordinary, LodFrameDrawEvidence::from_frozen(frozen.report()));
        f.assert_counts(frozen.report(), forward, Some(1));
        assert_selection(frozen.report(), Some(1), Some(1), 0.25, "Selected", Some(forward.is_some()));
        let forward_pass = ordinary.passes.iter().find(|pass| pass.kind == GeometryPassKind::Forward).unwrap();
        let shadow_pass = ordinary.passes.iter().find(|pass| pass.kind == (GeometryPassKind::DirectionalShadow { cascade: 0 })).unwrap();
        assert_eq!(forward_pass.lod_triangles_for(GROUP_ID), if forward.is_some() { 48 } else { 0 });
        assert_eq!(shadow_pass.lod_triangles_for(GROUP_ID), 48);
        let independent = forward_pass.draws.iter().find(|draw| draw.lod.is_none()).unwrap();
        let source = independent.source.unwrap();
        assert_eq!((source.renderer_stable_id, independent.indices, independent.triangles()), (Some(20), (0, 36), 12));
        let caster = shadow_pass.draws.iter().find(|draw| draw.lod.is_some()).unwrap();
        let expected = if forward.is_some() { GeometryColorDecision::Eligible } else { GeometryColorDecision::OutsideFrustum };
        assert_eq!(caster.source.unwrap().color_decision, expected);
    }
    let scene = f.game(4.0, 1.0);
    let target = me_gpu::OffscreenCaptureTarget::try_new(&f.gpu, 1, 1).unwrap();
    let (_, suspended) = f.renderer.render_frame_with_draw_evidence(&scene,
        FrameTarget { color: &target.view, depth: None, size: [0, 400], format: target.format }, CanvasDraw::default(),
        FrameDebugTarget::GameView, Lighting2DPreview::Enabled, None);
    assert!(suspended.passes.is_empty() && suspended.camera.is_none());
    let input = FrameDebugCaptureInput { size: [0, 400], ..capture_input(&scene, CanvasDraw::default()) };
    assert!(matches!(f.renderer.capture_frame_debug(input, None), Err(FrameDebugError::TargetViewportUnavailable([0, 400]))));
}

#[test]
fn frame_debug_lod_ld05_unavailable_selection_and_recovery() {
    let mut f = Fixture::new();
    for (unavailable, disabled, level) in [(false, [false, false], Some(1)), (true, [false, false], Some(2)),
        (true, [false, true], Some(0)), (true, [true, true], None), (false, [true, true], Some(1))] {
        f.app.world.get_mut::<MeshRenderer>(f.members[1]).unwrap().mesh_id = if unavailable { u32::MAX - 1 } else { f.meshes[1] };
        f.app.world.get_mut::<MeshRenderer>(f.members[0]).unwrap().enabled = !disabled[0];
        f.app.world.get_mut::<MeshRenderer>(f.members[2]).unwrap().enabled = !disabled[1];
        let scene = f.game(3.0, 4.0 / 3.0);
        let frozen = f.capture(&scene, FrameDebugTarget::GameView, SIZE);
        f.assert_counts(frozen.report(), level, level);
        let status = match level { Some(1) => "Selected", Some(_) => "Fallback", None => "NoUsableLevels" };
        assert_selection(frozen.report(), Some(1), level, 1.0 / 3.0, status, None);
        let issues = &frozen.report().lod_view.as_ref().unwrap().selections[0].unavailable_levels;
        assert_eq!(issues.iter().any(|entry| entry.level == 1 && entry.member_issues.iter().any(|(id, reason)|
            *id == MEMBER_IDS[1] && reason == "MeshUnavailable")), unavailable);
    }
    let scene = f.game(16.01, 4.0 / 3.0);
    let frozen = f.capture(&scene, FrameDebugTarget::GameView, SIZE);
    f.assert_counts(frozen.report(), None, None);
    assert_selection(frozen.report(), None, None, 1.0 / f64::from(16.01_f32), "CulledByThreshold", None);
}

#[test]
fn frame_debug_lod_ld06_pass_modes_and_frozen_replay() {
    let mut f = Fixture::new();
    for (mode, forward, shadow) in [(ShadowCastingMode::Off, Some(1), None), (ShadowCastingMode::On, Some(1), Some(1)),
        (ShadowCastingMode::TwoSided, Some(1), Some(1)), (ShadowCastingMode::ShadowsOnly, None, Some(1))] {
        f.app.world.get_mut::<MeshRenderer>(f.members[1]).unwrap().cast_shadows = mode;
        let mut scene = f.game(3.0, 4.0 / 3.0);
        scene.pipeline.additional_light_shadows = true;
        scene.point_lights = vec![ExtractedPointLight { position: Vec3::new(0.0, 3.0, 0.0), range: 16.0, color: Vec3::ONE, intensity: 8.0 }];
        let (_, ordinary) = f.ordinary(&scene, FrameDebugTarget::GameView, SIZE);
        let frozen = f.capture(&scene, FrameDebugTarget::GameView, SIZE);
        let report = frozen.report();
        assert_eq!(ordinary, LodFrameDrawEvidence::from_frozen(report));
        f.assert_counts(report, forward, shadow);
        let local = f.assert_pass(report, "shadow_local_pass[0]", shadow);
        let local_pass = ordinary.passes.iter().find(|pass| pass.kind == (GeometryPassKind::LocalShadow { slot: 0 })).unwrap();
        assert_eq!(local_pass.lod_triangles_for(GROUP_ID), if shadow.is_some() { 48 } else { 0 });
        if mode == ShadowCastingMode::ShadowsOnly {
            assert_eq!(local_pass.draws[0].source.unwrap().color_decision, GeometryColorDecision::ShadowsOnly);
        }
        if mode == ShadowCastingMode::TwoSided {
            let [draw] = local_pass.draws.as_slice() else { panic!("expected one local shadow Draw"); };
            let source = draw.source.unwrap();
            assert_eq!((draw.indices, draw.base_vertex, draw.triangles()), ((0, 144), 0, 48));
            assert_eq!((draw.pipeline.as_str(), draw.cull_mode.as_deref()), ("me-render-point-shadow-2s-pipe", None));
            assert_eq!((source.renderer_stable_id, source.cast_shadows), (Some(MEMBER_IDS[1]), 2));
            assert_eq!(source.mesh_identity, draw.lod.unwrap().mesh_identity);
            let index_hash: String = source.index_sha256.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(index_hash, "a1d5762fb818bc296b7e2c5eac684fc5e50e7d62e7d2db0de21a31dfad94e9e5");
            let sun = f.assert_pass(report, "shadow_csm_pass", shadow).unwrap();
            for (step, pipeline) in [(sun, "me-render-shadow-2s-pipe"), (local.unwrap(), "me-render-point-shadow-2s-pipe")] {
                let event = &report.events[step as usize];
                assert_eq!(event.pipeline_label, pipeline);
                assert_eq!(event.state.cull_mode, None);
            }
        }
    }
    f.app.world.get_mut::<MeshRenderer>(f.members[1]).unwrap().cast_shadows = ShadowCastingMode::On;
    let scene = f.game(3.0, 4.0 / 3.0);
    let (live, _) = f.renderer.render_headless_capture_with_draws(&scene, SIZE[0], SIZE[1], CanvasDraw::default()).unwrap();
    let (traced, ordinary) = f.ordinary(&scene, FrameDebugTarget::GameView, SIZE);
    assert_eq!(max_diff(&live, &traced.readback_rgba8(&f.gpu).unwrap()), 0);
    let mut frozen = f.capture(&scene, FrameDebugTarget::GameView, SIZE);
    let shadow = f.assert_pass(frozen.report(), "shadow_csm_pass", Some(1)).unwrap();
    let forward = f.assert_pass(frozen.report(), "forward_pbr_pass", Some(1)).unwrap();
    assert!(shadow < forward);
    let sources = [shadow, forward].map(|step| frozen.report().events[step as usize].lod_source.unwrap());
    assert_eq!(sources[0], sources[1]);
    let decoded: FrameCaptureReport = ron::from_str(&ron::to_string(frozen.report()).unwrap()).unwrap();
    assert_eq!(decoded.lod_view, frozen.report().lod_view);
    assert_eq!(decoded.events[forward as usize].lod_source, Some(sources[0]));
    assert_eq!(ordinary, LodFrameDrawEvidence::from_frozen(&decoded));
    let encoded = ron::to_string(&ordinary).unwrap();
    assert_eq!(ron::from_str::<LodFrameDrawEvidence>(&encoded).unwrap(), ordinary);
    let mut legacy_report = decoded.clone();
    legacy_report.geometry_camera = None;
    for event in &mut legacy_report.events { event.geometry_source = None; }
    let legacy_report: FrameCaptureReport = ron::from_str(&ron::to_string(&legacy_report).unwrap()).unwrap();
    let legacy = LodFrameDrawEvidence::from_frozen(&legacy_report);
    assert!(legacy.camera.is_none());
    assert!(legacy.passes.iter().flat_map(|pass| &pass.draws).all(|draw| draw.source.is_none() && draw.lod.is_some()));
    let mut ranged = decoded.events[forward as usize].clone();
    ranged.kind = FrameEventKind::DrawIndexed { indices: (17, 24), base_vertex: 9, instances: (4, 7) };
    assert_eq!(ranged.lod_triangles(), 6);
    let other = orthographic(f.game(2.0, 4.0 / 3.0), 2.0);
    let other = f.capture(&other, FrameDebugTarget::SceneView, SIZE);
    f.assert_counts(other.report(), Some(0), Some(0));
    let other_source = other.report().events.iter().find_map(|event| event.lod_source).unwrap();
    assert_ne!(other_source.mesh_identity, sources[0].mesh_identity);
    let preview = f.renderer.replay_frame_debug(&mut frozen, None, shadow, Default::default()).unwrap();
    assert_eq!(preview.attachment(), Some(InspectAttachmentKind::Depth));
    let preview = f.renderer.replay_frame_debug(&mut frozen, None, forward, Default::default()).unwrap();
    assert_eq!(preview.attachment(), Some(InspectAttachmentKind::Color0));
    let last = frozen.last_step();
    let final_rgba = f.renderer.replay_frame_debug(&mut frozen, None, last, Default::default()).unwrap().read_rgba8(&f.gpu).unwrap();
    assert_eq!(max_diff(&live, &final_rgba), 0);
    f.assert_counts(frozen.report(), Some(1), Some(1));
    let transparent = &mut f.app.world.get_mut::<MeshRenderer>(f.members[1]).unwrap();
    transparent.transparent = true;
    let transparent = f.game(3.0, 4.0 / 3.0);
    let transparent = f.capture(&transparent, FrameDebugTarget::GameView, SIZE);
    f.assert_counts(transparent.report(), Some(1), None);
    assert!(transparent.report().events.iter().any(|event| event.stage_tag == "pbr_transparent" && event.lod_triangles() == 48));

    let wire = ExtractedScene { debug_mode: DebugViewMode::Wireframe, ..scene };
    let wire = f.capture(&wire, FrameDebugTarget::GameView, SIZE);
    f.assert_counts(wire.report(), None, Some(1));
    assert!(wire.report().events.iter().any(|event| event.stage_tag == "wireframe" && event.lod_source.is_some() && event.lod_triangles() == 0));
    let wire_evidence = LodFrameDrawEvidence::from_frozen(wire.report());
    assert!(wire_evidence.passes.iter().find(|pass| pass.kind == GeometryPassKind::Forward).unwrap().draws.is_empty());

    let scene = orthographic(f.game(3.0, 4.0 / 3.0), 8.0);
    let forced = crate::LodScenePreviewOverride::Level { group: f.group, level: 0 };
    let plan = f.renderer.build_lod_view_plan(&scene, SIZE, Some(forced));
    let input = || FrameDebugCaptureInput { target: FrameDebugTarget::SceneView, ..capture_input(&scene, CanvasDraw::default()) };
    let lighting = FrameDebugTarget::SceneView.lighting_preview();
    let resized = FrameDebugCaptureInput { size: [32, 24], ..input() };
    assert!(matches!(f.renderer.capture_frame_debug_with_lod_plan(resized, None, lighting, plan.clone()), Err(FrameDebugError::LodPlanTargetMismatch)));
    let wrong_target = FrameDebugCaptureInput { target: FrameDebugTarget::GameView, ..input() };
    assert!(matches!(f.renderer.capture_frame_debug_with_lod_plan(wrong_target, None, lighting, plan.clone()), Err(FrameDebugError::LodPlanTargetMismatch)));
    let forced = f.renderer.capture_frame_debug_with_lod_plan(input(), None, lighting, plan.clone()).unwrap();
    f.assert_counts(forced.report(), Some(0), Some(0));
    f.renderer.clear_custom_assets();
    assert!(matches!(f.renderer.capture_frame_debug_with_lod_plan(input(), None, lighting, plan), Err(FrameDebugError::ResourcesChanged)));
    assert!(matches!(f.renderer.replay_frame_debug(&mut frozen, None, last, Default::default()), Err(FrameDebugError::ResourcesChanged)));
}
