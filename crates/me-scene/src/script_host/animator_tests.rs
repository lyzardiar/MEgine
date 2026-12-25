use super::SceneScriptHost;
use crate::animation_2d::{AnimationAssets2D, AnimationDriver2D, AnimationPlayer2D, AnimationRuntime2D};
use me_anim::{AnimatorParamValue, anim2d::ControllerRef, controller::AnimatorController};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::{Entity, World};
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader,
    begin_play_session, call_canvas_entity_click};
use std::{path::Path, sync::Arc};

struct AnimatorBehavior;

impl ScriptSourceLoader for AnimatorBehavior {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        let executable_js = r#"
            export default {
                onAwake(ctx) {
                    ctx.setAnimatorFloat(ctx.entity, "Speed", -0.5);
                    ctx.setAnimatorBool(ctx.entity, "IsRunning", true);
                    ctx.setAnimatorInt(ctx.entity, "ComboStep", -2147483648);
                    ctx.setAnimatorBool(ctx.entity, "ComboStep", false);
                    ctx.fireAnimatorTrigger(ctx.entity, "Jump");
                    ctx.setAnimatorBool(ctx.entity, "Jump", false);
                },
                onCanvasClick(ctx, count) {
                    if (count === 1) {
                        ctx.resetAnimatorTrigger(ctx.entity, "Jump");
                        ctx.setAnimatorInt(ctx.entity, "ComboStep", 2147483647);
                        return;
                    }
                    ctx.fireAnimatorTrigger(ctx.entity, "Jump");
                    if (count === 2) return;
                    ctx.setAnimatorInt(ctx.entity, "ComboStep", 17);
                    if (count === 3 || count === 4) {
                        try { ctx.setAnimatorInt(ctx.entity, "ComboStep", count === 3 ? 2147483648 : 0.5); }
                        catch (error) {
                            if (!(error instanceof RangeError)) throw error;
                            ctx.log.info("invalid animator integer " + count);
                        }
                    }
                    if (count === 5) throw Error("abort animator writes");
                }
            };
        "#;
        Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: executable_js.into(), source_map_v3: None, content_blake3: [1; 32] })
    }
}

fn behavior() -> ScriptComponents {
    ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/animator-behavior.js".into(), ..Default::default() }], 2)
}

fn start_scripts(world: &mut World) {
    let mut options = ScriptSessionOptions::player(env!("CARGO_MANIFEST_DIR"), None).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(AnimatorBehavior));
    begin_play_session(world, options).unwrap();
}

fn expect_parameters(controller: &AnimatorController, combo: i32, jump: bool) {
    use AnimatorParamValue::*;
    let get = |name| &controller.parameters.iter().find(|param| param.name == name).unwrap().value;
    assert_eq!(get("Speed"), &Float(-0.5));
    assert_eq!(get("IsRunning"), &Bool(true));
    assert_eq!(get("ComboStep"), &Int(combo));
    assert_eq!(get("Jump"), &Trigger(jump));
}

#[test]
fn script_animator_parameters_update_ecs_and_consumed_triggers_fire_once() {
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let actor = app.world.spawn((AnimationPlayer2D::default(), AnimatorController::default(), behavior())).id();
    start_scripts(&mut app.world);
    expect_parameters(app.world.get::<AnimatorController>(actor).unwrap(), i32::MIN, true);

    call_canvas_entity_click(&mut app.world, actor, 1);
    {
        let mut controller = app.world.get_mut::<AnimatorController>(actor).unwrap();
        expect_parameters(&controller, i32::MAX, false);
        assert!(controller.advance(1.0 / 60.0, None).is_none());
        assert_eq!(controller.current_state, "Idle");
    }
    call_canvas_entity_click(&mut app.world, actor, 2);
    let mut controller = app.world.get_mut::<AnimatorController>(actor).unwrap();
    assert_eq!(controller.advance(1.0 / 60.0, None).unwrap().0, "Jump");
    expect_parameters(&controller, i32::MAX, false);
    assert_eq!(controller.advance(1.0, None).unwrap().0, "Idle");
    assert!(controller.advance(1.0 / 60.0, None).is_none());
}

#[test]
fn script_animator_parameters_roll_back_invalid_integers_and_thrown_callbacks() {
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let actors = [3, 4, 5].map(|count| (app.world.spawn((AnimatorController::default(), behavior())).id(), count));
    start_scripts(&mut app.world);

    for (actor, count) in actors {
        call_canvas_entity_click(&mut app.world, actor, 1);
        expect_parameters(app.world.get::<AnimatorController>(actor).unwrap(), i32::MAX, false);
        call_canvas_entity_click(&mut app.world, actor, count);
        expect_parameters(app.world.get::<AnimatorController>(actor).unwrap(), i32::MAX, false);
    }
    let logs = app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    for reason in ["invalid animator integer 3", "invalid animator integer 4", "abort animator writes"] {
        assert!(logs.iter().any(|log| log.message.contains(reason)), "{logs:?}");
    }
}

fn player(reference: &ControllerRef) -> AnimationPlayer2D {
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Animator(reference.clone());
    player
}

fn begin_animation(world: &mut World, reference: &ControllerRef, controller: &AnimatorController) {
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = AnimationAssets2D::load_with_controller_override(world, project, reference.guid, controller).unwrap();
    AnimationRuntime2D::begin(world, assets);
}

fn runtime_controller(world: &mut World, actor: Entity) -> AnimatorController {
    world.resource_mut::<AnimationRuntime2D>().animator_mut(actor).unwrap().clone()
}

#[test]
fn script_animator_parameters_replay_startup_and_prefer_live_2d_controller() {
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let reference = ControllerRef { guid: AssetGuid::from_hash(b"script-animator-parameters"), path: "assets/animator.controller.ron".into() };
    let controller = AnimatorController::default();
    let actor = app.world.spawn((player(&reference), controller.clone(), behavior())).id();
    let removed = app.world.spawn((player(&reference), behavior())).id();
    let old_ref = ControllerRef { guid: AssetGuid::from_hash(b"old-script-animator-parameters"), path: "assets/old.controller.ron".into() };
    let rebound = app.world.spawn((player(&old_ref), behavior())).id();
    let missing = app.world.spawn((player(&old_ref), controller.clone(), behavior())).id();
    start_scripts(&mut app.world);
    assert_eq!(app.world.get::<AnimatorController>(actor).unwrap().parameters, controller.parameters);
    assert!(app.world.despawn(removed));
    let replacement = app.world.spawn(player(&reference)).id();
    app.world.entity_mut(rebound).insert(player(&reference));

    begin_animation(&mut app.world, &reference, &controller);
    expect_parameters(&runtime_controller(&mut app.world, actor), i32::MIN, true);
    assert_eq!(runtime_controller(&mut app.world, replacement).parameters, controller.parameters);
    assert_eq!(runtime_controller(&mut app.world, rebound).parameters, controller.parameters);
    expect_parameters(app.world.get::<AnimatorController>(missing).unwrap(), i32::MIN, true);

    call_canvas_entity_click(&mut app.world, actor, 1);
    expect_parameters(&runtime_controller(&mut app.world, actor), i32::MAX, false);
    assert_eq!(app.world.get::<AnimatorController>(actor).unwrap().parameters, controller.parameters);
    let runtime = app.world.resource::<AnimationRuntime2D>();
    assert_eq!(runtime.assets().controller(&reference).unwrap().parameters, controller.parameters);
}

#[test]
fn script_animator_parameters_reach_new_rebound_and_disabled_players_before_their_first_pose() {
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let reference = ControllerRef { guid: AssetGuid::from_hash(b"live-script-animator"), path: "assets/live.controller.ron".into() };
    let controller = AnimatorController::default();
    app.world.spawn(player(&reference));
    let rebound = app.world.spawn((AnimationPlayer2D::default(), controller.clone(), behavior())).id();
    begin_animation(&mut app.world, &reference, &controller);
    app.world.entity_mut(rebound).insert(player(&reference));
    let added = app.world.spawn((player(&reference), controller.clone(), behavior())).id();
    start_scripts(&mut app.world);
    AnimationRuntime2D::refresh(&mut app.world);
    for actor in [added, rebound] {
        expect_parameters(&runtime_controller(&mut app.world, actor), i32::MIN, true);
        app.world.get_mut::<AnimationPlayer2D>(actor).unwrap().enabled = false;
        AnimationRuntime2D::refresh(&mut app.world);
        call_canvas_entity_click(&mut app.world, actor, 1);
        app.world.get_mut::<AnimationPlayer2D>(actor).unwrap().enabled = true;
        AnimationRuntime2D::refresh(&mut app.world);
        expect_parameters(&runtime_controller(&mut app.world, actor), i32::MAX, false);
        assert_eq!(app.world.get::<AnimatorController>(actor).unwrap().parameters, controller.parameters);
    }
}

#[test]
fn script_animator_parameters_clear_startup_on_stop() {
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let reference = ControllerRef { guid: AssetGuid::from_hash(b"cancel-script-animator-parameters"), path: "assets/animator.controller.ron".into() };
    let actor = app.world.spawn((player(&reference), behavior())).id();
    start_scripts(&mut app.world);
    AnimationRuntime2D::stop(&mut app.world);
    let controller = AnimatorController::default();
    begin_animation(&mut app.world, &reference, &controller);
    assert_eq!(runtime_controller(&mut app.world, actor).parameters, controller.parameters);
}
