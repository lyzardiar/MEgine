use super::*;
use std::sync::{Arc, atomic::AtomicUsize};
use tracing::{Event, Metadata, Subscriber, field::{Field, Visit}, span::{Attributes, Id, Record}};

fn active(name: &str, build_index: Option<u32>) -> ActiveRuntimeScene {
    ActiveRuntimeScene { name: name.into(), path: format!("assets/scenes/{name}.mscene.ron"), build_index, enabled_count: 2 }
}

fn add_actor(world: &mut World, path: &str) -> Entity {
    world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(1, path)], 2))).id()
}

struct SupersededEvents(Arc<AtomicUsize>);

impl Subscriber for SupersededEvents {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool { *metadata.level() == tracing::Level::DEBUG }
    fn new_span(&self, _: &Attributes<'_>) -> Id { Id::from_u64(1) }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
    fn event(&self, event: &Event<'_>) { event.record(&mut EventCode(&self.0)); }
}

struct EventCode<'a>(&'a AtomicUsize);

impl Visit for EventCode<'_> {
    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "code" && value == "SceneSwitchSuperseded" { self.0.fetch_add(1, Ordering::Relaxed); }
    }
}

#[test]
fn scene_switch_last_valid_request_wins_across_callbacks() {
    let project = Project::new();
    project.write("assets/switch.js", r#"
        export default {
            onAwake(ctx) {
                if (!me.scene.load("First") || !ME.scene.loadByIndex(4294967295)) throw Error("valid syntax rejected");
                for (const value of [undefined, null, {}, new String("Name"), 1, "", "  ", "../Escape", "/Absolute", "C:\\Absolute", "assets//Scene", "Bad\0Name"]) {
                    if (ctx.scene.load(value) !== false) throw Error("invalid path accepted");
                }
                for (const value of [undefined, null, "0", new Number(0), true, 1n, NaN, Infinity, -1, 0.1, 4294967296]) {
                    if (me.scene.loadByIndex(value) !== false) throw Error("invalid index accepted");
                }
            },
            onCanvasClick(ctx, count) {
                if (!me.scene.load("Second") || !ctx.scene.load("assets\\scenes\\新 场景")) throw Error("valid path rejected");
            },
        };
    "#);
    let mut app = app();
    let entity = add_actor(&mut app.world, "assets/switch.js");
    app.world.insert_resource(SceneSwitchQueue::new(active("Main", Some(0))));
    let events = Arc::new(AtomicUsize::new(0));
    tracing::subscriber::with_default(SupersededEvents(events.clone()), || {
        begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
        assert_eq!(app.world.resource::<SceneSwitchQueue>().pending(), Some(&SceneSwitchTarget::Index(u32::MAX)));
        call_canvas_entity_click(&mut app.world, entity, 1);
        assert_eq!(app.world.resource_mut::<SceneSwitchQueue>().take_request(), Some(SceneSwitchTarget::PathOrName("assets/scenes/新 场景".into())));
        assert_eq!(events.load(Ordering::Relaxed), 1);
        call_canvas_entity_click(&mut app.world, entity, 2);
        assert_eq!(events.load(Ordering::Relaxed), 2);
        assert!(trace(&mut app.world).is_empty());
    });
}

#[test]
fn scene_switch_uncaught_callback_rolls_back_all_staged_operations() {
    let project = Project::new();
    project.write("assets/switch.js", r#"
        export default { onCanvasClick(ctx) {
            if (!me.scene.load("MustRollBack") || !ctx.scene.loadByIndex(1)) throw Error("valid syntax rejected");
            ctx.setPosition([3, 2, 1]);
            throw Error("roll back whole callback");
        } };
    "#);
    for pending in [None, Some(SceneSwitchTarget::Guid(AssetGuid::from_hash(b"host scene")))] {
        let mut app = app();
        let entity = add_actor(&mut app.world, "assets/switch.js");
        app.world.insert_resource(SceneSwitchQueue::new(active("Main", Some(0))));
        begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
        if let Some(target) = pending.clone() { app.world.resource_mut::<SceneSwitchQueue>().request(target); }
        call_canvas_entity_click(&mut app.world, entity, 1);
        assert_eq!(app.world.get_resource::<SceneSwitchQueue>().and_then(SceneSwitchQueue::pending), pending.as_ref());
        assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation, [0.0; 3]);
        let entries = logs(&mut app.world);
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert!(entries[0].message.contains("roll back whole callback"));
    }
}

#[test]
fn scene_switch_queries_report_host_state_without_replacing_the_behavior() {
    let project = Project::new();
    project.write("assets/switch.js", r#"
        export default {
            clicks: 0,
            onCanvasClick(ctx) {
                const current = me.scene.current();
                if (JSON.stringify(current) !== JSON.stringify(ctx.scene.current())) throw Error("aliases disagree");
                if (current.name !== "Outpost" || current.path !== "assets/scenes/Outpost.mscene.ron" || current.buildIndex !== 0 || current.enabledCount !== 2) throw Error("unexpected active scene");
                Object.defineProperty(Object.prototype, "code", { configurable: true, set() { throw Error("unexpected inherited setter"); } });
                try {
                    const error = me.scene.lastError();
                    if (error && !Object.isFrozen(error)) throw Error("mutable error");
                    ctx.log.info(`${++this.clicks}:${JSON.stringify(ctx.scene.lastError())}`);
                } finally {
                    delete Object.prototype.code;
                }
                if (!me.scene.load("Missing")) throw Error("catalog resolution occurred synchronously");
            },
        };
    "#);
    let mut app = app();
    let entity = add_actor(&mut app.world, "assets/switch.js");
    app.world.insert_resource(SceneSwitchQueue::new(active("Outpost", Some(0))));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    call_canvas_entity_click(&mut app.world, entity, 1);
    let mut queue = app.world.resource_mut::<SceneSwitchQueue>();
    assert_eq!(queue.take_request(), Some(SceneSwitchTarget::PathOrName("Missing".into())));
    queue.last_error = Some(me_project::ProjectError::new("SceneNotFound", "Missing"));
    call_canvas_entity_click(&mut app.world, entity, 2);
    assert_eq!(trace(&mut app.world), ["1:null", r#"2:{"code":"SceneNotFound","message":"Missing"}"#]);
}

#[test]
fn scene_switch_teardown_blocks_reentry_and_reloads_same_module_in_clean_context() {
    let project = Project::new();
    project.write("assets/shared.js", "export const scene = 'Outpost';");
    project.write("assets/switch.js", r#"
        import {scene} from "./shared.js";
        if (globalThis.priorScene !== undefined) throw Error("old JavaScript context survived");
        globalThis.priorScene = scene;
        export default {
            onAwake(ctx) {
                const active = me.scene.current();
                if (scene !== active.name || active.buildIndex !== null) throw Error("wrong scene for onAwake");
                ctx.log.info("awake:" + scene);
                if (!me.scene.load("Next")) throw Error("new scene could not queue");
            },
            onDisable(ctx) {
                if (ctx.scene.loadByIndex(0) !== false) throw Error("disable reentered scene switch");
            },
            onDestroy(ctx) {
                if (me.scene.load("Outpost") !== false || me.scene.loadByIndex(0) !== false) throw Error("destroy reentered scene switch");
                ctx.log.info("destroy:" + me.scene.current().name);
            },
        };
    "#);
    let mut app = app();
    let entity = add_actor(&mut app.world, "assets/switch.js");
    app.world.insert_resource(SceneSwitchQueue::new(active("Outpost", None)));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    assert_eq!(trace(&mut app.world), ["awake:Outpost"]);
    end_play_session(&mut app.world);
    assert_eq!(app.world.resource::<SceneSwitchQueue>().pending(), None);
    assert_eq!(trace(&mut app.world), ["destroy:Outpost"]);

    app.world.despawn(entity);
    project.write("assets/shared.js", "export const scene = 'Sanctum';");
    add_actor(&mut app.world, "assets/switch.js");
    app.world.insert_resource(SceneSwitchQueue::new(active("Sanctum", None)));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    assert_eq!(trace(&mut app.world), ["awake:Sanctum"]);
    assert_eq!(app.world.resource::<SceneSwitchQueue>().pending(), Some(&SceneSwitchTarget::PathOrName("Next".into())));
}

#[test]
fn scene_switch_teardown_discards_jobs_that_retain_the_previous_context() {
    let project = Project::new();
    project.write("assets/jobs.js", r#"
        export default { onAwake(ctx) { Promise.resolve().then(() => ctx.scene.load("Stale")); } };
    "#);
    let mut app = app();
    add_actor(&mut app.world, "assets/jobs.js");
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    assert!(app.world.non_send::<ScriptHost>().vm.is_job_pending());
    end_play_session(&mut app.world);
    assert!(!app.world.non_send::<ScriptHost>().vm.is_job_pending());
    assert!(app.world.get_resource::<SceneSwitchQueue>().is_none());
}

#[test]
fn scene_session_shares_committed_values_across_instances_and_scene_replacement() {
    let project = Project::new();
    project.write("assets/main.js", r#"
        export default {
            onCanvasClick(ctx) {
                const {getSessionValue: get, setSessionValue: set} = ctx.scene;
                if (!set("stageId", "15") || !set("chapter", "二") || get("chapter") !== "二")
                    throw Error("missing staged selection");
                if (!set("stageId", "17") || ME.scene.getSessionValue("stageId") !== "17")
                    throw Error("missing staged overwrite");
            },
            onDestroy(ctx) {
                if (ctx.scene.setSessionValue("chapter", null)) throw Error("teardown allowed write");
            }
        };
    "#);
    project.write("assets/reader.js", r#"
        export default {
            onAwake(ctx) { this.read(ctx); },
            onCanvasClick(ctx) { this.read(ctx); },
            read(ctx) { ctx.log.info(JSON.stringify([ctx.scene.getSessionValue("stageId"), me.scene.getSessionValue("chapter")])); }
        };
    "#);
    let mut app = app();
    let writer = add_actor(&mut app.world, "assets/main.js");
    let reader = add_actor(&mut app.world, "assets/reader.js");
    app.world.insert_resource(SceneSwitchQueue::new(active("Main", Some(0))));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    assert_eq!(trace(&mut app.world), ["[null,null]"]);
    call_canvas_entity_click(&mut app.world, writer, 1);
    call_canvas_entity_click(&mut app.world, reader, 1);
    let selection = r#"["17","二"]"#;
    assert_eq!(trace(&mut app.world), [selection]);

    end_play_session(&mut app.world);
    assert!(logs(&mut app.world).is_empty());
    app.world.despawn(writer);
    app.world.resource_mut::<SceneSwitchQueue>().set_current(active("PairPage", Some(1)));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    assert_eq!(trace(&mut app.world), [selection]);
    end_play_session(&mut app.world);
    app.world.resource_mut::<SceneSwitchQueue>().set_current(active("Main", Some(0)));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    assert_eq!(trace(&mut app.world), [selection]);

    end_play_session(&mut app.world);
    app.world.insert_resource(SceneSwitchQueue::new(active("Main", Some(0))));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    assert_eq!(trace(&mut app.world), ["[null,null]"]);
}

#[test]
fn scene_session_exception_rolls_back_deletes_overwrites_and_insertions() {
    let project = Project::new();
    project.write("assets/fail.js", r#"
        export default { onCanvasClick(ctx) {
            const {getSessionValue: get, setSessionValue: set} = ctx.scene;
            if (!set("chapter", null) || get("chapter") !== null || !set("stageId", "99") ||
                !set("new", "") || get("new") !== "") throw Error("failed to stage transaction");
            throw Error("discard selection");
        } };
    "#);
    let mut app = app();
    let writer = add_actor(&mut app.world, "assets/fail.js");
    let mut queue = SceneSwitchQueue::new(active("Main", Some(0)));
    assert!(queue.session_values.set("chapter", Some("2")));
    assert!(queue.session_values.set("stageId", Some("17")));
    let original = queue.session_values.clone();
    app.world.insert_resource(queue);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    call_canvas_entity_click(&mut app.world, writer, 1);
    let entries = logs(&mut app.world);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(entries[0].message.contains("discard selection"), "{entries:?}");
    assert!(original.same_snapshot(&app.world.resource::<SceneSwitchQueue>().session_values));
}

#[test]
fn scene_session_bounds_types_and_deletion() {
    let project = Project::new();
    project.write("assets/bounds.js", r#"
        export default { onCanvasClick(ctx) {
            const {getSessionValue: get, setSessionValue: set} = ctx.scene;
            if (ctx.scene.current() === null) {
                if (set("valid", "") || get("valid") !== null) throw Error("missing session");
                return;
            }
            const key = "x.A_0-".padEnd(64, "z");
            const text = "火".repeat(1365) + "!";
            if (!set(key, text) || get(key) !== text || set(key, text + "!")) throw Error("UTF-8 byte limit");
            for (const invalid of [key + "z", "", "a/b", "a b", "一", null, undefined, 1, {}]) {
                if (set(invalid, "value") || get(invalid) !== null) throw Error("key accepted");
            }
            for (const invalid of [undefined, 0, {}, true, new String("text")]) {
                if (set(key, invalid) || get(key) !== text) throw Error("value accepted");
            }
            for (let i = 1; i <= 31; ++i) if (!set(String(i), "")) throw Error("valid slot rejected");
            if (set("new", "v") || !set(key, "") || !set(key, null) || get(key) !== null ||
                !set(key, null) || !set("new", "v")) throw Error("full map or deletion");
        } };
    "#);
    let mut app = app();
    let writer = add_actor(&mut app.world, "assets/bounds.js");
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    call_canvas_entity_click(&mut app.world, writer, 1);
    assert!(logs(&mut app.world).is_empty());
    app.world.insert_resource(SceneSwitchQueue::new(active("Main", Some(0))));
    call_canvas_entity_click(&mut app.world, writer, 1);
    assert!(logs(&mut app.world).is_empty());
    assert_eq!(app.world.resource::<SceneSwitchQueue>().session_values.get("new"), Some("v"));
}

#[test]
fn scene_switch_sdk_matches_runtime_shapes() {
    let sdk = generate_sdk_dts(&me_base::TypeRegistry::default());
    for declaration in ["const me: ScriptGlobalHostApi;", "readonly scene: {", "getSessionValue(key: string): string | null;", "setSessionValue(key: string, value: string | null): boolean;", "load(pathOrUniqueName: string): boolean;", "loadByIndex(buildIndex: number): boolean;", "current(): ActiveRuntimeScene | null;", "lastError(): { readonly code: string; readonly message: string } | null;", "readonly buildIndex: number | null;", "readonly enabledCount: number;"] {
        assert!(sdk.contains(declaration), "missing declaration: {declaration}");
    }
}

#[test]
fn local_storage_commits_with_session_writes_and_rolls_back_failed_callbacks() {
    let project = Project::new();
    project.write("assets/writer.js", r#"
        export default {
            onCanvasClick(ctx) {
                if (!ctx.getPlatform() || ctx.storage.keys().length ||
                    !ctx.scene.setSessionValue("key", "session") ||
                    !ctx.storage.setItem("key", "local") || !ME.storage.setItem("../章节", "一") ||
                    !ctx.storage.setItem("", "") || me.storage.getItem("../章节") !== "一" ||
                    ctx.storage.getItem("") !== "" || !ctx.storage.setItem("", null) ||
                    ctx.storage.getItem("") !== null || ctx.storage.setItem("key", 4) ||
                    ctx.storage.setItem({}, "4") || ctx.storage.setItem("key", undefined) ||
                    ctx.storage.setItem("key", "x".repeat(262144)) ||
                    ctx.storage.getItem("key") !== "local" || ctx.scene.getSessionValue("key") !== "session" ||
                    !Object.isFrozen(ctx.storage.keys()) || ctx.storage.keys().length !== 2)
                    throw Error("failed local storage transaction");
            }
        };
    "#);
    project.write("assets/fail.js", r#"
        export default { onCanvasClick(ctx) {
            if (ctx.storage.getItem("key") !== "local" || !ctx.storage.clear() ||
                ctx.storage.keys().length || !ctx.storage.setItem("key", "bad") ||
                !ctx.scene.setSessionValue("key", "bad")) throw Error("failed staging");
            throw Error("cancel local write");
        } };
    "#);
    let mut app = app();
    let writer = add_actor(&mut app.world, "assets/writer.js");
    let fail = add_actor(&mut app.world, "assets/fail.js");
    app.world.insert_resource(SceneSwitchQueue::new(active("Main", Some(0))));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    call_canvas_entity_click(&mut app.world, writer, 1);
    let entries = logs(&mut app.world);
    assert!(entries.is_empty(), "{entries:?}");
    let saved = app.world.resource::<SceneSwitchQueue>().session_values.clone();
    assert_eq!(saved.local.get("key"), Some("local"));
    assert_eq!(saved.local.get("../章节"), Some("一"));
    assert_eq!(saved.get("key"), Some("session"));
    call_canvas_entity_click(&mut app.world, fail, 1);
    let entries = logs(&mut app.world);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(entries[0].message.contains("cancel local write"), "{entries:?}");
    assert!(saved.same_snapshot(&app.world.resource::<SceneSwitchQueue>().session_values));
}

#[test]
fn save_slots_round_trip_backup_and_migration_via_script() {
    let project = Project::new();
    let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let store_dir = temp.path().join("store");
    let (store, _) = crate::local_storage::native::Store::open_in(store_dir.clone()).unwrap();

    project.write("assets/slots.js", r#"
        export default {
            onCanvasClick(ctx, step) {
                const slots = ctx.storage.slots;
                if (step === 1) {
                    const saved = slots.save("hero-1", { hp: 100, name: "凛冬" }, { schemaVersion: 1, appVersion: "0.1.0", thumbnail: new Uint8Array([9, 8, 7]) });
                    if (!saved.ok || !Object.isFrozen(saved) || !Object.isFrozen(saved.meta)) throw Error("save failed");
                    if (!saved.meta.hasThumbnail || saved.meta.thumbnailBytes !== 3 || saved.meta.thumbnail !== null) throw Error("thumbnail should be off in save meta");
                    const listed = slots.list();
                    if (!Object.isFrozen(listed) || listed.length !== 1 || listed[0].thumbnail !== null) throw Error("list should hide thumbnail by default");
                    const listedThumb = slots.list({ includeThumbnail: true });
                    if (!listedThumb[0].thumbnail || listedThumb[0].thumbnail.length !== 3 || listedThumb[0].thumbnail[1] !== 8) throw Error("missing thumbnail bytes");
                    const saved2 = slots.save("hero-1", { hp: 75, name: "凛冬", stage: 2 }, { schemaVersion: 2 });
                    if (!saved2.ok || saved2.meta.hasThumbnail) throw Error("second save failed");
                } else if (step === 2) {
                    const recovered = slots.load("hero-1", {
                        includeThumbnail: true,
                        targetVersion: 2,
                        migrate(data, from, to) {
                            if (from !== 1 || to !== 2) throw Error("bad versions");
                            return { ...data, stage: 1, migratedFlag: true };
                        },
                    });
                    if (!recovered.ok || !recovered.migrated || recovered.fromVersion !== 1 || !recovered.recoveredFromBackup) throw Error("expected backup recovery and migration");
                    if (recovered.data.hp !== 100 || recovered.data.stage !== 1 || !recovered.data.migratedFlag) throw Error("unexpected migrated data");
                    if (!recovered.meta.thumbnail || recovered.meta.thumbnail[2] !== 7) throw Error("backup thumbnail lost");
                    const tooNew = slots.load("hero-1", { targetVersion: 0 });
                    if (tooNew.ok || tooNew.error.code !== "versionTooNew") throw Error("expected versionTooNew");
                    const del = slots.delete("hero-1");
                    if (!del.ok || !del.deleted || slots.list().length !== 0) throw Error("delete failed");
                }
            },
            onDestroy(ctx) {
                const blocked = ctx.storage.slots.save("during-destroy", { a: 1 });
                if (blocked.ok || blocked.error.code !== "tearingDown") throw Error("teardown allowed save slot write");
            },
        };
    "#);

    let mut app = app();
    let entity = add_actor(&mut app.world, "assets/slots.js");
    let mut queue = SceneSwitchQueue::new(active("Main", Some(0)));
    queue.set_storage_for_test(store);
    app.world.insert_resource(queue);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();

    call_canvas_entity_click(&mut app.world, entity, 1);
    let entries = logs(&mut app.world);
    assert!(entries.is_empty(), "{entries:?}");

    let primary = store_dir.join("slots").join(format!("{}.slot.json", crate::local_storage::slots::slot_id("hero-1")));
    std::fs::write(&primary, b"corrupted payload").unwrap();

    call_canvas_entity_click(&mut app.world, entity, 2);
    let entries = logs(&mut app.world);
    assert!(entries.is_empty(), "{entries:?}");

    end_play_session(&mut app.world);
    let entries = logs(&mut app.world);
    assert!(entries.is_empty(), "{entries:?}");
}
