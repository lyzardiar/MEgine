use super::*;
use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::LocalTransform;
use me_physics::{Collider2D, ColliderShape2D, PhysicsPlugin, sync_bodies_and_colliders_2d};
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader, begin_play_session, end_play_session};
use std::sync::Arc;

struct Replay;
impl ScriptSourceLoader for Replay {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        let (source, digest) = if path.ends_with("/point_velocity_observer.js") {
            (r#"export default { onFixedUpdate(ctx) {
                if (ctx.getText() !== "fixed") throw Error("PV2-07 callback order");
                const world = ME.getBodyPointVelocity2D([12, 2]);
                const local = ctx.getBodyRelativePointVelocity2D([2, 5]);
                if (world?.[0] !== 3 || world?.[1] !== -4 || local?.[0] !== 3 || local?.[1] !== -4) {
                    throw Error("PV2-07 later callback: " + JSON.stringify([world, local]));
                }
                ctx.setText("observed");
            } };"#, [43; 32])
        } else {
            (include_str!("point_velocity_replay.js"), [42; 32])
        };
        Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: digest, executable_js: source.into() })
    }
}

#[test]
fn point_velocity_replays_in_editor_and_player_sessions() {
    for player in [false, true] {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin).add_plugin(ScriptPlugin);
        app.world.resource_mut::<Time>().fixed_dt = 1.0 / 64.0;
        let mut spawn = |name: &str, origin: [f32; 2], angle: f32, offset, linear_velocity, angular_velocity, scale| {
            let transform = LocalTransform::from_trs(Vec3::new(origin[0], origin[1], 0.0), Quat::from_rotation_z(angle), scale);
            app.world.spawn((SceneName(name.into()), transform, RigidBody2D { gravity_scale: 0.0, angular_damping: 0.0, linear_velocity, angular_velocity, can_sleep: false, ..Default::default() },
                Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 / 32.0 }, density: 1.0, offset, ..Default::default() })).id()
        };
        let quarter_turn = std::f32::consts::FRAC_PI_2;
        let actor = spawn("PV2-01", [10.0, -3.0], 0.0, [0.0; 2], [3.0, -4.0], 0.0, Vec3::ONE);
        let target = spawn("PV2-02", [1.0, 2.0], 0.0, [0.0; 2], [0.0; 2], 2.0, Vec3::ONE);
        spawn("PV2-03", [1.0, 2.0], 0.0, [0.0; 2], [-1.0, 4.0], -3.0, Vec3::ONE);
        spawn("PV2-04", [10.0, 20.0], 0.0, [2.0, -1.0], [1.0, -3.0], 2.0, Vec3::ONE);
        spawn("PV2-05", [4.0, -2.0], quarter_turn, [1.0, 0.0], [2.0, 5.0], -2.0, Vec3::ONE);
        spawn("PV2-08", [4.0, -2.0], quarter_turn, [0.0; 2], [0.0; 2], 1.0, Vec3::new(2.0, 3.0, 1.0));
        app.world.spawn((SceneName("collider only".into()), LocalTransform::from_trs(Vec3::new(10.0 + 7.0 / 64.0, -3.0 + 2.0 / 64.0, 0.0), Quat::IDENTITY, Vec3::ONE),
            Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 / 32.0 }, is_sensor: true, ..Default::default() }));
        app.world.entity_mut(actor).insert((UiText::default(), ScriptComponents::from_slots(vec![
            ScriptSlot { slot_id: 1, script_path: "assets/point_velocity_replay.js".into(), ..Default::default() },
            ScriptSlot { slot_id: 2, script_path: "assets/point_velocity_observer.js".into(), ..Default::default() },
        ], 3)));
        sync_bodies_and_colliders_2d(&mut app.world);
        let path = env!("CARGO_MANIFEST_DIR");
        let options = if player { ScriptSessionOptions::player(path, None) } else { ScriptSessionOptions::editor(path, None) };
        let mut options = options.with_adapter(SceneScriptHost);
        options.loader = Some(Arc::new(Replay));
        begin_play_session(&mut app.world, options).unwrap();
        assert_stage(&mut app, actor, player, "startup");
        app.tick_fixed_once();
        assert_stage(&mut app, actor, player, "trigger|frame");
        app.world.despawn(target);
        app.tick(0.0);
        assert_stage(&mut app, actor, player, "trigger|frame|frame");
        app.tick(0.0);
        assert_stage(&mut app, actor, player, "trigger|frame|frame|frame");
        end_play_session(&mut app.world);
    }
}

fn assert_stage(app: &mut App, actor: Entity, player: bool, expected: &str) {
    let logs = app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    assert_eq!(app.world.get::<UiText>(actor).unwrap().text, expected, "player={player}, logs={logs:?}");
}
