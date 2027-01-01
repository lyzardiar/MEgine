use super::*;
use me_ecs::Resource;
use ScriptAnimationEventOutcome as EventOutcome;
use ScriptAnimationEventSlotOutcome as SlotOutcome;

#[derive(Resource, Default)]
struct Replays(Vec<Entity>);

#[derive(Resource, Default)]
struct OverrideWrites(Vec<(Entity, f64)>);

#[derive(Resource, Default)]
struct LayerWrites(Vec<(Entity, u32, f64)>);

#[derive(Resource, Default)]
struct TimelineCommands(Vec<(Entity, ScriptRuntimeCommand)>);

struct AnimationAdapter;

impl ScriptHostAdapter for AnimationAdapter {
    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.get_text(world, entity) }
    fn set_text(&self, world: &mut World, entity: Entity, value: String) { TestAdapter.set_text(world, entity, value); }
    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        match command {
            ScriptRuntimeCommand::ReplayAnimation => world.get_resource_or_init::<Replays>().0.push(entity),
            ScriptRuntimeCommand::AnimatorOverrideWeight(weight) => world.get_resource_or_init::<OverrideWrites>().0.push((entity, weight)),
            ScriptRuntimeCommand::AnimatorLayerWeight3D { layer_index, weight } => world.get_resource_or_init::<LayerWrites>().0.push((entity, layer_index, weight)),
            cmd @ (ScriptRuntimeCommand::PlayTimeline | ScriptRuntimeCommand::StopTimeline | ScriptRuntimeCommand::SetTimelineTime(_)) => {
                world.get_resource_or_init::<TimelineCommands>().0.push((entity, cmd));
            }
            _ => {}
        }
    }
}

fn dispatch(world: &mut World, target: Entity, player: Entity, function: &str) -> ScriptAnimationEventDispatch {
    call_animation_event(world, target, function, &ScriptAnimationEventParam::None, ScriptAnimationEventContext {
        player, clip_name: "Walk", state_name: None, tick: 15, slot: 0,
    })
}

fn actor(world: &mut World, slots: Vec<ScriptSlot>) -> Entity {
    let next_slot_id = slots.iter().map(|slot| slot.slot_id).max().unwrap_or(0) + 1;
    world.spawn((TestScene::new("actor", 10), LocalTransform::IDENTITY, ScriptComponents::from_slots(slots, next_slot_id))).id()
}

#[test]
fn animator_override_weight_is_staged_with_animation_event_effects() {
    let project = Project::new();
    project.write("assets/receiver.js", r#"
        export default {
            marker(_, event, ctx) {
                ctx.setAnimatorOverrideWeight(event.playerEntityId, Number.MAX_VALUE);
                ctx.setAnimatorOverrideWeight(ctx.entity, NaN);
            },
            rollback(_, event, ctx) {
                ctx.setAnimatorOverrideWeight(event.playerEntityId, 0.5);
                throw Error("rollback weight");
            },
        };
    "#);
    let mut app = app();
    let player = app.world.spawn(LocalTransform::IDENTITY).id();
    let receiver = actor(&mut app.world, vec![slot(1, "assets/receiver.js")]);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(AnimationAdapter)).unwrap();
    dispatch(&mut app.world, receiver, player, "marker");
    dispatch(&mut app.world, receiver, player, "rollback");
    let writes = &app.world.resource::<OverrideWrites>().0;
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0], (player, f64::MAX));
    assert_eq!(writes[1].0, receiver);
    assert!(writes[1].1.is_nan());
}

#[test]
fn animator_layer_weight_3d_is_staged_and_invalid_writes_roll_back() {
    let project = Project::new();
    project.write("assets/layers.js", r#"
        export default {
            marker(_, event, ctx) {
                ctx.setAnimatorLayerWeight3D(event.playerEntityId, 1, 0);
                ctx.setAnimatorLayerWeight3D(event.playerEntityId, 1, 0.5);
                ctx.setAnimatorLayerWeight3D(ctx.entity, 0, 1);
                ctx.setAnimatorLayerWeight3D(null, 0, 0.25);
            },
            rollback(_, event, ctx) {
                ctx.setAnimatorLayerWeight3D(event.playerEntityId, 1, 1);
                throw Error("rollback layer weight");
            },
            invalidIndex(_, event, ctx) {
                ctx.setAnimatorLayerWeight3D(event.playerEntityId, 1, 1);
                ctx.setAnimatorLayerWeight3D(event.playerEntityId, 1.5, 0.5);
            },
            invalidWeight(_, event, ctx) {
                ctx.setAnimatorLayerWeight3D(event.playerEntityId, 1, 1);
                ctx.setAnimatorLayerWeight3D(event.playerEntityId, 1, Infinity);
            },
        };
    "#);
    let mut app = app();
    let player = app.world.spawn(LocalTransform::IDENTITY).id();
    let receivers: [_; 4] = std::array::from_fn(|_| actor(&mut app.world, vec![slot(1, "assets/layers.js")]));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(AnimationAdapter)).unwrap();
    let committed = dispatch(&mut app.world, receivers[0], player, "marker");
    assert_eq!(committed.slots[0].outcome, SlotOutcome::Committed { ops: 3 });
    for (receiver, hook) in receivers[1..].iter().zip(["rollback", "invalidIndex", "invalidWeight"]) {
        let result = dispatch(&mut app.world, *receiver, player, hook);
        assert!(matches!(result.slots[0].outcome, SlotOutcome::RolledBack { ops: 1, .. }), "{result:?}");
    }
    assert_eq!(app.world.resource::<LayerWrites>().0, [(player, 1, 0.0), (player, 1, 0.5), (receivers[0], 0, 1.0)]);
}

#[test]
fn native_arguments_frozen_context_and_slot_array_order() {
    let project = Project::new();
    project.write("assets/receiver.js", r#"
        export default {
            count: 0,
            onAwake() { Object.freeze = value => value; },
            marker(param, eventCtx, ctx) {
                if (!Object.isFrozen(eventCtx) || !Object.isFrozen(eventCtx.playerEntityId)) throw Error("event context is mutable");
                let blocked = 0;
                try { eventCtx.tick = 0; } catch (error) { if (error instanceof TypeError) blocked++; }
                try { eventCtx.playerEntityId.extra = 0; } catch (error) { if (error instanceof TypeError) blocked++; }
                if (blocked !== 2) throw Error("expected strict-mode TypeError");
                if (eventCtx.playerEntityId.lo === ctx.entity.lo && eventCtx.playerEntityId.hi === ctx.entity.hi) throw Error("player alias");
                if (eventCtx.clipName !== "Walk" || eventCtx.tick !== 4294967295 || eventCtx.slot !== 5) throw Error("metadata mismatch");
                const state = eventCtx.stateName === null ? "timeline" : eventCtx.stateName;
                ctx.setText(ctx.getText() + `|${ctx.slotId}:${++this.count}:${state}:${typeof param}:${param}:${eventCtx.playerEntityId.lo}:${eventCtx.playerEntityId.hi}`);
            }
        };
    "#);
    let mut app = app();
    let player = app.world.spawn(LocalTransform::IDENTITY).id();
    let target = actor(&mut app.world, vec![slot(17, "assets/receiver.js"), slot(3, "assets/receiver.js")]);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    let mut expected = String::new();
    let player_bits = player.to_bits();
    for (index, (param, expected_param, state_name)) in [
        (ScriptAnimationEventParam::None, "undefined:undefined", None),
        (ScriptAnimationEventParam::Int(-12), "number:-12", Some("WalkState")),
        (ScriptAnimationEventParam::Float(0.75), "number:0.75", None),
        (ScriptAnimationEventParam::Bool(false), "boolean:false", None),
        (ScriptAnimationEventParam::String("片段".into()), "string:片段", None),
    ].into_iter().enumerate() {
        let result = call_animation_event(&mut app.world, target, "marker", &param, ScriptAnimationEventContext {
            player, clip_name: "Walk", state_name, tick: u32::MAX, slot: 5,
        });
        assert_eq!(result.outcome, EventOutcome::Dispatched);
        assert_eq!(result.slots, [17, 3].into_iter().enumerate().map(|(slot_index, slot_id)| ScriptAnimationEventSlotResult {
            slot_index, slot_id, generation: Some(0), outcome: SlotOutcome::Committed { ops: 1 },
        }).collect::<Vec<_>>());
        for slot_id in [17, 3] {
            let state = state_name.unwrap_or("timeline");
            expected.push_str(&format!("|{slot_id}:{}:{state}:{expected_param}:{}:{}", index + 1, player_bits as u32, (player_bits >> 32) as u32));
        }
    }
    assert_eq!(app.world.get::<TestScene>(target).unwrap().text, expected);
    assert!(logs(&mut app.world).is_empty());
}

#[test]
fn faults_rollback_replay_and_later_slots_and_events_continue() {
    let project = Project::new();
    project.write("assets/first.js", r#"export default { marker(_, event, ctx) { ctx.setText("first"); } };"#);
    project.write("assets/throw.js", r#"
        export default { marker(_, event, ctx) {
            ctx.setText("throw dirt");
            ctx.setPosition([90, 0, 0]);
            throw Error("animation boom");
        } };
    "#);
    project.write("assets/promise.js", r#"
        export default { async marker(_, event, ctx) {
            ctx.replayAnimation(event.playerEntityId);
            ctx.setText("promise dirt");
        } };
    "#);
    project.write("assets/not_function.js", r#"export default { marker: 42 };"#);
    project.write("assets/last.js", r#"
        export default {
            marker(_, event, ctx) {
                if (ctx.getText() !== "first" || ctx.getTransform().position[0] !== 0) throw Error("prior commits were lost or dirty writes escaped");
                ctx.setText(ctx.getText() + "|last");
                ctx.replayAnimation();
                ME.replayAnimation(event.playerEntityId);
                ctx.replayAnimation(null);
            },
            followUp(_, event, ctx) { ctx.setText(ctx.getText() + "|next"); }
        };
    "#);
    let mut app = app();
    let player = app.world.spawn(LocalTransform::IDENTITY).id();
    let target = actor(&mut app.world, vec![
        slot(20, "assets/first.js"), slot(2, "assets/throw.js"), slot(7, "assets/promise.js"),
        slot(4, "assets/not_function.js"), slot(5, "assets/last.js"),
    ]);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(AnimationAdapter)).unwrap();
    let result = dispatch(&mut app.world, target, player, "marker");
    assert_eq!(result.outcome, EventOutcome::Dispatched);
    assert_eq!(result.slots.iter().map(|slot| (slot.slot_index, slot.slot_id)).collect::<Vec<_>>(), [(0, 20), (1, 2), (2, 7), (3, 4), (4, 5)]);
    assert_eq!(result.slots[0].outcome, SlotOutcome::Committed { ops: 1 });
    for (index, expected_ops, message) in [
        (1, 2, "animation boom"), (2, 2, "callbacks must complete synchronously"), (3, 0, "must be a function"),
    ] {
        let SlotOutcome::RolledBack { ops, fault } = &result.slots[index].outcome else { panic!("{result:?}"); };
        assert_eq!(*ops, expected_ops);
        assert_eq!(fault.kind, ScriptFaultKind::RuntimeException);
        assert!(fault.message.contains(message), "{fault:?}");
    }
    assert_eq!(result.slots[4].outcome, SlotOutcome::Committed { ops: 3 });
    assert_eq!(app.world.get::<TestScene>(target).unwrap().text, "first|last");
    assert_eq!(app.world.get::<LocalTransform>(target).unwrap().translation, [0.0; 3]);
    assert_eq!(app.world.resource::<Replays>().0, [target, player]);
    let faults = logs(&mut app.world);
    assert_eq!(faults.iter().map(|entry| (entry.level, entry.origin.slot_id, entry.origin.hook.as_str())).collect::<Vec<_>>(), [
        (ScriptLogLevel::Error, Some(2), "marker"),
        (ScriptLogLevel::Error, Some(7), "marker"),
        (ScriptLogLevel::Error, Some(4), "marker"),
    ]);
    assert!(faults[0].origin.line.is_some(), "{:?}", faults[0]);
    for id in [2, 7, 4] { assert!(app.world.non_send::<ScriptHost>().slot_status(target, id).unwrap().fault.is_some()); }
    assert!(app.world.non_send_mut::<ScriptHost>().take_error_pause_request());

    let next = dispatch(&mut app.world, target, player, "followUp");
    assert_eq!(next.outcome, EventOutcome::Dispatched);
    assert_eq!(next.slots.into_iter().map(|slot| slot.outcome).collect::<Vec<_>>(), [
        SlotOutcome::MissingHandler, SlotOutcome::SkippedFaulted, SlotOutcome::SkippedFaulted, SlotOutcome::SkippedFaulted,
        SlotOutcome::Committed { ops: 1 },
    ]);
    assert_eq!(app.world.get::<TestScene>(target).unwrap().text, "first|last|next");
    let again = dispatch(&mut app.world, target, player, "marker");
    assert_eq!(again.slots[1].outcome, SlotOutcome::SkippedFaulted);
    assert_eq!(app.world.resource::<Replays>().0, [target, player, target, player]);
    assert!(logs(&mut app.world).is_empty());
    assert!(!app.world.non_send_mut::<ScriptHost>().take_error_pause_request());
}

#[test]
fn reserved_disabled_missing_and_faulted_have_distinct_receipts() {
    let project = Project::new();
    project.write("assets/status.js", r#"
        export default {
            fields: {},
            onAwake(ctx) {
                Object.setPrototypeOf(this, { inherited() { throw Error("prototype handler invoked"); } });
                Object.hasOwn = () => true;
                ctx.log.info("awake");
            },
            onUpdate() { throw Error("built-in hook invoked"); },
            absent: undefined,
            nullable: null,
            fail() { throw Error("fault once"); },
        };
    "#);
    let mut app = app();
    let disabled = actor(&mut app.world, vec![ScriptSlot { enabled: false, ..slot(8, "assets/status.js") }, slot(9, "")]);
    let healthy = actor(&mut app.world, vec![slot(10, "assets/status.js")]);
    let player = app.world.spawn(LocalTransform::IDENTITY).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    assert_eq!(trace(&mut app.world), ["awake"]);

    for name in std::iter::once("fields").chain(crate::vm_runtime::Hook::ALL.map(|hook| hook.name())) {
        assert!(is_reserved_animation_event_function(name));
        let result = dispatch(&mut app.world, healthy, player, name);
        assert_eq!(result, ScriptAnimationEventDispatch { outcome: EventOutcome::MissingEventHandler, slots: Vec::new() });
    }
    assert!(!is_reserved_animation_event_function("inherited"));
    for name in ["not_declared", "inherited", "absent", "nullable"] {
        let result = dispatch(&mut app.world, healthy, player, name);
        assert_eq!(result.outcome, EventOutcome::MissingEventHandler);
        assert_eq!(result.slots[0].outcome, SlotOutcome::MissingHandler);
    }
    let result = dispatch(&mut app.world, disabled, player, "fail");
    assert_eq!(result.outcome, EventOutcome::NoEnabledScript);
    assert_eq!(result.slots.into_iter().map(|slot| slot.outcome).collect::<Vec<_>>(), [SlotOutcome::SkippedDisabled, SlotOutcome::SkippedUnassigned]);
    assert_eq!(dispatch(&mut app.world, player, player, "fail").outcome, EventOutcome::NoEnabledScript);
    assert!(logs(&mut app.world).is_empty());

    let failed = dispatch(&mut app.world, healthy, player, "fail");
    assert_eq!(failed.outcome, EventOutcome::Dispatched);
    assert!(matches!(failed.slots[0].outcome, SlotOutcome::RolledBack { ops: 0, .. }));
    let faults = logs(&mut app.world);
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].origin.hook, "fail");
    let later = dispatch(&mut app.world, healthy, player, "fail");
    assert_eq!(later.outcome, EventOutcome::SkippedFaultedSlots);
    assert_eq!(later.slots[0].outcome, SlotOutcome::SkippedFaulted);
    assert!(logs(&mut app.world).is_empty());
}

#[test]
fn activation_commit_reconciles_before_the_next_slot() {
    let project = Project::new();
    project.write("assets/deactivate.js", r#"
        export default {
            marker(_, event, ctx) { ctx.setActive(false); },
            onDisable(ctx) { ctx.log.info("disable " + ctx.slotId); },
        };
    "#);
    project.write("assets/after.js", r#"
        export default {
            marker() { throw Error("inactive slot invoked"); },
            onDisable(ctx) { ctx.log.info("disable " + ctx.slotId); },
        };
    "#);
    let mut app = app();
    let target = actor(&mut app.world, vec![slot(22, "assets/deactivate.js"), slot(1, "assets/after.js")]);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    let result = dispatch(&mut app.world, target, target, "marker");
    assert_eq!(result.outcome, EventOutcome::Dispatched);
    assert_eq!(result.slots[0].outcome, SlotOutcome::Committed { ops: 1 });
    assert_eq!(result.slots[1].outcome, SlotOutcome::SkippedInactive);
    assert!(!app.world.get::<SceneActive>(target).unwrap().0);
    assert_eq!(trace(&mut app.world), ["disable 1", "disable 22"]);
}

#[test]
fn timeline_commands_queue_and_reject_negative_or_nan_time() {
    let project = Project::new();
    project.write("assets/tl.js", r#"
        export default {
            play(_, event, ctx) {
                ctx.playTimeline();
                ME.playTimeline(event.playerEntityId);
                ctx.setTimelineTime(1.25);
                ME.setTimelineTime(event.playerEntityId, 0.0);
                ctx.stopTimeline(event.playerEntityId);
            },
            badNeg(_, _event, ctx) {
                ctx.setTimelineTime(-0.1);
            },
            badNan(_, _event, ctx) {
                ctx.setTimelineTime(NaN);
            },
            badInf(_, _event, ctx) {
                ctx.setTimelineTime(Infinity);
            },
        };
    "#);
    let mut app = app();
    let player = app.world.spawn(LocalTransform::IDENTITY).id();
    let target = actor(&mut app.world, vec![slot(1, "assets/tl.js")]);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(AnimationAdapter)).unwrap();

    let ok = dispatch(&mut app.world, target, player, "play");
    assert_eq!(ok.outcome, EventOutcome::Dispatched);
    assert_eq!(ok.slots[0].outcome, SlotOutcome::Committed { ops: 5 });
    let cmds = &app.world.resource::<TimelineCommands>().0;
    assert_eq!(cmds.len(), 5);
    assert!(matches!(cmds[0], (e, ScriptRuntimeCommand::PlayTimeline) if e == target));
    assert!(matches!(cmds[1], (e, ScriptRuntimeCommand::PlayTimeline) if e == player));
    assert!(matches!(cmds[2], (e, ScriptRuntimeCommand::SetTimelineTime(t)) if e == target && (t - 1.25).abs() < 1e-6));
    assert!(matches!(cmds[3], (e, ScriptRuntimeCommand::SetTimelineTime(t)) if e == player && t == 0.0));
    assert!(matches!(cmds[4], (e, ScriptRuntimeCommand::StopTimeline) if e == player));

    for bad_hook in ["badNeg", "badNan", "badInf"] {
        let bad_target = actor(&mut app.world, vec![slot(1, "assets/tl.js")]);
        let res = dispatch(&mut app.world, bad_target, player, bad_hook);
        assert!(matches!(res.slots[0].outcome, SlotOutcome::RolledBack { .. }), "{bad_hook} should reject: {res:?}");
    }
    assert_eq!(app.world.resource::<TimelineCommands>().0.len(), 5);
}
