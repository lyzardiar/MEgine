use super::*;
use me_platform::MemoryMount;
use std::{sync::Arc, time::{Duration, Instant}};

const DATA: &str = "assets/Data/value.json";
const TEXT: &str = "assets/Data/value.txt";
const GUID: &str = "550e8400-e29b-41d4-a716-446655440000";
const STATS: &str = "assets/Data/moved/stats.data.json";
const STALE_STATS: &str = "assets/Data/stats.data.json";
const WEAPON: &str = r#"{"version":1,"schema":"WeaponStats","fields":{"damage":"i32"},"values":{"damage":8}}"#;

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

#[test]
fn typed_data_reads_share_frozen_guid_after_move_and_source_edit() {
    use me_asset::{AssetMeta, ImporterKind};

    let project = Project::new();
    let guid = GUID.parse().unwrap();
    let decoy = WEAPON.replace(":8", ":99");
    for (path, asset_guid, contents) in [(STATS, guid, WEAPON), (STALE_STATS, AssetGuid::from_hash(b"decoy"), decoy.as_str())] {
        let source = project.write(path, contents);
        let meta = AssetMeta { guid: asset_guid, ..AssetMeta::for_path(path, ImporterKind::Raw) };
        fs::write(AssetMeta::sidecar_path(&source), meta.encode_bin().unwrap()).unwrap();
    }
    project.write("read.js", r#"
        export default {
            fields: { stats: { type: "asset", dataSchema: "WeaponStats" } },
            onCanvasClick(ctx) {
                const { guid, path } = this.stats;
                ctx.assets.readJson(guid, { onSuccess(value, fresh) {
                    fresh.setText(path + ":" + value.values.damage);
                    fresh.log.info("guid");
                } });
                ctx.assets.readJson(path, { onError(error, fresh) { fresh.log.info(error.code); } });
            },
        };
    "#);
    let mut app = app();
    let first = spawn(&mut app.world, "first", 1, "read.js");
    let second = spawn(&mut app.world, "second", 2, "read.js");
    for (entity, hint) in [(first, STALE_STATS), (second, "../invalid.data.json")] {
        app.world.get_mut::<ScriptComponents>(entity).unwrap().slots[0].fields.push(
            ScriptFieldEntry { name: "stats".into(), value: ScriptFieldValue::AssetRef { guid: Some(guid), path: hint.into() } });
    }

    for damage in [8, 26] {
        app.world.insert_resource(ScriptAssetSources::from_project(project.root()).unwrap());
        begin_play_session(&mut app.world, ScriptSessionOptions::player(project.root(), None).with_adapter(TestAdapter)).unwrap();
        if damage == 8 { project.write(STATS, &WEAPON.replace(":8", ":26")); }
        for entity in [first, second] { call_canvas_entity_click(&mut app.world, entity, 1); }
        let mut messages = collect(&mut app, |messages| messages.len() >= 4);
        messages.sort();
        assert_eq!(messages, ["guid", "guid", "invalidPath", "invalidPath"]);
        for entity in [first, second] {
            assert_eq!(app.world.get::<TestScene>(entity).unwrap().text, format!("{STATS}:{damage}"));
        }
        end_play_session(&mut app.world);
    }
    let saved = &app.world.get::<ScriptComponents>(first).unwrap().slots[0].fields[0].value;
    assert_eq!(saved, &ScriptFieldValue::AssetRef { guid: Some(guid), path: STALE_STATS.into() });
}

#[test]
fn typed_data_bindings_reject_invalid_assignments_and_reload_as_a_group() {
    const READER: &str = r#"
        export default {
            fields: { stats: { type: "asset", dataSchema: "WeaponStats" } },
            onAwake(ctx) { ctx.log.info("old:awake"); },
            onCanvasClick(ctx) { ctx.setText(this.stats?.path ?? "empty"); },
        };
    "#;
    let project = Project::new();
    project.write("reader.js", READER);
    project.write("invalid.js", READER);
    let mut app = app();
    let armor = WEAPON.replace("WeaponStats", "ArmorStats");
    mount(&mut app, &[(STATS, WEAPON.as_bytes()), (STALE_STATS, armor.as_bytes()), (DATA, b"{}")]);
    let first = spawn(&mut app.world, "first", 1, "reader.js");
    let second = spawn(&mut app.world, "second", 2, "reader.js");
    let reference = |guid, path: &str| ScriptFieldValue::AssetRef { guid, path: path.into() };
    let bind = |world: &mut World, entity, value| {
        world.get_mut::<ScriptComponents>(entity).unwrap().slots[0].fields.push(ScriptFieldEntry { name: "stats".into(), value });
    };
    bind(&mut app.world, second, reference(Some(AssetGuid::from_hash(STATS.as_bytes())), STALE_STATS));
    let invalid = [
        (reference(None, STATS), "requires a GUID"),
        (reference(Some(AssetGuid::ZERO), ""), "requires a GUID"),
        (reference(Some(AssetGuid::from_hash(b"missing")), STATS), "not registered"),
        (reference(Some(AssetGuid::from_hash(STALE_STATS.as_bytes())), STATS), "has schema ArmorStats, expected WeaponStats"),
        (reference(Some(GUID.parse().unwrap()), STATS), "not structured data"),
        (ScriptFieldValue::Str(STATS.into()), "expected a structured data asset reference"),
    ].into_iter().enumerate().map(|(index, (value, reason))| {
        let entity = spawn(&mut app.world, "invalid", index as u32 + 3, "invalid.js");
        bind(&mut app.world, entity, value);
        (entity, reason)
    }).collect::<Vec<_>>();

    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    for (entity, reason) in invalid {
        let status = app.world.non_send::<ScriptHost>().slot_status(entity, 1).unwrap();
        assert!(!status.awake_called);
        assert!(status.fault.as_ref().unwrap().message.contains(reason), "{status:?}");
    }
    assert_eq!(trace(&mut app.world).iter().filter(|message| *message == "old:awake").count(), 2);

    project.write("reader.js", &READER.replace("WeaponStats", "ArmorStats").replace("old:awake", "candidate:awake").replace("empty", "candidate"));
    reload(&mut app);
    let receipts = script_reload_status(&app.world);
    let failure = receipts.iter().find_map(|receipt| match &receipt.state {
        ScriptReloadState::Rejected(failure) => Some(failure),
        _ => None,
    }).expect("incompatible binding must reject the whole candidate group");
    assert_eq!(failure.stage, ScriptReloadStage::PrepareSlot);
    assert_eq!(failure.slot.unwrap().entity, second);
    assert!(failure.fault.message.contains("has schema WeaponStats, expected ArmorStats"));
    assert!(!trace(&mut app.world).iter().any(|message| message == "candidate:awake"));
    for (entity, expected) in [(first, "empty"), (second, STATS)] {
        assert_eq!(app.world.non_send::<ScriptHost>().slot_status(entity, 1).unwrap().generation, 0);
        call_canvas_entity_click(&mut app.world, entity, 1);
        assert_eq!(app.world.get::<TestScene>(entity).unwrap().text, expected);
    }
}

#[test]
fn typed_data_bindings_reject_duplicate_fields_before_construction_and_callbacks() {
    let project = Project::new();
    project.write("duplicate.ts", r#"
        import { Behaviour, component, serializeField, type ScriptAssetRef } from "@mengine/sdk";
        @component
        export default class Reader extends Behaviour {
            @serializeField("asset", "WeaponStats") stats: ScriptAssetRef | null = null;
            constructor() { super(); throw new Error("constructor ran"); }
        }
    "#);
    project.write("reader.js", r#"
        export default {
            fields: { stats: { type: "asset", dataSchema: "WeaponStats" }, label: { type: "string" } },
            onCanvasClick(ctx) { ctx.setText(this.label); ctx.log.info("clicked"); },
        };
    "#);
    let mut app = app();
    let initial = spawn(&mut app.world, "initial", 1, "duplicate.ts");
    let active = spawn(&mut app.world, "active", 2, "reader.js");
    let field = |name: &str, value| ScriptFieldEntry { name: name.into(), value };
    let invalid = ScriptFieldValue::Str(STATS.into());
    let empty = ScriptFieldValue::AssetRef { guid: None, path: String::new() };
    app.world.get_mut::<ScriptComponents>(initial).unwrap().slots[0].fields = vec![field("stats", invalid.clone()), field("stats", empty.clone())];
    app.world.get_mut::<ScriptComponents>(active).unwrap().slots[0].fields = vec![
        field("label", ScriptFieldValue::Str("first".into())),
        field("label", ScriptFieldValue::Str("last".into())),
        field("stats", empty),
    ];
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    let status = app.world.non_send::<ScriptHost>().slot_status(initial, 1).unwrap();
    assert!(!status.awake_called);
    assert!(status.fault.as_ref().unwrap().message.contains("Field stats: duplicate saved field"), "{status:?}");

    call_canvas_entity_click(&mut app.world, active, 1);
    assert_eq!(app.world.get::<TestScene>(active).unwrap().text, "last");
    assert!(trace(&mut app.world).iter().any(|message| message == "clicked"));

    app.world.get_mut::<ScriptComponents>(active).unwrap().slots[0].fields.insert(0, field("stats", invalid));
    call_canvas_entity_click(&mut app.world, active, 1);
    let status = app.world.non_send::<ScriptHost>().slot_status(active, 1).unwrap();
    assert!(status.fault.as_ref().unwrap().message.contains("Field stats: duplicate saved field"), "{status:?}");
    assert!(!trace(&mut app.world).iter().any(|message| message == "clicked"));
}

#[test]
fn typed_data_sources_reject_invalid_envelopes_and_conflicting_shapes() {
    let memory = Arc::new(MemoryMount::new());
    let entries = [STATS, STALE_STATS].map(|path| (AssetGuid::from_hash(path.as_bytes()), path.to_owned()));
    memory.insert(STATS, b"{}".to_vec()).unwrap();
    assert!(matches!(ScriptAssetSources::memory(memory.clone(), [entries[0].clone()]), Err(ScriptAssetReadError::InvalidData)));
    memory.insert(STATS, WEAPON.as_bytes().to_vec()).unwrap();
    memory.insert(STALE_STATS, WEAPON.replace("damage", "count").into_bytes()).unwrap();
    assert!(matches!(ScriptAssetSources::memory(memory, entries), Err(ScriptAssetReadError::InvalidData)));
}
