use super::*;

fn spawn(world: &mut World, name: &'static str, order: u32, slots: Vec<ScriptSlot>) -> Entity {
    world.spawn((HierarchyOrder(order), TestScene::new(name, u64::from(order)), ScriptComponents::from_slots(slots, 3))).id()
}

#[test]
fn mailbox_routes_next_update_and_timers_use_simulated_time() {
    let project = Project::new();
    project.write("sender.js", r#"
        export default {
            fired: 0,
            onAwake(ctx) {
                const target = ctx.findEntityByName("target");
                const data = { items: ["消息", true, null] };
                if (!ctx.sendEvent(target, 0, "test.ping", data)) throw Error("send failed");
                data.items[0] = "changed";
                if (ctx.sendEvent(target, 99, "test.missing")) throw Error("missing slot");
                this.timer = ctx.setTimer(0.25, true, "beat");
                if (this.timer === null || ctx.setTimer(0, true) !== null) throw Error("timer");
                const canceled = ctx.setTimer(0);
                if (canceled === null || !ctx.cancelTimer(canceled) || ctx.cancelTimer(canceled)) throw Error("cancel staged");
            },
            onEvent(ctx, event) { ctx.log.info("sender:" + event.name); },
            onTimer(ctx, timer) {
                if (timer.id !== this.timer || timer.data !== "beat") throw Error("timer payload");
                ctx.log.info("sender:beat:" + ++this.fired);
                if (this.fired === 2 && !ctx.cancelTimer(timer.id)) throw Error("cancel repeating");
            },
        };
    "#);
    project.write("target.js", r#"
        import { Behaviour } from "@mengine/sdk";
        export default class Receiver extends Behaviour {
            static __mengine_component = true;
            onAwake(ctx) { ctx.setTimer(0, false); }
            onStart(ctx) { ctx.log.info("target:start"); }
            onEvent(ctx, event) {
                if (ctx !== this.ctx) throw Error("class callback context");
                if (event.sourceSlotId !== 0 || event.data.items.join(",") !== "消息,true,") throw Error("event payload");
                ctx.log.info("target:" + event.name);
                if (!ctx.sendEvent(event.source, event.sourceSlotId, "test.ack")) throw Error("reply");
            }
            onTimer(ctx, timer) {
                if (timer.data !== null || ctx.cancelTimer(timer.id)) throw Error("one-shot timer");
                ctx.log.info("target:timer");
            }
        }
    "#);
    project.write("other.js", r#"export default { onEvent() { throw Error("wrong slot"); } };"#);
    let mut app = app();
    spawn(&mut app.world, "sender", 1, vec![slot(0, "sender.js")]);
    spawn(&mut app.world, "target", 2, vec![slot(0, "target.js"), slot(1, "other.js")]);
    begin_play_session(&mut app.world, ScriptSessionOptions::player(project.root(), None).with_adapter(TestAdapter)).unwrap();
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["target:start", "target:test.ping", "target:timer"]);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["sender:test.ack", "sender:beat:1"]);
    app.tick(0.125);
    assert!(trace(&mut app.world).is_empty());
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["sender:beat:2"]);
    app.tick(0.125);
    app.tick(0.125);
    assert!(trace(&mut app.world).is_empty());
}

#[test]
fn mailbox_revokes_work_on_disable_replace_and_callback_fault() {
    let project = Project::new();
    project.write("sender.js", r#"
        export default {
            onUpdate(ctx) {
                if (this.sent) return;
                this.sent = true;
                const target = ctx.findEntityByName("target");
                if (!ctx.sendEvent(target, 0, "replace") || !ctx.sendEvent(target, 1, "disable")) throw Error("send failed");
            }
        };
    "#);
    project.write("fault.js", r#"
        export default {
            onUpdate(ctx) {
                if (!ctx.sendEvent(ctx.findEntityByName("target"), 2, "fault") || ctx.setTimer(0) === null) throw Error("stage failed");
                throw Error("mail rollback");
            },
        };
    "#);
    project.write("target.js", r#"
        export default {
            onAwake(ctx) { if (ctx.slotId === 1) ctx.setTimer(0.5, true); },
            onEvent() { throw Error("stale event"); },
            onTimer() { throw Error("stale timer"); },
        };
    "#);
    project.write("replacement.js", r#"export default { onEvent() { throw Error("replacement received event"); } };"#);
    let mut app = app();
    let target = spawn(&mut app.world, "target", 2, vec![slot(0, "target.js"), slot(1, "target.js"), slot(2, "target.js")]);
    let source = spawn(&mut app.world, "source", 1, vec![slot(0, "sender.js"), slot(1, "fault.js")]);
    begin_play_session(&mut app.world, ScriptSessionOptions::player(project.root(), None).with_adapter(TestAdapter)).unwrap();
    app.tick(0.125);
    let logs = trace(&mut app.world);
    assert_eq!(logs.len(), 1, "{logs:?}");
    assert!(logs[0].contains("mail rollback"), "{logs:?}");
    {
        let mut scripts = app.world.get_mut::<ScriptComponents>(target).unwrap();
        scripts.slots[0].script_path = "replacement.js".into();
        scripts.slots[1].enabled = false;
    }
    app.tick(0.125);
    app.world.get_mut::<ScriptComponents>(target).unwrap().slots[1].enabled = true;
    app.world.despawn(source);
    for _ in 0..6 { app.tick(0.125); }
    assert!(trace(&mut app.world).is_empty());
}

#[test]
fn mailbox_keeps_queued_work_across_successful_reload_domains() {
    let project = Project::new();
    project.write("sender.js", r#"
        export default {
            onAwake(ctx) {
                if (!ctx.sendEvent(ctx.findEntityByName("target"), 0, "reload")) throw Error("send failed");
            },
            onEvent(ctx, event) { ctx.log.info(event.name); },
        };
    "#);
    project.write("target.js", r#"export default { onEvent() { throw Error("old handler"); } };"#);
    let mut app = app();
    let source = spawn(&mut app.world, "source", 1, vec![slot(0, "sender.js")]);
    let target = spawn(&mut app.world, "target", 2, vec![slot(0, "target.js")]);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    project.write("target.js", r#"
        export default {
            onAwake(ctx) { if (ctx.setTimer(0) !== null) throw Error("candidate timer"); },
            onEvent(ctx, event) {
                ctx.log.info("reloaded:" + event.name);
                if (!ctx.sendEvent(event.source, event.sourceSlotId, "return")) throw Error("domain reply");
            },
            onTimer() { throw Error("candidate timer delivered"); },
        };
    "#);
    let watch = script_reload_watch(&app.world).unwrap();
    assert!(watch.observe(watch.capture()));
    poll_script_reload(&mut app.world);
    app.tick_fixed_once();
    let host = app.world.non_send::<ScriptHost>();
    assert_eq!(host.slot_status(source, 0).unwrap().generation, 0);
    assert_eq!(host.slot_status(target, 0).unwrap().generation, 1);
    assert_eq!(trace(&mut app.world), ["reloaded:reload"]);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["return"]);
}

#[test]
fn mailbox_callback_timers_coroutines_and_unscaled_resume() {
    let project = Project::new();
    project.write("clock.js", r#"
        export default {
            onStart(ctx) {
                if (ctx.getTimeScale() !== 1 || !ctx.setTimeScale(0.5) || ME.getTimeScale() !== 0.5 || ctx.setTimeScale(Infinity)) throw Error("scale");
                const canceled = ctx.setTimeout(() => { throw Error("canceled timer ran"); });
                if (canceled === null || !ME.clearTimeout(canceled) || ctx.clearTimeout(canceled)) throw Error("cancel");
                this.beats = 0;
                this.interval = ME.setInterval(function (fresh) {
                    if (fresh === ctx || fresh.time.dt !== 0.0625 || fresh.time.unscaledDt !== 0.125) throw Error("timer clock");
                    fresh.log.info("beat" + ++this.beats);
                    if (this.beats === 2 && !fresh.clearInterval(this.interval)) throw Error("clear interval");
                }, 62.5);
                ME.setTimeout(fresh => {
                    if (fresh.time.dt !== 0 || fresh.time.unscaledDt !== 0.125 || fresh.time.timeScale !== 0) throw Error("pause clock");
                    if (!fresh.setTimeScale(0.5)) throw Error("resume");
                    fresh.log.info("resume");
                }, 250, { unscaled: true });
                this.coroutine = ctx.startCoroutine(function* (first) {
                    first.log.info("begin");
                    const next = yield ME.WaitForSeconds(0.125);
                    if (next === first || next.time.elapsed !== 0.1875) throw Error("coroutine clock");
                    next.log.info("end");
                });
                const stopped = ctx.startCoroutine(function* () { throw Error("canceled coroutine ran"); });
                if (!this.interval || !this.coroutine || !stopped?.cancel()) throw Error("schedule");
            },
        };
    "#);
    let mut app = app();
    spawn(&mut app.world, "clock", 1, vec![slot(0, "clock.js")]);
    begin_play_session(&mut app.world, ScriptSessionOptions::player(project.root(), None).with_adapter(TestAdapter)).unwrap();
    app.tick(0.0);
    assert!(trace(&mut app.world).is_empty());
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["beat1", "begin"]);
    assert!(app.world.resource_mut::<me_app::Time>().set_time_scale(0.0));
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["resume"]);
    assert_eq!(app.world.resource::<me_app::Time>().time_scale(), 0.5);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["beat2"]);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["end"]);
}

#[test]
fn mailbox_callback_timer_fault_rolls_back_and_revokes_only_the_owner() {
    let project = Project::new();
    project.write("fault.js", r#"
        export default {
            onStart(ctx) {
                ctx.setTimeout(fresh => {
                    if (!fresh.setTimeScale(0) || fresh.setTimeout(() => { throw Error("stale staged callback"); }) === null) throw Error("stage failed");
                    throw Error("timer rollback");
                }, 125);
                ctx.setTimeout(() => { throw Error("stale committed callback"); }, 250);
            },
        };
    "#);
    project.write("healthy.js", r#"export default { onStart(ctx) { ctx.setTimeout(fresh => fresh.log.info("healthy"), 125); } };"#);
    project.write("disabled.js", r#"export default { onStart(ctx) { ctx.setTimeout(() => { throw Error("disabled timer"); }, 250); } };"#);
    let mut app = app();
    let owner = spawn(&mut app.world, "fault", 1, vec![slot(0, "fault.js")]);
    spawn(&mut app.world, "healthy", 2, vec![slot(0, "healthy.js")]);
    let disabled = spawn(&mut app.world, "disabled", 3, vec![slot(0, "disabled.js")]);
    begin_play_session(&mut app.world, ScriptSessionOptions::player(project.root(), None).with_adapter(TestAdapter)).unwrap();
    app.tick(0.0);
    app.world.get_mut::<ScriptComponents>(disabled).unwrap().slots[0].enabled = false;
    app.tick(0.125);
    let messages = trace(&mut app.world);
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(messages[0].contains("timer rollback"), "{messages:?}");
    assert_eq!(messages[1], "healthy");
    let host = app.world.non_send::<ScriptHost>();
    assert!(host.slot_status(owner, 0).unwrap().fault.is_some());
    assert!(host.vm.script.host.timer_callbacks.borrow().is_empty());
    assert_eq!(app.world.resource::<me_app::Time>().time_scale(), 1.0);
    app.world.get_mut::<ScriptComponents>(disabled).unwrap().slots[0].enabled = true;
    app.tick(0.25);
    assert!(trace(&mut app.world).is_empty());
}
