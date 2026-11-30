//! `me-cli new` project scaffolding and `me-cli build` standalone Player packaging.

use crate::cook::{cook_project, CookSummary};
use me_app::App;
use me_asset::{AssetMeta, ScriptAssetIndex, SpriteAssetIndex, is_script_asset};
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_render::{Camera3D, DirectionalLight, MeshRenderer};
use me_render::particle_2d_assets::particle_sprite_reference;
use me_render::sprite_assets::SpriteReference;
use me_scene::{SceneAsset, SceneName, capture_scene_snapshot, load_scene_bin, load_scene_ron, save_scene_bin};
use me_script::generate_sdk_dts;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
struct BuildManifest {
    project_name: String,
    target: String,
    player_binary: String,
    startup_scene: String,
    textures_cooked: usize,
    meshes_cooked: usize,
    total_triangles: u64,
}

pub(crate) fn basic_scene(app: &mut App, name: String) -> me_scene::SceneAsset {
    app.world.spawn((
        SceneName("MainCamera".into()),
        Camera3D::default(),
        LocalTransform::from_trs(Vec3::new(0.0, 2.5, 6.0), me_base::Quat::from_rotation_x(-0.28), Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Sun".into()),
        DirectionalLight::default(),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Ground".into()),
        MeshRenderer {
            mesh_id: 2,
            base_color: [0.45, 0.48, 0.52, 1.0],
            metallic: 0.05,
            roughness: 0.8,
            ..Default::default()
        },
        LocalTransform::from_trs(Vec3::ZERO, me_base::Quat::IDENTITY, Vec3::new(12.0, 1.0, 12.0)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("HeroCube".into()),
        MeshRenderer {
            mesh_id: 1,
            base_color: [0.9, 0.32, 0.2, 1.0],
            metallic: 0.2,
            roughness: 0.3,
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(0.0, 1.0, 0.0)),
        WorldTransform::IDENTITY,
    ));

    capture_scene_snapshot(&mut app.world, name)
}

pub(crate) fn write_starter_scripts(dir: &Path, app: &App) -> Result<(), String> {
    let dts = generate_sdk_dts(&app.world.resource::<me_app::AppTypeRegistry>().0);
    std::fs::write(dir.join("scripts").join("sdk").join("mengine.d.ts"), dts)
        .map_err(|e| e.to_string())?;

    let starter_js = r#"/// <reference path="./sdk/mengine.d.ts" />
globalThis.onBatchUpdate = function(dt, count, inBuf, cmdBuf) {
  const inU32 = new Uint32Array(inBuf);
  const inF32 = new Float32Array(inBuf);
  const outU32 = new Uint32Array(cmdBuf);
  const outF32 = new Float32Array(cmdBuf);
  let o = 0;
  for (let i = 0; i < count; i++) {
    const b = i * 14;
    outU32[o] = ME_OP_SET_LOCAL_TRANSFORM >>> 0;
    outU32[o + 1] = ME_CMD_TRANSFORM_PAYLOAD_BYTES >>> 0;
    outU32[o + 2] = inU32[b];
    outU32[o + 3] = inU32[b + 1];
    outF32[o + 4] = inF32[b + 2];
    outF32[o + 5] = inF32[b + 3];
    outF32[o + 6] = inF32[b + 4];
    outF32[o + 7] = 0;
    outF32[o + 8] = inF32[b + 6];
    outF32[o + 9] = inF32[b + 7];
    outF32[o + 10] = inF32[b + 8];
    outF32[o + 11] = inF32[b + 9];
    outF32[o + 12] = inF32[b + 10];
    outF32[o + 13] = inF32[b + 11];
    outF32[o + 14] = inF32[b + 12];
    outF32[o + 15] = 0;
    o += 16;
  }
  return o * 4;
};
"#;
    std::fs::write(dir.join("scripts").join("main.js"), starter_js).map_err(|e| e.to_string())?;
    Ok(())
}

/// Cook a project and assemble a standalone runnable Player directory.
pub fn build_project(project_dir: &Path, out_dir: &Path) -> Result<(CookSummary, PathBuf), String> {
    let summary = cook_project(project_dir, false)?;
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    let cache_src = project_dir.join("Library").join("Cache");
    if cache_src.exists() {
        copy_dir_recursive(&cache_src, &out_dir.join("Library").join("Cache"))?;
    }
    let scenes = me_project::asset_mount(project_dir).join("scenes");
    let scene_dir = scenes.strip_prefix(project_dir).expect("asset mount is inside project");
    for sub in [scene_dir, Path::new("scripts")] {
        let src = project_dir.join(sub);
        if src.exists() {
            copy_dir_recursive(&src, &out_dir.join(sub))?;
        }
    }

    let script_root = project_dir.canonicalize().map_err(|error| error.to_string())?;
    for (relative, source) in ScriptAssetIndex::source_files(&script_root).map_err(|error| error.to_string())? {
        let relative = Path::new(&relative);
        if !relative.starts_with("scripts") {
            copy_script_with_meta(&script_root, &source, &out_dir.join(relative))?;
        }
    }

    let mut archive = SceneArchive { project: project_dir, output: out_dir, sprites: None, copied_sprites: HashSet::new() };
    if scenes.is_dir() { archive.archive_dir(scene_dir)?; }
    let mut startup = scene_dir.join("Main.mscene.ron");
    if project_dir.join(me_project::PROJECT_FILE).is_file() {
        let project = me_project::Project::open(project_dir).map_err(|err| err.to_string())?;
        let role = if project.manifest.startup_scene.ends_with(".mscene") { me_project::Role::Editor } else { me_project::Role::Player };
        startup = project.scene(None, role, false).map_err(|err| err.to_string())?.relative;
        if !startup.starts_with(scene_dir) {
            copy_asset_with_meta(&project_dir.join(&startup), &out_dir.join(&startup))?;
            archive.archive_scene(&startup)?;
        }
        let mut manifest = project.manifest;
        let entry = Path::new(&manifest.script_entry);
        if is_script_asset(entry) {
            let source = me_project::contained_file(&project.root, entry, "ScriptMissing").map_err(|err| err.to_string())?;
            copy_script_with_meta(&project.root, &source, &out_dir.join(entry))?;
        }
        startup = packaged_scene(out_dir, startup);
        manifest.startup_scene = startup.to_string_lossy().replace('\\', "/");
        let text = ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default()).map_err(|err| err.to_string())?;
        std::fs::write(out_dir.join(me_project::PROJECT_FILE), text).map_err(|err| err.to_string())?;
    } else {
        startup = packaged_scene(out_dir, startup);
    }
    copy_tile_payload(project_dir, out_dir, &summary)?;

    let player_name = if cfg!(windows) {
        "me-player.exe"
    } else {
        "me-player"
    };
    let mut copied_player = false;
    if let Ok(exe) = std::env::current_exe()
        && let Some(bin_dir) = exe.parent()
    {
        let candidate = bin_dir.join(player_name);
        if candidate.is_file() {
            std::fs::copy(&candidate, out_dir.join(player_name)).map_err(|e| e.to_string())?;
            copied_player = true;
        }
    }

    let project_name = project_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("MEngineApp")
        .to_string();
    let manifest = BuildManifest {
        project_name,
        target: std::env::consts::OS.to_string(),
        player_binary: if copied_player {
            player_name.into()
        } else {
            format!("(build `me-player` next to `me-cli` to bundle {player_name})")
        },
        startup_scene: startup.to_string_lossy().replace('\\', "/"),
        textures_cooked: summary.textures_cooked,
        meshes_cooked: summary.meshes_cooked,
        total_triangles: summary.total_triangles,
    };
    let manifest_path = out_dir.join("build-manifest.ron");
    let ron_str = ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(&manifest_path, ron_str).map_err(|e| e.to_string())?;
    Ok((summary, manifest_path))
}

pub(crate) fn copy_tile_payload(project: &Path, output: &Path, summary: &CookSummary) -> Result<(), String> {
    for relative in &summary.tile_payload {
        let source = project.join(relative);
        let destination = output.join(relative);
        if let Some(parent) = destination.parent() { std::fs::create_dir_all(parent).map_err(|error| error.to_string())?; }
        std::fs::copy(&source, &destination).map_err(|error| format!("package {relative}: {error}"))?;
        let meta = me_asset::AssetMeta::sidecar_path(&source);
        std::fs::copy(&meta, me_asset::AssetMeta::sidecar_path(&destination)).map_err(|error| format!("package {}: {error}", meta.display()))?;
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if from.is_file() {
            std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn packaged_scene(output: &Path, relative: PathBuf) -> PathBuf {
    let binary = relative.with_extension("bin");
    if is_scene_file(&relative, ".mscene.ron") && output.join(&binary).is_file() { binary } else { relative }
}

fn is_scene_file(path: &Path, suffix: &str) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(suffix))
}

struct SceneArchive<'a> {
    project: &'a Path,
    output: &'a Path,
    sprites: Option<SpriteAssetIndex>,
    copied_sprites: HashSet<String>,
}

impl SceneArchive<'_> {
    fn archive_dir(&mut self, relative: &Path) -> Result<(), String> {
        for entry in std::fs::read_dir(self.project.join(relative)).map_err(|err| err.to_string())? {
            let entry = entry.map_err(|err| err.to_string())?;
            if !me_project::asset_entry_visible(&entry) { continue; }
            let path = relative.join(entry.file_name());
            // A source RON replaces any adjacent precompiled archive in the package.
            if entry.file_type().map_err(|err| err.to_string())?.is_dir() {
                self.archive_dir(&path)?;
            } else if !(is_scene_file(&path, ".mscene.bin") && self.project.join(&path).with_extension("ron").is_file()) {
                self.archive_scene(&path)?;
            }
        }
        Ok(())
    }

    fn archive_scene(&mut self, relative: &Path) -> Result<(), String> {
        let source = self.project.join(relative);
        let scene_error = |err| format!("{}: {err}", relative.display());
        if is_scene_file(relative, ".mscene.ron") {
            let scene = load_scene_ron(&source).map_err(scene_error)?;
            self.copy_scene_sprites(relative, &scene)?;
            save_scene_bin(&self.output.join(relative).with_extension("bin"), &scene).map_err(scene_error)?;
        } else if is_scene_file(relative, ".mscene.bin") {
            let scene = load_scene_bin(&source).map_err(scene_error)?;
            self.copy_scene_sprites(relative, &scene)?;
        }
        Ok(())
    }

    fn copy_scene_sprites(&mut self, relative: &Path, scene: &SceneAsset) -> Result<(), String> {
        for record in &scene.entities {
            if let Some(particle) = &record.particle_system_2d && particle.validate().is_ok() {
                let reference = particle_sprite_reference(particle);
                if !reference.is_empty() {
                    self.copy_scene_sprite(&reference, |err| format!("{}: entity {} ({}) ParticleSystem2D Sprite {:?} #{}: {err}",
                        relative.display(), record.stable_id, record.name, reference.path, reference.slice_id))?;
                }
            }
            if let Some(dropdown) = &record.ui_dropdown {
                for (index, option) in dropdown.options.iter().enumerate() {
                    if option.sprite_guid.is_none() && option.sprite_path.is_empty() { continue; }
                    let reference = SpriteReference { guid: option.sprite_guid, path: option.sprite_path.clone(), slice_id: option.sprite_slice_id };
                    self.copy_scene_sprite(&reference, |err| format!("{}: entity {} ({}) UiDropdown option {index} Sprite {:?} #{}: {err}",
                        relative.display(), record.stable_id, record.name, reference.path, reference.slice_id))?;
                }
            }
        }
        Ok(())
    }

    fn copy_scene_sprite(&mut self, reference: &SpriteReference, context: impl Fn(String) -> String) -> Result<(), String> {
        if self.sprites.is_none() {
            self.sprites = Some(SpriteAssetIndex::scan(self.project).map_err(|err| context(err.to_string()))?);
        }
        let sprites = self.sprites.as_ref().expect("Sprite index was loaded");
        let source = sprites.resolve(reference.guid, &reference.path).map_err(|err| context(err.to_string()))?;
        source.meta.sprite.region(source.dimensions().map_err(|err| context(err.to_string()))?, reference.slice_id)
            .map_err(|err| context(err.to_string()))?;
        if self.copied_sprites.insert(source.relative.clone()) {
            copy_asset_with_meta(&source.path, &self.output.join(&source.relative))?;
        }
        Ok(())
    }
}

fn copy_script_with_meta(project: &Path, source: &Path, output: &Path) -> Result<(), String> {
    let meta = AssetMeta::sidecar_path(source);
    if meta.is_file() && !meta.canonicalize().is_ok_and(|path| path.starts_with(project)) {
        return Err(format!("script sidecar resolves outside the project: {}", meta.display()));
    }
    copy_asset_with_meta(source, output)
}

fn copy_asset_with_meta(source: &Path, output: &Path) -> Result<(), String> {
    let copy = |from: &Path, to: &Path| std::fs::copy(from, to).map_err(|err| format!("{}: {err}", from.display()));
    if let Some(parent) = output.parent() { std::fs::create_dir_all(parent).map_err(|err| err.to_string())?; }
    copy(source, output)?;
    let meta = AssetMeta::sidecar_path(source);
    if meta.is_file() { copy(&meta, &AssetMeta::sidecar_path(output))?; }
    Ok(())
}

#[cfg(test)]
mod script_package_tests {
    use super::*;

    #[test]
    fn typescript_build_packages_guid_sidecars_and_relative_script_dependencies() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path().join("project");
        let package = stage.path().join("package");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pack = "assets/script-debugger-mvp";
        let mover = format!("{pack}/Scripts/DebugMover.ts");
        let helper = format!("{pack}/Scripts/MathHelper.js");
        let scene = format!("{pack}/scenes/Main.mscene.ron");
        for relative in [&mover, &helper, &scene] {
            let path = project.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::copy(fixture.join(relative), &path).unwrap();
            std::fs::copy(AssetMeta::sidecar_path(&fixture.join(relative)), AssetMeta::sidecar_path(&path)).unwrap();
        }
        let entry = "boot/main.ts";
        std::fs::create_dir_all(project.join("boot")).unwrap();
        std::fs::write(project.join(entry), "globalThis.count = (n: number) => n;").unwrap();
        std::fs::write(project.join(format!("{pack}/Scripts/ambient.d.ts")), "interface Ambient {}").unwrap();
        std::fs::write(project.join(me_project::PROJECT_FILE), format!(r#"(
            name: "Script Debugger MVP", engine_version: "2.0.0-alpha.0",
            startup_scene: "{scene}", script_entry: "{entry}",
        )"#)).unwrap();

        build_project(&project, &package).unwrap();
        let packaged = me_project::Project::open(&package).unwrap();
        assert_eq!(packaged.manifest.script_entry, entry);
        assert_eq!(std::fs::read(package.join(entry)).unwrap(), std::fs::read(project.join(entry)).unwrap());
        for relative in [&mover, &helper] {
            let path = package.join(relative);
            assert_eq!(std::fs::read(&path).unwrap(), std::fs::read(project.join(relative)).unwrap());
            assert_eq!(std::fs::read(AssetMeta::sidecar_path(&path)).unwrap(), std::fs::read(AssetMeta::sidecar_path(&project.join(relative))).unwrap());
        }
        assert!(!package.join(format!("{pack}/Scripts/ambient.d.ts")).exists());
        let schema = me_script::query_script_schema(&package, None, &mover).unwrap();
        assert_eq!(schema.fields.len(), 3);
        assert!(packaged.scene(None, me_project::Role::Player, false).unwrap().absolute.is_file());
    }
}
