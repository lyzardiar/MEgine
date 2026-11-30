//! Self-contained project templates published to a new directory.

use crate::build_cmd::{basic_scene, write_starter_scripts};
use me_app::{App, CorePlugin};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_project::{BUILD_ID, ENGINE_VERSION, PROJECT_FILE, Project, ProjectError, ProjectManifest, ProjectTemplate, Result, Role, SCHEMA_VERSION, StagingDir, atomic_ron, relative_path, unique_id};
use me_scene::{SceneAsset, load_scene_ron, save_scene_ron};
use std::{ffi::OsString, fs, path::{Path, PathBuf}};

const STARTUP: &str = "assets/scenes/Main.mscene.ron";
const SCRIPT: &str = "scripts/main.js";

pub fn run(args: &[OsString]) -> Result<PathBuf> {
    let arg_error = |message: &str| ProjectError::new("InvalidArgument", message);
    let dir = args.first().filter(|arg| !arg.to_string_lossy().starts_with("--")).ok_or_else(|| arg_error("new requires a directory"))?;
    let mut name = None;
    let mut template = None;
    for option in args[1..].chunks(2) {
        let value = option.get(1).and_then(|value| value.to_str()).ok_or_else(|| arg_error("option requires a UTF-8 value"))?;
        match option[0].to_str() {
            Some("--name") if name.is_none() => name = Some(value),
            Some("--template") if template.is_none() => template = Some(ProjectTemplate::parse(value)?),
            _ => return Err(arg_error("expected --name NAME or --template 2d|3d")),
        }
    }
    let path = Path::new(dir);
    let folder = path.file_name().ok_or_else(|| arg_error("expected a new folder name"))?;
    relative_path(Path::new(folder))?;
    let parent = path.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let parent = parent.canonicalize().map_err(|err| ProjectError::at("InvalidDestination", parent, err))?;
    let target = parent.join(folder);
    if fs::symlink_metadata(&target).is_ok() {
        return Err(ProjectError::at("DestinationExists", &target, "folder already exists"));
    }
    let name = name.unwrap_or_else(|| folder.to_str().unwrap_or_default()).trim();
    if name.is_empty() { return Err(arg_error("project name must be nonempty")); }
    let template = template.unwrap_or(ProjectTemplate::Basic3D);
    let stage = StagingDir::new(&parent)?;
    generate(stage.path(), name, template).map_err(|err| ProjectError::at("TemplateFailed", &target, err))?;
    stage.publish(&target)?;
    Ok(target)
}

fn generate(dir: &Path, name: &str, template: ProjectTemplate) -> std::result::Result<(), Box<dyn std::error::Error>> {
    for folder in ["assets/scenes", "assets/textures", "assets/models", "scripts/sdk"] {
        fs::create_dir_all(dir.join(folder))?;
    }
    let manifest = ProjectManifest {
        schema_version: SCHEMA_VERSION, name: name.into(), engine_version: ENGINE_VERSION.into(), engine_build: Some(BUILD_ID.into()),
        template: Some(template), startup_scene: STARTUP.into(), script_entry: SCRIPT.into(),
    };
    atomic_ron(&dir.join(PROJECT_FILE), &manifest, false)?;
    let seed = unique_id()?;
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(me_physics::PhysicsPlugin);
    let scene_path = dir.join(STARTUP);
    let scene = match template {
        ProjectTemplate::Canvas2D => canvas_scene(dir, &scene_path, &seed, name)?,
        ProjectTemplate::Basic3D => basic_scene(&mut app, format!("{name} Main")),
    };
    save_scene_ron(&scene_path, &scene)?;
    let mut meta = AssetMeta::for_path(STARTUP, ImporterKind::Scene);
    meta.guid = AssetGuid::from_hash(format!("{seed}/{STARTUP}").as_bytes());
    meta.write(&scene_path)?;
    write_starter_scripts(dir, &app)?;
    let project = Project::open(dir)?;
    let actual = project.scene(None, Role::Editor, true)?;
    let readback = load_scene_ron(&actual.absolute)?;
    if readback.name != scene.name || readback.entities.len() != scene.entities.len() || project.script_warning().is_some()
        || AssetMeta::read(&actual.absolute, STARTUP, ImporterKind::Scene)?.guid != meta.guid
    {
        return Err("scaffold readback failed".into());
    }
    Ok(())
}

macro_rules! sprite {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../../../assets/canvas-2d-mvp/Textures/", $name)),
         include_str!(concat!("../../../assets/canvas-2d-mvp/Textures/", $name, ".meta")))
    }
}

fn canvas_scene(dir: &Path, path: &Path, seed: &str, name: &str) -> std::result::Result<SceneAsset, Box<dyn std::error::Error>> {
    fs::write(path, include_bytes!("../../../assets/canvas-2d-mvp/scenes/Main.mscene.ron"))?;
    let mut scene = load_scene_ron(path)?;
    scene.name = format!("{name} Main");
    let sprites: [(&str, &[u8], &str); 4] = [sprite!("bg_checker.png"), sprite!("prop_crate.png"), sprite!("hero_sentinel.png"), sprite!("fg_shield_badge.png")];
    let mut bindings = std::collections::HashMap::new();
    for (filename, image, source_meta) in sprites {
        let relative = format!("assets/textures/{filename}");
        let path = dir.join(&relative);
        let mut meta: AssetMeta = ron::from_str(source_meta)?;
        let old = meta.guid;
        meta.guid = AssetGuid::from_hash(format!("{seed}/{relative}").as_bytes());
        fs::write(&path, image)?;
        meta.write(&path)?;
        let readback = AssetMeta::read(&path, &relative, ImporterKind::Sprite)?;
        if readback.guid != meta.guid { return Err("sprite sidecar readback failed".into()); }
        bindings.insert(old, (meta.guid, relative));
    }
    for record in &mut scene.entities {
        let sprite = record.sprite.as_mut().map(|sprite| (&mut sprite.sprite_guid, &mut sprite.sprite_path));
        let image = record.ui_image.as_mut().map(|image| (&mut image.sprite_guid, &mut image.sprite_path));
        for (guid, path) in sprite.into_iter().chain(image) {
            if let Some(id) = guid {
                let (new_id, new_path) = bindings.get(id).ok_or("template references an unknown sprite")?;
                *id = *new_id;
                path.clone_from(new_path);
            }
        }
    }
    Ok(scene)
}
