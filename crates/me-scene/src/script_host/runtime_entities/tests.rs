use super::*;
use me_script::{ScriptAssetItem, ScriptFieldValue};
use crate::{SceneName, save_prefab_subtree, script_host::SceneScriptHost};
use me_app::App;
use me_base::AssetGuid;
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader,
    begin_play_session, call_canvas_entity_click, end_play_session, sync_play_session};
use std::sync::Arc;

const PREFAB: &str = "assets/Prefabs/Drone.prefab.ron";

struct Scripts;

impl ScriptSourceLoader for Scripts {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        let executable_js = if path.ends_with("Pool.js") { r#"
            import { PrefabPool } from "@mengine/sdk";
            const pool = new PrefabPool({guid:null, path:"assets/Prefabs/Drone.prefab.ron"}, 1, {offset:[7, 0, 0]});
            let first;
            export default {
                onCanvasClick(ctx, count) {
                    if (count === 1) {
                        if (pool.warm(ctx) || pool.pending !== 1 || pool.acquire(ctx)) throw Error("expected deferred spawn");
                    } else if (count === 2) {
                        if (!pool.warm(ctx, 0) || pool.available !== 1) throw Error(pool.error ?? "pool did not fill");
                        first = pool.acquire(ctx);
                        if (!first || pool.acquire(ctx) || !pool.ready) throw Error("capacity exceeded");
                    } else if (count === 3) {
                        if (!ctx.getNodeInfo(first)?.active || !pool.release(ctx, first)) throw Error("inactive loan");
                    } else if (count === 4) {
                        if (ctx.getNodeInfo(first)?.active !== false) throw Error("loan still active");
                        const again = pool.acquire(ctx);
                        if (!again || again.lo !== first.lo || again.hi !== first.hi || pool.release(ctx, first)) throw Error("recycled loan");
                        if (!pool.dispose(ctx) || pool.acquire(ctx)) throw Error("pool did not close");
                        ctx.log.info("pool drained");
                    }
                }
            };
        "# } else if path.ends_with("Cache.js") { r#"
            export default {
                fields: { prefab: { type: "asset" }, prefabs: { type: "asset[]" } },
                onCanvasClick(ctx) {
                    if (!this.prefab && (this.prefabs.length !== 2 || this.prefabs[0] !== null)) throw Error("invalid prefab array");
                    const result = ctx.instantiatePrefab((this.prefab ?? this.prefabs[1]).path);
                    if (result.ok) {
                        if (!result.requestId || ctx.getPrefabSpawnResult(result.requestId) !== null) throw Error("expected pending spawn");
                        ctx.log.info("prefab accepted");
                    } else {
                        if (result.ok !== false || result.requestId !== undefined) throw Error("invalid prefab failure");
                        ctx.log.info(result.reason);
                    }
                }
            };
        "# } else if path.ends_with("Spawner.js") { r#"
            let request, spawned;
            function check(test, problem) { if (!test) throw new Error(problem); }
            export default {
                onCanvasClick(ctx, count) {
                    if (count === 1) {
                        check(ctx.instantiatePrefab('../Drone.prefab.ron').reason === 'InvalidPrefabPath', 'unsafe path');
                        check(ctx.instantiatePrefab('assets/Prefabs/Missing.prefab.ron').reason === 'PrefabMissing', 'missing prefab');
                        check(ctx.instantiatePrefab('assets/Prefabs/Drone.prefab.ron', { offset: [Infinity, 0, 0] }).reason === 'InvalidPrefabOffset', 'invalid offset');
                        request = ctx.instantiatePrefab('assets/Prefabs/Drone.prefab.ron', { parent: ctx.entity, offset: [4, 5, 6] });
                        check(request.ok && ctx.getPrefabSpawnResult(request.requestId) === null, 'spawn should be pending');
                    } else if (count === 2) {
                        const result = ME.getPrefabSpawnResult(request.requestId);
                        check(result?.ok, 'spawn result missing');
                        spawned = result.entity;
                        check(ctx.getNodeInfo(spawned).children.length === 1, 'missing child');
                        check(ME.destroyEntity(spawned).ok, 'destroy rejected');
                        check(ctx.getNodeInfo(spawned) !== null, 'destroy applied during callback');
                    } else if (count === 3) {
                        check(ctx.destroyEntity(spawned).reason === 'TargetMissing', 'stale destroy target');
                        check(ctx.instantiatePrefab('assets/Prefabs/Drone.prefab.ron', { parent: spawned }).reason === 'ParentMissing', 'stale parent');
                        ctx.log.info('stale handles rejected');
                    } else if (count === 4) {
                        check(ctx.instantiatePrefab('assets/Prefabs/Drone.prefab.ron').ok, 'rollback setup failed');
                        check(ctx.destroyEntity().ok, 'self destroy setup failed');
                        throw Error('rollback structure');
                    }
                }
            };
        "# } else { r#"
            export default {
                onAwake(ctx) { ctx.log.info('awake ' + ctx.getNodeInfo().name); },
                onEnable(ctx) { ctx.log.info('enable ' + ctx.getNodeInfo().name); },
                onStart(ctx) { ctx.log.info('start ' + ctx.getNodeInfo().name); },
                onDisable(ctx) { ctx.log.info('disable ' + ctx.getNodeInfo().name); },
                onDestroy(ctx) {
                    if (ctx.destroyEntity().reason !== 'UnavailableDuringTeardown') throw Error('teardown allowed a structural write');
                    ctx.log.info('destroy ' + ctx.getNodeInfo().name);
                }
            };
        "# };
        Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: executable_js.into(), source_map_v3: None, content_blake3: [1; 32] })
    }
}

fn behavior(path: &str) -> ScriptComponents {
    ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: path.into(), ..Default::default() }], 2)
}

fn prefab_project() -> me_project::StagingDir {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/runtime-prefab-tests");
    std::fs::create_dir_all(&artifacts).unwrap();
    me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap()
}

fn write_drone(project: &Path) {
    let mut source = World::new();
    let root = source.spawn((SceneName("Drone".into()), LocalTransform::IDENTITY)).id();
    save_prefab_subtree(&mut source, root, project, PREFAB).unwrap();
}

fn cache_session(options: ScriptSessionOptions, enabled: bool, value: ScriptFieldValue) -> (App, Entity) {
    let mut options = options.with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Scripts));
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let mut script = behavior("assets/Cache.js");
    script.slots[0].enabled = enabled;
    let name = if matches!(&value, ScriptFieldValue::AssetList(_)) { "prefabs" } else { "prefab" };
    script.slots[0].fields.push(me_script::ScriptFieldEntry { name: name.into(), value });
    let owner = app.world.spawn((SceneName("Probe".into()), LocalTransform::IDENTITY, script)).id();
    begin_play_session(&mut app.world, options).unwrap();
    (app, owner)
}

fn project_prefabs(world: &World) -> &ProjectPrefabs {
    let RuntimePrefabs::Project(assets) = world.resource::<RuntimePrefabs>() else { panic!("expected project Prefabs"); };
    assets
}

fn assert_first_spawn(world: &mut World, owner: Entity, failure: Option<&str>) {
    call_canvas_entity_click(world, owner, 1);
    assert_eq!(world.query::<&crate::PrefabInstanceNode>().iter(world).count(), 0);
    sync_play_session(world);
    let logs = world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    assert!(logs.iter().all(|log| log.fault_kind.is_none()), "{logs:?}");
    assert!(logs.iter().any(|log| log.message == failure.unwrap_or("prefab accepted")), "{logs:?}");
    assert_eq!(world.query::<&crate::PrefabInstanceNode>().iter(world).count(), usize::from(failure.is_none()));
}

#[test]
fn runtime_prefab_warms_only_enabled_typed_fields_and_keeps_templates_lazy() {
    let project = prefab_project();
    write_drone(project.path());
    let asset = |path: &str| ScriptFieldValue::AssetRef { guid: None, path: path.into() };
    let list = || ScriptFieldValue::AssetList(vec![ScriptAssetItem { guid: None, path: String::new() }, ScriptAssetItem { guid: None, path: PREFAB.into() }]);
    for options in [ScriptSessionOptions::editor(project.path(), None), ScriptSessionOptions::player(project.path(), None)] {
        for (enabled, value, warm) in [
            (true, asset(PREFAB), true),
            (true, list(), true),
            (false, list(), false),
            (false, asset(PREFAB), false),
            (true, ScriptFieldValue::Str(PREFAB.into()), false),
            (true, asset("assets/Icon.png"), false),
        ] {
            let (mut app, owner) = cache_session(options.clone(), enabled, value);
            {
                let cache = project_prefabs(&app.world).registry.lock().unwrap();
                assert_eq!(cache.is_some(), warm);
                if let Some(index) = cache.as_ref() {
                    assert!(index.as_ref().unwrap().get(&PrefabSourceRef { guid: None, path: PREFAB.into() }).is_none());
                }
            }
            if warm { assert_first_spawn(&mut app.world, owner, None); }
            end_play_session(&mut app.world);
            assert!(!app.world.contains_resource::<RuntimePrefabs>());
        }
    }
}

#[test]
fn runtime_prefab_first_request_sees_new_assets_and_retries_failed_warmup() {
    for (broken, repair) in [(false, true), (true, true), (true, false)] {
        let project = prefab_project();
        let assets = project.path().join("assets");
        if broken { std::fs::write(&assets, b"not a directory").unwrap(); }
        let options = ScriptSessionOptions::editor(project.path(), None);
        let (mut app, owner) = cache_session(options, true, ScriptFieldValue::AssetRef { guid: None, path: PREFAB.into() });
        assert_eq!(project_prefabs(&app.world).registry.lock().unwrap().is_none(), broken);
        if repair {
            if broken { std::fs::remove_file(assets).unwrap(); }
            write_drone(project.path());
        }
        let reason = (!repair).then(|| PrefabSourceRegistry::scan(project.path()).err().unwrap().to_string());
        assert_first_spawn(&mut app.world, owner, reason.as_deref());
        assert_eq!(project_prefabs(&app.world).registry.lock().unwrap().as_ref().unwrap().is_ok(), repair);
        end_play_session(&mut app.world);
        assert!(!app.world.contains_resource::<RuntimePrefabs>());
    }
}

#[test]
fn runtime_prefab_first_request_sees_a_repaired_sidecar() {
    let project = prefab_project();
    write_drone(project.path());
    let sidecar = me_asset::AssetMeta::sidecar_path(&project.path().join(PREFAB));
    let original = std::fs::read(&sidecar).unwrap();
    std::fs::write(&sidecar, b"invalid metadata").unwrap();
    let options = ScriptSessionOptions::player(project.path(), None);
    let (mut app, owner) = cache_session(options, true, ScriptFieldValue::AssetRef { guid: None, path: PREFAB.into() });
    std::fs::write(sidecar, original).unwrap();
    assert_first_spawn(&mut app.world, owner, None);
    end_play_session(&mut app.world);
}

#[test]
fn runtime_prefab_pool_reuses_one_root_and_destroys_its_children() {
    let project = prefab_project();
    let mut source = World::new();
    let root = source.spawn((SceneName("Drone".into()), LocalTransform::IDENTITY)).id();
    source.spawn((SceneName("Child".into()), LocalTransform::IDENTITY, ParentEntity(root)));
    save_prefab_subtree(&mut source, root, project.path(), PREFAB).unwrap();
    for options in [ScriptSessionOptions::editor(project.path(), None), ScriptSessionOptions::player(project.path(), None)] {
        let mut app = App::new();
        app.add_plugin(ScriptPlugin);
        let owner = app.world.spawn((SceneName("Pool".into()), LocalTransform::IDENTITY, behavior("assets/Pool.js"))).id();
        let mut options = options.with_adapter(SceneScriptHost);
        options.loader = Some(Arc::new(Scripts));
        begin_play_session(&mut app.world, options).unwrap();
        for step in 1..=4 {
            call_canvas_entity_click(&mut app.world, owner, step);
            sync_play_session(&mut app.world);
            let logs = app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
            let names = app.world.query::<&SceneName>().iter(&app.world).filter(|name| name.0 == "Drone" || name.0 == "Child").count();
            assert_eq!(names, if step == 4 { 0 } else { 2 }, "step {step}: {logs:?}");
            if step == 4 { assert!(logs.iter().any(|log| log.message == "pool drained"), "{logs:?}"); }
        }
        end_play_session(&mut app.world);
    }
}

#[test]
fn runtime_prefab_script_commands_cover_lifecycle_and_rollback() {
    let project = prefab_project();
    let mut source = World::new();
    let root = source.spawn((SceneName("Drone".into()), LocalTransform::IDENTITY, behavior("assets/Drone.js"))).id();
    source.spawn((SceneName("Child".into()), LocalTransform::IDENTITY, ParentEntity(root), behavior("assets/Drone.js")));
    save_prefab_subtree(&mut source, root, project.path(), PREFAB).unwrap();

    for options in [ScriptSessionOptions::editor(project.path(), None), ScriptSessionOptions::player(project.path(), None)] {
        let mut app = App::new();
        app.add_plugin(ScriptPlugin);
        let spawner = app.world.spawn((SceneName("Spawner".into()), LocalTransform::IDENTITY, behavior("assets/Spawner.js"))).id();
        let mut options = options.with_adapter(SceneScriptHost);
        options.loader = Some(Arc::new(Scripts));
        begin_play_session(&mut app.world, options).unwrap();
        call_canvas_entity_click(&mut app.world, spawner, 1);
        assert_eq!(app.world.query::<&crate::PrefabInstanceNode>().iter(&app.world).count(), 0);
        sync_play_session(&mut app.world);
        let root = app.world.query::<(Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "Drone").unwrap().0;
        let child = app.world.query::<(Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "Child").unwrap().0;
        assert_eq!(app.world.get::<ParentEntity>(root).unwrap().0, spawner);
        assert_eq!(app.world.get::<ParentEntity>(child).unwrap().0, root);
        assert_eq!(app.world.get::<LocalTransform>(root).unwrap().translation, [4.0, 5.0, 6.0]);
        app.tick(0.02);
        call_canvas_entity_click(&mut app.world, spawner, 2);
        assert!(app.world.get_entity(root).is_ok());
        sync_play_session(&mut app.world);
        assert!(app.world.get_entity(root).is_err());
        assert!(app.world.get_entity(child).is_err());
        call_canvas_entity_click(&mut app.world, spawner, 3);
        let logs = app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
        let messages: Vec<_> = logs.iter().map(|log| log.message.as_str()).collect();
        for event in ["awake Drone", "awake Child", "enable Drone", "enable Child", "start Drone", "start Child", "stale handles rejected"] {
            assert_eq!(messages.iter().filter(|&&message| message == event).count(), 1, "{messages:?}");
        }
        assert_eq!(&messages[messages.len() - 5..messages.len() - 1], ["disable Child", "destroy Child", "disable Drone", "destroy Drone"]);
        call_canvas_entity_click(&mut app.world, spawner, 4);
        sync_play_session(&mut app.world);
        assert!(app.world.get_entity(spawner).is_ok());
        assert_eq!(app.world.query::<&crate::PrefabInstanceNode>().iter(&app.world).count(), 0);
        let logs = app.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
        assert!(logs.iter().any(|log| log.message.contains("rollback structure")), "{logs:?}");
        end_play_session(&mut app.world);
    }
}
