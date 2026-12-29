use super::*;
use me_platform::MemoryMount;
use std::{sync::Arc, time::{Duration, Instant}};

const DATA: &str = "assets/Data/value.json";
const TEXT: &str = "assets/Data/value.txt";
const GUID: &str = "550e8400-e29b-41d4-a716-446655440000";

fn spawn(world: &mut World, name: &'static str, order: u32, path: &str) -> Entity {
    world.spawn((HierarchyOrder(order), TestScene::new(name, u64::from(order)),
        ScriptComponents::from_slots(vec![slot(1, path)], 2))).id()
}

fn mount(app: &mut App, files: &[(&str, &[u8])]) {
    let mount = Arc::new(MemoryMount::new());
    let entries = files.iter().map(|&(path, bytes)| {
        mount.insert(path, bytes.to_vec()).unwrap();
        let guid = if path == DATA { GUID.parse().unwrap() } else { AssetGuid::from_hash(path.as_bytes()) };
        (guid, path.to_owned())
    }).collect::<Vec<_>>();
    app.world.insert_resource(ScriptAssetSources::memory(mount, entries).unwrap());
}

fn collect(app: &mut App, done: impl Fn(&[String]) -> bool) -> Vec<String> {
    let limit = Instant::now() + Duration::from_secs(3);
    let mut messages = Vec::new();
    loop {
        app.tick(0.125);
        messages.extend(trace(&mut app.world));
        if done(&messages) { return messages; }
        assert!(Instant::now() < limit, "asset callbacks timed out: {messages:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn asset_reads_validate_and_deliver_with_a_fresh_context() {
    let project = Project::new();
    project.write("read.js", r#"
        import { Behaviour } from "@mengine/sdk";
        export default class Reader extends Behaviour {
            static __mengine_component = true;
            onAwake(ctx) {
                const err = { onError: (error, fresh) => fresh.log.info(error.code) };
                ctx.assets.readJson("550e8400-e29b-41d4-a716-446655440000", {
                    onSuccess(value, fresh) {
                        if (fresh === ctx || fresh !== this.ctx) throw Error("stale context");
                        fresh.setText(value.name);
                        fresh.assets.readText("assets/Data/.private/value.txt", err);
                        fresh.log.info("json:" + value.name);
                    },
                    onComplete: fresh => fresh.log.info("complete"),
                });
                ctx.assets.readText("assets/Data/value.txt", { onSuccess: (value, fresh) => fresh.log.info(value) });
                ctx.assets.readJson("assets/Data/bad.json", err);
                ctx.assets.readText("assets/Data/invalid.txt", err);
                ctx.assets.readText("assets/Data/large.txt", err);
                ctx.assets.readJson("assets/Data/value.txt", err);
                ctx.assets.readText("assets/Data/../secret.txt", err);
                ctx.assets.readText("assets/Data/unlisted.txt", err);
                let rejected = false;
                try { ctx.assets.readText("assets/Data/over-limit.txt", err); }
                catch (error) { rejected = error.message.includes("too many pending"); }
                if (!rejected) throw Error("missing per-slot limit");
            }
        }
    "#);
    let mut app = app();
    let oversized = vec![b'x'; 1024 * 1024 + 1];
    mount(&mut app, &[(DATA, "\u{feff}{\"name\":\"配置\"}".as_bytes()), (TEXT, b"text"),
        ("assets/Data/bad.json", b"{"), ("assets/Data/invalid.txt", b"\xff"), ("assets/Data/large.txt", &oversized)]);
    let target = spawn(&mut app.world, "reader", 1, "read.js");
    begin_play_session(&mut app.world, ScriptSessionOptions::player(project.root(), None).with_adapter(TestAdapter)).unwrap();
    assert!(trace(&mut app.world).is_empty());
    let mut messages = collect(&mut app, |messages| messages.len() >= 10);
    messages.sort();
    assert_eq!(messages, ["complete", "invalidJson", "invalidPath", "invalidPath", "invalidType", "invalidUtf8", "json:配置", "text", "tooLarge", "unregistered"]);
    assert_eq!(app.world.get::<TestScene>(target).unwrap().text, "配置");
}

#[test]
fn asset_reads_cancel_and_revoke_requests_on_rollback_and_slot_retirement() {
    let project = Project::new();
    project.write("retire.js", r#"
        export default {
            onAwake(ctx) {
                ctx.assets.readText("assets/Data/value.txt", { onComplete(fresh) { fresh.log.info("stale"); } });
            },
        };
    "#);
    project.write("cancel.js", r#"
        export default {
            onAwake(ctx) {
                const handlers = { onComplete(fresh) { fresh.log.info("canceled"); } };
                const staged = ctx.assets.readText("assets/Data/value.txt", handlers);
                if (!staged.cancel() || staged.cancel()) throw Error("staged cancellation");
                this.pending = ctx.assets.readText("assets/Data/value.txt", handlers);
            },
            onStart(ctx) {
                if (!this.pending.cancel() || this.pending.cancel()) throw Error("pending cancellation");
                ctx.assets.readText("assets/Data/value.txt", { onComplete(fresh) { fresh.log.info("live"); } });
            },
        };
    "#);
    project.write("rollback.js", r#"
        export default {
            onAwake(ctx) {
                ctx.assets.readText("assets/Data/value.txt", { onComplete(fresh) { fresh.log.info("rolled back"); } });
                throw Error("start rejected");
            },
        };
    "#);
    project.write("replacement.js", "export default { onStart(ctx) { ctx.log.info('replacement'); } };");
    let mut app = app();
    mount(&mut app, &[(TEXT, b"text")]);
    let replaced = spawn(&mut app.world, "replace", 1, "retire.js");
    let removed = spawn(&mut app.world, "remove", 2, "retire.js");
    let faulty = spawn(&mut app.world, "rollback", 3, "rollback.js");
    spawn(&mut app.world, "cancel", 4, "cancel.js");
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    assert!(app.world.non_send::<ScriptHost>().slot_status(faulty, 1).unwrap().fault.is_some());
    trace(&mut app.world);
    app.world.get_mut::<ScriptComponents>(replaced).unwrap().slots[0].script_path = "replacement.js".into();
    app.world.despawn(removed);
    let messages = collect(&mut app, |messages| messages.iter().any(|message| message == "live"));
    assert_eq!(messages, ["replacement", "live"]);
}

fn reload(app: &mut App) {
    let watch = script_reload_watch(&app.world).unwrap();
    assert!(watch.observe(watch.capture()));
    poll_script_reload(&mut app.world);
    app.tick_fixed_once();
}

fn fail_pending(app: &App, owners: impl IntoIterator<Item = Entity>) {
    let host = app.world.non_send::<ScriptHost>();
    for owner in owners { host.session.as_ref().unwrap().fail_pending_asset_reads_for_test(&host.vm, (owner, 1)); }
}

#[test]
fn asset_reads_rotate_the_callback_budget_across_vm_domains() {
    let project = Project::new();
    project.write("head.js", r#"
        function enqueue(ctx) {
            ctx.assets.readText("assets/Data/value.txt", {
                onComplete: fresh => { fresh.log.info("head"); enqueue(fresh); },
            });
        }
        export default {
            onCanvasClick(ctx) {
                for (let index = 0; index < 8; index++) enqueue(ctx);
            },
            onUpdate(ctx) { ctx.log.info("update:head"); },
        };
    "#);
    project.write("tail.js", "export default {};");
    let mut app = app();
    mount(&mut app, &[(TEXT, b"text")]);
    let heads = [("first", 1), ("second", 2), ("third", 3), ("fourth", 4)].map(|(name, order)| spawn(&mut app.world, name, order, "head.js"));
    let tail = spawn(&mut app.world, "tail", 5, "tail.js");
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    project.write("tail.js", r#"
        export default {
            onCanvasClick(ctx) {
                ctx.assets.readText("assets/Data/value.txt", { onComplete: fresh => fresh.log.info("tail") });
            },
            onUpdate(ctx) { ctx.log.info("update:tail"); },
        };
    "#);
    reload(&mut app);
    let host = app.world.non_send::<ScriptHost>();
    assert!(heads.iter().all(|&head| host.slot_status(head, 1).unwrap().generation == 0));
    assert_eq!(host.slot_status(tail, 1).unwrap().generation, 1);
    trace(&mut app.world);

    for head in heads { call_canvas_entity_click(&mut app.world, head, 1); }
    call_canvas_entity_click(&mut app.world, tail, 1);
    // Inject completed errors so the budget and ordering assertions never depend on worker timing.
    fail_pending(&app, heads.into_iter().chain([tail]));
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["head", "update:head", "head", "update:head", "head", "update:head", "head", "update:head", "update:tail"]);

    fail_pending(&app, heads.into_iter().chain([tail]));
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["head", "update:head", "head", "update:head", "head", "update:head", "update:head", "tail", "update:tail"]);
}

#[test]
fn asset_reads_rotation_is_safe_after_cancellation_and_an_empty_update() {
    let project = Project::new();
    project.write("read.js", r#"
        export default {
            onCanvasClick(ctx, count) {
                if (count === 2) {
                    if (!this.pending.cancel()) throw Error("pending cancellation");
                    return;
                }
                this.pending = ctx.assets.readText("assets/Data/value.txt", {
                    onComplete: fresh => fresh.log.info("result:" + count),
                });
            },
        };
    "#);
    let mut app = app();
    mount(&mut app, &[(TEXT, b"text")]);
    let head = spawn(&mut app.world, "head", 1, "read.js");
    let tail = spawn(&mut app.world, "tail", 2, "read.js");
    begin_play_session(&mut app.world, ScriptSessionOptions::player(project.root(), None).with_adapter(TestAdapter)).unwrap();
    app.tick(0.125);
    assert!(trace(&mut app.world).is_empty());

    call_canvas_entity_click(&mut app.world, tail, 1);
    fail_pending(&app, [tail]);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["result:1"]);

    call_canvas_entity_click(&mut app.world, tail, 3);
    call_canvas_entity_click(&mut app.world, tail, 2);
    fail_pending(&app, [tail]);
    app.tick(0.125);
    assert!(trace(&mut app.world).is_empty());
    app.world.despawn(tail);
    app.tick(0.125);
    assert!(trace(&mut app.world).is_empty());

    call_canvas_entity_click(&mut app.world, head, 4);
    fail_pending(&app, [head]);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["result:4"]);
}

#[test]
fn successful_asset_read_reload_revokes_only_the_old_instance() {
    let project = Project::new();
    project.write("reload.js", r#"
        export default {
            onCanvasClick(ctx, count) {
                ctx.assets.readText("assets/Data/value.txt", { onComplete(fresh) { fresh.log.info("old:" + count); } });
            },
        };
    "#);
    let mut app = app();
    mount(&mut app, &[(TEXT, b"text")]);
    let entity = spawn(&mut app.world, "reload", 1, "reload.js");
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    call_canvas_entity_click(&mut app.world, entity, 1);
    project.write("reload.js", r#"
        export default {
            onAwake(ctx) {
                ctx.assets.readText("assets/Data/value.txt", { onComplete(fresh) { fresh.log.info("rejected"); } });
            },
            onStart() { throw Error("candidate rejected"); },
        };
    "#);
    reload(&mut app);
    assert!(script_reload_status(&app.world).iter().any(|receipt| matches!(&receipt.state,
        ScriptReloadState::Rejected(failure) if failure.stage == ScriptReloadStage::Start)));
    // tick_fixed_once also runs ScriptUpdate. Keep any callback delivered on the rejection frame.
    let mut delivered: Vec<_> = logs(&mut app.world).into_iter().filter(|entry| entry.level == ScriptLogLevel::Info).map(|entry| entry.message).collect();
    if delivered.is_empty() { delivered = collect(&mut app, |messages| !messages.is_empty()); }
    assert_eq!(delivered, ["old:1"]);

    call_canvas_entity_click(&mut app.world, entity, 2);
    project.write("reload.js", r#"
        export default {
            onAwake(ctx) {
                this.pending = ctx.assets.readText("assets/Data/value.txt", { onComplete(fresh) { fresh.log.info("canceled"); } });
                ctx.assets.readText("assets/Data/value.txt", { onSuccess(value, fresh) { fresh.log.info("new:" + value); } });
            },
            onStart() {
                if (!this.pending.cancel() || this.pending.cancel()) throw Error("candidate cancellation");
            },
            onCanvasClick(ctx) {
                ctx.assets.readText("assets/Data/value.txt", { onComplete(fresh) { fresh.log.info("click"); } });
            },
        };
    "#);
    reload(&mut app);
    assert_eq!(app.world.non_send::<ScriptHost>().slot_status(entity, 1).unwrap().generation, 1);
    call_canvas_entity_click(&mut app.world, entity, 3);
    let mut delivered = collect(&mut app, |messages| messages.iter().any(|message| message == "click"));
    app.tick_fixed_once();
    delivered.extend(trace(&mut app.world));
    assert_eq!(delivered, ["new:text", "click"]);
}

#[test]
fn retiring_slot_cannot_issue_asset_reads_even_when_the_error_is_caught() {
    let project = Project::new();
    project.write("retire.js", r#"
        export default {
            onDisable(ctx) {
                try { ctx.assets.readText("assets/Data/value.txt"); } catch (_) {}
            },
        };
    "#);
    let mut app = app();
    mount(&mut app, &[(TEXT, b"text")]);
    spawn(&mut app.world, "reader", 1, "retire.js");
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    project.write("retire.js", "export default { onStart(ctx) { ctx.log.info('active'); } };");
    reload(&mut app);
    let receipts = script_reload_status(&app.world);
    let ScriptReloadState::Applied { generation: 1, retirement_faults, .. } = &receipts[0].state else { panic!("{receipts:?}"); };
    assert_eq!(retirement_faults.len(), 1);
    assert_eq!(retirement_faults[0].stage, ScriptReloadStage::RetireDisable);
    assert!(retirement_faults[0].fault.message.contains("retirement"));
    assert!(trace(&mut app.world).iter().any(|message| message == "active"));
}

#[test]
fn native_project_asset_reads_reject_links() {
    let project = Project::new();
    let original = project.write("assets/Data/value.txt", "text");
    let hardlink = project.root().join("assets/Data/hardlink.txt");
    std::fs::hard_link(original, hardlink).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("value.txt", project.root().join("assets/Data/symlink.txt")).unwrap();
    let paths = ["assets/Data/hardlink.txt", "assets/Data/symlink.txt"];
    let sources = ScriptAssetSources::project(project.root(), paths.map(|path| (AssetGuid::from_hash(path.as_bytes()), path.to_owned()))).unwrap();
    project.write("read.js", r#"
        export default { onAwake(ctx) {
            const handler = { onSuccess() { throw Error("link allowed"); }, onError(error, fresh) { fresh.log.info(error.code); } };
            ctx.assets.readText("assets/Data/hardlink.txt", handler);
            ctx.assets.readText("assets/Data/symlink.txt", handler);
        } };
    "#);
    let mut app = app();
    app.world.insert_resource(sources);
    spawn(&mut app.world, "links", 1, "read.js");
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    let messages = collect(&mut app, |messages| messages.len() >= 2);
    #[cfg(unix)]
    assert_eq!(messages, ["invalidFile", "invalidFile"]);
    #[cfg(windows)]
    assert_eq!(messages, ["invalidFile", "missing"]);
}
