//! Self-contained project templates published to a new directory.

mod cavern_lantern;

use crate::build_cmd::{basic_scene, write_starter_scripts};
use me_app::{App, CorePlugin};
use me_asset::{AssetMeta, ImporterKind};
use me_base::{AssetGuid, Vec3};
use me_ecs::{LocalTransform, WorldTransform};
use me_project::{BUILD_ID, ENGINE_VERSION, PROJECT_FILE, Project, ProjectError, ProjectManifest, ProjectTemplate, Result, Role, SCHEMA_VERSION, StagingDir, atomic_ron, relative_path, unique_id};
use me_render::{Camera3D, CameraClearFlags, CameraProjection};
use me_scene::{SceneAsset, SceneName, capture_scene_snapshot, save_scene_ron};
use me_scene_importer::load_scene_ron;
use std::{collections::HashMap, ffi::OsString, fs, path::{Path, PathBuf}};

const STARTUP: &str = "assets/scenes/Main.mscene.ron";
const SCRIPT: &str = "scripts/main.js";
pub(crate) const SAMPLE_NOTICE: &str = "SAMPLE-NOTICE.txt";

pub fn run(args: &[OsString]) -> Result<PathBuf> {
    let arg_error = |message: &str| ProjectError::new("InvalidArgument", message);
    let dir = args.first().filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--")).ok_or_else(|| arg_error("new requires a directory"))?;
    let mut name = None;
    let mut template = None;
    for option in args[1..].chunks(2) {
        let value = option.get(1).and_then(|value| value.to_str()).ok_or_else(|| arg_error("option requires a UTF-8 value"))?;
        match option[0].to_str() {
            Some("--name") if name.is_none() => {
                let value = value.trim();
                if value.is_empty() { return Err(arg_error("project name must be nonempty")); }
                name = Some(value);
            }
            Some("--template") if template.is_none() => template = Some(ProjectTemplate::parse(value)?),
            _ => return Err(arg_error("expected --name NAME or --template 2d|pixel-2d|3d|empty|cavern-lantern")),
        }
    }
    let path = Path::new(dir);
    let folder = path.file_name().ok_or_else(|| ProjectError::at("InvalidDestination", path, "expected a new folder name"))?;
    relative_path(Path::new(folder))?;
    let name = name.unwrap_or_else(|| folder.to_str().unwrap_or_default()).trim();
    if name.is_empty() { return Err(arg_error("project name must be nonempty")); }
    let parent = path.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let parent = parent.canonicalize().map_err(|err| ProjectError::at("InvalidDestination", parent, err))?;
    let target = parent.join(folder);
    if fs::symlink_metadata(&target).is_ok() {
        return Err(ProjectError::at("DestinationExists", &target, "folder already exists"));
    }
    let template = template.unwrap_or(ProjectTemplate::Basic3D);
    let stage = StagingDir::new(&parent)?;
    generate(stage.path(), name, template).map_err(|err| ProjectError::at("TemplateFailed", &target, err))?;
    stage.publish(&target)?;
    Ok(target)
}

type ScaffoldResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn generate(dir: &Path, name: &str, template: ProjectTemplate) -> ScaffoldResult<()> {
    let script_entry = if matches!(template, ProjectTemplate::Empty | ProjectTemplate::CavernLantern) { "" } else { SCRIPT };
    let mut manifest = ProjectManifest {
        schema_version: SCHEMA_VERSION, name: name.into(), engine_version: ENGINE_VERSION.into(), engine_build: Some(BUILD_ID.into()),
        template: Some(template), startup_scene: STARTUP.into(), script_entry: script_entry.into(), scenes: None,
    };
    if template == ProjectTemplate::CavernLantern { return cavern_lantern::generate(dir, manifest); }

    fs::create_dir_all(dir.join("assets/scenes"))?;
    let seed = unique_id()?;
    let mut app = App::new();
    if !script_entry.is_empty() {
        for folder in ["assets/textures", "scripts/sdk"] { fs::create_dir_all(dir.join(folder))?; }
        app.add_plugin(CorePlugin).add_plugin(me_physics::PhysicsPlugin);
    }
    if matches!(template, ProjectTemplate::Canvas2D | ProjectTemplate::Basic3D) {
        fs::create_dir_all(dir.join("assets/models"))?;
    }
    let scene_path = dir.join(STARTUP);
    let scene = match template {
        ProjectTemplate::Canvas2D => sprite_scene(dir, &scene_path, &seed, name, &CANVAS_2D)?,
        ProjectTemplate::Pixel2D => sprite_scene(dir, &scene_path, &seed, name, &PIXEL_2D)?,
        ProjectTemplate::Basic3D => basic_scene(&mut app, format!("{name} Main")),
        ProjectTemplate::Empty => empty_scene(&mut app, format!("{name} Main")),
        ProjectTemplate::CavernLantern => unreachable!("sample uses its embedded scenes"),
    };
    save_scene_ron(&scene_path, &scene)?;
    let meta = if template == ProjectTemplate::Pixel2D {
        ron::from_str(include_str!("../../../assets/pixel-2d-template/scenes/Main.mscene.ron.meta"))?
    } else {
        AssetMeta::for_path(STARTUP, ImporterKind::Scene)
    };
    let guid = write_resalted_meta(&scene_path, STARTUP, &seed, meta, ImporterKind::Scene)?;
    manifest.scenes = Some(vec![me_project::ProjectSceneEntry { guid, path: STARTUP.into(), enabled: true }]);
    atomic_ron(&dir.join(PROJECT_FILE), &manifest, false)?;
    if !script_entry.is_empty() { write_starter_scripts(dir)?; }

    let project = Project::open(dir)?;
    let actual = project.scene(None, Role::Editor, true)?;
    let readback = load_scene_ron(&actual.absolute)?;
    if readback != scene || project.manifest.name != name || project.manifest.template != Some(template)
        || project.manifest.startup_scene != STARTUP || project.manifest.script_entry != script_entry || project.script_warning().is_some()
        || (!script_entry.is_empty() && (!dir.join("scripts/sdk/mengine.d.ts").is_file() || !dir.join("tsconfig.json").is_file()))
    {
        return Err("scaffold readback failed".into());
    }
    Ok(())
}

fn empty_scene(app: &mut App, name: String) -> SceneAsset {
    app.world.spawn((
        SceneName("MainCamera".into()),
        Camera3D {
            projection: CameraProjection::Orthographic, orthographic_size: 5.0,
            clear_flags: CameraClearFlags::SolidColor, clear_color: [0.13, 0.16, 0.20, 1.0],
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(0.0, 0.0, 10.0)),
        WorldTransform::IDENTITY,
    ));
    let mut scene = capture_scene_snapshot(&mut app.world, name);
    scene.entities[0].stable_id = 1;
    scene
}

struct EmbeddedScene {
    scene: &'static [u8],
    sprites: [(&'static str, &'static [u8], &'static str); 4],
}

macro_rules! sprite {
    ($template:literal, $name:literal) => {
        ($name, include_bytes!(concat!("../../../assets/", $template, "/Textures/", $name)),
         include_str!(concat!("../../../assets/", $template, "/Textures/", $name, ".meta")))
    }
}

const CANVAS_2D: EmbeddedScene = EmbeddedScene {
    scene: include_bytes!("../../../assets/canvas-2d-mvp/scenes/Main.mscene.ron"),
    sprites: [sprite!("canvas-2d-mvp", "bg_checker.png"), sprite!("canvas-2d-mvp", "prop_crate.png"),
        sprite!("canvas-2d-mvp", "hero_sentinel.png"), sprite!("canvas-2d-mvp", "fg_shield_badge.png")],
};

const PIXEL_2D: EmbeddedScene = EmbeddedScene {
    scene: include_bytes!("../../../assets/pixel-2d-template/scenes/Main.mscene.ron"),
    sprites: [sprite!("pixel-2d-template", "px_sky_hills.png"), sprite!("pixel-2d-template", "px_hero_knight.png"),
        sprite!("pixel-2d-template", "px_coin_gem.png"), sprite!("pixel-2d-template", "px_hud_frame.png")],
};

fn sprite_scene(dir: &Path, path: &Path, seed: &str, name: &str, source: &EmbeddedScene) -> ScaffoldResult<SceneAsset> {
    fs::write(path, source.scene)?;
    let mut scene = load_scene_ron(path)?;
    scene.name = format!("{name} Main");
    let mut bindings = HashMap::new();
    for (filename, image, source_meta) in source.sprites {
        let relative = format!("assets/textures/{filename}");
        let path = dir.join(&relative);
        let meta: AssetMeta = ron::from_str(source_meta)?;
        let source_guid = meta.guid;
        fs::write(&path, image)?;
        let guid = write_resalted_meta(&path, &relative, seed, meta, ImporterKind::Sprite)?;
        if fs::read(&path)? != image { return Err(format!("sprite readback failed: {relative}").into()); }
        if bindings.insert(source_guid, (guid, relative)).is_some() { return Err("duplicate template sprite GUID".into()); }
    }
    for record in &mut scene.entities {
        let sprite = record.sprite.as_mut().map(|sprite| (&mut sprite.sprite_guid, &mut sprite.sprite_path));
        let image = record.ui_image.as_mut().map(|image| (&mut image.sprite_guid, &mut image.sprite_path));
        for (guid, path) in sprite.into_iter().chain(image) {
            if let Some(id) = guid {
                let (new_id, new_path) = bindings.get(id).ok_or("template references an unknown sprite")?;
                *id = *new_id;
                path.clone_from(new_path);
            } else if !path.is_empty() {
                return Err(format!("template sprite path has no GUID: {path}").into());
            }
        }
    }
    Ok(scene)
}

fn write_resalted_meta(path: &Path, relative: &str, seed: &str, mut meta: AssetMeta, importer: ImporterKind) -> ScaffoldResult<AssetGuid> {
    if meta.importer != importer { return Err(format!("unexpected template importer: {relative}").into()); }
    meta.guid = AssetGuid::from_hash(format!("{seed}/{relative}").as_bytes());
    meta.write(path)?;
    let readback = AssetMeta::read(path, relative, importer)?;
    if readback.guid != meta.guid || readback.importer != meta.importer || readback.schema_version != meta.schema_version
        || readback.texture != meta.texture || readback.sprite != meta.sprite
    {
        return Err(format!("asset sidecar readback failed: {relative}").into());
    }
    Ok(meta.guid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_is_removed_after_generation_failure_and_late_destination_conflict() {
        let root = StagingDir::new(&std::env::temp_dir()).unwrap();
        let target = root.path().join("project");
        let stage_path;
        {
            let stage = StagingDir::new(root.path()).unwrap();
            stage_path = stage.path().to_owned();
            fs::create_dir_all(stage.path().join(SCRIPT)).unwrap();
            assert!(generate(stage.path(), "Broken", ProjectTemplate::Canvas2D).is_err());
            assert!(stage.path().join(PROJECT_FILE).is_file(), "generation must fail after writing partial content");
        }
        assert!(!stage_path.exists());
        assert!(!target.exists());

        for contents in [None, Some(b"keep".as_slice())] {
            let stage = StagingDir::new(root.path()).unwrap();
            let stage_path = stage.path().to_owned();
            generate(stage.path(), "Racing", ProjectTemplate::Empty).unwrap();
            fs::create_dir(&target).unwrap();
            let marker = target.join("user.txt");
            if let Some(bytes) = contents { fs::write(&marker, bytes).unwrap(); }

            assert_eq!(stage.publish(&target).unwrap_err().code, "DestinationExists");
            assert!(!stage_path.exists());
            assert_eq!(fs::read_dir(&target).unwrap().count(), usize::from(contents.is_some()));
            if let Some(bytes) = contents {
                assert_eq!(fs::read(&marker).unwrap(), bytes);
                fs::remove_file(&marker).unwrap();
            }
            fs::remove_dir(&target).unwrap();
        }
    }
}
