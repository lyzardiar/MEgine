use super::*;
use me_app::App;
use crate::session::to_fault;
use me_base::AssetGuid;
use me_ecs::{Component, HierarchyOrder, LocalTransform, ParentEntity, SceneActive};
use std::{fs, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};

#[path = "scene_gizmos/tests.rs"]
mod scene_gizmo_tests;

#[path = "scene_switch_tests.rs"]
mod scene_switch_tests;
#[path = "android_permission_api/tests.rs"]
mod android_permission_tests;
#[path = "frame_pacing_api/tests.rs"]
mod frame_pacing_tests;
#[path = "quality_api/tests.rs"]
mod quality_tests;
#[path = "scene_node_api_tests.rs"]
mod scene_node_api_tests;

#[path = "action_input_tests.rs"]
mod action_input_tests;
#[path = "one_way_tests.rs"]
mod one_way_tests;

#[path = "anim_events_tests.rs"]
mod anim_events_tests;

#[path = "hot_reload_tests.rs"]
mod hot_reload_tests;

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
#[path = "lifecycle_tests/project_script_order.rs"]
mod project_script_order;

#[path = "canvas_control_tests.rs"]
mod canvas_control_tests;
#[path = "typescript_tests.rs"]
mod typescript_tests;
#[path = "behaviour_tests.rs"]
mod behaviour_tests;
#[path = "mailbox_tests.rs"]
mod mailbox_tests;
#[path = "asset_reads_tests.rs"]
mod asset_reads_tests;

#[path = "sorting_group_tests.rs"]
mod sorting_group_tests;

#[path = "canvas_group_tests.rs"]
mod canvas_group_tests;
#[path = "drag_drop_tests.rs"]
mod drag_drop_tests;
#[path = "canvas_link_tests.rs"]
mod canvas_link_tests;
#[path = "canvas_trigger_tests.rs"]
mod canvas_trigger_tests;
#[path = "virtual_list_api/tests.rs"]
mod virtual_list_tests;

#[path = "image_fill_tests.rs"]
mod image_fill_tests;
#[path = "audio_mixer_tests.rs"]
mod audio_mixer_tests;

#[path = "joints_2d_tests.rs"]
mod joints_2d_tests;
#[path = "joints_3d_tests.rs"]
mod joints_3d_tests;
#[path = "joints_extended_tests.rs"]
mod joints_extended_tests;

#[path = "physics_3d_tests.rs"]
mod physics_3d_tests;

#[cfg(feature = "navigation")]
#[path = "navigation_area_tests.rs"]
mod navigation_area_tests;

#[path = "physics_2d_tests.rs"]
mod physics_2d_tests;

#[path = "particle_emit_tests.rs"]
mod particle_emit_tests;

#[path = "particle_playback_3d_tests.rs"]
mod particle_playback_3d_tests;

#[path = "particle_state_tests.rs"]
mod particle_state_tests;

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!("mengine-script-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }
    fn write(&self, relative: &str, source: &str) -> PathBuf {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, source).unwrap();
        path
    }
    fn root(&self) -> &Path { &self.0 }
}
impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[derive(Component)]
struct TestScene { name: &'static str, stable: u64, text: String, order: i32, color: [f32; 4] }

impl TestScene {
    fn new(name: &'static str, stable: u64) -> Self { Self { name, stable, text: String::new(), order: 0, color: [0.0; 4] } }
}

struct TestAdapter;
#[derive(Component)]
struct RetunePriority { slot: u32, value: i32 }

impl ScriptHostAdapter for TestAdapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { Some(world.get::<TestScene>(entity)?.name) }
    fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> { Some(world.get::<TestScene>(entity)?.stable) }
    fn get_text<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { Some(&world.get::<TestScene>(entity)?.text) }
    fn get_sprite_order(&self, world: &World, entity: Entity) -> Option<i32> { Some(world.get::<TestScene>(entity)?.order) }
    fn set_text(&self, world: &mut World, entity: Entity, value: String) {
        if let Some(retune) = world.get::<RetunePriority>(entity) {
            let (id, priority) = (retune.slot, retune.value);
            if let Some(mut scripts) = world.get_mut::<ScriptComponents>(entity)
                && let Some(slot) = scripts.slots.iter_mut().find(|slot| slot.slot_id == id)
            {
                slot.execution_priority = priority;
            }
        }
        if let Some(mut scene) = world.get_mut::<TestScene>(entity) { scene.text = value; }
    }
    fn set_sprite_order(&self, world: &mut World, entity: Entity, value: i32) {
        if let Some(mut scene) = world.get_mut::<TestScene>(entity) { scene.order = value; }
    }
    fn set_sprite_color(&self, world: &mut World, entity: Entity, value: [f32; 4]) {
        if let Some(mut scene) = world.get_mut::<TestScene>(entity) { scene.color = value; }
    }
}

fn slot(slot_id: u32, script_path: &str) -> ScriptSlot { ScriptSlot { slot_id, script_path: script_path.into(), ..Default::default() } }

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 0.125;
    app
}

fn logs(world: &mut World) -> Vec<ScriptLog> { world.non_send_mut::<ScriptHost>().drain_logs() }

fn trace(world: &mut World) -> Vec<String> { logs(world).into_iter().map(|entry| entry.message).collect() }

#[test]
fn additive_scene_lifecycle_preserves_primary_session() {
    let project = Project::new();
    project.write("assets/global.js", r#"
        let clicks = 0;
        globalThis.sceneClick = () => ME.log.info("global:" + ++clicks);
    "#);
    project.write("assets/main.js", r#"
        export default {
            count: 0,
            onAwake(ctx) { ctx.log.info("main:awake"); },
            onUpdate(ctx) { ctx.log.info("main:" + ++this.count); },
        };
    "#);
    project.write("assets/additive.js", r#"
        export default {
            onAwake(ctx) { ctx.log.info("additive:awake"); },
            onEnable(ctx) { ctx.log.info("additive:enable"); },
            onStart(ctx) { ctx.log.info("additive:start"); },
            onFixedUpdate(ctx) { ctx.log.info("additive:fixed"); },
            onDisable(ctx) {
                ctx.log.info("disable:" + ctx.scene.unloadAdditive());
                throw Error("disable fault");
            },
            onDestroy(ctx) {
                const scene = ctx.scene;
                ctx.log.info("destroy:" + [
                    scene.load("Main"), scene.loadByIndex(0), scene.loadAdditive("Overlay"),
                    scene.loadAdditiveByIndex(1), scene.unloadAdditive()
                ].join(","));
            },
        };
    "#);
    let mut app = app();
    let main = app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/main.js")], 2)).id();
    app.world.insert_resource(SceneSwitchQueue::new(ActiveRuntimeScene {
        name: "Main".into(), path: "assets/Main.mscene.ron".into(), build_index: Some(0), enabled_count: 2,
    }));
    let options = ScriptSessionOptions::editor(project.root(), Some("assets/global.js".into())).with_adapter(TestAdapter);
    begin_play_session(&mut app.world, options).unwrap();
    app.tick(0.125);
    call_canvas_global_callback(&mut app.world, main, "sceneClick", 1).unwrap();
    assert_eq!(trace(&mut app.world), ["main:awake", "main:1", "global:1"]);

    let additive = app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/additive.js")], 2)).id();
    let inactive = app.world.spawn((SceneActive(false), ScriptComponents::from_slots(vec![slot(1, "assets/additive.js")], 2))).id();
    let unrelated = app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/main.js")], 2)).id();
    let entities = std::collections::HashSet::from([additive, inactive]);
    activate_scene_entities(&mut app.world, &entities);
    activate_scene_entities(&mut app.world, &entities);
    assert_eq!(trace(&mut app.world), ["additive:awake", "additive:enable", "additive:start"]);
    assert!(app.world.despawn(unrelated));
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["additive:fixed", "main:2"]);

    destroy_scene_entities(&mut app.world, &entities);
    destroy_scene_entities(&mut app.world, &entities);
    let teardown = trace(&mut app.world);
    assert_eq!(teardown.iter().filter(|line| line.as_str() == "disable:false").count(), 1);
    assert_eq!(teardown.iter().filter(|line| line.as_str() == "destroy:false,false,false,false,false").count(), 1);
    assert_eq!(teardown.first().map(String::as_str), Some("disable:false"));
    assert_eq!(teardown.last().map(String::as_str), Some("destroy:false,false,false,false,false"));
    assert!(app.world.resource_mut::<SceneSwitchQueue>().take_request().is_none());
    assert!(app.world.despawn(additive));
    assert!(app.world.despawn(inactive));
    app.tick(0.125);
    call_canvas_global_callback(&mut app.world, main, "sceneClick", 1).unwrap();
    assert_eq!(trace(&mut app.world), ["main:3", "global:2"]);
}

#[test]
fn additive_scene_requests_follow_callback_transactions() {
    let project = Project::new();
    project.write("assets/requests.js", r#"
        globalThis.request = () => {
            const scene = ME.scene;
            if (scene.current().name !== "Main" || scene.additive() !== null) throw Error("initial scene metadata");
            if (!scene.loadByIndex(0) || !scene.loadAdditive("Overlay") || scene.loadAdditive("../escape")) {
                throw Error("path requests");
            }
        };
        globalThis.replaceRequest = () => {
            if (!ME.scene.loadAdditiveByIndex(1) || ME.scene.loadAdditiveByIndex(1.5)) throw Error("index requests");
        };
        globalThis.throwRequest = () => {
            if (!ME.scene.unloadAdditive()) throw Error("request rejected early");
            throw Error("rollback");
        };
        globalThis.unload = () => {
            const scene = ME.scene;
            const info = scene.additive();
            if (scene.current().name !== "Main" || info.name !== "Overlay" || info.path !== "assets/Overlay.mscene.ron"
                || info.buildIndex !== 1 || info.enabledCount !== 2 || !Object.isFrozen(info)) throw Error("active scene metadata");
            if (!scene.unloadAdditive()) throw Error("unload request");
        };
        globalThis.unloadNamed = () => {
            const scene = ME.scene;
            if (!scene.unloadAdditive("assets/Overlay") || scene.unloadAdditive("../escape") || scene.unloadAdditive(1)) {
                throw Error("named unload request");
            }
        };
    "#);
    let mut app = app();
    let entity = app.world.spawn_empty().id();
    let main = ActiveRuntimeScene { name: "Main".into(), path: "assets/Main.mscene.ron".into(), build_index: Some(0), enabled_count: 2 };
    app.world.insert_resource(SceneSwitchQueue::new(main.clone()));
    let options = ScriptSessionOptions::editor(project.root(), Some("assets/requests.js".into())).with_adapter(TestAdapter);
    begin_play_session(&mut app.world, options).unwrap();
    call_canvas_global_callback(&mut app.world, entity, "request", 1).unwrap();
    assert_eq!(app.world.resource_mut::<SceneSwitchQueue>().take_request(), Some(SceneSwitchTarget::AdditivePathOrName("Overlay".into())));
    call_canvas_global_callback(&mut app.world, entity, "request", 1).unwrap();
    call_canvas_global_callback(&mut app.world, entity, "replaceRequest", 1).unwrap();
    let error = call_canvas_global_callback(&mut app.world, entity, "throwRequest", 1).unwrap_err();
    assert!(error.to_string().contains("rollback"));
    let mut queue = app.world.resource_mut::<SceneSwitchQueue>();
    assert_eq!(queue.take_request(), Some(SceneSwitchTarget::AdditiveIndex(1)));
    queue.set_additive(Some(ActiveRuntimeScene {
        name: "Overlay".into(), path: "assets/Overlay.mscene.ron".into(), build_index: Some(1), enabled_count: 2,
    }));
    call_canvas_global_callback(&mut app.world, entity, "unload", 1).unwrap();
    let mut queue = app.world.resource_mut::<SceneSwitchQueue>();
    assert_eq!(queue.take_request(), Some(SceneSwitchTarget::UnloadAdditive));
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    {
        call_canvas_global_callback(&mut app.world, entity, "unloadNamed", 1).unwrap();
        assert_eq!(app.world.resource_mut::<SceneSwitchQueue>().take_request(), Some(SceneSwitchTarget::UnloadAdditivePathOrName("assets/Overlay".into())));
    }
    let mut queue = app.world.resource_mut::<SceneSwitchQueue>();
    queue.set_additive(None);
    assert_eq!(queue.current, main);
    assert!(queue.additive.is_none());
    assert_eq!(queue.revision, 1);
}

#[test]
fn script_priority_changes_from_a_host_write_take_effect_at_the_next_phase() {
    let project = Project::new();
    project.write("assets/order.js", r#"
        export default {
            onAwake(ctx) { ctx.log.info("A" + ctx.slotId); },
            onStart(ctx) { ctx.log.info("S" + ctx.slotId); },
            onFixedUpdate(ctx) {
                ctx.log.info("F" + ctx.slotId);
                if (ctx.slotId === 41) ctx.setText("change slot 25");
            },
            onUpdate(ctx) { ctx.log.info("U" + ctx.slotId); },
        };
    "#);
    let mut app = app();
    let actor = app.world.spawn((HierarchyOrder(0), TestScene::new("priority", 501), LocalTransform::IDENTITY,
        RetunePriority { slot: 25, value: i32::MIN }, ScriptComponents::from_slots(vec![
            slot(41, "assets/order.js"), slot(7, "assets/order.js"), slot(25, "assets/order.js"),
        ], 51))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    assert_eq!(trace(&mut app.world), ["A41", "A7", "A25"]);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["S41", "F41", "S7", "F7", "S25", "F25", "U25", "U41", "U7"]);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["F25", "F41", "F7", "U25", "U41", "U7"]);
    let host = app.world.non_send::<ScriptHost>();
    for id in [41, 7, 25] {
        let status = host.slot_status(actor, id).unwrap();
        assert!(status.awake_called && status.start_called && status.currently_enabled && status.fault.is_none());
        assert_eq!(status.generation, 0);
    }
}

#[test]
fn hierarchy_slot_order_activation_rebind_and_fresh_restart() {
    let project = Project::new();
    project.write("assets/shared.js", r#"
        const evaluated = globalThis.evaluated = (globalThis.evaluated ?? 0) + 1;
        export default {
            fields: { vec: {type: "vec2", default: [4, 0]} },
            nested: {count: 0},
            onAwake(ctx) {
                if (evaluated !== 1 || this.nested.count++ !== 0 || this.vec[0] !== 4) throw Error("shared instance state");
                this.vec[0]++;
                ctx.log.info("A" + ctx.slotId);
            },
            onEnable(ctx) { ctx.log.info("E" + ctx.slotId); },
            onStart(ctx) { ctx.log.info("S" + ctx.slotId); },
            onFixedUpdate(ctx, dt) {
                if (dt !== ctx.time.fixedDt) throw Error("wrong fixed delta");
                ctx.log.info("F" + ctx.slotId);
            },
            onUpdate(ctx, dt) {
                if (this.nested.count !== 1 || dt !== ctx.time.dt) throw Error("lost instance state");
                ctx.log.info("U" + ctx.slotId + ":" + this.vec[0]);
            },
            onDisable(ctx) { ctx.log.info("D" + ctx.slotId); },
            onDestroy(ctx) { ctx.log.info("X" + ctx.slotId); },
        };
    "#);
    let mut app = app();
    let root = app.world.spawn((HierarchyOrder(7), TestScene::new("parent", 7), ScriptComponents::from_slots(vec![
        slot(9, "assets/shared.js"), slot(1, "assets/shared.js"),
    ], 10))).id();
    let child = app.world.spawn((HierarchyOrder(8), ParentEntity(root), SceneActive(false), TestScene::new("child", 8),
        ScriptComponents::from_slots(vec![slot(3, "assets/shared.js")], 4))).id();

    let enter = |world: &mut World| begin_play_session(world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    enter(&mut app.world);
    assert_eq!(trace(&mut app.world), ["A9", "E9", "A1", "E1"]);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["S9", "F9", "S1", "F1", "U9:5", "U1:5"]);

    app.world.get_mut::<SceneActive>(child).unwrap().0 = true;
    sync_play_session(&mut app.world);
    assert_eq!(trace(&mut app.world), ["A3", "E3"]);
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["F9", "F1", "S3", "F3", "U9:5", "U1:5", "U3:5"]);

    app.world.entity_mut(root).insert(SceneActive(false));
    sync_play_session(&mut app.world);
    assert_eq!(trace(&mut app.world), ["D3", "D1", "D9"]);
    app.world.get_mut::<SceneActive>(root).unwrap().0 = true;
    sync_play_session(&mut app.world);
    assert_eq!(trace(&mut app.world), ["E9", "E1", "E3"]);

    app.world.get_mut::<ScriptComponents>(root).unwrap().slots[1].fields.push(ScriptFieldEntry { name: "vec".into(), value: ScriptFieldValue::Vec2([21.0, 2.0]) });
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["F9", "F1", "F3", "U9:5", "U1:21", "U3:5"]);
    assert!(app.world.despawn(child));
    sync_play_session(&mut app.world);
    let removed = logs(&mut app.world);
    assert_eq!(removed.iter().map(|entry| entry.message.as_str()).collect::<Vec<_>>(), ["D3", "X3"]);
    assert_eq!(removed[1].origin.entity_name.as_deref(), Some("child"));
    assert_eq!(removed[1].origin.entity_stable_id, Some(8));

    end_play_session(&mut app.world);
    assert!(!app.world.non_send::<ScriptHost>().enabled);
    assert_eq!(trace(&mut app.world), ["D1", "X1", "D9", "X9"]);
    app.world.get_mut::<ScriptComponents>(root).unwrap().slots[1].fields.clear();
    enter(&mut app.world);
    assert_eq!(trace(&mut app.world), ["A9", "E9", "A1", "E1"]);
}

#[test]
fn callback_rollback_timeout_oom_and_legacy_button_order() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.badClick = (lo, hi, count) => { ME.setText({lo, hi}, "dirty global"); throw Error("legacy boom"); };
        globalThis.goodClick = (lo, hi, count) => ME.setText({lo, hi}, "global:" + count);
    "#);
    project.write("assets/throw.js", r#"
        export default { onUpdate(ctx) {
            ctx.setPosition([99, 0, 0]);
            ctx.setText("dirty slot");
            throw Error("slot boom");
        } };
    "#);
    project.write("assets/timeout.js", r#"
        export default { onUpdate(ctx) { ctx.setText("dirty timeout"); while (true) {} } };
    "#);
    project.write("assets/oom.js", r#"
        export default { onUpdate(ctx) { ctx.setText("dirty OOM"); this.buffer = new ArrayBuffer(130 * 1024 * 1024); } };
    "#);
    project.write("assets/invalid.js", r#"
        export default { onUpdate(ctx) {
            ctx.setText("dirty invalid");
            try { ctx.setPosition([0, Infinity, 0]); } catch (_) {}
        } };
    "#);
    project.write("assets/healthy.js", r#"
        export default {
            fields: { label: {type: "entity"} },
            onUpdate(ctx) {
                const {position} = ctx.getTransform();
                ctx.setPosition([position[0] + 1, 0, 0]);
                if (ctx.getTransform().position[0] !== position[0] || ctx.getText()?.startsWith("dirty")) throw Error("dirty read");
                ctx.setText("healthy:" + (position[0] + 1));
                if (this.label !== null) ctx.setText(this.label, "ref");
                ctx.setSpriteOrder(3.8);
                ctx.setSpriteColor([-1, 0, 0.5, 2]);
            },
            onCanvasClick(ctx, count) { ctx.setText(ctx.getText() + ":component:" + count); },
            onDestroy(ctx) { ctx.log.info("healthy destroyed"); },
        };
    "#);
    let mut app = app();
    let label = app.world.spawn(TestScene::new("label", 11)).id();
    let mut healthy = slot(5, "assets/healthy.js");
    healthy.fields.push(ScriptFieldEntry { name: "label".into(), value: ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(label, 11)) });
    let actor = app.world.spawn((TestScene::new("actor", 10), LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![
        slot(1, "assets/throw.js"), slot(2, "assets/timeout.js"), slot(3, "assets/oom.js"), slot(4, "assets/invalid.js"), healthy,
    ], 6))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into())).with_adapter(TestAdapter)).unwrap();
    app.tick(0.01);

    let fault_logs = logs(&mut app.world);
    assert_eq!(fault_logs.len(), 4, "{fault_logs:?}");
    assert_eq!(fault_logs[0].fault_kind, Some(ScriptFaultKind::RuntimeException));
    assert_eq!(fault_logs[0].origin.frame, 1);
    assert_eq!(fault_logs[0].origin.slot_id, Some(1));
    assert_eq!(fault_logs[0].origin.hook, "onUpdate");
    assert_eq!(fault_logs[0].origin.entity_stable_id, Some(10));
    assert!(fault_logs[0].origin.line.is_some(), "{:?}", fault_logs[0]);
    assert!(fault_logs[0].origin.stack_trace.contains("assets/throw.js"));
    assert_eq!(fault_logs[1].fault_kind, Some(ScriptFaultKind::ExecutionTimeout));
    assert_eq!(fault_logs[2].fault_kind, Some(ScriptFaultKind::OutOfMemory));
    assert_eq!(fault_logs[3].fault_kind, Some(ScriptFaultKind::RuntimeException));
    let mut host = app.world.non_send_mut::<ScriptHost>();
    assert!(host.take_error_pause_request());
    assert!(!host.slot_status(actor, 1).unwrap().currently_enabled);
    assert!(host.slot_status(actor, 5).unwrap().currently_enabled);

    assert_eq!(app.world.get::<TestScene>(label).unwrap().text, "ref");
    assert!(app.world.despawn(label));
    app.tick(0.01);
    assert!(logs(&mut app.world).is_empty());
    let scene = app.world.get::<TestScene>(actor).unwrap();
    assert_eq!(scene.text, "healthy:2");
    assert_eq!(scene.order, 3);
    assert_eq!(scene.color, [0.0, 0.0, 0.5, 1.0]);
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation[0], 2.0);

    assert!(dispatch_canvas_click(&mut app.world, actor, 4, Some("badClick")).is_err());
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "healthy:2:component:4");
    assert_eq!(logs(&mut app.world)[0].origin.hook, "badClick");
    dispatch_canvas_click(&mut app.world, actor, 7, Some("goodClick")).unwrap();
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "global:7:component:7");
    end_play_session(&mut app.world);
    assert_eq!(trace(&mut app.world), ["healthy destroyed"]);
}

#[test]
fn schema_sandbox_and_editor_player_preflight() {
    let project = Project::new();
    project.write("assets/fields.js", r#"
        export default {
            fields: {
                flag: {type: "bool"}, i: {type: "i32", default: 4.8}, f: {type: "f32", default: Infinity},
                v2: {type: "vec2", default: [3, NaN]}, v3: {type: "vec3"}, color: {type: "color", default: [2, 0, 0, 1]},
                text: {type: "string", default: "字"}, entity: {type: "entity"}, asset: {type: "asset", default: {path: "assets/a.png"}},
            },
            get onAwake() { throw Error("schema ran a hook getter"); },
        };
    "#);
    project.write("assets/invalid.js", "export default { invalid syntax");
    project.write("assets/throws-syntax-error.js", "throw new SyntaxError('runtime'); export default {};");
    project.write("assets/timeout.js", "while (true) {} export default {};");
    project.write("assets/oom.js", "new ArrayBuffer(20 * 1024 * 1024); export default {};");
    project.write("assets/cannot-read-world.js", "ME.findEntityByName('actor'); export default {};");
    project.write("assets/unsupported.ts", "namespace Example {}\nexport default {};");
    let mut cache = ScriptSchemaCache::new(project.root()).unwrap();
    let schema = cache.query(None, "assets/fields.js").unwrap();
    assert_eq!(schema.fields.len(), 9);
    assert_eq!(schema.fields[1].default, ScriptFieldValue::I32(4));
    assert_eq!(schema.fields[2].default, ScriptFieldValue::F32(0.0));
    assert_eq!(schema.fields[3].default, ScriptFieldValue::Vec2([3.0, 0.0]));
    assert_eq!(schema.fields[5].default, ScriptFieldValue::Color([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(schema.field_status("removed", Some(&ScriptFieldValue::I32(3))), ScriptFieldStatus::Orphaned);
    assert_eq!(schema.field_status("i", Some(&ScriptFieldValue::F32(3.0))), ScriptFieldStatus::TypeMismatch);
    for (path, kind) in [
        ("assets/invalid.js", ScriptFaultKind::SyntaxError),
        ("assets/throws-syntax-error.js", ScriptFaultKind::ModuleEval),
        ("assets/timeout.js", ScriptFaultKind::ExecutionTimeout),
        ("assets/oom.js", ScriptFaultKind::OutOfMemory),
        ("assets/cannot-read-world.js", ScriptFaultKind::ModuleEval),
        ("assets/unsupported.ts", ScriptFaultKind::TsUnsupportedSyntax { feature: "namespace" }),
        ("../escape.js", ScriptFaultKind::InvalidScriptPath),
    ] {
        let fault = to_fault(cache.query(None, path).unwrap_err(), path);
        assert_eq!(fault.kind, kind, "{path}: {fault:?}");
    }

    let mut app = app();
    let actor = app.world.spawn((TestScene::new("actor", 41), ScriptComponents::from_slots(vec![
        slot(6, "assets/missing.js"), slot(7, "assets/invalid.js"), slot(8, "assets/invalid.js"),
    ], 9))).id();
    let player = ScriptSessionOptions::player(project.root(), Some("scripts/missing.js".into())).with_adapter(TestAdapter);
    let failures = preflight(&mut app.world, &player).unwrap_err().failures;
    assert_eq!(failures.len(), 2);
    assert_eq!(failures[1].origin.entity_name.as_deref(), Some("actor"));
    assert!(matches!(begin_play_session(&mut app.world, player), Err(ScriptSessionStartError::Preflight(_))));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    let editor = logs(&mut app.world);
    assert_eq!(editor.len(), 2, "{editor:?}");
    let host = app.world.non_send::<ScriptHost>();
    for id in [6, 7, 8] { assert!(host.slot_status(actor, id).unwrap().fault.is_some()); }
    assert_eq!(host.slot_status(actor, 7).unwrap().fault.as_ref().unwrap().kind, ScriptFaultKind::SyntaxError);
}

#[test]
fn canonical_module_imports_guid_moves_and_log_limit() {
    let project = Project::new();
    project.write("assets/shared.mjs", r#"
        globalThis.moduleHits = (globalThis.moduleHits ?? 0) + 1;
        export const count = () => globalThis.moduleHits;
        export default { onStart(ctx) { ctx.log.info("shared:" + count()); } };
    "#);
    let path = project.write("assets/moved.js", r#"
        import {count} from "./shared.mjs";
        export default { onStart(ctx) {
            ctx.log.info("importer:" + count());
            for (let i = 0; i < 80; i++) ctx.log.info("rate:" + i);
        } };
    "#);
    let mut meta = me_asset::AssetMeta::for_path("assets/moved.js", me_asset::ImporterKind::Script);
    let guid = AssetGuid::from_hash(b"script lifecycle test");
    meta.guid = guid;
    meta.write(&path).unwrap();
    let mut app = app();
    let mut moved = slot(1, "assets/old.js");
    moved.script_guid = Some(guid);
    app.world.spawn(ScriptComponents::from_slots(vec![moved.clone(), slot(2, "assets/shared.mjs")], 3));
    begin_play_session(&mut app.world, ScriptSessionOptions::player(project.root(), None)).unwrap();
    assert_eq!(trace(&mut app.world), ["Moved -> assets/moved.js (updates on Save)"]);
    app.tick(0.125);
    let entries = trace(&mut app.world);
    assert_eq!(entries.len(), 66, "{entries:?}");
    assert_eq!(entries[0], "importer:1");
    assert_eq!(entries[63], "rate:62");
    assert!(entries[64].starts_with("Rate limit 64"));
    assert_eq!(entries[65], "shared:1");

    let duplicate = project.write("assets/duplicate.js", "export default {}");
    meta.write(&duplicate).unwrap();
    let errors = preflight(&mut app.world, &ScriptSessionOptions::player(project.root(), None)).unwrap_err();
    assert_eq!(errors.failures.len(), 1);
    assert!(errors.failures[0].message.contains("multiple assets"));
}

#[test]
fn script_update_defers_disable_until_after_batch_and_skips_deactivated_slots() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.onBatchUpdate = (dt, count) => { ME.log.info("batch:" + count); return 0; };
    "#);
    project.write("assets/self-disable.js", r#"
        export default {
            onUpdate(ctx) {
                ctx.log.info("update");
                ctx.setActive(false);
                if (!ctx.isActive()) throw Error("active read saw uncommitted write");
            },
            onDisable(ctx) { ctx.log.info("disable:" + ctx.slotId); },
        };
    "#);
    project.write("assets/second.js", r#"
        export default {
            onUpdate(ctx) { throw Error("inactive slot updated"); },
            onDisable(ctx) { ctx.log.info("disable:" + ctx.slotId); },
        };
    "#);
    let mut app = app();
    let actor = app.world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![
        slot(1, "assets/self-disable.js"), slot(2, "assets/second.js"),
    ], 3))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into()))).unwrap();
    app.tick(0.01);
    assert_eq!(trace(&mut app.world), ["update", "batch:1", "disable:2", "disable:1"]);
    assert_eq!(app.world.get::<SceneActive>(actor), Some(&SceneActive(false)));
}

#[test]
fn legacy_batch_bad_command_rolls_back_host_and_pod_writes() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        let batchCount = 0;
        globalThis.onBatchUpdate = (dt, count, source, commands) => {
            const input = new Uint32Array(source);
            const output = new Uint32Array(commands);
            const f32 = new Float32Array(commands);
            ME.setText({lo: input[0], hi: input[1]}, "batch:" + ++batchCount);
            output[0] = ME_OP_SET_LOCAL_POSITION;
            output[1] = ME_CMD_POSITION_PAYLOAD_BYTES;
            output[2] = input[0];
            output[3] = input[1];
            f32[4] = 17;
            f32[5] = 0;
            f32[6] = 0;
            if (batchCount === 1) {
                output[7] = ME_OP_SET_LOCAL_POSITION;
                output[8] = ME_CMD_POSITION_PAYLOAD_BYTES;
                return 36;
            }
            return 28;
        };
    "#);
    let mut app = app();
    let actor = app.world.spawn((LocalTransform::IDENTITY, TestScene::new("actor", 401))).id();
    let options = ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into())).with_adapter(TestAdapter);
    begin_play_session(&mut app.world, options).unwrap();
    app.tick(0.01);
    assert_eq!(logs(&mut app.world)[0].origin.hook, "onBatchUpdate");
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [0.0; 3]);
    assert!(app.world.get::<TestScene>(actor).unwrap().text.is_empty());
    app.tick(0.01);
    assert!(logs(&mut app.world).is_empty());
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [17.0, 0.0, 0.0]);
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "batch:2");
}
