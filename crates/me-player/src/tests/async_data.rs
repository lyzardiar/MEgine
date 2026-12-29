use crate::{begin_player_session, end_player_session, load_app};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::{LocalTransform, World};
use me_project::{Project, ProjectManifest, ProjectSceneEntry};
use me_scene::SceneName;
use me_script::{SceneSwitchQueue, SceneSwitchTarget, ScriptAssetSources, ScriptComponents, ScriptHost, ScriptSessionOptions, ScriptSlot};
use std::{fs, path::Path, time::{Duration, Instant}};

const JSON: &str = "assets/Data/settings.json";
const MALFORMED: &str = "assets/Data/malformed.json";
const TEXT: &str = "assets/Data/message.txt";
const UNLISTED: &str = "assets/Data/unlisted.txt";

fn write_scene(root: &Path, name: &str, source: &str) -> ProjectSceneEntry {
    let script = format!("assets/{name}.js");
    fs::write(root.join(&script), source).unwrap();
    let script_meta = AssetMeta::for_path(&script, ImporterKind::Script);
    script_meta.write(&root.join(&script)).unwrap();

    let mut world = World::new();
    world.spawn((SceneName(name.into()), LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![ScriptSlot {
        slot_id: 1, script_path: script, script_guid: Some(script_meta.guid), ..Default::default()
    }], 2)));
    let path = format!("assets/scenes/{name}.mscene.bin");
    me_scene::save_scene_bin(&root.join(&path), &me_scene::capture_scene_document(&mut world, name)).unwrap();
    let meta = AssetMeta::for_path(&path, ImporterKind::Scene);
    meta.write(&root.join(&path)).unwrap();
    ProjectSceneEntry { guid: meta.guid, path, enabled: true }
}

fn drain(app: &mut App) -> Vec<String> {
    app.world.non_send_mut::<ScriptHost>().drain_logs().into_iter().map(|log| log.message).collect()
}

fn expect_callbacks(app: &mut App, expected: &[&str]) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut messages = drain(app);
    while messages.len() < expected.len() {
        assert!(Instant::now() < deadline, "expected {expected:?}, received {messages:?}");
        app.tick_fixed_once();
        messages.extend(drain(app));
        if messages.len() < expected.len() { std::thread::sleep(Duration::from_millis(2)); }
    }
    messages.sort_unstable();
    assert_eq!(messages.iter().map(String::as_str).collect::<Vec<_>>().as_slice(), expected);
}

#[test]
fn desktop_player_reads_project_data_across_single_scene_switch() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path();
    fs::create_dir_all(root.join("assets/Data")).unwrap();
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    fs::write(root.join(JSON), r#"{"title":"Player 配置"}"#).unwrap();
    let json_meta = AssetMeta::for_path(JSON, ImporterKind::Raw);
    json_meta.write(&root.join(JSON)).unwrap();
    fs::write(root.join(TEXT), "initial text").unwrap();
    AssetMeta::for_path(TEXT, ImporterKind::Raw).write(&root.join(TEXT)).unwrap();
    fs::write(root.join(UNLISTED), "must not be delivered").unwrap();
    fs::write(root.join(MALFORMED), "{").unwrap();
    AssetMeta::for_path(MALFORMED, ImporterKind::Raw).write(&root.join(MALFORMED)).unwrap();

    let first = write_scene(root, "First", &r#"
        export default {
            onAwake(ctx) {
                ctx.assets.readJson("$JSON_GUID", {
                    onSuccess(value, fresh) {
                        if (fresh === ctx) throw Error("stale context");
                        fresh.log.info("json:" + value.title);
                    },
                    onComplete(fresh) { fresh.log.info("json:complete"); },
                    onError(error, fresh) { fresh.log.info("json-error:" + error.code); },
                });
                ctx.assets.readText("assets/Data/message.txt", {
                    onSuccess(value, fresh) { fresh.log.info("text:" + value); },
                    onError(error, fresh) { fresh.log.info("text-error:" + error.code); },
                });
                ctx.assets.readText("assets/Data/unlisted.txt", {
                    onSuccess(value, fresh) { fresh.log.info("unexpected:" + value); },
                    onError(error, fresh) { fresh.log.info("unlisted:" + error.code); },
                });
                ctx.assets.readJson("assets/Data/malformed.json", {
                    onSuccess(value, fresh) { fresh.log.info("unexpected:" + JSON.stringify(value)); },
                    onError(error, fresh) { fresh.log.info("bad-at-start:" + error.code); },
                });
                ctx.log.info("issued");
            },
        };
    "#.replace("$JSON_GUID", &json_meta.guid.to_string()));
    let second = write_scene(root, "Second", r#"
        export default {
            onAwake(ctx) {
                ctx.assets.readJson("assets/Data/settings.json", {
                    onSuccess(value, fresh) { fresh.log.info("unexpected:" + JSON.stringify(value)); },
                    onError(error, fresh) { fresh.log.info("bad:" + error.code); },
                    onComplete(fresh) { fresh.log.info("bad:complete"); },
                });
                ctx.assets.readText("assets/Data/message.txt", {
                    onSuccess(value, fresh) { fresh.log.info("second:" + value); },
                    onError(error, fresh) { fresh.log.info("second-error:" + error.code); },
                });
                ctx.assets.readText("assets/Data/unlisted.txt", {
                    onSuccess(value, fresh) { fresh.log.info("unexpected:" + value); },
                    onError(error, fresh) { fresh.log.info("late-sidecar:" + error.code); },
                });
            },
        };
    "#);
    let manifest = ProjectManifest {
        schema_version: me_project::SCHEMA_VERSION, name: "Player Data Test".into(), engine_version: me_project::ENGINE_VERSION.into(),
        engine_build: None, template: None, startup_scene: first.path.clone(), script_entry: String::new(),
        scenes: Some(vec![first.clone(), second.clone()]),
    };
    me_project::atomic_ron(&root.join(me_project::PROJECT_FILE), &manifest, true).unwrap();
    let project = Project::open(root).unwrap();
    let mut app = load_app(&project.root, Some(Path::new(&first.path)), true).unwrap();
    let scripts = ScriptSessionOptions::player(&project.root, None).with_adapter(me_scene::SceneScriptHost);
    me_scene::scene_switch::begin(&mut app.world, project.scene_list().unwrap().catalog, &first.path, scripts, 0);
    begin_player_session(&mut app, &project.root, None).unwrap();

    assert_eq!(drain(&mut app), ["issued"]);
    expect_callbacks(&mut app, &["bad-at-start:invalidJson", "json:Player 配置", "json:complete", "text:initial text", "unlisted:unregistered"]);

    // Change registered content and add a sidecar after the session has registered its sources.
    fs::write(root.join(JSON), "{").unwrap();
    fs::write(root.join(TEXT), "updated text").unwrap();
    AssetMeta::for_path(UNLISTED, ImporterKind::Raw).write(&root.join(UNLISTED)).unwrap();
    assert!(app.world.resource_mut::<SceneSwitchQueue>().request(SceneSwitchTarget::Index(1)));
    app.tick_fixed_once();

    let queue = app.world.resource::<SceneSwitchQueue>();
    assert!(queue.last_error.is_none(), "Single failed: {:?}", queue.last_error);
    assert_eq!(queue.current.path, second.path);
    expect_callbacks(&mut app, &["bad:complete", "bad:invalidJson", "late-sidecar:unregistered", "second:updated text"]);

    end_player_session(&mut app);
    assert!(!app.world.contains_resource::<ScriptAssetSources>());
}
