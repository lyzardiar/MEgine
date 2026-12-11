use super::{Result, check, verify};
use crate::{SceneName, capture_scene_document, save_scene_ron};
use me_asset::{AssetMeta, ImporterKind};
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity, SceneRecordId, World};
use me_project::{PROJECT_FILE, Project, ProjectManifest, ProjectSceneEntry, RuntimeSceneCatalog, SceneAddress, SceneEntry};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, SpriteRenderer};
use me_script::{ScriptComponents, ScriptSlot};
use std::{fs, io::ErrorKind, path::Path};

pub const MAIN: &str = verify::OUTPOST;
pub(super) const ADDITIVE: &str = "assets/scenes/Additive.mscene.ron";
pub(super) const NEXT: &str = "assets/scenes/Sanctum.mscene.ron";
pub(super) const MISSING_FILE: &str = "assets/scenes/MissingFile.mscene.ron";
pub(super) const MISSING_DEPENDENCY: &str = "assets/scenes/MissingDependency.mscene.ron";
pub(super) const CORRUPT_ASSET: &str = "assets/scenes/CorruptAsset.mscene.ron";
const SCENES: [&str; 6] = [MAIN, ADDITIVE, NEXT, MISSING_FILE, MISSING_DEPENDENCY, CORRUPT_ASSET];
const ENTRY: &str = "scripts/main.js";
const BEHAVIOR: &str = "scripts/additive_probe.js";
const SHARED: &str = "assets/textures/shared_mark.png";
const MAIN_TEXTURE: &str = "assets/textures/outpost_emblem.png";
const ADDITIVE_TEXTURE: &str = "assets/textures/additive_emblem.png";
const NEXT_TEXTURE: &str = "assets/textures/sanctum_crest.png";
pub(super) const MISSING_TEXTURE: &str = "assets/textures/missing.png";
pub(super) const CORRUPT_TEXTURE: &str = "assets/textures/corrupt.png";
pub(super) const PROBE_ID: u64 = 100;
pub(super) const CHILD_ID: u64 = 101;
pub(super) const SCENE_ENTITIES: usize = 5;

pub(super) fn catalog(project: &Project) -> Result<RuntimeSceneCatalog> {
    let catalog = match RuntimeSceneCatalog::from_build(project)? {
        Some(catalog) => catalog,
        None => {
            let list = project.scene_list()?;
            for (enabled, issue) in list.issues {
                if enabled && !(issue.code == "SceneFileMissing" && issue.path.as_deref() == Some(Path::new(MISSING_FILE))) {
                    return Err(issue.into());
                }
            }
            list.catalog
        }
    };
    check(catalog.enabled().len() == SCENES.len(), "unexpected additive fixture scene count")?;
    for (index, path) in SCENES.into_iter().enumerate() {
        let entry = catalog.resolve(&SceneAddress::Index(index as u32))?;
        check(entry.path == path && entry.guid == AssetMeta::for_path(path, ImporterKind::Scene).guid,
            &format!("wrong fixture scene identity at build index {index}: expected {path}"))?;
        for address in [&entry.path[..], entry.load_path()] {
            check(catalog.resolve(&SceneAddress::PathOrName(address.into()))?.guid == entry.guid,
                &format!("wrong scene identity for path {address}"))?;
        }
    }
    check(catalog.active_entry(&project.manifest.startup_scene).is_some_and(|entry| entry.build_index == Some(0)),
        "fixture startup does not identify Outpost")?;
    Ok(catalog)
}

pub(super) fn matches_scene(value: &serde_json::Value, entry: &SceneEntry) -> bool {
    value["path"].as_str().is_some_and(|path| path == entry.path || path == entry.load_path())
        && value["name"] == entry.short_name && value["buildIndex"].as_u64() == entry.build_index.map(u64::from)
}

fn remove_fixture_file(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Generate the project and all sidecars in the caller-owned output/sandbox.
pub fn prepare(output: &Path) -> Result<Project> {
    write_fixture(output, false)
}

/// Generate a healthy author project for the normal package build.
pub fn prepare_package_fixture(output: &Path) -> Result<Project> {
    fs::create_dir_all(output)?;
    fs::create_dir(output.join("sandbox"))?;
    write_fixture(output, true)
}

fn write_fixture(output: &Path, package: bool) -> Result<Project> {
    let root = output.join("sandbox");
    for path in ["assets/scenes", "assets/textures", "scripts"] { fs::create_dir_all(root.join(path))?; }
    for (path, color) in [
        (MAIN_TEXTURE, [36, 127, 255, 255]), (ADDITIVE_TEXTURE, [247, 172, 45, 255]),
        (NEXT_TEXTURE, [233, 41, 85, 255]), (SHARED, [80, 205, 122, 255]),
    ] {
        let file = root.join(path);
        image::RgbaImage::from_pixel(16, 16, image::Rgba(color)).save(&file)?;
        AssetMeta::for_path(path, ImporterKind::Sprite).write(&file)?;
    }
    for path in [MISSING_TEXTURE, CORRUPT_TEXTURE] {
        let file = root.join(path);
        if package {
            image::RgbaImage::from_pixel(16, 16, image::Rgba([255u8, 255, 255, 255])).save(&file)?;
        } else if path == CORRUPT_TEXTURE {
            fs::write(&file, "invalid PNG for the additive scene probe")?;
        } else {
            remove_fixture_file(&file)?;
            remove_fixture_file(&AssetMeta::sidecar_path(&file))?;
            continue;
        }
        AssetMeta::for_path(path, ImporterKind::Sprite).write(&file)?;
    }
    for (path, source) in [(ENTRY, include_str!("requests.js")), (BEHAVIOR, include_str!("behavior.js"))] {
        let file = root.join(path);
        fs::write(&file, source)?;
        AssetMeta::for_path(path, ImporterKind::Script).write(&file)?;
    }
    let mut entries = Vec::new();
    for (path, texture, color) in [
        (MAIN, Some(MAIN_TEXTURE), [0.06, 0.12, 0.24, 1.0]),
        (ADDITIVE, Some(ADDITIVE_TEXTURE), [0.12, 0.12, 0.12, 1.0]),
        (NEXT, Some(NEXT_TEXTURE), [0.26, 0.08, 0.14, 1.0]),
        (MISSING_FILE, package.then_some(MAIN_TEXTURE), [0.0; 4]),
        (MISSING_DEPENDENCY, Some(MISSING_TEXTURE), [0.0; 4]),
        (CORRUPT_ASSET, Some(CORRUPT_TEXTURE), [0.0; 4]),
    ] {
        let file = root.join(path);
        let meta = AssetMeta::for_path(path, ImporterKind::Scene);
        if let Some(texture) = texture {
            let name = me_project::scene_short_name(path);
            save_scene_ron(&file, &scene(name, texture, color))?;
            meta.write(&file)?;
        } else {
            remove_fixture_file(&file)?;
            remove_fixture_file(&AssetMeta::sidecar_path(&file))?;
        }
        entries.push(ProjectSceneEntry { guid: meta.guid, path: path.into(), enabled: true });
    }
    let manifest = ProjectManifest {
        schema_version: me_project::SCHEMA_VERSION, name: "Additive regression".into(),
        engine_version: me_project::ENGINE_VERSION.into(), engine_build: None, template: None,
        startup_scene: MAIN.into(), script_entry: ENTRY.into(), scenes: Some(entries),
    };
    me_project::atomic_ron(&root.join(PROJECT_FILE), &manifest, true)?;
    Ok(Project::open(&root)?)
}

fn scene(name: &str, exclusive: &str, clear_color: [f32; 4]) -> crate::SceneAsset {
    let mut world = World::new();
    let probe = world.spawn((SceneName(name.into()), SceneRecordId(PROBE_ID), LocalTransform::IDENTITY,
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: BEHAVIOR.into(), ..Default::default() }], 2))).id();
    world.spawn((SceneName(format!("{name} Child")), SceneRecordId(CHILD_ID), LocalTransform::IDENTITY, ParentEntity(probe)));
    world.spawn((SceneName(format!("{name} Camera")), SceneRecordId(102), LocalTransform::from_translation(Vec3::new(0.0, 0.0, 10.0)),
        Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
            clear_color, active: name != "Additive", ..Default::default() }));
    let y = if name == "Additive" { 1.5 } else { -1.5 };
    for (id, path, x) in [(103, exclusive, -2.0), (104, SHARED, 2.0)] {
        world.spawn((SceneName(format!("{name} Texture {id}")), SceneRecordId(id), ParentEntity(probe),
            LocalTransform::from_translation(Vec3::new(x, y, 0.0)), SpriteRenderer {
                sprite_path: path.into(), sprite_guid: Some(AssetMeta::for_path(path, ImporterKind::Sprite).guid), ..Default::default()
            }));
    }
    capture_scene_document(&mut world, name)
}
