use super::*;

const A: &str = r#"
    import { step } from './step.ts';
    let moduleCount = 0;
    export default {
        fields: { speed: { type: 'i32', default: 3 } },
        reloadState: { counter: 'number' }, counter: 0, unlisted: 0,
        onAwake(ctx) { ctx.setSpriteOrder(step); ctx.log.info('A:awake'); },
        onEnable(ctx) { ctx.log.info('A:enable'); },
        onStart(ctx) { ctx.log.info('A:start'); },
        onFixedUpdate(ctx) {
            ctx.setPosition([ctx.getTransform().position[0] + step, 0, 0]);
            ctx.log.info(`A:fixed:${step}:${++this.counter}:${++this.unlisted}:${++moduleCount}:${this.speed}`);
        },
        onDisable(ctx) { ctx.setPosition([900, 0, 0]); },
        onDestroy(ctx) { ctx.setText('retired'); },
        marker(_, event, ctx) { ctx.setText(ctx.getText() + `:${step}/${event.tick}`); }
    };
"#;
const B: &str = r#"
    import { step } from './step.ts';
    export default {
        reloadState: { counter: 'number' }, counter: 0,
        onAwake(ctx) {
            if (ctx.getSpriteOrder(ctx.findEntityByName('A')) !== step) throw Error('group overlay order');
            ctx.log.info('B:awake');
        },
        onEnable(ctx) { ctx.log.info('B:enable'); },
        onStart(ctx) { ctx.log.info('B:start'); },
        onFixedUpdate(ctx) { ctx.log.info(`B:fixed:${step}:${++this.counter}`); },
        onDisable(ctx) { ctx.setSpriteOrder(-900); },
        onDestroy(ctx) { ctx.setText('retired'); }
    };
"#;

fn spawn(world: &mut World, name: &'static str, order: u32, assignment: ScriptSlot) -> Entity {
    world.spawn((HierarchyOrder(order), TestScene::new(name, u64::from(order)), LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![assignment], 2))).id()
}

fn x(world: &World, entity: Entity) -> f32 { world.get::<LocalTransform>(entity).unwrap().translation[0] }

fn observe(app: &mut App, retry: bool) {
    let watch = script_reload_watch(&app.world).unwrap();
    let revision = watch.capture();
    assert!(if retry { watch.retry(revision) } else { watch.observe(revision) });
    poll_script_reload(&mut app.world);
}

fn event(world: &mut World, target: Entity, tick: u32, generation: u64) {
    let result = call_animation_event(world, target, "marker", &ScriptAnimationEventParam::None, ScriptAnimationEventContext {
        player: target, clip_name: "Walk", state_name: None, tick, slot: 0,
    });
    assert_eq!(result.slots, vec![ScriptAnimationEventSlotResult { slot_index: 0, slot_id: 1, generation: Some(generation), outcome: ScriptAnimationEventSlotOutcome::Committed { ops: 1 } }]);
}

fn stage(app: &mut App, expected: ScriptReloadStage, slot: Entity) -> ScriptReloadReceipt {
    let receipts = script_reload_status(&app.world);
    let receipt = receipts.into_iter().find(|receipt| matches!(&receipt.state, ScriptReloadState::Rejected(failure) if failure.stage == expected)).unwrap();
    let ScriptReloadState::Rejected(failure) = &receipt.state else { unreachable!() };
    assert_eq!(failure.slot.unwrap().entity, slot);
    receipt
}

#[test]
fn hr_fixed_boundary_transaction_and_event_dispatch() {
    let project = Project::new();
    project.write("A.js", A);
    project.write("B.ts", B);
    project.write("step.ts", "export const step: number = 1;");
    project.write("U.js", "export default { n: 0, onFixedUpdate(ctx) { ctx.log.info(`U:${++this.n}`); } };");
    let mut app = app();
    let mut a_slot = slot(1, "A.js");
    a_slot.fields.push(ScriptFieldEntry { name: "speed".into(), value: ScriptFieldValue::I32(7) });
    let a = spawn(&mut app.world, "A", 1, a_slot.clone());
    let b = spawn(&mut app.world, "B", 2, slot(1, "B.ts"));
    let inactive = spawn(&mut app.world, "inactive", 3, slot(1, "B.ts"));
    app.world.entity_mut(inactive).insert(SceneActive(false));
    let u = spawn(&mut app.world, "U", 4, slot(1, "U.js"));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    app.tick_fixed_once();
    app.tick_fixed_once();
    event(&mut app.world, a, 2, 0);
    assert_eq!(x(&app.world, a), 2.0);
    assert!(trace(&mut app.world).iter().any(|line| line == "A:fixed:1:2:2:2:7"));

    project.write("step.ts", "export const step: number = 10;");
    observe(&mut app, false);
    assert!(matches!(script_reload_status(&app.world)[0].state, ScriptReloadState::Pending(ScriptReloadPendingReason::FixedStep)));
    app.tick_fixed_once();
    event(&mut app.world, a, 3, 1);
    assert_eq!(x(&app.world, a), 12.0);
    assert_eq!(app.world.get::<TestScene>(a).unwrap().text, ":1/2:10/3");
    let receipt = &script_reload_status(&app.world)[0];
    assert_eq!(receipt.slots.iter().map(|slot| (slot.slot.entity, slot.generation, slot.active)).collect::<Vec<_>>(), [(a, 1, true), (b, 1, true), (inactive, 1, false)]);
    let ScriptReloadState::Applied { generation: 1, recovered: false, retirement_faults } = &receipt.state else { panic!("{:?}", receipt.state); };
    assert_eq!(retirement_faults.iter().map(|fault| (fault.slot.unwrap().entity, fault.stage)).collect::<Vec<_>>(), [
        (b, ScriptReloadStage::RetireDisable), (b, ScriptReloadStage::RetireDestroy), (a, ScriptReloadStage::RetireDisable), (a, ScriptReloadStage::RetireDestroy),
    ]);
    let updates = trace(&mut app.world);
    let expected = ["A:awake", "A:enable", "A:start", "B:awake", "B:enable", "B:start", "A:fixed:10:3:1:1:7", "B:fixed:10:3", "U:3"];
    assert_eq!(updates.iter().filter(|line| expected.contains(&line.as_str())).map(String::as_str).collect::<Vec<_>>(), expected);
    assert_eq!(app.world.non_send::<ScriptHost>().slot_status(u, 1).unwrap().generation, 0);
    assert!(!app.world.non_send::<ScriptHost>().slot_status(inactive, 1).unwrap().awake_called);

    project.write("B.ts", "export default { onStart(ctx: any) { const broken = @; } };");
    observe(&mut app, false);
    app.tick_fixed_once();
    let syntax = stage(&mut app, ScriptReloadStage::Source, b);
    let ScriptReloadState::Rejected(failure) = syntax.state else { unreachable!() };
    assert_eq!(failure.fault.location.as_ref().map(|loc| (loc.script_path.as_str(), loc.line)), Some(("B.ts", 1)));
    assert_eq!(x(&app.world, a), 22.0);
    assert!(trace(&mut app.world).iter().any(|line| line == "A:fixed:10:4:2:2:7"));

    let broken_a = A.replace("ctx.setSpriteOrder(step);", "ctx.setSpriteOrder(step); ctx.setPosition([800, 0, 0]); ctx.setText('candidate');");
    project.write("A.js", &broken_a);
    project.write("B.ts", &B.replace("ctx.log.info('B:start');", "throw Error('candidate start failure');"));
    observe(&mut app, false);
    app.tick_fixed_once();
    let first = stage(&mut app, ScriptReloadStage::Start, b);
    assert_eq!(x(&app.world, a), 32.0);
    assert_eq!(app.world.get::<TestScene>(a).unwrap().text, ":1/2:10/3");
    assert!(!trace(&mut app.world).iter().any(|line| line == "A:awake"));
    drain_script_reload_receipts(&mut app.world);
    observe(&mut app, false);
    app.tick_fixed_once();
    assert!(drain_script_reload_receipts(&mut app.world).is_empty());
    observe(&mut app, true);
    app.tick_fixed_once();
    assert_eq!(stage(&mut app, ScriptReloadStage::Start, b).fingerprint, first.fingerprint);

    project.write("B.ts", &B.replace("ctx.log.info('B:start');", "try { ctx.replayAnimation(); } catch (_) {}"));
    observe(&mut app, false);
    app.tick_fixed_once();
    stage(&mut app, ScriptReloadStage::Start, b);
    assert_eq!(x(&app.world, a), 62.0);
    assert_eq!(app.world.get::<TestScene>(a).unwrap().text, ":1/2:10/3");
    trace(&mut app.world);

    project.write("A.js", A);
    project.write("B.ts", B);
    project.write("step.ts", "export const step: number = 50;");
    let outdated = script_reload_watch(&app.world).unwrap();
    let intermediate = outdated.capture();
    assert!(outdated.set_gate(ScriptReloadGate::EditorPaused));
    project.write("step.ts", "export const step: number = 100;");
    let latest = outdated.next_observation().unwrap();
    assert!(latest.observe(latest.capture()));
    assert!(outdated.has_queued_observation());
    poll_script_reload(&mut app.world);
    assert!(!outdated.observe(intermediate));
    assert!(matches!(script_reload_status(&app.world)[0].state, ScriptReloadState::Pending(ScriptReloadPendingReason::Gate(ScriptReloadGate::EditorPaused))));
    assert!(outdated.set_gate(ScriptReloadGate::ManualStep));
    app.tick_fixed_once();
    assert_eq!(x(&app.world, a), 72.0);
    assert!(outdated.set_gate(ScriptReloadGate::Running));
    app.tick_fixed_once();
    assert_eq!(x(&app.world, a), 172.0);
    let final_receipts = script_reload_status(&app.world);
    assert!(matches!(final_receipts[0].state, ScriptReloadState::Applied { generation: 2, recovered: true, .. }));
    let updates = trace(&mut app.world);
    assert!(updates.iter().any(|line| line == "A:fixed:100:10:1:1:7"));
    assert!(updates.iter().any(|line| line == "B:fixed:100:10"));
    assert!(updates.iter().any(|line| line == "U:10"));
    assert_eq!(app.world.get::<ScriptComponents>(a).unwrap().slots, [a_slot]);
    app.world.entity_mut(inactive).insert(SceneActive(true));
    app.tick_fixed_once();
    let logs = logs(&mut app.world);
    let activated: Vec<_> = logs.iter().filter(|log| log.origin.entity() == Some(inactive)).map(|log| log.message.as_str()).collect();
    assert_eq!(activated, ["B:awake", "B:enable", "B:start", "B:fixed:100:1"]);

    project.write("step.ts", "export const step: number = 200;");
    observe(&mut app, false);
    project.write("step.ts", "export const step: number = 300;");
    app.tick_fixed_once();
    assert_eq!(x(&app.world, a), 372.0);
    assert!(matches!(script_reload_status(&app.world)[0].state, ScriptReloadState::Pending(ScriptReloadPendingReason::SourceChanged)));
    observe(&mut app, false);
    let failed_capture = script_reload_watch(&app.world).unwrap();
    assert!(failed_capture.set_gate(ScriptReloadGate::FrameDebuggerFrozen));
    assert!(failed_capture.observe(Err(ScriptError::Js("source capture interrupted".into()))));
    poll_script_reload(&mut app.world);
    assert!(matches!(script_reload_status(&app.world)[0].state, ScriptReloadState::Pending(ScriptReloadPendingReason::Gate(ScriptReloadGate::FrameDebuggerFrozen))));
    let stale = script_reload_watch(&app.world).unwrap();
    let stale_revision = stale.capture();
    end_play_session(&mut app.world);
    assert!(script_reload_status(&app.world).is_empty());
    assert!(!stale.observe(stale_revision));
    assert!(!stale.set_gate(ScriptReloadGate::Running));
    assert!(stale.next_observation().is_none());
}
