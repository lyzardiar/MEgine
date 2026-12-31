use super::*;

#[path = "hot_reload_tests/controller_fields.rs"]
mod controller_fields;
#[path = "hot_reload_tests/list_fields.rs"]
mod list_fields;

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
    assert_eq!(result.slots, vec![ScriptAnimationEventSlotResult { slot_index: 0, slot_id: 1, generation: Some(generation), outcome: ScriptAnimationEventSlotOutcome::Committed { ops: 1 } }],
        "status={:?}, trace={:?}", world.non_send::<ScriptHost>().slot_status(target, 1).cloned(), trace(world));
}

fn stage(app: &mut App, expected: ScriptReloadStage, slot: Entity) -> ScriptReloadReceipt {
    let receipts = script_reload_status(&app.world);
    let receipt = receipts.into_iter().find(|receipt| matches!(&receipt.state, ScriptReloadState::Rejected(failure) if failure.stage == expected)).unwrap();
    let ScriptReloadState::Rejected(failure) = &receipt.state else { unreachable!() };
    assert_eq!(failure.slot.unwrap().entity, slot);
    receipt
}

#[test]
fn hr_character_controller_lookup_uses_only_live_callbacks() {
    struct Attached;
    impl ScriptHostAdapter for Attached {
        fn has_character_controller_3d(&self, world: &World, entity: Entity) -> bool { world.get::<TestScene>(entity).is_some() }
    }
    let project = Project::new();
    let source = r#"
        import { Behaviour, CharacterController3D, component } from "@mengine/sdk";
        @component
        export default class Motor extends Behaviour {
            onStart() {}
            onFixedUpdate() {
                const motor = this.getComponent<CharacterController3D>();
                if (!motor || motor !== this.gameObject.getComponent<CharacterController3D>() || motor.getMovement() !== null) throw Error("bad controller");
                this.ctx.log.info("motor:old");
            }
        }
    "#;
    project.write("Motor.ts", source);
    let mut app = app();
    let actor = spawn(&mut app.world, "actor", 1, slot(1, "Motor.ts"));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(Attached)).unwrap();
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["motor:old"]);

    project.write("Motor.ts", &source.replace("onStart() {}", "onStart() { try { this.getComponent(CharacterController3D); } catch (_) {} }"));
    observe(&mut app, false);
    app.tick_fixed_once();
    stage(&mut app, ScriptReloadStage::Start, actor);
    assert_eq!(trace(&mut app.world), ["hasCharacterController3D: reload callbacks require snapshot reads; live 3D physics reads are unavailable", "motor:old"]);

    project.write("Motor.ts", &source.replace("motor:old", "motor:new"));
    observe(&mut app, false);
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["motor:new"]);
}

#[test]
fn quickjs_memory_limits_sampling_and_resets_on_replay() {
    use std::time::{Duration, Instant};

    let project = Project::new();
    let options = || ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter);
    let mut app = app();
    begin_play_session(&mut app.world, options()).unwrap();
    let start = Instant::now();
    let sample = |app: &App, ms| app.world.non_send::<ScriptHost>().sample_quickjs_memory(start + Duration::from_millis(ms));
    assert_eq!(sample(&app, 0), QuickJsMemorySample::default());
    assert!(!app.world.non_send::<ScriptHost>().vm.is_initialized());

    app.world.non_send_mut::<ScriptHost>().load_module("globalThis.memoryProbe = new ArrayBuffer(4 * 1024 * 1024);").unwrap();
    assert_eq!(sample(&app, 249), QuickJsMemorySample::default());
    let allocated = sample(&app, 250);
    assert_eq!(allocated.runtime_count, 1);
    assert!(allocated.allocated_bytes >= 4 * 1024 * 1024 && allocated.object_count > 0);
    assert_eq!(allocated.peak_allocated_bytes, allocated.allocated_bytes);

    app.world.non_send::<ScriptHost>().vm.eval_named("delete globalThis.memoryProbe;", "mengine:memory-probe").unwrap();
    assert_eq!(sample(&app, 499), allocated);
    let released = sample(&app, 500);
    assert!(released.allocated_bytes < allocated.allocated_bytes);
    assert_eq!(released.peak_allocated_bytes, allocated.peak_allocated_bytes);

    end_play_session(&mut app.world);
    assert_eq!(sample(&app, 500), QuickJsMemorySample::default());
    assert!(app.world.non_send::<ScriptHost>().quickjs_memory.get().is_none());
    begin_play_session(&mut app.world, options()).unwrap();
    assert_eq!(sample(&app, 500), QuickJsMemorySample::default());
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
    assert!(!project.root().join("Library/Cache/scripts").exists(), "initial TypeScript graph compiled twice");
    assert!(trace(&mut app.world).iter().any(|line| line == "A:fixed:1:2:2:2:7"));
    let now = std::time::Instant::now();
    let memory = |app: &App| app.world.non_send::<ScriptHost>().sample_quickjs_memory(now);
    let vm = &app.world.non_send::<ScriptHost>().vm;
    vm.eval_named("globalThis.memoryProbe = new ArrayBuffer(4 * 1024 * 1024);", "mengine:memory-probe").unwrap();
    let initial_memory = memory(&app);
    assert_eq!(initial_memory.runtime_count, 1);
    vm.eval_named("delete globalThis.memoryProbe;", "mengine:memory-probe").unwrap();

    project.write("step.ts", "export const step: number = 10;");
    observe(&mut app, false);
    assert!(matches!(script_reload_status(&app.world)[0].state, ScriptReloadState::Pending(ScriptReloadPendingReason::FixedStep)));
    assert_eq!(memory(&app), initial_memory);
    app.tick_fixed_once();
    event(&mut app.world, a, 3, 1);
    assert_eq!(x(&app.world, a), 12.0);
    assert_eq!(app.world.get::<TestScene>(a).unwrap().text, ":1/2:10/3");
    let receipt = &script_reload_status(&app.world)[0];
    assert_eq!(receipt.slots.iter().map(|slot| (slot.slot.entity, slot.generation, slot.active)).collect::<Vec<_>>(), [(a, 1, true), (b, 1, true), (inactive, 1, false)]);
    let ScriptReloadState::Applied { generation: 1, recovered: false, retirement_faults } = &receipt.state else { panic!("{:?}", receipt.state); };
    let reloaded_memory = memory(&app);
    assert_eq!(reloaded_memory.runtime_count, 2);
    assert!(reloaded_memory.allocated_bytes < initial_memory.allocated_bytes);
    assert_eq!(reloaded_memory.peak_allocated_bytes, reloaded_memory.allocated_bytes);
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
    assert_eq!(memory(&app), reloaded_memory);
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

#[test]
fn hr_debug_step_gates_rebind_until_old_stack_unwinds() {
    use std::{cell::{Cell, RefCell}, rc::Rc, sync::{Arc, atomic::{AtomicUsize, Ordering}}, thread, time::Duration};

    let project = Project::new();
    let path = "Mover.ts";
    let rev1 = "export default {\n  onFixedUpdate(ctx) {\n    const amount: number = 1;\n    const previous = ctx.getTransform().position[0];\n    if (previous === 1) { debugger; }\n    ctx.setPosition([previous + amount, 0, 0]);\n  }\n};";
    let rev2 = "export default {\n  onFixedUpdate(ctx) {\n    const amount: number = 10;\n\n      const previous = ctx.getTransform().position[0];\n      ctx.setPosition([previous + amount, 0, 0]);\n  }\n};";
    project.write("Mover.ts", rev1);
    let mut app = app();
    let mover = spawn(&mut app.world, "Mover", 1, slot(1, "Mover.ts"));
    let (transport, wire) = script_debug_channel();
    let pauses = Arc::new(AtomicUsize::new(0));
    let notify = pauses.clone();
    let mut options = ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter);
    options.debug_hook = Some(Rc::new(RefCell::new(ScriptDebugChannelHook::new(transport)
        .with_pause_notice(move || { notify.fetch_add(1, Ordering::Release); }))));
    let point = || ScriptDebugCommand::SetBreakpoints { path: path.into(), breakpoints: vec![DebugBreakpoint {
        line: 4, hit_condition: Some(DebugHitCondition::Equal(1)), ..Default::default()
    }] };
    wire.requests.send(DebugRequest { id: 0, command: point() }).unwrap();
    begin_play_session(&mut app.world, options).unwrap();
    let watch = script_reload_watch(&app.world).unwrap();
    let wire = thread::scope(|scope| {
        let project = &project;
        let watch = &watch;
        let driver = scope.spawn(move || {
            let next = Cell::new(1);
            let event = || wire.events.recv_timeout(Duration::from_secs(5)).unwrap();
            let until = |predicate: fn(&ScriptDebugEvent) -> bool| std::iter::from_fn(|| Some(event())).find(predicate).unwrap();
            let call = |command| {
                let id = next.replace(next.get() + 1);
                wire.requests.send(DebugRequest { id, command }).unwrap();
                loop {
                    match event() {
                        ScriptDebugEvent::Response { id: got, result } if got == id => break result.unwrap(),
                        ScriptDebugEvent::Stopped(stop) => panic!("unexpected stop: {stop:?}"),
                        _ => {}
                    }
                }
            };
            let stop = || {
                let ScriptDebugEvent::Stopped(stop) = until(|event| matches!(event, ScriptDebugEvent::Stopped(_))) else { unreachable!() };
                stop
            };
            let inspect = |line, col, amount| {
                let DebugResponse::StackTrace { frames, .. } = call(ScriptDebugCommand::StackTrace { start: 0, count: None }) else { panic!() };
                let frame = &frames[0];
                assert_eq!((&*frame.location.script_path, frame.location.line, frame.location.col), (path, line, col));
                let DebugResponse::Scopes(scopes) = call(ScriptDebugCommand::Scopes { frame: frame.id }) else { panic!() };
                let DebugResponse::Variables(values) = call(ScriptDebugCommand::Variables { reference: scopes[0].variables_reference, start: 0, count: None }) else { panic!() };
                assert_eq!(values.iter().find(|value| value.name == "amount").unwrap().value, amount);
            };
            let first = stop();
            assert_eq!(pauses.load(Ordering::Acquire), 1);
            assert_eq!(first.reason, DebugStopReason::Breakpoint);
            project.write("Mover.ts", rev2);
            let observation = watch.next_observation().unwrap();
            assert!(observation.observe(observation.capture()));
            assert!(watch.has_queued_observation());
            inspect(4, 5, "1");
            let DebugResponse::Breakpoints(bindings) = call(point()) else { panic!() };
            assert_eq!(bindings[0].site_id, first.site_id);
            assert_eq!(bindings[0].location.as_ref(), Some(&first.location));
            call(ScriptDebugCommand::Resume(DebugResumeAction::StepOut));

            let old = stop();
            assert_eq!((old.reason, old.location.line), (DebugStopReason::Debugger, 5));
            inspect(5, old.location.col, "1");
            call(ScriptDebugCommand::Resume(DebugResumeAction::Continue));

            let ScriptDebugEvent::BreakpointsChanged { bindings, .. } = until(|event| matches!(event, ScriptDebugEvent::BreakpointsChanged { .. })) else { unreachable!() };
            let new = stop();
            assert_eq!(new.reason, DebugStopReason::Breakpoint);
            assert_eq!(bindings[0].location.as_ref(), Some(&new.location));
            assert_eq!(bindings[0].site_id, new.site_id);
            assert_ne!(new.site_id, first.site_id);
            inspect(5, 7, "10");
            call(ScriptDebugCommand::Resume(DebugResumeAction::Continue));
            wire
        });
        app.tick_fixed_once();
        assert_eq!(x(&app.world, mover), 1.0);
        assert_eq!(app.world.non_send::<ScriptHost>().debugger_reload_gate(), Some(ScriptReloadGate::DebuggerStep));
        poll_script_reload(&mut app.world);
        assert!(matches!(script_reload_status(&app.world)[0].state, ScriptReloadState::Pending(ScriptReloadPendingReason::Gate(ScriptReloadGate::DebuggerStep))));
        app.tick_fixed_once();
        assert_eq!(x(&app.world, mover), 2.0);
        assert!(matches!(script_reload_status(&app.world)[0].state, ScriptReloadState::Pending(ScriptReloadPendingReason::Gate(ScriptReloadGate::DebuggerStep))));
        app.tick_fixed_once();
        assert_eq!(x(&app.world, mover), 12.0);
        assert!(matches!(script_reload_status(&app.world)[0].state, ScriptReloadState::Applied { generation: 1, .. }));
        driver.join().unwrap()
    });

    project.write("Mover.ts", rev1);
    let next = watch.next_observation().unwrap();
    assert!(next.observe(next.capture()));
    wire.requests.send(DebugRequest { id: 100, command: ScriptDebugCommand::Stop }).unwrap();
    app.tick_fixed_once();
    assert_eq!(x(&app.world, mover), 12.0);
    assert!(app.world.non_send::<ScriptHost>().debugger_stopped());
    end_play_session(&mut app.world);
    assert!(watch.next_observation().is_none());
}
