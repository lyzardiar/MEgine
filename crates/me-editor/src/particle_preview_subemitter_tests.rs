//! Offscreen SE-06 coverage for the Scene preview and the independent Play session.

use super::*;
use crate::compositor::EditorCompositor;
use me_ecs::SceneRecordId;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::RenderPipelineAsset;
use me_scene::{SceneName, SceneOp, TransactionBatch, TransactionLog};
use me_ui::paint::{PaintOutput, ViewportSlotRect};
use me_vfx::{ParticleMotionSample2D, ParticleRuntime2D, ParticleSubEmitterSlot2D, ParticleSubEmitterStep2D, ParticleSubEmitterTarget2D, ParticleSubEmitters2D};

const PARENT: u64 = 10;
const CHILD: u64 = 42;
const WALL: u64 = 90;

fn entity(app: &App, record: u64) -> Entity {
    app.world.try_query::<(Entity, &SceneRecordId)>().unwrap().iter(&app.world).find(|(_, id)| id.0 == record).unwrap().0
}

fn fixture() -> (EditorState, App, Instant) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    state.auto_convert_legacy_scenes_on_load = false;
    let mut app = crate::build_editor_app(true);
    state.open_scene_document(&root.join("assets/particles-2d-subemitters/scenes/Lethal.mscene.ron"), &mut app).unwrap();
    state.scene_is_2d = true;
    state.game_maximize_on_play = false;
    state.show_grid = false;
    state.show_gizmos = false;
    state.dock.maximized = Some(me_ui::DockTab::new("scene_view", "Scene", false));
    let parent = entity(&app, PARENT);
    let child = entity(&app, CHILD);
    let dt = app.world.resource::<Time>().fixed_step_seconds();
    app.world.get_mut::<ParticleSystem2D>(parent).unwrap().bursts.push(ParticleBurst { time_seconds: dt, count: 1 });
    let mut config = app.world.get_mut::<ParticleSystem2D>(child).unwrap();
    config.lifetime = [3.0 * dt; 2];
    config.order_in_layer = 2;
    app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    state.select_entity(Some(parent), &app);
    let now = Instant::now();
    sync(&mut state, &mut app, now);
    (state, app, now)
}

fn click_control(state: &mut EditorState, app: &mut App, name: &str) {
    click(&mut EditorInputController::default(), &pane(state, app, 600.0), state, app, name);
}

fn scrub(state: &mut EditorState, app: &mut App, now: Instant, frame: u32) {
    click_control(state, app, input::Control::Frame.id());
    let value = frame.to_string();
    let code = match frame { 1 => KeyCode::Digit1, 2 => KeyCode::Digit2, _ => unreachable!() };
    for (code, text) in [(code, Some(value.as_str())), (KeyCode::Enter, None)] {
        assert!(input::key(state, EditorKeyInput { code: Some(code), pressed: true, repeat: false, text }, [false; 3]));
    }
    for _ in 0..16 {
        sync(state, app, now);
        if state.particle_preview.playback() == Playback::Paused && state.particle_preview.frame() == u64::from(frame) { return; }
    }
    panic!("Scene did not scrub to F{frame}");
}

#[derive(Debug, PartialEq)]
struct ChildFrame {
    step: ParticleSubEmitterStep2D,
    seed: u32,
    stats: ParticleStats2D,
    ordinals: Option<[u64; 2]>,
    particles: Vec<ParticleMotionSample2D>,
    quads: Vec<ParticleQuad2D>,
}

fn child_frame(simulation: &ParticleSimulation2D, key: u64) -> ChildFrame {
    ChildFrame { step: simulation.sub_emitter_step(), seed: simulation.actual_seed(key).unwrap(), stats: simulation.stats(key).unwrap(),
        ordinals: simulation.alive_ordinals(key), particles: simulation.motion_samples(key), quads: simulation.quads(key) }
}

fn preview_child(state: &EditorState) -> ChildFrame {
    child_frame(state.particle_preview.completed.as_ref().unwrap().simulation.two_d().unwrap(), 1)
}

fn scene_pixels(compositor: &mut EditorCompositor, target: &OffscreenCaptureTarget, gpu: &GpuDevice, state: &mut EditorState, app: &mut App) -> blake3::Hash {
    let [width, height] = [320, 180];
    let mut paint = PaintOutput::default();
    paint.viewports.push(ViewportSlotRect { view_id: 0, rect: UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 } });
    let (scene, _, _) = compositor.prepare_views(app, state, &paint);
    let (scene, w, h) = scene.unwrap();
    let overlay = crate::overlay_cfg(app, state);
    compositor.render_frame(&[(0, &scene, w, h)], overlay, false, &paint, &target.view, [width, height]);
    blake3::hash(&target.readback_rgba8(gpu).unwrap())
}

fn rename(state: &mut EditorState, app: &mut App, entity: Entity, name: &str) {
    state.commit_tx(app, TransactionBatch { label: name.into(), ops: vec![SceneOp::SetName { entity_bits: entity.to_bits(), name: name.into() }] }).unwrap();
}

fn history(app: &App) -> (Vec<(u64, String)>, Vec<(u64, String)>) {
    let log = app.world.resource::<TransactionLog>();
    (log.undo_labels(), log.redo_labels())
}

#[test]
fn scene_subemitters_offscreen_scrub_and_play_stop_restore() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 320, 180);
    let mut compositor = EditorCompositor::new(gpu.clone(), target.format);
    let (mut state, mut app, now) = fixture();
    let (parent, child) = (entity(&app, PARENT), entity(&app, CHILD));
    rename(&mut state, &mut app, child, "Authored target");
    rename(&mut state, &mut app, child, "Redo target");
    assert_eq!(state.undo(&mut app).as_deref(), Some("Redo target"));
    let edit_history = history(&app);
    assert_eq!((edit_history.0.len(), edit_history.1.len(), state.scene_dirty), (1, 1, true));
    let authored = me_scene::capture_scene_document(&mut app.world, "SE-06");
    sync(&mut state, &mut app, now);

    click_control(&mut state, &mut app, "ParticlePreviewPlay");
    sync(&mut state, &mut app, now);
    let at_f2 = now + Duration::from_millis(34);
    sync(&mut state, &mut app, at_f2);
    click_control(&mut state, &mut app, "ParticlePreviewPlay");
    sync(&mut state, &mut app, at_f2 + Duration::from_secs(30));
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame(), state.particle_preview.seed()), (Playback::Paused, 2, Some(11)));
    let f2 = preview_child(&state);
    assert_eq!((f2.step.step, f2.step.requested, f2.step.born, f2.stats.requested, f2.ordinals, f2.seed), (2, 2, 2, 2, Some([0, 1]), 37));
    assert!(f2.particles.iter().all(|particle| particle.center.abs_diff_eq(me_base::Vec3::new(0.5, 0.0, 0.0), 1e-4)));
    assert_eq!(scene_batches(&state, &app, 0).map(|batch| (batch.entity, batch.config.order_in_layer, batch.quads.len())).collect::<Vec<_>>(), [(parent, 0, 1), (child, 2, 2)]);
    assert_eq!(scene_batches(&state, &app, 2).count(), 0);
    let f2_pixels = scene_pixels(&mut compositor, &target, &gpu, &mut state, &mut app);
    state.hidden_entities.insert(child.to_bits());
    assert_ne!(scene_pixels(&mut compositor, &target, &gpu, &mut state, &mut app), f2_pixels, "the target must contribute Scene pixels");
    state.hidden_entities.remove(&child.to_bits());

    scrub(&mut state, &mut app, at_f2, 1);
    assert_eq!((preview_child(&state).stats.requested, preview_child(&state).ordinals), (0, None));
    scrub(&mut state, &mut app, at_f2, 2);
    assert_eq!(preview_child(&state), f2);
    assert_eq!(scene_pixels(&mut compositor, &target, &gpu, &mut state, &mut app), f2_pixels);
    click_control(&mut state, &mut app, "ParticlePreviewRestart");
    let restarted = preview_child(&state);
    assert_eq!((state.particle_preview.frame(), restarted.step.step, restarted.stats.requested, restarted.seed), (0, 0, 0, 37));
    for _ in 0..3 { click_control(&mut state, &mut app, "ParticlePreviewStep"); }
    let f3 = preview_child(&state);
    let f3_pixels = scene_pixels(&mut compositor, &target, &gpu, &mut state, &mut app);
    assert_eq!((f3.step.step, f3.step.born, f3.stats.requested, f3.ordinals), (3, 2, 4, Some([0, 3])));
    assert_ne!(f3_pixels, f2_pixels);
    scrub(&mut state, &mut app, at_f2, 2);

    state.enter_play_mode(&mut app);
    assert_eq!(state.particle_preview.playback(), Playback::Suspended);
    assert_eq!(scene_batches(&state, &app, 0).count(), 0);
    let runtime = |app: &App| child_frame(app.world.resource::<ParticleRuntime2D>().simulation(), child.to_bits());
    assert_eq!((runtime(&app).step.step, runtime(&app).stats.requested, runtime(&app).ordinals), (0, 0, None));
    for _ in 0..4 { state.step_play_frame(&mut app); }
    let f4 = runtime(&app);
    assert_eq!((state.play_step_count, f4.step.step, f4.step.born, f4.stats.requested, f4.ordinals), (4, 4, 0, 4, Some([0, 3])));
    rename(&mut state, &mut app, child, "Runtime target");
    let wall = entity(&app, WALL);
    app.world.get_mut::<LocalTransform>(wall).unwrap().translation[0] += 4.0;
    state.scene_dirty = false;
    state.exit_play_mode(&mut app);
    assert_ne!(entity(&app, CHILD), child);
    assert_eq!(app.world.get::<SceneName>(entity(&app, CHILD)).unwrap().0, "Authored target");
    assert!(!app.world.contains_resource::<ParticleRuntime2D>());
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame(), state.particle_preview.seed()), (Playback::Paused, 2, Some(11)));
    assert_eq!(preview_child(&state), f2);
    assert_eq!(scene_pixels(&mut compositor, &target, &gpu, &mut state, &mut app), f2_pixels);
    assert_eq!((history(&app), state.scene_dirty), (edit_history, true));
    assert!(me_scene::capture_scene_document(&mut app.world, "SE-06") == authored);
    click_control(&mut state, &mut app, "ParticlePreviewStep");
    assert_eq!(preview_child(&state), f3);
    assert_eq!(scene_pixels(&mut compositor, &target, &gpu, &mut state, &mut app), f3_pixels);
    assert_eq!(state.redo(&mut app).as_deref(), Some("Redo target"));
    assert_eq!(app.world.get::<SceneName>(entity(&app, CHILD)).unwrap().0, "Redo target");
}

#[test]
fn scene_subemitters_actual_seeds_and_target_changes_invalidate_scrub() {
    let (mut state, mut app, now) = fixture();
    let (parent, child) = (entity(&app, PARENT), entity(&app, CHILD));
    app.world.get_mut::<ParticleSystem2D>(parent).unwrap().seed = ParticleSeed::RandomOnPlay;
    app.world.get_mut::<ParticleSystem2D>(child).unwrap().seed = ParticleSeed::RandomOnPlay;
    let other = app.world.spawn((SceneRecordId(43), SceneName("Target42".into()), LocalTransform::default(), WorldTransform::IDENTITY,
        ParticleSystem2D { trigger_only: true, seed: ParticleSeed::RandomOnPlay, ..Default::default() })).id();
    app.world.get_mut::<ParticleSystem2D>(parent).unwrap().sub_emitters.on_lifetime_end = Some(ParticleSubEmitterSlot2D::new(ParticleSubEmitterTarget2D::Entity(43)));
    sync(&mut state, &mut app, now);
    let mut seeds = [11, 37, 77].into_iter();
    state.particle_preview.step(|| seeds.next().unwrap());
    assert_eq!(seeds.len(), 0);
    state.particle_preview.step(no_seed);
    let f2 = preview_child(&state);
    assert_eq!((state.particle_preview.seed(), f2.seed), (Some(11), 37));
    assert_eq!(state.particle_preview.completed.as_ref().unwrap().simulation.two_d().unwrap().actual_seed(2), Some(77));
    scrub(&mut state, &mut app, now, 1);
    scrub(&mut state, &mut app, now, 2);
    assert_eq!(preview_child(&state), f2);
    state.particle_preview.restart();
    assert_eq!(preview_child(&state).seed, 37);
    assert_eq!(state.particle_preview.completed.as_ref().unwrap().simulation.two_d().unwrap().actual_seed(2), Some(77));

    for change in ["config", "pose", "identity"] {
        state.particle_preview.seek(2, || 7);
        let mut late = state.particle_preview.replay.take().unwrap();
        late.simulated = late.target;
        match change {
            "config" => app.world.get_mut::<ParticleSystem2D>(child).unwrap().seed = ParticleSeed::Fixed(54),
            "pose" => app.world.get_mut::<WorldTransform>(child).unwrap().matrix[12] += 1.0,
            _ => { app.world.entity_mut(child).remove::<SceneRecordId>(); }
        }
        sync(&mut state, &mut app, now);
        state.particle_preview.publish_replay(late);
        assert_eq!((state.particle_preview.playback(), state.particle_preview.frame()), (Playback::Ready, 0), "{change}");
    }
    state.particle_preview.step(|| 7);
    state.particle_preview.step(no_seed);
    let sim = state.particle_preview.completed.as_ref().unwrap().simulation.two_d().unwrap();
    assert_eq!(sim.sub_emitter_step().rejected(me_vfx::ParticleSubEmitterRejection2D::SubEmitterTargetMissing), 1);
    assert_eq!(sim.sub_emitter_step().alive, 0);
    app.world.entity_mut(other).insert(SceneRecordId(CHILD));
    app.world.get_mut::<ParticleSystem2D>(parent).unwrap().sub_emitters = ParticleSubEmitters2D {
        on_collision: Some(ParticleSubEmitterSlot2D::new(ParticleSubEmitterTarget2D::Missing(CHILD))), on_lifetime_end: None,
    };
    sync(&mut state, &mut app, now);
    state.particle_preview.step(|| 8);
    state.particle_preview.step(no_seed);
    assert_eq!(preview_child(&state).ordinals, Some([0, 0]));
    assert_eq!(scene_batches(&state, &app, 0).find(|batch| batch.entity == other).unwrap().quads.len(), 1);

    app.world.get_mut::<ParticleSystem2D>(other).unwrap().start_size[0] = f32::NAN;
    sync(&mut state, &mut app, now);
    state.particle_preview.step(|| 9);
    sync(&mut state, &mut app, now);
    assert_eq!(state.particle_preview.frame(), 1);
    state.particle_preview.step(no_seed);
    let sim = state.particle_preview.completed.as_ref().unwrap().simulation.two_d().unwrap();
    assert_eq!(sim.sub_emitter_step().rejected(me_vfx::ParticleSubEmitterRejection2D::SubEmitterTargetIneligible), 1);
}

#[test]
fn scene_subemitters_capture_child_colliders_and_finish_after_the_child_tail() {
    let (mut state, mut app, now) = fixture();
    let (parent, child) = (entity(&app, PARENT), entity(&app, CHILD));
    let dt = app.world.resource::<Time>().fixed_step_seconds();
    let collision = {
        let mut config = app.world.get_mut::<ParticleSystem2D>(parent).unwrap();
        config.bursts.truncate(1);
        config.duration = dt;
        config.lifetime = [dt; 2];
        let collision = config.collision;
        config.collision.enabled = false;
        collision
    };
    let mut config = app.world.get_mut::<ParticleSystem2D>(child).unwrap();
    config.direction_degrees = [0.0; 2];
    config.start_speed = [60.0; 2];
    config.collision = collision;
    config.collision.lifetime_loss = 0.0;
    sync(&mut state, &mut app, now);
    let preview = &mut state.particle_preview;
    preview.step(no_seed);
    preview.step(no_seed);
    let sim = preview.completed.as_ref().unwrap().simulation.two_d().unwrap();
    assert!(!sim.is_playing(scene::EMITTER));
    assert_eq!((preview.playback(), sim.sub_emitter_step().alive), (Playback::Paused, 1));
    preview.step(no_seed);
    assert_eq!(preview_child(&state).stats.collision.step_collided_hits, 1);
    state.particle_preview.step(no_seed);
    state.particle_preview.step(no_seed);
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame(), preview_child(&state).step.alive), (Playback::Finished, 5, 0));
}
