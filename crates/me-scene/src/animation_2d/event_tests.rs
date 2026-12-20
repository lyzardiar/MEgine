use super::*;
use crate::{SceneScriptHost, UiText, record_keys::SceneRecordId};
use me_anim::{anim2d::{AnimationEventMarker2D, AnimationEventParam2D, TransitionBlend2D}, controller::{ConditionOp, ParamCondition}};
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader, begin_play_session, end_play_session};
use std::sync::Arc;

#[path = "blend_tree_tests.rs"]
mod blend_tree_tests;

#[path = "override_layer_tests.rs"]
mod override_layer_tests;

struct Behavior(&'static str);
impl ScriptSourceLoader for Behavior {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [4; 32], executable_js: self.0.into() })
    }
}

const TRACE: &str = r#"
export default {
    onEnable(ctx) { ctx.setText("ready"); },
    mark(label, event, ctx) {
        const text = ctx.getText();
        ctx.setText(text + "|" + label + "@" + event.tick + ":" + ctx.getImageFillAmount().toFixed(2));
    },
    deactivate(_, event, ctx) { ctx.setActive(ctx.findEntityByName("Receiver"), false); },
    pause(_, event, ctx) { ctx.setAnimationPaused(true); },
    replay(_, event, ctx) { ctx.replayAnimation(); },
    tracked(_, event, ctx) {
        const target = event.playerEntityId;
        const ticket = ctx.replayAnimationTracked(target);
        if (typeof ticket !== "string" || ctx.getNodeInfo(target).animation?.run === ticket) throw Error("uncommitted replay");
        ctx.setText(ticket);
    },
    inspectTracked(_, event, ctx) {
        const state = ctx.getNodeInfo(event.playerEntityId).animation;
        if (state && !Object.isFrozen(state)) throw Error("mutable run snapshot");
        ctx.setText(state ? state.run + "/" + state.finished : "none");
    },
    rejectTracked(_, event, ctx) {
        ctx.replayAnimationTracked(event.playerEntityId);
        throw Error("reject this replay");
    },
    shared(label, _, ctx) {
        const target = ctx.findEntityByName("Receiver");
        ctx.setText(target, ctx.getText(target) + "|" + label);
    }
};
"#;

fn host(project: &Project, app: &mut App, player_mode: bool) {
    let options = if player_mode { ScriptSessionOptions::player(&project.0, None) } else { ScriptSessionOptions::editor(&project.0, None) };
    let mut options = options.with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Behavior(TRACE)));
    begin_play_session(&mut app.world, options).unwrap();
}

fn owner(app: &mut App, id: u64, name: &str) -> Entity {
    app.world.spawn((SceneRecordId(id), SceneName(name.into()), UiCanvas::default(), UiText::default(), UiImage::default(), LocalTransform::IDENTITY,
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/event-test.js".into(), ..Default::default() }], 2))).id()
}

fn marker(tick: u32, slot: u32, function: &str, label: &str) -> AnimationEventMarker2D {
    AnimationEventMarker2D { tick, slot, function: function.into(), param: AnimationEventParam2D::String(label.into()) }
}

fn motion(project: &Project, name: &str, wrap_mode: WrapMode2D, start: f32, end: f32, events: Vec<AnimationEventMarker2D>) -> ClipRef {
    project.clip(&format!("{name}.anim2d.ron"), &AnimationClip2D {
        name: name.into(), duration_ticks: 4, wrap_mode, events,
        tracks: vec![track(0, TrackProperty2D::ImageFillAmount, [(0, TrackValue2D::ImageFillAmount(start)), (4, TrackValue2D::ImageFillAmount(end))])],
        ..Default::default()
    })
}

fn start(project: &Project, app: &mut App) {
    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
}

fn text(app: &App, entity: Entity) -> &str { &app.world.get::<UiText>(entity).unwrap().text }
fn summary(app: &App) -> AnimationEventSummary2D { app.world.resource::<AnimationRuntime2D>().event_summary() }

#[test]
fn tracked_once_replay_matches_only_its_committed_run_and_holds_the_terminal_sample() {
    let project = Project::new();
    let reference = motion(&project, "Tracked", WrapMode2D::Once, 0., 1., vec![]);
    let mut app = App::new();
    app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
    let player = owner(&mut app, 741, "Tracked");
    set_driver(&mut app.world, player, player, AnimationDriver2D::Timeline(reference));
    host(&project, &mut app, false);
    start(&project, &mut app);
    let call = |app: &mut App, function| {
        me_script::call_animation_event(&mut app.world, player, function, &me_script::ScriptAnimationEventParam::None,
            me_script::ScriptAnimationEventContext { player, clip_name: "Tracked", state_name: None, tick: 0, slot: 0 })
    };
    call(&mut app, "tracked");
    let a = text(&app, player).to_owned();
    call(&mut app, "tracked");
    let b = text(&app, player).to_owned();
    assert_ne!(a, b);
    app.world.resource_mut::<AnimationRuntime2D>().pause_player(player);
    for _ in 0..6 { app.tick_fixed_once(); }
    call(&mut app, "inspectTracked");
    assert_eq!(text(&app, player), format!("{b}/false"));
    app.world.resource_mut::<AnimationRuntime2D>().resume_player(player);
    for _ in 0..3 { app.tick_fixed_once(); }
    call(&mut app, "inspectTracked");
    assert_eq!(text(&app, player), format!("{b}/false"));
    app.tick_fixed_once();
    assert_eq!(app.world.get::<UiImage>(player).unwrap().fill.amount, 1.);
    for _ in 0..6 { app.tick_fixed_once(); }
    call(&mut app, "inspectTracked");
    assert_eq!(text(&app, player), format!("{b}/true"));

    AnimationRuntime2D::restart_player(&mut app.world, player);
    call(&mut app, "inspectTracked");
    assert_eq!(text(&app, player), "none");
    call(&mut app, "tracked");
    AnimationRuntime2D::stop_player(&mut app.world, player);
    call(&mut app, "inspectTracked");
    assert_eq!(text(&app, player), "none");
    call(&mut app, "tracked");
    let c = text(&app, player).to_owned();
    let result = call(&mut app, "rejectTracked");
    assert!(result.slots.iter().any(|slot| matches!(slot.outcome, me_script::ScriptAnimationEventSlotOutcome::RolledBack { .. })));
    let run = app.world.resource::<AnimationRuntime2D>().tracked_run(player, app.world.get::<AnimationPlayer2D>(player).unwrap()).unwrap();
    assert_eq!(run.run.to_string(), c);
    app.world.get_mut::<AnimationPlayer2D>(player).unwrap().driver = AnimationDriver2D::Unassigned;
    assert!(app.world.resource::<AnimationRuntime2D>().tracked_run(player, app.world.get::<AnimationPlayer2D>(player).unwrap()).is_none());
}

#[test]
fn clip_event_f0_is_once_per_editor_and_player_script_session_and_reads_published_pose() {
    let project = Project::new();
    let reference = motion(&project, "Forward", WrapMode2D::Once, 0.25, 1.0,
        vec![marker(0, 0, "mark", "boot"), marker(1, 0, "mark", "body")]);
    let mut app = App::new();
    app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
    let entity = owner(&mut app, 501, "PlayerHost");
    set_driver(&mut app.world, entity, entity, AnimationDriver2D::Timeline(reference));
    for player_mode in [false, true] {
        host(&project, &mut app, player_mode);
        start(&project, &mut app);
        AnimationRuntime2D::refresh(&mut app.world);
        app.tick_edit_only();
        let runtime = app.world.resource::<AnimationRuntime2D>();
        let AnimationDriver2D::Timeline(reference) = &app.world.get::<AnimationPlayer2D>(entity).unwrap().driver else { unreachable!() };
        let clip = runtime.assets().clip(reference).unwrap();
        let _ = sample_animation_preview_2d(&app.world, entity, reference.guid, clip, 2.0, runtime.assets().sprite_faults());
        assert_eq!(text(&app, entity), "ready");
        assert_eq!(summary(&app), AnimationEventSummary2D::default());

        AnimationRuntime2D::dispatch_initial_events(&mut app.world);
        AnimationRuntime2D::dispatch_initial_events(&mut app.world);
        app.tick_edit_only();
        assert_eq!(text(&app, entity), "ready|boot@0:0.25");
        assert_eq!(summary(&app), AnimationEventSummary2D { dispatched: 1, slot_commits: 1, ..Default::default() });
        app.tick_fixed_once();
        assert_eq!(text(&app, entity), "ready|boot@0:0.25|body@1:0.44");
        assert_eq!(summary(&app).steps, 1);
        assert_eq!(summary(&app).dispatched, 2);
        AnimationRuntime2D::stop(&mut app.world);
        end_play_session(&mut app.world);
    }
}

#[test]
fn clip_event_hard_cut_exit_time_and_live_blend_assign_events_to_the_correct_state() {
    let project = Project::new();
    let source = motion(&project, "Source", WrapMode2D::Loop, 0.2, 0.2, vec![
        marker(0, 0, "mark", "source"), marker(2, 0, "mark", "exit"), marker(3, 0, "mark", "late"),
    ]);
    let target = motion(&project, "Target", WrapMode2D::Once, 0.8, 0.8,
        vec![marker(0, 0, "mark", "target"), marker(1, 0, "mark", "target-body")]);
    for (has_exit_time, duration) in [(true, 0.0), (false, 0.0), (true, 0.1)] {
        let mut graph = AnimatorController::default();
        graph.states[0].motion_2d = Some(source.clone());
        graph.states[0].looping = true;
        graph.states[1].motion_2d = Some(target.clone());
        graph.states[1].looping = false;
        graph.transitions = vec![AnimatorTransition { from_state: graph.states[0].name.clone(), to_state: graph.states[1].name.clone(),
            duration: 0.0, blend_2d: TransitionBlend2D { duration_sec: duration, ..Default::default() }, has_exit_time, exit_time: 0.5,
            condition: (!has_exit_time).then(|| ParamCondition { param: "Speed".into(), op: ConditionOp::Greater, threshold: 0.5 }) }];
        let file = "Events.controller.ron";
        let guid = project.asset(file, &ron::to_string(&graph).unwrap(), ImporterKind::AnimatorController);
        let mut app = App::new();
        app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
        let entity = owner(&mut app, 601, "Controller");
        set_driver(&mut app.world, entity, entity, AnimationDriver2D::Animator(ControllerRef { guid, path: format!("assets/{file}") }));
        host(&project, &mut app, false);
        start(&project, &mut app);
        AnimationRuntime2D::dispatch_initial_events(&mut app.world);
        app.tick_fixed_once();
        if !has_exit_time { app.world.resource_mut::<AnimationRuntime2D>().animator_mut(entity).unwrap().set_float("Speed", 1.0); }
        app.tick_fixed_once();
        let sample = if duration == 0.0 { "0.80" } else { "0.30" };
        let exit = if has_exit_time { format!("|exit@2:{sample}") } else { String::new() };
        assert_eq!(text(&app, entity), format!("ready|source@0:0.20{exit}|target@0:{sample}"));
        app.tick_fixed_once();
        let sample = if duration == 0.0 { "0.80" } else { "0.40" };
        assert!(text(&app, entity).ends_with(&format!("|target-body@1:{sample}")));
        assert!(!text(&app, entity).contains("late"));
    }
}

#[test]
fn clip_event_same_substep_activation_controls_delivery_and_faults_rearm_after_success() {
    let project = Project::new();
    let reference = motion(&project, "Loop", WrapMode2D::Loop, 0.5, 0.5,
        vec![marker(1, 0, "deactivate", ""), marker(1, 2, "mark", "blocked"), marker(2, 2, "mark", "repaired")]);
    let mut app = App::new();
    app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
    let player = owner(&mut app, 701, "Owner");
    let receiver = owner(&mut app, 702, "Receiver");
    set_driver(&mut app.world, player, receiver, AnimationDriver2D::Timeline(reference));
    app.world.get_mut::<AnimationPlayer2D>(player).unwrap().set_binding(2, Some(RuntimeAnimationTarget2D::Entity { entity: receiver, stable_id: 702 }));
    host(&project, &mut app, false);
    start(&project, &mut app);
    AnimationRuntime2D::dispatch_initial_events(&mut app.world);
    app.tick_fixed_once();
    assert_eq!(text(&app, receiver), "ready");
    assert_eq!((summary(&app).dispatched, summary(&app).skipped, summary(&app).warnings), (1, 1, 1));
    app.tick_fixed_once();
    assert_eq!((summary(&app).skipped, summary(&app).warnings), (2, 1));
    for _ in 0..3 { app.tick_fixed_once(); }
    assert_eq!((summary(&app).skipped, summary(&app).warnings), (3, 1));
    app.world.entity_mut(receiver).insert(SceneActive(true));
    app.tick_fixed_once();
    assert!(text(&app, receiver).contains("|repaired@2"));
    for _ in 0..3 { app.tick_fixed_once(); }
    assert_eq!((summary(&app).skipped, summary(&app).warnings), (4, 2));
}

#[test]
fn clip_event_zero_speed_pause_and_replay_preserve_queue_and_cursor_boundaries() {
    let project = Project::new();
    let reference = motion(&project, "Controls", WrapMode2D::Once, 0.5, 0.5, vec![
        marker(0, 0, "mark", "head"), marker(1, 0, "pause", ""), marker(1, 0, "mark", "queued"), marker(2, 0, "replay", ""),
    ]);
    let mut app = App::new();
    app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
    let player = owner(&mut app, 801, "Controls");
    set_driver(&mut app.world, player, player, AnimationDriver2D::Timeline(reference));
    app.world.get_mut::<AnimationPlayer2D>(player).unwrap().speed = 0.0;
    host(&project, &mut app, false);
    start(&project, &mut app);
    AnimationRuntime2D::dispatch_initial_events(&mut app.world);
    assert_eq!(summary(&app).dispatched, 0);
    app.world.get_mut::<AnimationPlayer2D>(player).unwrap().speed = 1.0;
    app.tick_fixed_once();
    assert_eq!(text(&app, player), "ready|head@0:0.50|queued@1:0.50");
    app.tick_fixed_once();
    assert_eq!(summary(&app).dispatched, 3);
    app.world.resource_mut::<AnimationRuntime2D>().resume_player(player);
    app.tick_fixed_once();
    assert_eq!(summary(&app).dispatched, 4);
    app.tick_fixed_once();
    assert_eq!(text(&app, player), "ready|head@0:0.50|queued@1:0.50|head@0:0.50|queued@1:0.50");
}

#[test]
fn clip_event_f0_uses_scene_preorder_even_if_child_was_spawned_first() {
    let project = Project::new();
    let parent_clip = motion(&project, "Parent", WrapMode2D::Once, 0.5, 0.5, vec![marker(0, 0, "shared", "parent")]);
    let child_clip = motion(&project, "Child", WrapMode2D::Once, 0.5, 0.5, vec![marker(0, 0, "shared", "child")]);
    let mut app = App::new();
    app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
    let child = owner(&mut app, 901, "Child");
    let parent = owner(&mut app, 902, "Parent");
    let receiver = owner(&mut app, 903, "Receiver");
    app.world.entity_mut(child).insert(ParentEntity(parent));
    set_driver(&mut app.world, child, receiver, AnimationDriver2D::Timeline(child_clip));
    set_driver(&mut app.world, parent, receiver, AnimationDriver2D::Timeline(parent_clip));
    host(&project, &mut app, false);
    start(&project, &mut app);
    AnimationRuntime2D::dispatch_initial_events(&mut app.world);
    assert_eq!(text(&app, receiver), "ready|parent|child");
    assert_eq!(summary(&app).steps, 0);
    assert_eq!(summary(&app).dispatched, 2);
}
