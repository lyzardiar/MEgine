use super::*;
use std::sync::{Arc, atomic::AtomicUsize};
use tracing::{Event, Metadata, Subscriber, field::{Field, Visit}, span::{Attributes, Id, Record}};

fn active(name: &str, build_index: Option<u32>) -> ActiveSceneInfo {
    ActiveSceneInfo { name: name.into(), path: format!("assets/scenes/{name}.mscene.ron"), build_index, enabled_count: 2 }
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
    let events = Arc::new(AtomicUsize::new(0));
    tracing::subscriber::with_default(SupersededEvents(events.clone()), || {
        begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
        assert_eq!(app.world.resource::<SceneSwitchQueue>().pending(), Some(&SceneSwitchTarget::Index(u32::MAX)));
        call_canvas_entity_click(&mut app.world, entity, 1);
        assert_eq!(app.world.resource_mut::<SceneSwitchQueue>().take_pending(), Some(SceneSwitchTarget::PathOrName("assets/scenes/新 场景".into())));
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
        begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
        if let Some(target) = pending.clone() { app.world.get_resource_or_init::<SceneSwitchQueue>().request(target); }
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
                    if (error) error.code = "tampered";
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
    app.world.insert_resource(active("Outpost", Some(0)));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    call_canvas_entity_click(&mut app.world, entity, 1);
    let mut queue = app.world.resource_mut::<SceneSwitchQueue>();
    assert_eq!(queue.take_pending(), Some(SceneSwitchTarget::PathOrName("Missing".into())));
    queue.set_last_error(Some(SceneSwitchError { code: "SceneNotFound".into(), message: "Missing".into() }));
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
    app.world.insert_resource(active("Outpost", None));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    assert_eq!(trace(&mut app.world), ["awake:Outpost"]);
    end_play_session(&mut app.world);
    assert_eq!(app.world.resource::<SceneSwitchQueue>().pending(), None);
    let entries = logs(&mut app.world);
    assert_eq!(entries.len(), 3, "{entries:?}");
    for (entry, hook) in entries.iter().zip(["onDisable", "onDestroy"]) {
        assert_eq!(entry.level, ScriptLogLevel::Warn);
        assert_eq!(entry.origin.hook, hook);
        assert!(entry.message.starts_with("SceneSwitchIgnoredDuringTeardown"));
    }
    assert_eq!(entries[2].message, "destroy:Outpost");

    app.world.despawn(entity);
    project.write("assets/shared.js", "export const scene = 'Sanctum';");
    add_actor(&mut app.world, "assets/switch.js");
    app.world.insert_resource(active("Sanctum", None));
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
    assert!(app.world.non_send::<ScriptHost>().vm.runtime.is_job_pending());
    end_play_session(&mut app.world);
    assert!(!app.world.non_send::<ScriptHost>().vm.runtime.is_job_pending());
    assert!(app.world.get_resource::<SceneSwitchQueue>().is_none());
}

#[test]
fn scene_switch_sdk_matches_runtime_shapes() {
    let sdk = generate_sdk_dts(&me_base::TypeRegistry::default());
    for declaration in ["const me: ScriptHostApi;", "readonly scene: SceneApi;", "load(pathOrUniqueName: string): boolean;", "loadByIndex(buildIndex: number): boolean;", "current(): ActiveSceneInfo;", "lastError(): SceneSwitchError | null;", "readonly buildIndex: number | null;", "readonly enabledCount: number;"] {
        assert!(sdk.contains(declaration), "missing declaration: {declaration}");
    }
}
