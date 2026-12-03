use super::*;
use crate::state::EditorState;
use me_base::Vec3;
use me_ecs::{LocalTransform, SceneRecordId, WorldTransform};
use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, CameraStack2D, CameraStackMode2D};
use me_scene::{SceneName, capture_scene_document};
use me_vfx::{ParticleBurst, ParticleRuntime3D, ParticleSystem3D};

#[test]
fn game_particle_3d_capture_and_debugger_share_the_play_frame() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 128, 80);
    let mut compositor = EditorCompositor::new(gpu, target.format);
    let mut app = crate::build_editor_shell_app(true);
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/particles-3d").canonicalize().unwrap();
    let mut state = EditorState::for_project(project.clone(), project.join("assets"));
    app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    let camera = Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor, orthographic_size: 2.0, ..Default::default() };
    app.world.spawn((camera, CameraStack2D::default(), SceneRecordId(1), SceneName("Base".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY));
    let emitter = ParticleSystem3D { rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }], start_speed: [0.0; 2],
        start_size: [1.0; 2], sprite_path: "assets/particle-3d-capture-nonexistent.png".into(), ..Default::default() };
    app.world.spawn((emitter, SceneRecordId(2), SceneName("Emitter".into()), LocalTransform::from_translation(Vec3::NEG_Z * 3.0), WorldTransform::IDENTITY));
    app.tick_edit_only();
    let authored = capture_scene_document(&mut app.world, "Game particle fixture");
    let slot = me_ui::UiRect { width: 128.0, height: 80.0, ..Default::default() };

    let (edit, cameras) = compositor.capture_game_with_particles_3d(&mut app, &mut state, slot).unwrap();
    assert_eq!(cameras.len(), 1);
    assert_eq!(cameras[0].submitted_quads, 0);
    assert_eq!(compositor.canvas.game_screen.as_ref().unwrap().plan.mode(), CameraStackMode2D::Stacked);

    state.enter_play_mode(&mut app);
    assert!(state.is_playing);
    let (f0, cameras) = compositor.capture_game_with_particles_3d(&mut app, &mut state, slot).unwrap();
    assert_eq!(cameras[0].submitted_quads, 0);
    assert_eq!(f0, edit);
    state.step_play_frame(&mut app);
    let (f1, cameras) = compositor.capture_game_with_particles_3d(&mut app, &mut state, slot).unwrap();
    assert_eq!(compositor.canvas.game_screen.as_ref().unwrap().plan.mode(), CameraStackMode2D::Single);
    assert_eq!(cameras[0].submitted_quads, 1);
    assert_eq!(me_scene::scene_record_id(&app.world, cameras[0].entity), Some(1));
    assert_ne!(f1.get_pixel(64, 40), f0.get_pixel(64, 40));
    let debug = compositor.freeze_game_capture(&mut app, &mut state, slot).unwrap();
    assert_eq!(debug.report().events.iter().filter(|event| event.stage_tag == "particle_3d").count(), 1);

    state.exit_play_mode(&mut app);
    assert!(!app.world.contains_resource::<ParticleRuntime3D>());
    assert_eq!(capture_scene_document(&mut app.world, "Game particle fixture"), authored);
    let (stopped, cameras) = compositor.capture_game_with_particles_3d(&mut app, &mut state, slot).unwrap();
    assert_eq!(cameras[0].submitted_quads, 0);
    assert_eq!(stopped, edit);
    assert_eq!(compositor.canvas.game_screen.as_ref().unwrap().plan.mode(), CameraStackMode2D::Stacked);
}
