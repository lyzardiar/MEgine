use super::*;
use crate::{compositor::{EditorCompositor, ViewportOverlayConfig}, tool_state::frame_debugger_actions::Target};
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity, SceneRecordId, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{ExtractedCamera, ExtractedScene, LodMemberRef, MeshRenderer};
use me_render::frame_debugger::{EventSourceSummary, FrameDebugTarget, LodScenePreviewEvidence};
use me_ui::{PaintOutput, UiRect, ViewportSlotRect};

#[test]
fn lod_viewport_scene_preview_and_frozen_report_share_selection() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() }).unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, 800, 400);
    let mut compositor = EditorCompositor::new(gpu, output.format);
    let mut app = me_app::App::new();
    app.add_plugin(me_app::CorePlugin).add_plugin(me_render::RenderPlugin);
    app.world.insert_resource(me_scene::TransactionLog::default());
    let group = app.world.spawn((SceneRecordId(1000), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let camera = app.world.spawn_empty().id();
    let mut authored = LodGroup { local_diameter: 2.0, ..Default::default() };
    for (level, triangle_count) in [120, 48, 12].into_iter().enumerate() {
        let stable_id = 1001 + level as u64;
        let mesh_id = if level == 0 { u32::MAX } else {
            let mut mesh = me_render::create_cube_mesh(0.3);
            mesh.indices = mesh.indices.repeat(triangle_count / 12);
            compositor.scene_renderer.upload_named_mesh(format!("LOD{level}"), None, &mesh).unwrap()
        };
        let entity = app.world.spawn((SceneRecordId(stable_id), ParentEntity(group), LocalTransform::IDENTITY, WorldTransform::IDENTITY,
            MeshRenderer { mesh_id, ..Default::default() })).id();
        authored.levels[level].members.push(LodMemberRef::Resolved { entity, stable_id });
    }
    app.world.entity_mut(group).insert(authored.clone());
    app.tick(0.0);
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    scene.active_camera = None;
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::Z * 3.0, Vec3::NEG_Z, Vec3::Y, 8.0, 1.0);
    let mut game = scene.clone();
    game.active_camera = Some(camera);
    game.camera = ExtractedCamera::from_pose_perspective(Vec3::Z * 3.0, Vec3::NEG_Z, Vec3::Y, 90.0, 1.0, 0.1, 100.0);
    let mut state = EditorState::default();
    state.selected = Some(group);
    let overlay = ViewportOverlayConfig { show_grid: false, show_gizmos: false, ..Default::default() };
    let paint = PaintOutput { viewports: LOD_VIEW_IDS.into_iter().enumerate().map(|(i, view_id)| ViewportSlotRect {
        view_id, rect: UiRect { x: i as f32 * 400.0, y: 0.0, width: 400.0, height: 400.0 },
    }).collect(), ..Default::default() };
    let frame = |compositor: &mut EditorCompositor, state: &mut EditorState, width| {
        compositor.render_frame_with_debugger(&[(0, &scene, width, 400), (2, &game, 400, 400)], overlay.clone(), state, &paint, &output.view, [800, 400]);
    };
    let levels = |state: &EditorState, view_id| {
        let selected = state.lod_view_selection(view_id, group).unwrap();
        (selected.requested_level, selected.effective_level)
    };
    frame(&mut compositor, &mut state, 400);
    assert_eq!(levels(&state, 0), (Some(2), Some(2)));
    assert_eq!(levels(&state, 2), (Some(1), Some(1)));
    assert!(state.set_lod_scene_preview(&app, group, LodScenePreviewMode::Level(0)));
    assert_eq!(state.lod_scene_preview(group), LodScenePreviewMode::Level(0));
    frame(&mut compositor, &mut state, 400);
    let live = state.lod_view_selection(0, group).unwrap().clone();
    assert_eq!((live.requested_level, live.effective_level, live.status), (Some(0), Some(1), LodSelectionStatus::Fallback));
    assert!(status_lines(&live, false).iter().any(|row| row == "LOD0 mesh unavailable · ID 1001"));
    state.tools.frame_dbg.target = Target::Scene;
    state.arm_frame_debugger();
    frame(&mut compositor, &mut state, 400);
    let capture = state.tools.frame_dbg.session.as_ref().unwrap();
    assert_eq!(capture.lod_plan().unwrap().selection(group), Some(&live));
    let report = capture.shared_report().unwrap();
    assert_eq!(report.target_viewport, FrameDebugTarget::SceneView);
    assert_eq!(report.lod_view.as_ref().unwrap().selections[0].preview, Some(LodScenePreviewEvidence::Level { level: 0 }));
    let forward = report.passes.iter().find(|pass| pass.pass_label == "forward_pbr_pass").unwrap();
    assert_eq!(report.lod_triangles_in_pass(forward.pass_index), 48);
    assert!(report.events.iter().any(|event| matches!(&event.source, EventSourceSummary::FullscreenOrClear { label }
        if label == "LODGroup reference sphere") && event.lod_triangles() == 0));
    assert_eq!(levels(&state, 2), (Some(1), Some(1)));
    state.close_frame_debugger(None);
    assert!(state.set_lod_scene_preview(&app, group, LodScenePreviewMode::Cull));
    frame(&mut compositor, &mut state, 400);
    assert_eq!(levels(&state, 0), (None, None));
    assert_eq!(levels(&state, 2), (Some(1), Some(1)));
    for (playing, paused) in [(true, false), (true, true)] {
        state.is_playing = playing;
        state.is_paused = paused;
        assert!(!state.set_lod_scene_preview(&app, group, LodScenePreviewMode::Level(0)));
        frame(&mut compositor, &mut state, 400);
        assert_eq!(levels(&state, 0), (Some(2), Some(2)));
    }
    state.is_playing = false;
    state.is_paused = false;
    assert!(state.set_lod_scene_preview(&app, group, LodScenePreviewMode::Auto));
    frame(&mut compositor, &mut state, 400);
    assert_eq!(levels(&state, 0), (Some(2), Some(2)));
    frame(&mut compositor, &mut state, 0);
    assert_eq!(state.lod_view_selection(0, group).unwrap().status, LodSelectionStatus::ViewportSuspended);
    assert_eq!(levels(&state, 2), (Some(1), Some(1)));
    assert_eq!(app.world.get::<LodGroup>(group), Some(&authored));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
    assert!(!state.scene_dirty);
}
