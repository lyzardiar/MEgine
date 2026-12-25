use super::SceneScriptHost;
use crate::animation_2d::{AnimationAssets2D, AnimationDriver2D, AnimationPlayer2D, AnimationPlugin2D, AnimationRuntime2D};
use me_anim::{AnimatorParamValue, anim2d::ControllerRef, controller::{AnimatorController, AnimatorStateNode, OverrideLayer2D}};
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
                    if (count === 6) {
                        ctx.fireAnimatorTrigger(ctx.entity, "Jump");
                        ctx.replayAnimation(ctx.entity);
                        return;
                    }
                    if (count === 7) {
                        ctx.setAnimatorInt(ctx.entity, "ComboStep", 17);
                        return;
                    }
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

#[test]
fn script_animator_replay_resets_rebound_controller_inputs() {
    let source = ControllerRef { guid: AssetGuid::from_hash(b"replay-source"), path: "assets/source.controller.ron".into() };
    let target = ControllerRef { guid: AssetGuid::from_hash(b"replay-target"), path: "assets/target.controller.ron".into() };
    let original = AnimatorController { default_state: "Source".into(), states: vec![AnimatorStateNode::empty("Source".into(), [0.0; 2])], ..AnimatorController::idle() };
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    for layered in [false, true] {
        let controller = AnimatorController { override_layer_2d: layered.then(|| OverrideLayer2D {
            weight: 1.0, default_state: "Upper".into(), states: vec![AnimatorStateNode::empty("Upper".into(), [0.0; 2])], transitions: Vec::new(),
        }), ..AnimatorController::default() };
        for (refresh_before_write, write_after_replay, refresh_after_write) in [
            (false, false, false), (false, true, false), (true, false, false), (true, true, false), (false, true, true),
        ] {
            let case = format!("override={layered}, refresh_before_write={refresh_before_write}, write_after_replay={write_after_replay}, refresh_after_write={refresh_after_write}");
            let mut app = App::new();
            app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
            let actor = app.world.spawn((me_ecs::LocalTransform::IDENTITY, player(&source), controller.clone(), behavior())).id();
            let other = app.world.spawn(player(&target)).id();
            let assets = AnimationAssets2D::load_with_controller_overrides(&mut app.world, project, &[(source.guid, &original), (target.guid, &controller)]).unwrap();
            AnimationRuntime2D::begin(&mut app.world, assets);
            start_scripts(&mut app.world);

            app.world.get_mut::<AnimationPlayer2D>(actor).unwrap().driver = AnimationDriver2D::Animator(target.clone());
            assert_eq!(app.world.resource::<AnimationRuntime2D>().frame(actor).unwrap().state.as_deref(), Some("Source"), "{case}");
            call_canvas_entity_click(&mut app.world, actor, 6);
            if refresh_before_write { AnimationRuntime2D::refresh(&mut app.world); }
            if write_after_replay { call_canvas_entity_click(&mut app.world, actor, 7); }
            if refresh_after_write { AnimationRuntime2D::refresh(&mut app.world); }

            let mut expected = controller.clone();
            if write_after_replay { expected.set_int("ComboStep", 17); }
            for step in 1..=2 {
                app.tick_fixed_once();
                assert_eq!(runtime_controller(&mut app.world, actor).parameters, expected.parameters, "{case}, step={step}");
                let runtime = app.world.resource::<AnimationRuntime2D>();
                assert_eq!(runtime.steps(), step, "{case}");
                assert_eq!(runtime.animator_fixed_frame(actor).unwrap().state, "Idle", "{case}, step={step}");
                assert_eq!(runtime.override_fixed_frame(actor).map(|frame| frame.frame.state.as_str()), layered.then_some("Upper"), "{case}, step={step}");
            }
            assert_eq!(runtime_controller(&mut app.world, other).parameters, controller.parameters, "{case}");
            assert_eq!(app.world.get::<AnimatorController>(actor), Some(&controller), "{case}");
            assert_eq!(app.world.resource::<AnimationRuntime2D>().assets().controller(&target).unwrap(), &controller, "{case}");
            let saved = crate::capture_scene_document(&mut app.world, "Animator replay").entities.into_iter().find_map(|record| record.animator_controller).unwrap();
            assert_eq!(saved.parameters, controller.parameters, "{case}");
        }
    }
}
