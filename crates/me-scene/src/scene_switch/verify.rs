#[path = "verify_render.rs"]
pub mod render;

use crate::{ButtonClickBinding, CanvasScaler, RectTransform, SceneName, UiButton, UiCanvas, UiImage, UiText, capture_scene_snapshot, save_scene_ron};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, ParentEntity, World};
use me_project::{PROJECT_FILE, Project, ProjectManifest, ProjectSceneEntry, SceneAddress};
use me_script::{SceneSwitchQueue, ScriptComponents, ScriptHost, ScriptSlot};
use std::{fs, path::{Path, PathBuf}};

pub const OUTPOST: &str = "assets/scenes/Outpost.mscene.ron";
const SCRIPT: &str = "scripts/single.js";
const PORTAL: &str = "scripts/scene_portal.js";
const BADGES: [(&str, [u8; 4]); 2] = [
    ("assets/textures/outpost_emblem.png", [36, 127, 255, 255]),
    ("assets/textures/sanctum_crest.png", [233, 41, 85, 255]),
];
const DESTROYED: &str = "scene-list probe onDestroy: Outpost";

pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn prepare(output: &Path) -> Result<PathBuf> {
    let root = output.join("sandbox");
    fs::create_dir_all(root.join("assets/scenes"))?;
    fs::create_dir_all(root.join("assets/textures"))?;
    fs::create_dir_all(root.join("scripts"))?;
    for (path, color) in BADGES {
        let absolute = root.join(path);
        image::RgbaImage::from_pixel(16, 16, image::Rgba(color)).save(&absolute)?;
        AssetMeta::for_path(path, ImporterKind::Sprite).write(&absolute)?;
    }
    fs::write(root.join(PORTAL), format!(r#"export default {{ onDestroy(ctx) {{ ctx.log.info({DESTROYED:?}); }} }};"#))?;
    AssetMeta::for_path(PORTAL, ImporterKind::Script).write(&root.join(PORTAL))?;
    let mut entries = Vec::new();
    for (name, enabled, color) in [
        ("Outpost", true, [0.06, 0.12, 0.24, 1.0]),
        ("DraftSandbox", false, [0.12, 0.12, 0.12, 1.0]),
        ("Sanctum", true, [0.26, 0.08, 0.14, 1.0]),
        ("Broken", true, [0.0, 0.0, 0.0, 1.0]),
    ] {
        let path = format!("assets/scenes/{name}.mscene.ron");
        let absolute = root.join(&path);
        let meta = AssetMeta::for_path(&path, ImporterKind::Scene);
        meta.write(&absolute)?;
        if name == "Broken" { fs::write(&absolute, "invalid scene RON")?; } else {
            let mut world = World::new();
            let portal = world.spawn((SceneName(name.into()), LocalTransform::IDENTITY)).id();
            if name == "Outpost" {
                world.entity_mut(portal).insert(ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: PORTAL.into(), ..Default::default() }], 2));
            }
            world.spawn((SceneName("Camera".into()), LocalTransform::from_translation(Vec3::new(0.0, 0.0, 10.0)),
                me_render::Camera3D { projection: me_render::CameraProjection::Orthographic, clear_flags: me_render::CameraClearFlags::SolidColor, clear_color: color, ..Default::default() }));
            if matches!(name, "Outpost" | "Sanctum") { spawn_canvas(&mut world, name == "Outpost"); }
            save_scene_ron(&absolute, &capture_scene_snapshot(&mut world, name))?;
        }
        entries.push(ProjectSceneEntry { guid: meta.guid, path, enabled });
    }
    fs::write(root.join(SCRIPT), r#"
let count = 0;
globalThis.probeIncrement = () => {
    me.setPosition(me.findEntityByName("Outpost"), [++count, 0, 0]);
    me.setText(me.findEntityByName("Clicks"), `Clicks: ${count}`);
};
let expected;
globalThis.probeMissing = () => { expected = "SceneNotFound"; me.scene.load("Unknown"); };
globalThis.probeDisabled = () => { expected = "SceneDisabled"; me.scene.load("DraftSandbox"); };
globalThis.probeBroken = () => { expected = "SceneCorruptOrUnsupported"; me.scene.load("Broken"); };
globalThis.probeDiagnostic = () => {
    if (me.scene.lastError()?.code !== expected || me.scene.current()?.name !== "Outpost") throw new Error("scene API diagnostics");
};
globalThis.probeRollback = () => { me.scene.loadByIndex(1); throw new Error("rollback probe"); };
globalThis.probeNext = () => { me.scene.load("Unknown"); me.scene.loadByIndex(1); };
globalThis.probeBack = () => me.scene.load("assets/scenes/Outpost");
"#)?;
    let manifest = ProjectManifest { schema_version: me_project::SCHEMA_VERSION, name: "Single regression".into(),
        engine_version: me_project::ENGINE_VERSION.into(), engine_build: None, template: None,
        startup_scene: "assets/scenes/Sanctum.mscene.ron".into(), script_entry: SCRIPT.into(), scenes: Some(entries) };
    me_project::atomic_ron(&root.join(PROJECT_FILE), &manifest, true)?;
    Ok(root)
}

fn spawn_canvas(world: &mut World, outpost: bool) {
    let canvas = world.spawn((SceneName("Portal Canvas".into()), UiCanvas::default(), CanvasScaler { reference_resolution: [320.0, 180.0], ..Default::default() })).id();
    let (path, _) = BADGES[usize::from(!outpost)];
    world.spawn((SceneName("Emblem".into()), ParentEntity(canvas), RectTransform { size_delta: [32.0; 2], ..Default::default() },
        UiImage { sprite_path: path.into(), sprite_guid: Some(AssetMeta::for_path(path, ImporterKind::Sprite).guid), raycast_target: false, ..Default::default() }));
    world.spawn((SceneName("Clicks".into()), ParentEntity(canvas), RectTransform { anchored_position: [0.0, 55.0], size_delta: [110.0, 26.0], ..Default::default() },
        UiText { text: "Clicks: 0".into(), font_size: 16.0, ..Default::default() }));
    let buttons: &[(f32, &str, &str)] = if outpost {
        &[(60.0, "Increment", "probeIncrement"), (130.0, "Missing", "probeMissing"), (200.0, "Disabled", "probeDisabled"), (270.0, "Sanctum", "probeNext"), (60.0, "Broken", "probeBroken")]
    } else { &[(160.0, "Outpost", "probeBack")] };
    for &(x, title, callback) in buttons {
        let y = if title == "Broken" { -77.0 } else { -50.0 };
        world.spawn((SceneName(format!("Button {title}")), ParentEntity(canvas), RectTransform { anchored_position: [x - 160.0, y], size_delta: [62.0, 25.0], ..Default::default() },
            UiButton { on_click: ButtonClickBinding::ScriptCallback { fn_name: callback.into() }, ..Default::default() },
            UiImage { color: [0.22, 0.27, 0.36, 1.0], ..Default::default() },
            UiText { text: title.into(), font_size: 12.0, raycast_target: false, ..Default::default() }));
    }
}

pub fn check_legacy(output: &Path, project: &Project, role: me_project::Role, mut launch: impl FnMut(&Project, &Path) -> Result) -> Result {
    let root = output.join("legacy");
    fs::create_dir_all(root.join("scenes"))?;
    fs::create_dir_all(root.join("scripts"))?;
    fs::copy(project.root.join(OUTPOST), root.join("scenes/Outpost.mscene.ron"))?;
    fs::copy(project.root.join(SCRIPT), root.join(SCRIPT))?;
    let (badge, _) = BADGES[0];
    let flat_badge = root.join(badge.trim_start_matches("assets/"));
    fs::create_dir_all(flat_badge.parent().unwrap())?;
    fs::copy(project.root.join(badge), &flat_badge)?;
    fs::copy(AssetMeta::sidecar_path(&project.root.join(badge)), AssetMeta::sidecar_path(&flat_badge))?;
    fs::copy(project.root.join(PORTAL), root.join(PORTAL))?;
    fs::copy(AssetMeta::sidecar_path(&project.root.join(PORTAL)), AssetMeta::sidecar_path(&root.join(PORTAL)))?;
    let mut manifest = project.manifest.clone();
    manifest.scenes = None;
    manifest.startup_scene = OUTPOST.into();
    let path = root.join(PROJECT_FILE);
    me_project::atomic_ron(&path, &manifest, true)?;
    let contents = fs::read(&path)?;
    let legacy = Project::open(&root)?;
    let scene = legacy.scene(None, role, true)?;
    check(scene.flat_fallback, "legacy startup did not use the flat layout")?;
    let list = legacy.scene_list()?;
    check(list.catalog.startup()?.guid == legacy.scene_list()?.catalog.startup()?.guid, "legacy GUID changed")?;
    check(list.warnings.iter().any(|error| error.code == "SceneMetaMissing"), "legacy SceneMetaMissing warning absent")?;
    launch(&legacy, &scene.absolute)?;
    check(fs::read(path)? == contents, "legacy launch changed meproject.ron")
}

pub fn run(app: &mut App, project: &Project, output: &Path, mut advance: impl FnMut(&mut App), mut click: impl FnMut(&mut World, [f32; 2], &str) -> std::result::Result<(), String>) -> Result {
    let current = |app: &App| app.world.resource::<SceneSwitchQueue>().current.clone();
    let locate = |app: &mut App, name: &str| -> Result<Entity> {
        app.world.query::<(Entity, &SceneName)>().iter(&app.world).find(|(_, entry)| entry.0 == name)
            .map(|(entity, _)| entity).ok_or_else(|| format!("missing {name} entity").into())
    };
    let invoke = |app: &mut App, entity, function| me_script::call_canvas_global_callback(&mut app.world, entity, function, 1);
    let destroy_count = |app: &mut App| app.world.non_send_mut::<ScriptHost>().drain_logs().iter().filter(|log| log.message == DESTROYED).count();
    let outpost = locate(app, "Outpost")?;
    click(&mut app.world, [60.0, 140.0], "Increment")?;
    for (point, button, code) in [([130.0, 140.0], "Missing", "SceneNotFound"), ([200.0, 140.0], "Disabled", "SceneDisabled"), ([60.0, 167.0], "Broken", "SceneCorruptOrUnsupported")] {
        click(&mut app.world, point, button)?;
        advance(app);
        let queue = app.world.resource::<SceneSwitchQueue>();
        check(queue.current.path == OUTPOST && queue.last_error.as_ref().is_some_and(|error| error.code == code), code)?;
        check(locate(app, "Outpost")? == outpost, "failure replaced the live entity")?;
        check(destroy_count(app) == 0, "failure invoked onDestroy")?;
        invoke(app, outpost, "probeDiagnostic")?;
    }
    let _ = invoke(app, outpost, "probeRollback");
    advance(app);
    check(locate(app, "Outpost")? == outpost, "throwing callback committed its request")?;
    click(&mut app.world, [60.0, 140.0], "Increment")?;
    check(app.world.get::<LocalTransform>(outpost).unwrap().translation[0] == 2.0, "failure reset the script instance")?;
    let counter = locate(app, "Clicks")?;
    check(app.world.get::<UiText>(counter).is_some_and(|text| text.text == "Clicks: 2"), "failure reset the Canvas text")?;
    let authored_count = crate::load_scene_ron(&project.root.join(OUTPOST))?.entities.len();
    click(&mut app.world, [270.0, 140.0], "Sanctum")?;
    check(current(app).path == OUTPOST, "scene switch occurred inside the callback")?;
    advance(app);
    check(current(app).build_index == Some(1), "index 1 did not activate")?;
    locate(app, "Sanctum")?;
    check(destroy_count(app) == 1, "successful Single did not invoke onDestroy exactly once")?;
    click(&mut app.world, [160.0, 140.0], "Outpost")?;
    advance(app);
    check(current(app).path == OUTPOST, "relative path did not return to Outpost")?;
    let reloaded = locate(app, "Outpost")?;
    let counter = locate(app, "Clicks")?;
    check(app.world.get::<UiText>(counter).is_some_and(|text| text.text == "Clicks: 0"), "return did not reset the Canvas text")?;
    check(app.world.query::<&SceneName>().iter(&app.world).count() == authored_count, "round trip changed scene entity count")?;
    click(&mut app.world, [60.0, 140.0], "Increment")?;
    check(app.world.get::<LocalTransform>(reloaded).unwrap().translation[0] == 1.0, "successful Single did not restart script state")?;
    let catalog = project.scene_list()?.catalog;
    let guid = catalog.resolve(&SceneAddress::PathOrName("Sanctum".into()))?.guid;
    app.world.resource_mut::<SceneSwitchQueue>().load_by_guid(guid);
    advance(app);
    check(current(app).name == "Sanctum", "host GUID did not activate Sanctum")?;
    fs::write(output.join("single-checks.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "failure_codes": ["SceneNotFound", "SceneDisabled", "SceneCorruptOrUnsupported"],
        "failure_on_destroy_calls": 0, "successful_outpost_on_destroy_calls": 1,
        "clicks_after_failures": 2, "clicks_after_return": 0, "round_trip_entities": authored_count,
        "index_forward_path_return_guid_forward": true
    }))?)?;
    Ok(())
}

pub fn check(condition: bool, detail: &str) -> Result {
    if condition { Ok(()) } else { Err(detail.to_owned().into()) }
}
