#![cfg(not(target_arch = "wasm32"))]

use me_scene::{SceneName, SceneScriptHost};
use me_app::{App, Time};
use me_base::{Vec2, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, SceneRecordId};
use me_physics::{BodyDisplayPose2D, Collider2D, ColliderShape2D, ContactQuery2D, PhysicsEventKind, PhysicsEvents2D, PhysicsPlugin, PhysicsSettings2D, PhysicsWorld2D, RigidBody2D, SceneLayer,
    reset_physics_2d, sync_bodies_and_colliders_2d};
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader,
    begin_play_session, dispatch_canvas_click};

struct Source;

impl ScriptSourceLoader for Source {
    fn load(&self, _: Option<me_base::AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        Ok(LoadedScriptModule {
            module_specifier: path.into(), source_map_v3: None, content_blake3: [1; 32],
            executable_js: include_str!("fixtures/ct2_probe.js").into(),
        })
    }
}

fn circle_pair() -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin).add_plugin(ScriptPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    app.world.resource_mut::<Time>().fixed_dt = 1.0 / 60.0;
    let circle = Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 }, ..Default::default() };
    let a = app.world.spawn((SceneName("A".into()), SceneRecordId(9007199254740993), HierarchyOrder(0), LocalTransform::IDENTITY, RigidBody2D::default(),
        circle.clone(), ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/contacts.js".into(), ..Default::default() }], 2))).id();
    let b = app.world.spawn((SceneName("B".into()), SceneRecordId(9007199254740995), HierarchyOrder(1), SceneLayer(31), circle,
        LocalTransform::from_translation(Vec3::new(1.75, 0.0, 0.0)))).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    app.world.resource_mut::<PhysicsWorld2D>().set_body_frozen(a, true);
    let mut options = ScriptSessionOptions::editor(env!("CARGO_MANIFEST_DIR"), None).with_adapter(SceneScriptHost);
    options.loader = Some(std::sync::Arc::new(Source));
    begin_play_session(&mut app.world, options).unwrap();
    (app, a, b)
}

#[test]
fn ct2_script_replay() {
    let (mut app, a, b) = circle_pair();
    app.tick_fixed_once();
    dispatch_canvas_click(&mut app.world, a, 1, None).unwrap();
    app.tick(0.0);
    dispatch_canvas_click(&mut app.world, a, 1, None).unwrap();
    assert!(app.world.despawn(b));
    dispatch_canvas_click(&mut app.world, a, 2, None).unwrap();
    // Run an independent Exit replay so destruction does not replace the separation boundary.
    let b = app.world.spawn((SceneName("B".into()), SceneRecordId(9007199254740995), HierarchyOrder(1), SceneLayer(31),
        Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 }, ..Default::default() },
        LocalTransform::from_translation(Vec3::new(1.75, 0.0, 0.0)))).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    app.tick_fixed_once();
    let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
    assert_eq!(physics.contact_fixed_step(), 2);
    assert!(physics.queue_body_pose_reset(a, BodyDisplayPose2D { position: Vec2::new(5.0, 0.0), angle: 0.0 }));
    app.tick_fixed_once();
    assert_eq!(app.world.resource::<PhysicsWorld2D>().contact_fixed_step(), 3);
    assert!(app.world.get_entity(b).is_ok());
    app.world.remove_resource::<PhysicsWorld2D>();
    dispatch_canvas_click(&mut app.world, a, 3, None).unwrap();
    let logs = app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    assert!(logs.iter().all(|log| log.fault_kind.is_none()), "{logs:?}");
    let samples: Vec<_> = logs.iter().map(|log| log.message.as_str()).filter(|msg| msg.starts_with("CT2")).collect();
    assert_eq!(samples, ["CT2 fixed 0 empty", "CT2 click 1 contact", "CT2 click 1 contact", "CT2 click 2 empty",
        "CT2 fixed 1 empty", "CT2 fixed 2 contact", "CT2 frame 3 empty", "CT2 click 3 empty"]);
}

#[test]
fn ct2_10_ignore_and_reverse_restore() {
    let (mut app, a, b) = circle_pair();
    let geometry = |app: &App| [a, b].map(|entity| (*app.world.get::<LocalTransform>(entity).unwrap(), app.world.get::<Collider2D>(entity).unwrap().clone()));
    let initial_geometry = geometry(&app);
    let circle = Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 }, ..Default::default() };
    assert_eq!(initial_geometry, [(LocalTransform::IDENTITY, circle.clone()), (LocalTransform::from_translation(Vec3::new(1.75, 0.0, 0.0)), circle)]);
    let ids = [a, b].map(|entity| app.world.get::<SceneRecordId>(entity).unwrap().0.to_string());
    let contacts = |app: &App| [a, b].map(|entity| app.world.resource::<PhysicsWorld2D>().get_contacts(&app.world, entity, ContactQuery2D::default()));
    let mut f1 = None;
    for (count, step, sample, event) in [(4, 1, "f1", Some(PhysicsEventKind::Enter)), (5, 1, "ignore-zero", None),
        (6, 2, "f2", Some(PhysicsEventKind::Exit)), (7, 2, "restore-zero", None), (8, 3, "f3", Some(PhysicsEventKind::Enter))] {
        if event.is_some() { app.tick_fixed_once(); } else { app.tick(0.0); }
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, u32::from(event.is_some()), "{sample}");
        assert_eq!(app.world.resource::<PhysicsWorld2D>().contact_fixed_step(), step, "{sample}");
        let events = app.world.resource::<PhysicsEvents2D>();
        let collisions: Vec<_> = events.collisions.iter().map(|hit| (hit.entity_a, hit.entity_b, hit.kind)).collect();
        assert_eq!(collisions, event.map(|kind| (a, b, kind)).as_slice(), "{sample}");
        assert!(events.triggers.is_empty(), "{sample}");
        let before = contacts(&app);
        if count == 4 { f1 = Some(before.clone()); }
        if count == 5 { assert_eq!(&before, f1.as_ref().unwrap(), "{sample}"); }
        dispatch_canvas_click(&mut app.world, a, count, None).unwrap();
        assert_eq!(contacts(&app), before, "{sample}");
        assert_eq!(app.world.resource::<PhysicsWorld2D>().contact_fixed_step(), step, "{sample}");
        assert_eq!(geometry(&app), initial_geometry, "{sample}");
        assert!(app.world.get::<SceneLayer>(a).is_none(), "{sample}");
        assert_eq!(app.world.get::<SceneLayer>(b).unwrap().0, 31, "{sample}");
        let events = app.world.resource::<PhysicsEvents2D>();
        assert_eq!(events.collisions.iter().map(|hit| (hit.entity_a, hit.entity_b, hit.kind)).collect::<Vec<_>>(), collisions, "{sample}");
        assert!(events.triggers.is_empty(), "{sample}");
        let logs = app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
        assert!(logs.iter().all(|log| log.fault_kind.is_none()), "{sample}: {logs:?}");
        let receipts: Vec<_> = logs.iter().filter_map(|log| log.message.strip_prefix("CT2-10 ")).collect();
        let [receipt] = receipts.as_slice() else { panic!("{sample}: {logs:?}"); };
        let receipt: serde_json::Value = serde_json::from_str(receipt).unwrap();
        assert_eq!(receipt["sample"], sample);
        assert_eq!(receipt["fixed_step"], step);
        assert_eq!(receipt["ids"], serde_json::json!(ids));
        println!("CT2-10 {receipt} Collision={event:?} count={}", collisions.len());
    }
}
