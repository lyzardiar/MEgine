use super::*;
use me_asset::AssetMeta;
use me_base::Vec2;
use me_ecs::WorldTransform;
use me_physics::{Collider2D, CollisionEvent2D, OneWayPlatform2D, PhysicsEventKind, PhysicsEvents2D, PhysicsWorld2D, RigidBody2D, TriggerEvent2D};
use me_scene::transaction::CanvasComponentEdit;
use std::{fs, path::Path};

fn seed_transients(app: &mut App, platform: Entity, actor: Entity, duration: f32) {
    let allowed = app.world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>| physics.allow_one_way_pass_through(world, actor, Some(platform), duration));
    assert!(allowed);
    let mut events = app.world.resource_mut::<PhysicsEvents2D>();
    events.collisions.push(CollisionEvent2D { kind: PhysicsEventKind::Enter, entity_a: platform, entity_b: actor, point: Vec2::ZERO, normal_a_to_b: Vec2::Y });
    events.triggers.push(TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: platform, other: actor });
}

fn assert_transients_empty(app: &App) {
    assert_eq!(app.world.resource::<PhysicsWorld2D>().one_way_pass_through_count(), 0);
    let events = app.world.resource::<PhysicsEvents2D>();
    assert!(events.collisions.is_empty() && events.triggers.is_empty());
}

#[test]
fn one_way_play_cancels_drag_and_stop_restores_authoring_selection_and_history() {
    for was_dirty in [false, true] {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        let base = OneWayPlatform2D::default();
        let authored = OneWayPlatform2D { surface_arc_deg: 100.0, ..base };
        let pending_redo = OneWayPlatform2D { surface_arc_deg: 75.0, ..base };
        let platform = app.world.spawn((SceneName("Platform".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY, Collider2D::default(), base)).id();
        let actor = app.world.spawn((LocalTransform::from_translation(Vec3::new(0.0, 10.0, 0.0)), WorldTransform::IDENTITY, Collider2D::default(), RigidBody2D::default())).id();
        state.select_entity(Some(platform), &app);
        for (label, value) in [("Author platform", authored), ("Adjust arc", pending_redo)] {
            let op = SceneOp::SetCanvasComponent { entity_bits: platform.to_bits(), component: Box::new(CanvasComponentEdit::OneWayPlatform2D(Some(value))) };
            state.commit_tx(&mut app, TransactionBatch { label: label.into(), ops: vec![op] }).unwrap();
        }
        state.undo(&mut app).unwrap();
        state.scene_dirty = was_dirty;
        let selected_id = capture_scene_document(&mut app.world, "One Way").entities.into_iter().find(|record| record.name == "Platform").unwrap().stable_id;
        sync_bodies_and_colliders_2d(&mut app.world);
        seed_transients(&mut app, platform, actor, 1.0);

        let rect = me_ui::UiRect { x: 0.0, y: 0.0, width: 179.0, height: 24.0 };
        let drag = crate::physics_2d::begin_one_way_drag("Slider_P2OneWayArc", rect, 99.0, &mut state, &mut app).unwrap();
        drag.update(89.0, &state, &mut app);
        assert_eq!(app.world.get::<OneWayPlatform2D>(platform).unwrap().surface_arc_deg, 90.0);
        state.enter_play_mode_with(&mut app, |_, _, _| Ok(()));
        assert_transients_empty(&app);
        assert_eq!(app.world.get::<OneWayPlatform2D>(platform), Some(&authored));
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
        assert_eq!(state.scene_dirty, was_dirty);

        let fixed_dt = app.world.resource::<Time>().fixed_dt;
        seed_transients(&mut app, platform, actor, fixed_dt * 1.5);
        state.toggle_pause();
        assert!(state.is_paused);
        let before = app.world.resource::<Time>().frame_count;
        for _ in 0..4 { app.tick_edit_only(); }
        assert_eq!(app.world.resource::<Time>().frame_count, before);
        assert_eq!(app.world.resource::<PhysicsWorld2D>().one_way_pass_through_count(), 1);
        state.step_play_frame(&mut app);
        assert!(state.is_paused);
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 1);
        assert_eq!(app.world.resource::<PhysicsWorld2D>().one_way_pass_through_count(), 1);
        state.step_play_frame(&mut app);
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 1);
        assert_eq!(state.play_step_count, 2);
        assert_transients_empty(&app);

        seed_transients(&mut app, platform, actor, 1.0);
        app.world.entity_mut(platform).insert(OneWayPlatform2D { enabled: false, ..pending_redo });
        state.exit_play_mode(&mut app);
        assert_transients_empty(&app);
        assert!(!state.is_playing && !state.is_paused);
        assert_eq!(state.scene_dirty, was_dirty);
        let restored = state.selected.unwrap();
        assert_ne!(restored, platform);
        assert_eq!(scene_record_id(&app.world, restored), Some(selected_id));
        assert_eq!(app.world.get::<OneWayPlatform2D>(restored), Some(&authored));
        let history = app.world.resource::<TransactionLog>();
        assert_eq!((history.undo_len(), history.redo_len()), (1, 1));

        state.redo(&mut app).unwrap();
        assert_eq!(app.world.get::<OneWayPlatform2D>(restored), Some(&pending_redo));
        state.undo(&mut app).unwrap();
        state.undo(&mut app).unwrap();
        assert_eq!(app.world.get::<OneWayPlatform2D>(restored), Some(&base));
        state.enter_play_mode_with(&mut app, |_, _, _| Ok(()));
        assert_transients_empty(&app);
        state.exit_play_mode(&mut app);
    }
}

#[test]
fn one_way_open_legacy_or_invalid_scene_keeps_document_clean_and_save_preserves_guid() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let dir = workspace.join("tmp/docs-artifacts/subtask-7d59fc86").join(format!("editor-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    state.project_root = dir.clone();
    state.assets_root = dir.join("assets");
    fs::create_dir_all(&state.assets_root).unwrap();
    let path = state.assets_root.join("Platform.mscene.ron");
    let sidecar = AssetMeta::sidecar_path(&path);
    let legacy = fs::read_to_string(workspace.join("crates/me-scene/tests/fixtures/legacy-v11.ron")).unwrap();
    fs::write(&path, &legacy).unwrap();
    state.open_scene_document(&path, &mut app).unwrap();
    assert!(!state.scene_dirty);
    assert_eq!(fs::read_to_string(&path).unwrap(), legacy);
    assert!(!sidecar.exists());

    let mut scene = me_scene::load_scene_ron(&path).unwrap();
    scene.entities[0].one_way_platform_2d = Some(OneWayPlatform2D::default());
    crate::scene_document::save_scene_document(&path, "assets/Platform.mscene.ron", &scene).unwrap();
    let original_meta = fs::read(&sidecar).unwrap();
    let raw_text = fs::read_to_string(&path).unwrap().replace("surface_arc_deg: 120.0", "surface_arc_deg: 250.0");
    fs::write(&path, &raw_text).unwrap();
    state.open_scene_document(&path, &mut app).unwrap();
    assert!(!state.scene_dirty);
    assert_eq!(app.world.query::<&OneWayPlatform2D>().single(&app.world).unwrap().surface_arc_deg, 250.0);
    assert_eq!(fs::read_to_string(&path).unwrap(), raw_text);
    state.save_current_scene(&mut app);
    assert!(!state.scene_dirty);
    assert_eq!(fs::read(&sidecar).unwrap(), original_meta);
    let reopened = me_scene::load_scene_ron(&path).unwrap();
    let record = reopened.entities.iter().find(|record| record.one_way_platform_2d.is_some()).unwrap();
    assert_eq!(record.one_way_platform_2d.unwrap().surface_arc_deg, 180.0);
    assert!(record.one_way_platform_2d_source.is_none());
}
