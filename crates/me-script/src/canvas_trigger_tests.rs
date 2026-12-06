use super::*;
use CanvasTriggerDispatch as Dispatch;
use CanvasTriggerSkipReason as Skip;

const PATH: &str = "assets/trigger.js";

fn target(world: &mut World, name: &'static str, stable: u64, ids: &[u32]) -> Entity {
    let scripts = ScriptComponents::from_slots(ids.iter().map(|&id| slot(id, PATH)).collect(), 1);
    world.spawn((TestScene::new(name, stable), LocalTransform::IDENTITY, scripts)).id()
}

#[test]
fn canvas_trigger_et05_exact_slot_order_and_receipts() {
    let project = Project::new();
    project.write(PATH, r#"
        globalThis.missing = () => { throw Error("unexpected global fallback"); };
        export default {
            count: 0,
            notCallable: 42,
            record(ctx, event) {
                ctx.log.info(`${event.kind}:${ctx.slotId}:${++this.count}`);
            },
            deactivate(ctx, event) {
                this.record(ctx, event);
                ctx.setActive(event.canvas, false);
            },
            explode(ctx) {
                ctx.log.info(`entered:${ctx.slotId}`);
                ctx.setText("rolled back");
                throw Error("ET-05 callback failed");
            },
            get unavailable() { throw Error("method lookup failed"); },
        };
    "#);
    #[derive(Clone, Copy, Debug)]
    enum Case { Valid, Removed, Disabled, NoMethod, NonCallable, Faulted, TargetMissing, TargetInactive, Throws, LookupThrows }
    use Case::*;
    for case in [Valid, Removed, Disabled, NoMethod, NonCallable, Faulted, TargetMissing, TargetInactive, Throws, LookupThrows] {
        let mut app = app();
        let world = &mut app.world;
        let source = target(world, "source", 1, &[31, 11, 21]);
        let separate = matches!(case, TargetMissing | TargetInactive);
        let receiver = if separate { target(world, "receiver", 2, &[21]) } else { source };
        let parent = world.spawn(SceneActive(true)).id();
        if separate { world.entity_mut(receiver).insert(ParentEntity(parent)); }
        let canvas = if matches!(case, TargetInactive) { parent } else { world.spawn_empty().id() };
        begin_play_session(world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
        let mut event = CanvasTriggerEvent { kind: CanvasTriggerKind::PointerClick, source, canvas, pointer_id: Some(0), target_px: Some([90., 40.]) };
        let method = match case {
            NoMethod => "missing",
            NonCallable => "notCallable",
            Throws => "explode",
            LookupThrows => "unavailable",
            _ => "record",
        };
        match case {
            Removed => {
                let mut component = world.get_mut::<ScriptComponents>(receiver).unwrap();
                component.slots.retain(|slot| slot.slot_id != 21);
                assert_eq!(component.add_slot(slot(21, PATH)), Some(32));
            }
            Disabled => world.get_mut::<ScriptComponents>(receiver).unwrap().slots.iter_mut().find(|slot| slot.slot_id == 21).unwrap().enabled = false,
            Faulted => {
                assert!(matches!(dispatch_canvas_trigger(world, receiver, 21, "explode", &event), Dispatch::Failed(_)));
                assert_eq!(logs(world).iter().filter(|entry| entry.level == ScriptLogLevel::Error).count(), 1);
            }
            TargetMissing => {
                assert!(world.despawn(receiver));
                assert_ne!(target(world, "receiver", 2, &[21]), receiver);
            }
            _ => {}
        }
        for kind in [CanvasTriggerKind::PointerEnter, CanvasTriggerKind::FocusGained] {
            event.kind = kind;
            assert_eq!(dispatch_canvas_trigger(world, source, 11, "record", &event), Dispatch::Succeeded);
        }
        assert_eq!(trace(world), ["PointerEnter:11:1", "FocusGained:11:2"]);
        event.kind = CanvasTriggerKind::PointerClick;
        for round in 1..=2 {
            let first = if matches!(case, TargetInactive) { "deactivate" } else { "record" };
            assert_eq!(dispatch_canvas_trigger(world, source, 11, first, &event), Dispatch::Succeeded);
            let result = dispatch_canvas_trigger(world, receiver, 21, method, &event);
            let called = matches!(case, Valid) || matches!(case, Throws) && round == 1;
            assert_eq!(result.attempted(), called, "{case:?} round {round}: {result:?}");
            assert_eq!(dispatch_canvas_trigger(world, source, 31, "record", &event), Dispatch::Succeeded);
            match (case, round) {
                (Valid, _) => assert_eq!(result, Dispatch::Succeeded),
                (Removed, _) => assert_eq!(result, Dispatch::Skipped(Skip::SlotMissing)),
                (Disabled, _) => assert_eq!(result, Dispatch::Skipped(Skip::SlotDisabled)),
                (NoMethod | NonCallable, _) => assert_eq!(result, Dispatch::Skipped(Skip::MethodMissing)),
                (TargetMissing, _) => assert_eq!(result, Dispatch::Skipped(Skip::TargetMissing)),
                (TargetInactive, _) => assert_eq!(result, Dispatch::Skipped(Skip::TargetInactive)),
                (Throws, 1) => assert!(matches!(result, Dispatch::Failed(fault) if fault.message.contains("ET-05 callback failed"))),
                (LookupThrows, 1) => assert!(matches!(result, Dispatch::Skipped(Skip::PreparationFailed(fault)) if fault.message.contains("method lookup failed"))),
                (Faulted | Throws | LookupThrows, _) => assert_eq!(result, Dispatch::Skipped(Skip::SlotFaulted)),
            }
            let entries = logs(world);
            let mut expected = vec![format!("PointerClick:11:{}", round + 2)];
            if matches!(case, Valid) { expected.push(format!("PointerClick:21:{round}")); }
            if matches!(case, Throws) && round == 1 { expected.push("entered:21".into()); }
            expected.push(format!("PointerClick:31:{round}"));
            assert_eq!(entries.iter().filter(|entry| entry.level == ScriptLogLevel::Info).map(|entry| &entry.message).collect::<Vec<_>>(), expected.iter().collect::<Vec<_>>(), "{case:?} round {round}");
            assert_eq!(entries.iter().filter(|entry| entry.level == ScriptLogLevel::Error).count(), usize::from(matches!(case, Throws | LookupThrows) && round == 1));
            assert!(world.get::<TestScene>(source).unwrap().text.is_empty());
        }
    }
}

#[test]
fn canvas_trigger_payload_is_fresh_and_uses_controlled_refs() {
    let project = Project::new();
    project.write(PATH, r#"
        export default {
            previous: null,
            record(ctx, event) {
                if (this.previous === event || this.previous?.source === event.source || this.previous?.canvas === event.canvas) throw Error("shared payload");
                if (![event, event.source, event.canvas].every(Object.isFrozen)) throw Error("mutable payload");
                if (ctx.getText(event.source) !== "source text" || ctx.getText(event.canvas) !== "canvas text") throw Error("invalid entity refs");
                if (event.kind === "PointerEnter" && (event.pointerId !== 0 || !Object.isFrozen(event.targetPx) || event.targetPx[0] !== 90 || event.targetPx[1] !== 40)) throw Error("invalid pointer payload");
                if (event.kind === "PointerExit" && (event.pointerId !== 0 || event.targetPx !== null)) throw Error("invalid exit payload");
                if (event.kind === "FocusLost" && (event.pointerId !== null || event.targetPx !== null)) throw Error("invalid focus payload");
                ctx.log.info(event.kind);
                this.previous = event;
            },
        };
    "#);
    let mut app = app();
    let world = &mut app.world;
    let receiver = target(world, "receiver", 1, &[9]);
    let source = world.spawn((TestScene { text: "source text".into(), ..TestScene::new("source", 2) }, SceneActive(false))).id();
    let canvas = world.spawn(TestScene { text: "canvas text".into(), ..TestScene::new("canvas", 3) }).id();
    let mut event = CanvasTriggerEvent { kind: CanvasTriggerKind::PointerEnter, source, canvas, pointer_id: Some(0), target_px: Some([90., 40.]) };
    assert_eq!(dispatch_canvas_trigger(world, receiver, 9, "record", &event), Dispatch::Skipped(Skip::SessionInactive));
    begin_play_session(world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    for (kind, target_px) in [
        (CanvasTriggerKind::PointerEnter, Some([90., 40.])),
        (CanvasTriggerKind::PointerExit, None),
        (CanvasTriggerKind::FocusLost, Some([90., 40.])),
    ] {
        event.kind = kind;
        event.target_px = target_px;
        assert_eq!(dispatch_canvas_trigger(world, receiver, 9, "record", &event), Dispatch::Succeeded);
    }
    assert_eq!(trace(world), ["PointerEnter", "PointerExit", "FocusLost"]);
}
