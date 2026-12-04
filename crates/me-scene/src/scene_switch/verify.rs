use crate::{SceneName, capture_scene_snapshot, save_scene_ron};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform};
use me_project::{PROJECT_FILE, Project, ProjectManifest, ProjectSceneEntry, SceneAddress};
use me_script::SceneSwitchQueue;
use std::{fs, path::{Path, PathBuf}};

pub const OUTPOST: &str = "assets/scenes/Outpost.mscene.ron";
const SCRIPT: &str = "scripts/single.js";

pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn prepare(output: &Path) -> Result<PathBuf> {
    let root = output.join("sandbox");
    fs::create_dir_all(root.join("assets/scenes"))?;
    fs::create_dir_all(root.join("scripts"))?;
    let mut entries = Vec::new();
    for (name, enabled, color) in [
        ("Outpost", true, [0.02, 0.08, 0.24, 1.0]),
        ("DraftSandbox", false, [0.12, 0.12, 0.12, 1.0]),
        ("Sanctum", true, [0.28, 0.02, 0.06, 1.0]),
        ("Broken", true, [0.0, 0.0, 0.0, 1.0]),
    ] {
        let path = format!("assets/scenes/{name}.mscene.ron");
        let absolute = root.join(&path);
        let meta = AssetMeta::for_path(&path, ImporterKind::Scene);
        meta.write(&absolute)?;
        if name == "Broken" { fs::write(&absolute, "invalid scene RON")?; } else {
            let mut world = me_ecs::World::new();
            world.spawn((SceneName(name.into()), LocalTransform::IDENTITY));
            world.spawn((SceneName("Camera".into()), LocalTransform::from_translation(Vec3::new(0.0, 0.0, 10.0)),
                me_render::Camera3D { projection: me_render::CameraProjection::Orthographic, clear_flags: me_render::CameraClearFlags::SolidColor, clear_color: color, ..Default::default() }));
            save_scene_ron(&absolute, &capture_scene_snapshot(&mut world, name))?;
        }
        entries.push(ProjectSceneEntry { guid: meta.guid, path, enabled });
    }
    fs::write(root.join(SCRIPT), r#"
let count = 0;
globalThis.probeIncrement = () => {
    me.setPosition(me.findEntityByName("Outpost"), [++count, 0, 0]);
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

pub fn check_legacy(output: &Path, project: &Project, role: me_project::Role, mut launch: impl FnMut(&Project, &Path) -> Result) -> Result {
    let root = output.join("legacy");
    fs::create_dir_all(root.join("scenes"))?;
    fs::create_dir_all(root.join("scripts"))?;
    fs::copy(project.root.join(OUTPOST), root.join("scenes/Outpost.mscene.ron"))?;
    fs::copy(project.root.join(SCRIPT), root.join(SCRIPT))?;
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

pub fn run(app: &mut App, project: &Project, mut advance: impl FnMut(&mut App)) -> Result {
    let current = |app: &App| app.world.resource::<SceneSwitchQueue>().current.clone();
    let locate = |app: &mut App, name: &str| -> Result<Entity> {
        app.world.query::<(Entity, &SceneName)>().iter(&app.world).find(|(_, entry)| entry.0 == name)
            .map(|(entity, _)| entity).ok_or_else(|| format!("missing {name} entity").into())
    };
    let invoke = |app: &mut App, entity, function| me_script::call_canvas_global_callback(&mut app.world, entity, function, 1);
    let outpost = locate(app, "Outpost")?;
    invoke(app, outpost, "probeIncrement")?;
    for (function, code) in [("probeMissing", "SceneNotFound"), ("probeDisabled", "SceneDisabled"), ("probeBroken", "SceneCorruptOrUnsupported")] {
        invoke(app, outpost, function)?;
        advance(app);
        let queue = app.world.resource::<SceneSwitchQueue>();
        check(queue.current.path == OUTPOST && queue.last_error.as_ref().is_some_and(|error| error.code == code), function)?;
        check(locate(app, "Outpost")? == outpost, "failure replaced the live entity")?;
        invoke(app, outpost, "probeDiagnostic")?;
    }
    let _ = invoke(app, outpost, "probeRollback");
    advance(app);
    check(locate(app, "Outpost")? == outpost, "throwing callback committed its request")?;
    invoke(app, outpost, "probeIncrement")?;
    check(app.world.get::<LocalTransform>(outpost).unwrap().translation[0] == 2.0, "failure reset the script instance")?;
    invoke(app, outpost, "probeNext")?;
    check(current(app).path == OUTPOST, "scene switch occurred inside the callback")?;
    advance(app);
    check(current(app).build_index == Some(1), "index 1 did not activate")?;
    let sanctum = locate(app, "Sanctum")?;
    invoke(app, sanctum, "probeBack")?;
    advance(app);
    check(current(app).path == OUTPOST, "relative path did not return to Outpost")?;
    let reloaded = locate(app, "Outpost")?;
    invoke(app, reloaded, "probeIncrement")?;
    check(app.world.get::<LocalTransform>(reloaded).unwrap().translation[0] == 1.0, "successful Single did not restart script state")?;
    let catalog = project.scene_list()?.catalog;
    let guid = catalog.resolve(&SceneAddress::PathOrName("Sanctum".into()))?.guid;
    app.world.resource_mut::<SceneSwitchQueue>().load_by_guid(guid);
    advance(app);
    check(current(app).name == "Sanctum", "host GUID did not activate Sanctum")
}

pub fn check(condition: bool, detail: &str) -> Result {
    if condition { Ok(()) } else { Err(detail.to_owned().into()) }
}
