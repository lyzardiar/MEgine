//! Headless `me-player` verification for async asset preloading and async scene loading.

use me_asset::{AssetMeta, ImporterKind};
use me_base::Vec3;
use me_ecs::{LocalTransform, World};
use me_project::{PROJECT_FILE, Project, ProjectManifest, ProjectSceneEntry};
use me_scene::{SceneName, capture_scene_snapshot, save_scene_ron};
use me_script::{SceneSwitchQueue, ScriptComponents, ScriptHost, ScriptLog, ScriptSlot};
use std::fs;
use std::path::Path;

const OUTPOST: &str = "assets/scenes/Outpost.mscene.ron";
const SANCTUM: &str = "assets/scenes/Sanctum.mscene.ron";
const PROBE_SCRIPT: &str = "scripts/async_probe.js";

pub(crate) fn run(output: &Path) -> me_scene::scene_switch::verify::Result {
    fs::create_dir_all(output)?;
    let sandbox = me_project::StagingDir::new(output)?;
    let root = sandbox.path();
    fs::create_dir_all(root.join("assets/scenes"))?;
    fs::create_dir_all(root.join("assets/Data"))?;
    fs::create_dir_all(root.join("assets/textures"))?;
    fs::create_dir_all(root.join("scripts"))?;

    let data_path = "assets/Data/config.json";
    let data_abs = root.join(data_path);
    fs::write(&data_abs, r#"{"difficulty":"hard","waves":4}"#)?;
    AssetMeta::for_path(data_path, ImporterKind::Raw).write(&data_abs)?;

    let tex_path = "assets/textures/emblem.png";
    let tex_abs = root.join(tex_path);
    image::RgbaImage::from_pixel(8, 8, image::Rgba([32, 160, 240, 255])).save(&tex_abs)?;
    AssetMeta::for_path(tex_path, ImporterKind::Sprite).write(&tex_abs)?;

    let script_abs = root.join(PROBE_SCRIPT);
    fs::write(
        &script_abs,
        r#"
function checkProgress(name, samples) {
    if (samples[samples.length - 1] !== 1 || samples.some((p, i) => !Number.isFinite(p) || p < 0 || p > 1 || (i > 0 && p < samples[i - 1]))) {
        throw new Error(name + " progress before completion: " + JSON.stringify(samples));
    }
}

export default {
    preloadProgress: [],
    sceneProgress: [],
    onStart(ctx) {
        const self = this;
        const preload = ctx.assets.preload(
            ["assets/Data/config.json", "assets/textures/emblem.png"],
            {
                onProgress(p) { self.preloadProgress.push(p); },
                onError(err) { throw new Error("preload failed: " + JSON.stringify(err)); },
            }
        );
        preload.promise.then((res) => {
            if (!res.ok || res.loaded !== 2 || res.failed !== 0) {
                throw new Error("unexpected preload result: " + JSON.stringify(res));
            }
            checkProgress("preload", self.preloadProgress);
            me.log.info("ASYNC_PRELOAD_OK:" + JSON.stringify(self.preloadProgress));
            const canceled = me.scene.loadAsync("Sanctum", {
                onError(err, c) {
                    if (err.code !== "canceled") throw new Error("expected canceled, got " + JSON.stringify(err));
                    c.log.info("ASYNC_CANCEL_OK");
                },
            });
            if (!canceled.cancel()) throw new Error("cancel returned false");
            const broken = me.scene.loadAsync("Broken", {
                onError(err, c) {
                    if (err.code !== "SceneCorruptOrUnsupported") {
                        throw new Error("expected SceneCorruptOrUnsupported, got " + JSON.stringify(err));
                    }
                    c.log.info("ASYNC_BROKEN_OK");
                    const load = c.scene.loadAsync("Sanctum", {
                        onProgress(p) { self.sceneProgress.push(p); },
                        onComplete(scene, doneCtx) {
                            if (scene.name !== "Sanctum" || doneCtx.scene.current()?.name !== "Outpost") throw new Error("wrong scene: " + scene.name);
                            checkProgress("scene", self.sceneProgress);
                            doneCtx.log.info("ASYNC_SCENE_COMPLETE:" + JSON.stringify(self.sceneProgress));
                        },
                        onError(e) { throw new Error("sanctum load failed: " + JSON.stringify(e)); },
                    });
                    load.promise.then((scene) => {
                        if (me.scene.current()?.name !== "Outpost") throw new Error("late scene promise");
                        me.log.info("ASYNC_SCENE_PROMISE:" + scene.name);
                    }).catch(err => me.log.error("scene promise: " + String(err)));
                },
            });
            void broken;
        }).catch(err => me.log.error("preload promise: " + String(err)));
    },
};
"#,
    )?;
    AssetMeta::for_path(PROBE_SCRIPT, ImporterKind::Script).write(&script_abs)?;

    let mut entries = Vec::new();
    for (name, path, color) in [
        ("Outpost", OUTPOST, [0.1, 0.2, 0.3, 1.0]),
        ("Sanctum", SANCTUM, [0.3, 0.1, 0.2, 1.0]),
        ("Broken", "assets/scenes/Broken.mscene.ron", [0.0, 0.0, 0.0, 1.0]),
    ] {
        let abs = root.join(path);
        let meta = AssetMeta::for_path(path, ImporterKind::Scene);
        meta.write(&abs)?;
        if name == "Broken" {
            fs::write(&abs, "not valid ron")?;
        } else {
            let mut world = World::new();
            let actor = world.spawn((SceneName(name.into()), LocalTransform::IDENTITY)).id();
            if name == "Outpost" {
                world.entity_mut(actor).insert(ScriptComponents::from_slots(
                    vec![ScriptSlot { slot_id: 1, script_path: PROBE_SCRIPT.into(), ..Default::default() }],
                    2,
                ));
            }
            world.spawn((
                SceneName("Camera".into()),
                LocalTransform::from_translation(Vec3::new(0.0, 0.0, 10.0)),
                me_render::Camera3D {
                    projection: me_render::CameraProjection::Orthographic,
                    clear_flags: me_render::CameraClearFlags::SolidColor,
                    clear_color: color,
                    ..Default::default()
                },
            ));
            save_scene_ron(&abs, &capture_scene_snapshot(&mut world, name))?;
        }
        entries.push(ProjectSceneEntry { guid: meta.guid, path: path.into(), enabled: true });
    }

    let manifest = ProjectManifest {
        schema_version: me_project::SCHEMA_VERSION,
        name: "Async Load Verification".into(),
        engine_version: me_project::ENGINE_VERSION.into(),
        engine_build: None,
        template: None,
        startup_scene: OUTPOST.into(),
        script_entry: String::new(),
        scenes: Some(entries),
    };
    me_project::atomic_ron(&root.join(PROJECT_FILE), &manifest, true)?;

    let project = Project::open(&root)?;
    let scene = project.scene(None, me_project::Role::Player, true)?;
    let mut app = crate::load_app(&project.root, Some(&scene.absolute), true)?;
    let scripts = me_script::ScriptSessionOptions::player(&project.root, None).with_adapter(me_scene::SceneScriptHost);
    me_scene::scene_switch::begin(&mut app.world, project.scene_list()?.catalog, OUTPOST, scripts, 0);
    crate::begin_player_session(&mut app, &project.root, None)?;

    let mut logs: Vec<ScriptLog> = Vec::new();
    let mut reached_sanctum = false;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        app.tick_fixed_once();
        if let Some(mut host) = app.world.get_non_send_mut::<ScriptHost>() {
            logs.extend(host.drain_logs());
        }
        if app.world.resource::<SceneSwitchQueue>().current.name == "Sanctum" {
            reached_sanctum = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    crate::end_player_session(&mut app);

    let messages: Vec<String> = logs.iter().map(|l| l.message.clone()).collect();
    let errors: Vec<_> = logs
        .iter()
        .filter(|l| matches!(l.level, me_script::ScriptLogLevel::Error))
        .map(|l| l.message.clone())
        .collect();
    let has = |prefix: &str| messages.iter().any(|m| m.starts_with(prefix));

    let report = serde_json::json!({
        "reachedSanctum": reached_sanctum,
        "preloadOk": has("ASYNC_PRELOAD_OK:"),
        "cancelOk": has("ASYNC_CANCEL_OK"),
        "brokenOk": has("ASYNC_BROKEN_OK"),
        "sceneComplete": has("ASYNC_SCENE_COMPLETE:"),
        "scenePromise": has("ASYNC_SCENE_PROMISE:Sanctum"),
        "errors": errors,
        "messages": messages,
    });
    fs::write(output.join("report.json"), serde_json::to_string_pretty(&report)?)?;

    if !errors.is_empty() {
        return Err(format!("async load verification script errors: {errors:?}").into());
    }
    for (flag, label) in [
        (has("ASYNC_PRELOAD_OK:"), "preload"),
        (has("ASYNC_CANCEL_OK"), "cancel"),
        (has("ASYNC_BROKEN_OK"), "broken"),
        (has("ASYNC_SCENE_COMPLETE:"), "scene complete"),
        (has("ASYNC_SCENE_PROMISE:Sanctum"), "scene promise"),
        (reached_sanctum, "reached Sanctum"),
    ] {
        if !flag {
            return Err(format!("async load verification missing {label}: {messages:?}").into());
        }
    }
    println!("Player async load checks passed");
    Ok(())
}
