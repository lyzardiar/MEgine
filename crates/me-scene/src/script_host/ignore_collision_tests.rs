use super::*;
use me_app::{App, Time};
use me_base::Vec3;
use me_ecs::{HierarchyOrder, LocalTransform};
use me_physics::{Collider2D, ColliderShape2D, PhysicsPlugin, PhysicsSettings2D, reset_physics_2d, sync_bodies_and_colliders_2d};
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptPlugin, ScriptSessionMode, ScriptSessionOptions,
    ScriptSlot, ScriptSourceLoader, begin_play_session, end_play_session};
use std::sync::Arc;

struct ReplaySource;

impl ScriptSourceLoader for ReplaySource {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [0; 32],
            executable_js: include_str!("ignore_collision_tests/IC2.js").into() })
    }
}

#[test]
fn ic2_quickjs_trigger_requests_commit_on_the_next_substep() {
    for mode in [ScriptSessionMode::Editor, ScriptSessionMode::Player] {
        for two_substeps in [false, true] {
            let mut app = App::new();
            app.add_plugin(PhysicsPlugin);
            app.add_plugin(ScriptPlugin);
            reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
            let a = app.world.spawn((LocalTransform::from_translation(Vec3::new(0.0, -0.5, 0.0)),
                Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [4.0, 0.5] }, is_sensor: true, ..Default::default() },
                ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/IC2.js".into(), ..Default::default() }], 2))).id();
            let mut spawn = |name: &str, x, order| app.world.spawn((SceneName(name.into()), HierarchyOrder(order), LocalTransform::from_translation(Vec3::new(x, 0.49, 0.0)),
                RigidBody2D::default(), Collider2D { shape: ColliderShape2D::Ball { radius: 0.5 }, ..Default::default() })).id();
            let b = spawn("B", -2.0, 1);
            let c = spawn("C", 2.0, 2);
            let mut options = match mode {
                ScriptSessionMode::Editor => ScriptSessionOptions::editor(".", None),
                ScriptSessionMode::Player => ScriptSessionOptions::player(".", None),
            }.with_adapter(SceneScriptHost);
            options.loader = Some(Arc::new(ReplaySource));
            begin_play_session(&mut app.world, options).unwrap();
            sync_bodies_and_colliders_2d(&mut app.world);
            app.world.resource_mut::<PhysicsWorld2D>().set_step_event_capture(true);
            let dt = app.world.resource::<Time>().fixed_dt;
            if two_substeps {
                app.tick((dt * 2.0).next_up());
                assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 2);
            } else {
                app.tick_fixed_once();
                app.tick(dt / 4.0);
                assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 0);
                assert!(app.world.resource::<PhysicsEvents2D>().triggers.is_empty());
                app.tick_fixed_once();
            }
            app.tick_fixed_once();
            let samples = app.world.resource_mut::<PhysicsWorld2D>().take_step_events();
            let events = |step: usize| samples[step - 1].events.triggers.iter().map(|e| (e.sensor, e.other, e.kind)).collect::<Vec<_>>();
            assert_eq!(samples.iter().map(|s| s.step).collect::<Vec<_>>(), [1, 2, 3]);
            assert_eq!(events(1), [(a, b, PhysicsEventKind::Enter), (a, c, PhysicsEventKind::Enter)]);
            assert_eq!(events(2), [(a, b, PhysicsEventKind::Exit)]);
            assert_eq!(events(3), [(a, b, PhysicsEventKind::Enter)]);
            let logs: Vec<_> = app.world.non_send_mut::<ScriptHost>().drain_logs().into_iter().map(|entry| entry.message).collect();
            assert_eq!(logs, ["awake", "fixed 1", "B enter 1", "C enter 1", "fixed 2", "fixed 3", "B enter 3"]);
            end_play_session(&mut app.world);
        }
    }
}
