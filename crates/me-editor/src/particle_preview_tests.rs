//! Directed CPU, input and layout probes for the Scene preview.

use super::*;
use crate::controls::EditorInputController;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusPanel};
use me_app::{App, Stage, Time};
use me_ecs::{bevy_ecs, LocalTransform, ParentEntity, ResMut, Resource, SceneActive, WorldTransform};
use me_ui::{UiRect, UiTree, WidgetKind};
use me_render::{LightMode2D, particle_2d_assets::ParticleSpriteState};
use me_vfx::{ParticleBurst, ParticleLightMode2D, ParticleShape};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::KeyCode;

#[path = "particle_preview_trails_tests.rs"]
mod trails;
#[path = "particle_preview_subemitter_tests.rs"]
mod subemitters;
#[path = "particle_preview_3d_tests.rs"]
mod three_d;

fn main_emitter(dt: f64) -> ParticleSystem2D {
    ParticleSystem2D {
        duration: 6.0 * dt, looping: false, rate_per_second: 0.5 / dt,
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }, ParticleBurst { time_seconds: 2.0 * dt, count: 3 }],
        max_particles: 3, direction_degrees: [0.0; 2], start_speed: [60.0; 2], lifetime: [4.0 * dt; 2], seed: ParticleSeed::Fixed(7),
        ..Default::default()
    }
}

fn seed_probe(mode: ParticleSeed) -> ParticleSystem2D {
    ParticleSystem2D {
        duration: 1.0 / 60.0, looping: false, rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }],
        shape: ParticleShape::Box { half_extents: [1.0; 2] }, start_speed: [0.0; 2], lifetime: [4.0 / 60.0; 2],
        start_size: [0.2; 2], seed: mode, play_on_awake: false, ..Default::default()
    }
}

fn preview(config: ParticleSystem2D, dt: f64) -> ParticlePreview {
    let mut preview = ParticlePreview::default();
    preview.replace_target(Some(Target {
        entity: Entity::from_raw_u32(1).unwrap(), name: "MainEmitter".into(), config: Config::TwoD(config), pose: Mat4::IDENTITY,
        has_pose: true, dt, active: true, error: None, order: u32::MAX, record_id: None, references: Vec::new(), modules_3d: None,
    }));
    preview
}

fn fixture(config: ParticleSystem2D) -> (EditorState, App, Entity, Instant) {
    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn((me_scene::SceneName("MainEmitter".into()), LocalTransform::default(), WorldTransform::IDENTITY, config)).id();
    let mut state = EditorState::default();
    state.selected = Some(entity);
    state.scene_is_2d = true;
    state.dock.maximized = Some(me_ui::DockTab::new("scene_view", "Scene", false));
    let now = Instant::now();
    sync(&mut state, &mut app, now);
    (state, app, entity, now)
}

fn no_seed() -> u32 { panic!("existing or fixed session should not request a seed") }

fn resolve_seek(preview: &mut ParticlePreview) {
    for _ in 0..1000 {
        if preview.replay.is_none() { return; }
        preview.advance_replay(REPLAY_STEPS_PER_UPDATE);
    }
    panic!("seek did not complete");
}

#[test]
fn fixed_seed_restart_new_random_session_and_finished_step() {
    for seed in [7, 8] {
        let mut preview = preview(seed_probe(ParticleSeed::Fixed(seed)), 1.0 / 60.0);
        preview.step(no_seed);
        let first = preview.quads().to_vec();
        assert_eq!(first[0].ordinal, 0);
        if seed == 7 {
            assert!((first[0].center.x - (-0.6365844)).abs() < 1e-5);
            assert!((first[0].center.y - (-0.5796516)).abs() < 1e-5);
        }
        preview.restart();
        assert_eq!((preview.playback(), preview.frame(), preview.seed()), (Playback::Paused, 0, Some(seed)));
        assert!(preview.quads().is_empty());
        preview.step(no_seed);
        assert_eq!(preview.quads(), first);
    }

    let mut preview = preview(seed_probe(ParticleSeed::RandomOnPlay), 1.0 / 60.0);
    preview.step(|| 7);
    let first = preview.quads().to_vec();
    preview.restart();
    preview.seek(1, no_seed);
    resolve_seek(&mut preview);
    assert_eq!((preview.seed(), preview.quads()), (Some(7), first.as_slice()));
    for _ in 1..5 { preview.step(no_seed); }
    assert_eq!((preview.playback(), preview.frame(), preview.stats().expired), (Playback::Finished, 5, 1));
    preview.step(no_seed);
    assert_eq!((preview.playback(), preview.frame(), preview.stats().expired), (Playback::Finished, 6, 1));
    preview.toggle(|| 8);
    assert_eq!((preview.playback(), preview.seed(), preview.frame()), (Playback::Playing, Some(8), 0));
    preview.toggle(no_seed);
    preview.step(no_seed);
    assert_ne!(preview.quads()[0].center, first[0].center);
}

#[test]
fn pause_holds_and_steps_once_at_60_and_240_hz() {
    for hz in [60.0, 240.0] {
        let dt = 1.0 / hz;
        let mut preview = preview(main_emitter(dt), dt);
        assert_eq!((preview.playback(), preview.frame(), preview.axis_end), (Playback::Ready, 0, 10));
        preview.toggle(no_seed);
        let now = Instant::now();
        preview.update(now, true, 8);
        preview.update(now + Duration::from_secs_f64(dt + 1e-9), true, 8);
        assert_eq!((preview.frame(), preview.stats().alive), (1, 2));
        preview.toggle(no_seed);
        let still = preview.quads().to_vec();
        for i in 1..=10 { preview.update(now + Duration::from_secs(i), true, 8); }
        assert_eq!((preview.frame(), preview.quads()), (1, still.as_slice()));
        preview.step(no_seed);
        assert_eq!((preview.frame(), preview.stats().alive), (2, 3));
        preview.step(no_seed);
        assert_eq!((preview.frame(), preview.stats().alive, preview.stats().dropped_capacity), (3, 3, 3));
    }
}

#[test]
fn seek_publishes_only_latest_request_and_keeps_completed_image() {
    let mut preview = preview(main_emitter(1.0 / 60.0), 1.0 / 60.0);
    for _ in 0..3 { preview.step(no_seed); }
    let f3 = (preview.stats(), preview.quads().to_vec());
    preview.seek(1, no_seed);
    assert_eq!((preview.playback(), preview.frame(), preview.quads()), (Playback::Seeking(1), 3, f3.1.as_slice()));
    resolve_seek(&mut preview);
    assert_eq!((preview.playback(), preview.frame(), preview.seed()), (Playback::Paused, 1, Some(7)));
    preview.seek(3, no_seed);
    resolve_seek(&mut preview);
    assert_eq!((preview.stats(), preview.quads()), (f3.0, f3.1.as_slice()));

    preview.seek(1, no_seed);
    let mut delayed = preview.replay.take().unwrap();
    delayed.simulation.step(None, None);
    delayed.simulated = 1;
    preview.seek(4, no_seed);
    let latest = preview.replay.as_ref().unwrap().id;
    preview.seek(4, no_seed);
    assert_eq!(preview.replay.as_ref().unwrap().id, latest);
    preview.seek(3, no_seed);
    preview.publish_replay(delayed);
    assert_eq!((preview.frame(), preview.stats(), preview.quads()), (3, f3.0, f3.1.as_slice()));

    preview.seek(MAX_FRAME, no_seed);
    let old_frame = preview.frame();
    preview.advance_replay(4);
    assert_eq!(preview.frame(), old_frame);
    resolve_seek(&mut preview);
    assert_eq!((preview.playback(), preview.frame(), preview.axis_end), (Playback::Paused, u64::from(MAX_FRAME), MAX_FRAME));
    preview.step(no_seed);
    assert_eq!((preview.frame(), preview.axis_frame()), (18_001, MAX_FRAME));
    preview.seek(18_001, no_seed);
    assert!(preview.feedback.unwrap().contains("F18000"));
    assert_eq!(preview.frame(), 18_001);
}

#[test]
fn precise_input_clamps_track_preserves_frame_and_consumes_editor_keys() {
    let mut preview = preview(main_emitter(1.0 / 60.0), 1.0 / 60.0);
    let timeline = input::Control::Timeline;
    input::set_focus(&mut preview, timeline);
    assert!(input::route_key(&mut preview, KeyCode::ArrowRight, [false; 3], false, None, no_seed));
    resolve_seek(&mut preview);
    assert_eq!(preview.frame(), 1);
    assert!(input::route_key(&mut preview, KeyCode::Tab, [false; 3], false, None, no_seed));
    assert_eq!(preview.input.focus, Some(input::Control::Frame));
    assert!(input::route_key(&mut preview, KeyCode::Digit1, [false; 3], false, Some("18001"), no_seed));
    assert!(input::route_key(&mut preview, KeyCode::Enter, [false; 3], false, None, no_seed));
    assert!(preview.feedback.is_some());
    assert_eq!(preview.frame(), 1);
    assert!(input::route_key(&mut preview, KeyCode::KeyA, [true, false, false], false, None, no_seed));
    assert!(input::route_key(&mut preview, KeyCode::KeyF, [false; 3], false, Some("F100"), no_seed));
    assert!(input::route_key(&mut preview, KeyCode::NumpadEnter, [false; 3], false, None, no_seed));
    assert_eq!(preview.playback(), Playback::Seeking(100));
    assert!(preview.axis_end >= 100);
    resolve_seek(&mut preview);
    assert_eq!(preview.frame(), 100);
    assert!(input::route_key(&mut preview, KeyCode::Tab, [false, true, false], false, None, no_seed));
    assert_eq!(preview.input.focus, Some(timeline));
    assert!(input::route_key(&mut preview, KeyCode::Home, [false; 3], false, None, no_seed));
    resolve_seek(&mut preview);
    assert_eq!(preview.frame(), 0);
    assert!(!input::route_key(&mut preview, KeyCode::Space, [false, true, false], false, None, no_seed));
}

#[test]
fn suspended_snapshot_rebinds_and_resumes_without_wall_clock_catchup() {
    let dt = 1.0 / 60.0;
    let (mut state, mut app, old, now) = fixture(main_emitter(dt));
    for _ in 0..3 { state.particle_preview.step(no_seed); }
    let before = (state.particle_preview.seed(), state.particle_preview.stats(), state.particle_preview.quads().to_vec());
    assert!(scene_quads(&state, &app, 0).is_some());
    assert!(scene_quads(&state, &app, 2).is_none());
    state.particle_preview.seek(MAX_FRAME, no_seed);
    let mut delayed = state.particle_preview.replay.take().unwrap();
    delayed.simulated = delayed.target;
    state.particle_preview.suspend();
    state.is_playing = true;
    assert_eq!(state.particle_preview.playback(), Playback::Suspended);
    assert!(scene_quads(&state, &app, 0).is_none());
    let new = app.world.spawn((WorldTransform::IDENTITY, main_emitter(dt))).id();
    app.world.despawn(old);
    state.particle_preview.restore(&HashMap::from([(old.to_bits(), new)]));
    state.is_playing = false;
    state.selected = Some(new);
    state.particle_preview.publish_replay(delayed);
    sync(&mut state, &mut app, now + Duration::from_secs(90));
    let actual = &mut state.particle_preview;
    assert_eq!((actual.playback(), actual.frame()), (Playback::Paused, 3));
    assert_eq!((actual.seed(), actual.stats(), actual.quads()), (before.0, before.1, before.2.as_slice()));
    let draw = scene_quads(&state, &app, 0).unwrap();
    assert_eq!((draw.entity, draw.order.key.0, draw.config.seed, draw.quads), (new, 0, ParticleSeed::Fixed(7), before.2.as_slice()));
    state.particle_preview.toggle(no_seed);
    sync(&mut state, &mut app, now + Duration::from_secs(91));
    state.particle_preview.suspend();
    state.particle_preview.restore(&HashMap::from([(new.to_bits(), new)]));
    sync(&mut state, &mut app, now + Duration::from_secs(200));
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame()), (Playback::Playing, 3));
    sync(&mut state, &mut app, now + Duration::from_secs(200) + Duration::from_millis(17));
    assert_eq!(state.particle_preview.frame(), 4);
}

#[test]
fn change_target_pose_author_active_or_scene_discards_the_old_request() {
    let (mut state, mut app, entity, now) = fixture(seed_probe(ParticleSeed::Fixed(7)));
    state.particle_preview.step(no_seed);
    state.particle_preview.seek(4, no_seed);
    let mut delayed = state.particle_preview.replay.take().unwrap();
    delayed.simulated = delayed.target;

    let translated = Mat4::from_translation(me_base::Vec3::X);
    app.world.get_mut::<WorldTransform>(entity).unwrap().matrix = translated.to_cols_array();
    sync(&mut state, &mut app, now);
    state.particle_preview.publish_replay(delayed);
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame()), (Playback::Ready, 0));

    state.particle_preview.step(no_seed);
    app.world.get_mut::<ParticleSystem2D>(entity).unwrap().seed = ParticleSeed::Fixed(8);
    sync(&mut state, &mut app, now);
    assert_eq!(state.particle_preview.frame(), 0);
    state.particle_preview.step(no_seed);
    assert_eq!(state.particle_preview.seed(), Some(8));

    let parent = app.world.spawn(SceneActive(false)).id();
    app.world.entity_mut(entity).insert(ParentEntity(parent));
    sync(&mut state, &mut app, now);
    assert!(state.particle_preview.target.as_ref().unwrap().error.as_deref().unwrap().contains("inactive"));
    assert!(scene_quads(&state, &app, 0).is_none());

    app.world.get_mut::<SceneActive>(parent).unwrap().0 = true;
    sync(&mut state, &mut app, now);
    state.particle_preview.step(no_seed);
    assert_eq!(state.particle_preview.frame(), 1);
    app.world.get_mut::<ParticleSystem2D>(entity).unwrap().enabled = false;
    sync(&mut state, &mut app, now);
    assert!(state.particle_preview.target.as_ref().unwrap().error.as_deref().unwrap().contains("disabled"));

    state.selected = Some(parent);
    sync(&mut state, &mut app, now);
    assert!(state.particle_preview.target.is_none());
    state.selected = Some(entity);
    sync(&mut state, &mut app, now);
    state.particle_preview.reset();
    assert!(state.particle_preview.target.is_none());
}

#[test]
fn scene_particle_light_mode_follows_the_scene_lighting_session() {
    let config = ParticleSystem2D { light_mode: ParticleLightMode2D::Lit, ..seed_probe(ParticleSeed::Fixed(7)) };
    let (mut state, mut app, entity, now) = fixture(config.clone());
    state.particle_preview.step(no_seed);
    for enabled in [true, false, true] {
        assert_eq!(crate::lighting_2d_panel::preview(&state).enabled(), enabled);
        let preview = scene_quads(&state, &app, 0).unwrap();
        let frame = preview.draw_frame(&ParticleSpriteState::Solid);
        let draw = frame.draws().next().unwrap();
        assert_eq!((draw.order, draw.light_mode), (preview.order, Some(LightMode2D::Lit)));
        assert_eq!(state.particle_preview.frame(), 1);
        assert_eq!(app.world.get::<ParticleSystem2D>(entity), Some(&config));
        assert!(scene_quads(&state, &app, 2).is_none());
        assert!(crate::lighting_2d_actions::command("Btn_SceneToggle2dLighting", &mut state, &mut app));
        sync(&mut state, &mut app, now);
    }
    app.world.get_mut::<ParticleSystem2D>(entity).unwrap().light_mode = ParticleLightMode2D::Unlit;
    sync(&mut state, &mut app, now);
    state.particle_preview.step(no_seed);
    let frame = scene_quads(&state, &app, 0).unwrap().draw_frame(&ParticleSpriteState::Solid);
    assert_eq!(frame.draws().next().unwrap().light_mode, Some(LightMode2D::Unlit));
}

#[test]
fn hiding_scene_freezes_preview_clock_and_in_flight_seek() {
    let (mut state, mut app, _, now) = fixture(main_emitter(1.0 / 60.0));
    state.particle_preview.toggle(no_seed);
    sync(&mut state, &mut app, now);
    sync(&mut state, &mut app, now + Duration::from_millis(17));
    state.dock.maximized = Some(me_ui::DockTab::new("game_view", "Game", true));
    sync(&mut state, &mut app, now + Duration::from_secs(20));
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame()), (Playback::Playing, 1));
    state.particle_preview.seek(MAX_FRAME, no_seed);
    sync(&mut state, &mut app, now + Duration::from_secs(21));
    assert_eq!(state.particle_preview.replay.as_ref().unwrap().simulated, 0);
    state.dock.maximized = Some(me_ui::DockTab::new("scene_view", "Scene", false));
    sync(&mut state, &mut app, now + Duration::from_secs(22));
    assert!(state.particle_preview.replay.as_ref().unwrap().simulated > 0);
    assert_eq!(state.particle_preview.frame(), 1);
}

fn pane(state: &EditorState, app: &mut App, width: f32) -> UiTree {
    pane_at_height(state, app, width, 360.0)
}

fn pane_at_height(state: &EditorState, app: &mut App, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::viewport_tabs::build_scene_pane(&mut tree, app, state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn mouse_position(tree: &UiTree, id: &str) -> [f32; 2] {
    let rect = find_named_rect(tree, id).unwrap();
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, point[0], point[1]), id, "{rect:?}");
    point
}

fn click(controls: &mut EditorInputController, tree: &UiTree, state: &mut EditorState, app: &mut App, id: &str) {
    let [x, y] = mouse_position(tree, id);
    controls.handle_cursor_moved(x, y, Some(tree), state, app);
    controls.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, state, app, None);
    controls.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, state, app, None);
}

#[test]
fn tree_layout_keeps_all_controls_reachable_and_narrow_strip_below_scene() {
    let mut config = main_emitter(1.0 / 60.0);
    config.collision.enabled = true;
    let (mut state, mut app, _, _) = fixture(config);
    let mut controls = EditorInputController::default();
    for width in [600.0, 300.0, 299.0, 260.0, 259.0, 200.0] {
        let tree = pane_at_height(&state, &mut app, width, 520.0);
        let strip = find_named_rect(&tree, input::ROOT).unwrap();
        let viewport = find_named_rect(&tree, "scene_view").unwrap();
        if width < 260.0 { assert!((strip.y - viewport.y - viewport.height).abs() < 1.0); }
        else { assert!(strip.x > viewport.x && strip.y + strip.height < viewport.y + viewport.height, "{width}px: {strip:?}, viewport {viewport:?}"); }
        let mut rects: Vec<UiRect> = Vec::new();
        for control in input::Control::ALL {
            let [x, y] = mouse_position(&tree, control.id());
            assert!(strip.contains(x, y) && rects.iter().all(|rect| !rect.contains(x, y)));
            let rect = find_named_rect(&tree, control.id()).unwrap();
            assert!(strip.contains(rect.x, rect.y) && strip.contains(rect.x + rect.width, rect.y + rect.height));
            rects.push(rect);
        }
        assert!(find_named_rect(&tree, "ParticlePreview::Status0").is_some_and(|rect| rect.width > 150.0));
        let show_counts = find_named_rect(&tree, "ParticlePreview::Counts0").is_some();
        assert_eq!(show_counts, width >= 260.0);
    }
    let tree = pane(&state, &mut app, 200.0);
    click(&mut controls, &tree, &mut state, &mut app, input::Control::Details.id());
    let tree = pane(&state, &mut app, 200.0);
    assert!(find_named_rect(&tree, "ParticlePreview::Details0").is_some());
    let color = |id| tree.iter().find(|(_, node)| node.name == id).unwrap().1.style.border_color;
    assert_eq!(color(input::Control::Details.id()), crate::theme_ext::pk::PINK);
}

#[test]
fn compact_preview_respects_collision_visibility_and_docking() {
    const PREVIEW_PANE_HEIGHT: f32 = 360.0;
    for collision_enabled in [false, true] {
        let mut config = main_emitter(1.0 / 60.0);
        config.collision.enabled = collision_enabled;
        let (mut state, mut app, _, _) = fixture(config);
        let mut controls = EditorInputController::default();
        for width in [600.0, 300.0, 299.0, 260.0, 259.0, 200.0] {
            let tree = pane_at_height(&state, &mut app, width, PREVIEW_PANE_HEIGHT);
            let strip = find_named_rect(&tree, input::ROOT).unwrap();
            let viewport = find_named_rect(&tree, "scene_view").unwrap();
            // Floating needs two 8 px margins and at least 64 px of unobstructed Scene above the strip.
            let collision_summary_needs_dock = collision_enabled && strip.height + 80.0 > PREVIEW_PANE_HEIGHT - viewport.y;
            if width < 260.0 || collision_summary_needs_dock {
                assert!((strip.y - viewport.y - viewport.height).abs() < 1.0, "{width} px, collision={collision_enabled}: {strip:?} below {viewport:?}");
            } else {
                assert!(strip.x > viewport.x && strip.y + strip.height < viewport.y + viewport.height,
                    "{width} px, collision={collision_enabled}: {strip:?} inside {viewport:?}");
            }
            let mut rects: Vec<UiRect> = Vec::new();
            for control in input::Control::ALL {
                if control == input::Control::Contacts && !collision_enabled {
                    assert!(find_named_rect(&tree, control.id()).is_none(), "Contacts visible with collision off at {width} px");
                    continue;
                }
                let [x, y] = mouse_position(&tree, control.id());
                assert!(strip.contains(x, y) && rects.iter().all(|rect| !rect.contains(x, y)));
                let rect = find_named_rect(&tree, control.id()).unwrap();
                assert!(strip.contains(rect.x, rect.y) && strip.contains(rect.x + rect.width, rect.y + rect.height));
                rects.push(rect);
            }
            assert!(find_named_rect(&tree, "ParticlePreview::Status0").is_some_and(|rect| rect.width > 150.0));
            let show_counts = find_named_rect(&tree, "ParticlePreview::Counts0").is_some();
            assert_eq!(show_counts, width >= 260.0);
        }
        let tree = pane(&state, &mut app, 200.0);
        click(&mut controls, &tree, &mut state, &mut app, input::Control::Details.id());
        let tree = pane(&state, &mut app, 200.0);
        assert!(find_named_rect(&tree, "ParticlePreview::Details0").is_some());
        let color = |id| tree.iter().find(|(_, node)| node.name == id).unwrap().1.style.border_color;
        assert_eq!(color(input::Control::Details.id()), crate::theme_ext::pk::PINK);
    }
}

#[test]
fn real_input_drag_escape_and_blur_respect_scene_ownership() {
    let (mut state, mut app, entity, now) = fixture(main_emitter(1.0 / 60.0));
    let mut controls = EditorInputController::default();
    for _ in 0..3 { state.particle_preview.step(no_seed); }
    state.particle_preview.toggle(no_seed);
    let f3 = state.particle_preview.quads().to_vec();
    let tree = pane(&state, &mut app, 300.0);
    let timeline = input::Control::Timeline.id();
    let [x, y] = mouse_position(&tree, timeline);
    let camera = state.cam_target;
    controls.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
    controls.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    controls.handle_cursor_moved(450.0, 10.0, Some(&tree), &mut state, &mut app);
    assert_eq!(state.particle_preview.playback(), Playback::Seeking(10));
    resolve_seek(&mut state.particle_preview);
    assert_eq!(state.particle_preview.frame(), 10);
    controls.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame(), state.particle_preview.quads()), (Playback::Playing, 3, f3.as_slice()));
    controls.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!((state.selected, state.focus_panel, state.cam_target), (Some(entity), FocusPanel::Scene, camera));

    let [x, y] = mouse_position(&tree, timeline);
    controls.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
    let distance = state.cam_distance;
    controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, 1.0), Some(&tree), &mut state, &mut app);
    assert_eq!(state.cam_distance, distance);
    click(&mut controls, &tree, &mut state, &mut app, timeline);
    assert!(matches!(state.particle_preview.playback(), Playback::Seeking(_)));
    state.focus_panel = FocusPanel::Inspector;
    sync(&mut state, &mut app, now + Duration::from_secs(2));
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame()), (Playback::Paused, 3));
    click(&mut controls, &tree, &mut state, &mut app, timeline);
    assert!(matches!(state.particle_preview.playback(), Playback::Seeking(_)));
    controls.handle_window_focus_lost(&mut state, &mut app);
    sync(&mut state, &mut app, now + Duration::from_secs(5));
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame()), (Playback::Paused, 3));
}

#[test]
fn unavailable_reasons_and_global_suspend_are_readable() {
    let (mut state, mut app, entity, now) = fixture(main_emitter(1.0 / 60.0));
    app.world.get_mut::<ParticleSystem2D>(entity).unwrap().duration = 0.0;
    sync(&mut state, &mut app, now);
    assert!(!input::Control::Play.enabled(&state.particle_preview));
    let diagnose = |tree: &UiTree| tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with("ParticlePreview::Diagnostic") => Some(text.as_str()), _ => None,
    }).collect::<Vec<_>>().join(" ");
    assert!(diagnose(&pane(&state, &mut app, 200.0)).contains("Invalid particle settings · duration"));
    app.world.get_mut::<ParticleSystem2D>(entity).unwrap().duration = 0.1;
    app.world.get_mut::<WorldTransform>(entity).unwrap().matrix = Mat4::from_rotation_x(0.4).to_cols_array();
    sync(&mut state, &mut app, now);
    assert!(diagnose(&pane(&state, &mut app, 200.0)).contains("world XY plane"));
    state.particle_preview.suspend();
    let tree = pane(&state, &mut app, 200.0);
    let status = tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with("ParticlePreview::Status") => Some(text.as_str()), _ => None,
    }).collect::<Vec<_>>().join(" ");
    assert!(status.contains("Scene Preview suspended · Use main toolbar"));
    assert!(input::Control::ALL.iter().all(|control| !control.enabled(&state.particle_preview)));
}

#[derive(Resource, Default)]
struct GlobalFixedCount(u32);

#[test]
fn global_toolbar_step_calls_the_exact_fixed_entry_at_240_hz() {
    let mut app = crate::build_editor_app(true);
    app.world.insert_resource(GlobalFixedCount::default());
    app.world.resource_mut::<Time>().fixed_dt = 1.0 / 240.0;
    app.add_systems(Stage::FixedUpdate, |mut count: ResMut<GlobalFixedCount>| { count.0 += 1; });
    let mut state = EditorState::default();
    state.is_playing = true;
    state.step_play_frame(&mut app);
    assert!(state.is_paused);
    assert_eq!((app.world.resource::<GlobalFixedCount>().0, app.world.resource::<Time>().fixed_steps_this_frame), (1, 1));
}

#[test]
fn pst_03_and_07_editor_play_pause_step_and_stop() {
    use me_vfx::{ParticleState2D, get_particle_state_2d};

    let config = ParticleSystem2D { duration: 0.5, looping: true, rate_per_second: 0.0, lifetime: [0.25; 2],
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }], ..Default::default() };
    let (mut state, mut app, entity, _) = fixture(config);
    app.world.resource_mut::<Time>().fixed_dt = 0.125;
    let sample = |app: &App, entity, count, paused: bool| assert_eq!(get_particle_state_2d(&app.world, entity),
        Some(ParticleState2D { particle_count: count, is_playing: !paused, is_paused: paused }));
    assert_eq!(get_particle_state_2d(&app.world, entity), None);
    state.enter_play_mode(&mut app);
    sample(&app, entity, 0, false);
    app.tick(0.125);
    sample(&app, entity, 2, false);
    state.toggle_pause();
    sample(&app, entity, 2, true);
    app.tick_edit_only();
    app.tick_edit_only();
    sample(&app, entity, 2, true);
    state.step_play_frame(&mut app);
    sample(&app, entity, 2, true);
    state.toggle_pause();
    sample(&app, entity, 2, false);
    app.tick(0.125);
    sample(&app, entity, 0, false);
    state.exit_play_mode(&mut app);
    assert_eq!(get_particle_state_2d(&app.world, entity), None);
    let restored = state.selected.unwrap();
    state.enter_play_mode(&mut app);
    sample(&app, restored, 0, false);
    app.tick(0.125);
    sample(&app, restored, 2, false);
}

#[test]
fn play_stop_restores_the_edit_preview_and_author_settings() {
    use me_vfx::ParticleRuntime2D;

    let (mut state, mut app, entity, now) = fixture(main_emitter(1.0 / 60.0));
    let config = app.world.get::<ParticleSystem2D>(entity).unwrap().clone();
    state.particle_preview.step(no_seed);
    state.particle_preview.step(no_seed);
    let edit_quads = state.particle_preview.quads().to_vec();
    assert_eq!(state.particle_preview.frame(), 2);
    assert_eq!(edit_quads.len(), 3);

    state.enter_play_mode(&mut app);
    assert_eq!(state.particle_preview.playback(), Playback::Suspended);
    assert!(scene_quads(&state, &app, 0).is_none());
    let runtime_frame = |app: &App| app.world.resource::<ParticleRuntime2D>().simulation().frame(entity.to_bits());
    assert_eq!(runtime_frame(&app), Some(0));
    state.step_play_frame(&mut app);
    assert_eq!(runtime_frame(&app), Some(1));
    let runtime = app.world.resource::<ParticleRuntime2D>().simulation();
    assert_eq!(runtime.actual_seed(entity.to_bits()), Some(7));
    assert_eq!(runtime.stats(entity.to_bits()).unwrap().spawned, 2);
    app.tick_edit_only();
    assert_eq!(runtime_frame(&app), Some(1));

    app.world.get_mut::<ParticleSystem2D>(entity).unwrap().enabled = false;
    state.exit_play_mode(&mut app);
    let restored = state.selected.expect("restored emitter is selected");
    assert_eq!(app.world.get::<ParticleSystem2D>(restored), Some(&config));
    assert!(!app.world.contains_resource::<ParticleRuntime2D>());
    sync(&mut state, &mut app, now);
    assert_eq!(state.particle_preview.playback(), Playback::Paused);
    assert_eq!(state.particle_preview.frame(), 2);
    assert_eq!(state.particle_preview.seed(), Some(7));
    assert_eq!(scene_quads(&state, &app, 0).unwrap().quads, edit_quads);
    assert!(scene_quads(&state, &app, 2).is_none());
}

#[test]
fn particle_ring_buffer_scene_preview_feedback_and_toolbar_restore() {
    use me_vfx::{ParticleRingBuffer2D, ParticleRuntime2D};
    const DT: f64 = 0.125;
    let config = ParticleSystem2D {
        duration: 7.0 * DT, looping: false, rate_per_second: 0.0,
        bursts: [(0, 1), (1, 1), (2, 1), (5, 1), (6, 3)].map(|(step, count)| ParticleBurst { time_seconds: f64::from(step) * DT, count }).to_vec(),
        max_particles: 2, start_speed: [0.0; 2], acceleration: [0.0; 2], lifetime: [4.0 * DT; 2], seed: ParticleSeed::Fixed(7),
        ring_buffer: ParticleRingBuffer2D::LoopUntilReplaced { start: 0.25, end: 0.75 }, ..Default::default()
    };
    let (mut state, mut app, entity, now) = fixture(config.clone());
    app.world.resource_mut::<Time>().fixed_dt = DT as f32;
    sync(&mut state, &mut app, now);
    for _ in 0..5 { state.particle_preview.step(no_seed); }
    let edit_quads = state.particle_preview.quads().to_vec();
    assert_eq!(edit_quads.iter().map(|quad| quad.ordinal).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(state.particle_preview.stats().replaced, 1);
    let history = app.world.resource::<me_scene::TransactionLog>().undo_len();
    let dirty = state.scene_dirty;
    let mut controls = EditorInputController::default();
    let toolbar = |state: &EditorState, app: &mut App| crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), app, state, 1600.0, 900.0);
    let tree = toolbar(&state, &mut app);
    click(&mut controls, &tree, &mut state, &mut app, "PlayButton");
    assert_eq!(state.particle_preview.playback(), Playback::Suspended);
    let runtime_frame = |app: &App, entity: Entity| app.world.resource::<ParticleRuntime2D>().simulation().frame(entity.to_bits());
    assert_eq!(runtime_frame(&app, entity), Some(0));
    let tree = toolbar(&state, &mut app);
    click(&mut controls, &tree, &mut state, &mut app, "PauseButton");
    let tree = toolbar(&state, &mut app);
    click(&mut controls, &tree, &mut state, &mut app, "StepButton");
    assert_eq!(runtime_frame(&app, entity), Some(1));
    let tree = toolbar(&state, &mut app);
    click(&mut controls, &tree, &mut state, &mut app, "PlayButton");
    sync(&mut state, &mut app, now);
    let restored = state.selected.unwrap();
    assert_eq!(app.world.get::<ParticleSystem2D>(restored), Some(&config));
    assert!(!app.world.contains_resource::<ParticleRuntime2D>());
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame(), state.particle_preview.seed()), (Playback::Paused, 5, Some(7)));
    assert_eq!(state.particle_preview.quads(), edit_quads);
    assert_eq!(state.particle_preview.stats().replaced, 1);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), history);
    assert_eq!(state.scene_dirty, dirty);
    state.particle_preview.step(no_seed);
    assert_eq!(state.particle_preview.quads().iter().map(|quad| quad.ordinal).collect::<Vec<_>>(), [2, 3]);
    assert_eq!(state.particle_preview.stats().replaced, 2);
    state.particle_preview.step(no_seed);
    assert_eq!(state.particle_preview.quads().iter().map(|quad| quad.ordinal).collect::<Vec<_>>(), [5, 6]);
    assert_eq!(state.particle_preview.stats().replaced, 5);
    state.particle_preview.input.details_open = true;
    let tree = pane(&state, &mut app, 360.0);
    let text = |group: &str| tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with(group) => Some(text.as_str()), _ => None,
    }).collect::<Vec<_>>().join(" ");
    assert!(text("ParticlePreview::Status").contains("Emission ended · Particles retained"));
    let counts = text("ParticlePreview::Counts");
    assert!(counts.contains("Alive 2 / 2") && counts.contains("Replaced 5"));
    let tree = toolbar(&state, &mut app);
    click(&mut controls, &tree, &mut state, &mut app, "PlayButton");
    assert_eq!(runtime_frame(&app, restored), Some(0));
}

#[test]
fn flipbook_completed_frame_readout_replays_and_survives_play_stop() {
    use me_vfx::ParticleFlipbookFrame2D;
    let mut config = seed_probe(ParticleSeed::Fixed(7));
    let valid = ParticleFlipbookFrame2D { sprite_path: "assets/tilemap-rule-tile/Textures/RuleSwatches.png".into(), sprite_slice_id: 1, ..Default::default() };
    let broken = ParticleFlipbookFrame2D { sprite_slice_id: 999, ..valid.clone() };
    config.flipbook.enabled = true;
    config.flipbook.frames = vec![valid.clone(), ParticleFlipbookFrame2D::default(), broken.clone(), valid.clone()];
    let (mut state, mut app, entity, now) = fixture(config.clone());
    use crate::inspector_particle_2d::flipbook_actions::FrameAssetProblem;
    let reference = |frame: ParticleFlipbookFrame2D| me_render::sprite_assets::SpriteReference { guid: frame.sprite_guid, path: frame.sprite_path, slice_id: frame.sprite_slice_id };
    state.particle_inspector.frame_assets.update([
        (reference(valid), FrameAssetProblem::Ready),
        (reference(broken), FrameAssetProblem::Missing("Missing Slice #999".into())),
    ]);
    let mut controls = EditorInputController::default();
    let readout = |tree: &UiTree| tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == "ParticlePreview::Frames" => Some(text.clone()), _ => None,
    }).unwrap();
    let tree = pane(&state, &mut app, 600.0);
    click(&mut controls, &tree, &mut state, &mut app, "ParticlePreviewDetails");
    assert_eq!(readout(&pane(&state, &mut app, 600.0)), "Frames (Oldest→Youngest): []");
    for label in ["[0]", "[1(S)]", "[!2]", "[3]"] {
        let tree = pane(&state, &mut app, 600.0);
        click(&mut controls, &tree, &mut state, &mut app, "ParticlePreviewStep");
        let actual = readout(&pane(&state, &mut app, 600.0));
        assert!(actual.ends_with(label), "expected {label}, got {actual}");
    }
    let completed = state.particle_preview.quads().to_vec();
    for (frame, code, text, label) in [(1, KeyCode::Digit1, "1", "[0]"), (4, KeyCode::Digit4, "4", "[3]")] {
        let tree = pane(&state, &mut app, 600.0);
        click(&mut controls, &tree, &mut state, &mut app, input::Control::Frame.id());
        for (code, text) in [(code, Some(text)), (KeyCode::Enter, None)] {
            controls.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text }, &mut state, &mut app, None);
        }
        resolve_seek(&mut state.particle_preview);
        assert_eq!((state.particle_preview.playback(), state.particle_preview.frame()), (Playback::Paused, frame));
        assert!(readout(&pane(&state, &mut app, 600.0)).ends_with(label));
    }
    assert_eq!(state.particle_preview.quads(), completed);
    assert_eq!(state.particle_preview.seed(), Some(7));
    assert!(!state.scene_dirty);

    state.enter_play_mode(&mut app);
    assert_eq!(state.particle_preview.playback(), Playback::Suspended);
    state.exit_play_mode(&mut app);
    sync(&mut state, &mut app, now);
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame(), state.particle_preview.seed()), (Playback::Paused, 4, Some(7)));
    assert_eq!(state.particle_preview.quads(), completed);
    assert!(!state.scene_dirty);
    assert_eq!(app.world.get::<ParticleSystem2D>(state.selected.unwrap()), Some(&config));
    assert!(readout(&pane(&state, &mut app, 600.0)).ends_with("[3]"));

    let tree = pane(&state, &mut app, 600.0);
    click(&mut controls, &tree, &mut state, &mut app, "ParticlePreviewRestart");
    assert_eq!((state.particle_preview.frame(), state.particle_preview.seed()), (0, Some(7)));
    assert!(state.particle_preview.quads().is_empty());

    let selected = state.selected.unwrap_or(entity);
    state.particle_preview.step(no_seed);
    app.world.get_mut::<ParticleSystem2D>(selected).unwrap().flipbook.frames.swap(0, 1);
    sync(&mut state, &mut app, now);
    resolve_seek(&mut state.particle_preview);
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame(), state.particle_preview.seed()), (Playback::Paused, 1, Some(7)));
    assert!(readout(&pane(&state, &mut app, 600.0)).ends_with("[0(S)]"));
}

#[test]
fn flipbook_details_truncates_in_painter_order() {
    use me_vfx::{ParticleFlipbookFrame2D, ParticleSortMode};
    let dt = 1.0 / 60.0;
    let mut config = seed_probe(ParticleSeed::Fixed(7));
    config.duration = dt * 2.0;
    config.bursts[0].count = 10;
    config.bursts.push(ParticleBurst { time_seconds: dt, count: 10 });
    config.sort_mode = ParticleSortMode::YoungestFirst;
    config.flipbook.enabled = true;
    config.flipbook.frames = vec![ParticleFlipbookFrame2D::default(); 4];
    let (mut state, mut app, _, _) = fixture(config);
    state.particle_preview.input.details_open = true;
    state.particle_preview.step(no_seed);
    state.particle_preview.step(no_seed);
    let tree = pane(&state, &mut app, 600.0);
    let text = tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with("ParticlePreview::Frames") => Some(text.as_str()), _ => None,
    }).collect::<Vec<_>>().join(" ");
    let values = state.particle_preview.quads().iter().take(16).map(|quad| format!("{}(S)", quad.frame_index.unwrap())).collect::<Vec<_>>().join(", ");
    assert!(state.particle_preview.quads().len() == 20);
    assert!(text.starts_with("Frames (Youngest→Oldest): ["));
    assert!(text.ends_with(&format!("{values},+4]")));
}

#[test]
fn prewarm_scene_preview_restarts_scrubs_and_survives_game_play() {
    let config = me_scene_importer::particle_prewarm_evidence::fixture();
    let (mut state, mut app, _, now) = fixture(config);
    app.world.resource_mut::<Time>().fixed_dt = me_scene_importer::particle_prewarm_evidence::DT;
    sync(&mut state, &mut app, now);
    let samples = |preview: &ParticlePreview| preview.motion_samples().into_iter().map(|p| (p.ordinal, p.age_ticks)).collect::<Vec<_>>();
    let preview = &mut state.particle_preview;
    assert_eq!(preview.prewarm_steps(), None);
    preview.toggle(no_seed);
    assert_eq!((preview.frame(), preview.prewarm_steps(), preview.seed()), (0, Some(4), Some(7)));
    let f0 = [(2, 2), (3, 1), (4, 1), (5, 0)];
    let f1 = [(3, 2), (4, 2), (5, 1), (6, 0), (7, 0)];
    assert_eq!(samples(preview), f0);
    preview.toggle(no_seed);
    assert_eq!(preview.playback(), Playback::Paused);
    preview.step(no_seed);
    assert_eq!(samples(preview), f1);
    preview.restart();
    assert_eq!((preview.playback(), preview.frame(), preview.seed()), (Playback::Paused, 0, Some(7)));
    assert_eq!(samples(preview), f0);
    preview.seek_completed(1);
    resolve_seek(preview);
    assert_eq!(samples(preview), f1);
    state.enter_play_mode(&mut app);
    assert_eq!(state.particle_preview.playback(), Playback::Suspended);
    state.exit_play_mode(&mut app);
    sync(&mut state, &mut app, now);
    let preview = &state.particle_preview;
    assert_eq!((preview.playback(), preview.frame(), preview.prewarm_steps(), preview.seed()), (Playback::Paused, 1, Some(4), Some(7)));
    assert_eq!(samples(preview), f1);
}
