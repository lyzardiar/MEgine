use super::*;

fn launch(project: &Project, slots: Vec<ScriptSlot>) -> (App, Entity) {
    let mut app = app();
    let actor = app.world.spawn((HierarchyOrder(0), TestScene::new("Hero", 10), LocalTransform::IDENTITY, ScriptComponents::from_slots(slots, 100))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    (app, actor)
}

fn marker(world: &mut World, actor: Entity, name: &str) -> ScriptAnimationEventDispatch {
    call_animation_event(world, actor, name, &ScriptAnimationEventParam::None, ScriptAnimationEventContext {
        player: actor, clip_name: "Walk", state_name: None, tick: 7, slot: 0,
    })
}

#[test]
fn behaviour_typescript_looks_up_later_slots_and_detaches_stale_handles() {
    let project = Project::new();
    project.write("Counter.js", r#"
        import { Behaviour } from "@mengine/sdk";
        export default class Counter extends Behaviour {
            static __mengine_component = true;
            #count = 0;
            next() { return ++this.#count; }
            onAwake() { this.ctx.log.info("awake:" + this.slotId + ":" + this.next()); }
            onDestroy() { this.ctx.log.info("destroy:" + this.slotId); }
        }
    "#);
    project.write("Reader.ts", r#"
        import { Behaviour, component, serializeField, Transform, ME_CMD_TRANSFORM_STRIDE } from "@mengine/sdk";
        import Counter from "./Counter.js";
        @component
        export default class Reader extends Behaviour {
            @serializeField("i32") speed: number = 3;
            onAwake() {
                if (ME_CMD_TRANSFORM_STRIDE !== globalThis.ME_CMD_TRANSFORM_STRIDE) throw Error("ABI mismatch");
                const first = this.getComponent<Counter>();
                const second = this.getComponent(Counter, 3);
                if (first === second || this.getComponents(Counter).length !== 2) throw Error("slot identity");
                if (this.getComponent<Transform>() !== this.transform || this.gameObject.name !== "Hero") throw Error("owner");
                this.previous = second;
                this.transform.position = [this.speed, first.next(), second.next() + second.next()];
            }
            marker(_, event, ctx) {
                if (ctx !== this.ctx) throw Error("context");
                this.ctx.setText(this.gameObject.name + event.tick);
            }
            onUpdate() {
                if (this.getComponents(Counter).length !== 1 || this.getComponent(Counter, 3)) throw Error("stale");
                try { this.previous.transform.position = [99,0,0]; }
                catch (error) { this.ctx.log.info("expired:" + error.name); }
            }
        }
    "#);
    let mut reader = slot(1, "Reader.ts");
    reader.fields.push(ScriptFieldEntry { name: "speed".into(), value: ScriptFieldValue::I32(8) });
    let (mut app, actor) = launch(&project, vec![reader, slot(2, "Counter.js"), slot(3, "Counter.js")]);
    assert_eq!(trace(&mut app.world), ["awake:2:2", "awake:3:3"]);
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [8.0, 1.0, 3.0]);
    let fired = marker(&mut app.world, actor, "marker");
    assert_eq!(fired.slots[0].outcome, ScriptAnimationEventSlotOutcome::Committed { ops: 1 });
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "Hero7");
    app.world.get_mut::<ScriptComponents>(actor).unwrap().slots.pop();
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["destroy:3", "expired:ReferenceError"]);
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation[0], 8.0);
}

#[test]
fn behaviour_reload_swaps_registered_instances_and_keeps_declared_state() {
    let project = Project::new();
    let source = r#"
        import { Behaviour } from "@mengine/sdk";
        export default class Counter extends Behaviour {
            static __mengine_component = true;
            static reloadState = { value: "number" };
            value = 0;
            onAwake() {
                if (this.getComponent(Counter) !== this) throw Error("not registered");
                this.ctx.log.info("awake:" + this.value);
            }
            onFixedUpdate() { this.value += 1; this.transform.position = [this.value, 0, 0]; }
        }
    "#;
    project.write("Counter.js", source);
    let (mut app, actor) = launch(&project, vec![slot(1, "Counter.js")]);
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["awake:0"]);
    project.write("Counter.js", &source.replace("+= 1", "+= 10"));
    let watch = script_reload_watch(&app.world).unwrap();
    assert!(watch.observe(watch.capture()));
    poll_script_reload(&mut app.world);
    app.tick_fixed_once();
    assert_eq!(app.world.non_send::<ScriptHost>().slot_status(actor, 1).unwrap().generation, 1, "{:?}", script_reload_status(&app.world));
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation[0], 11.0);
    assert!(trace(&mut app.world).iter().any(|line| line == "awake:1"));
}

#[test]
fn behaviour_invalid_exports_and_exceptions_preserve_legacy_objects() {
    let project = Project::new();
    project.write("bad.js", r#"import { Behaviour } from "@mengine/sdk"; export default class Bad extends Behaviour {}"#);
    project.write("near.js", r#"import { Behaviour } from "@mengine/sdk/impl"; export default {};"#);
    project.write("fault.js", r#"
        import { Behaviour } from "@mengine/sdk";
        export default class Fault extends Behaviour {
            static __mengine_component = true;
            onAwake() {
                globalThis.expired = this;
                this.transform.position = [10, 0, 0];
                throw Error("rollback");
            }
        }
    "#);
    project.write("legacy.js", r#"
        export default {
            onAwake(ctx) {
                try { globalThis.expired.ctx.setText("leaked"); }
                catch (error) { ctx.setText(error.name); }
            }
        };
    "#);
    let (app, actor) = launch(&project, vec![slot(1, "bad.js"), slot(2, "near.js"), slot(3, "fault.js"), slot(4, "legacy.js")]);
    let host = app.world.non_send::<ScriptHost>();
    for id in 1..=3 { assert!(host.slot_status(actor, id).unwrap().fault.is_some()); }
    assert!(host.slot_status(actor, 4).unwrap().fault.is_none());
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation[0], 0.0);
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "ReferenceError");
}
