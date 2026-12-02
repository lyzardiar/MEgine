//! `me-cli new` project scaffolding and `me-cli build` standalone Player packaging.

use crate::{audio_assets, cook::CookSummary};
use crate::sprite_normals::{SpritePayload, scene_paths};
use crate::font_pack::{FontPack, is_loose_font};
use crate::package_output::stage_package;
use me_app::App;
use me_asset::{AssetMeta, ScriptAssetIndex, SpriteAssetIndex, SpriteAtlasCatalog, is_script_asset};
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_render::{Camera3D, DirectionalLight, MeshRenderer};
use me_render::sprite_assets::SpriteReference;
use me_scene::{SceneAsset, SceneName, capture_scene_snapshot, load_scene_bin, load_scene_ron, save_scene_bin};
use me_script::generate_sdk_dts;
use serde::Serialize;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

#[derive(Serialize)]
struct BuildManifest<'a> {
    project_name: String,
    target: String,
    player_binary: String,
    startup_scene: String,
    textures_cooked: usize,
    meshes_cooked: usize,
    total_triangles: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    animation_assets: Vec<String>,
    fonts_packaged: usize,
    font_bytes: u64,
    font_sources: std::collections::BTreeMap<&'a str, &'a BTreeSet<String>>,
    font_payload: std::collections::BTreeMap<String, String>,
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

#[derive(Debug)]
pub(crate) enum BuildError { AnimationPreflight(String), Other(String) }

impl From<String> for BuildError {
    fn from(message: String) -> Self { Self::Other(message) }
}

impl From<BuildError> for String {
    fn from(error: BuildError) -> Self {
        match error { BuildError::AnimationPreflight(message) | BuildError::Other(message) => message }
    }
}

/// Cook a project and assemble a standalone runnable Player directory.
pub fn build_project(project_dir: &Path, out_dir: &Path) -> Result<(CookSummary, PathBuf), BuildError> {
    let fonts = FontPack::collect(project_dir, true)?;
    let (mut summary, payload) = SpritePayload::cook_for_windows(project_dir)?;
    summary.fonts_packaged = fonts.count();
    summary.font_bytes = fonts.bytes();
    Ok(stage_package(out_dir, |stage| publish_desktop(project_dir, stage, summary, payload, &fonts))?)
}

fn publish_desktop(project_dir: &Path, out_dir: &Path, summary: CookSummary, payload: SpritePayload, fonts: &FontPack) -> Result<(CookSummary, PathBuf), String> {
    let cache_src = project_dir.join("Library").join("Cache");
    if cache_src.exists() || !summary.audio.is_empty() {
        let atlas_cache = SpriteAtlasCatalog::index_path(project_dir);
        let mut excluded: BTreeSet<_> = summary.audio.iter().filter_map(|clip| clip.stream_cache_path(&cache_src)).collect();
        excluded.extend(atlas_cache.parent().map(Path::to_path_buf));
        copy_dir_recursive(&cache_src, &out_dir.join("Library").join("Cache"), &excluded)?;
        audio_assets::stage_windows(&cache_src, out_dir, &summary.audio)?;
    }
    let scene_dir = payload.authored.scene_dir.as_path();
    copy_scene_assets(&project_dir.join(scene_dir), &out_dir.join(scene_dir))?;
    if project_dir.join("scripts").is_dir() {
        copy_dir_recursive(&project_dir.join("scripts"), &out_dir.join("scripts"), &BTreeSet::new())?;
    }

    let script_root = project_dir.canonicalize().map_err(|error| error.to_string())?;
    for (relative, source) in ScriptAssetIndex::source_files(&script_root).map_err(|error| error.to_string())? {
        let relative = Path::new(&relative);
        if !relative.starts_with("scripts") {
            copy_script_with_meta(&script_root, &source, &out_dir.join(relative))?;
        }
    }

    let mut archive = SceneArchive { project: project_dir, output: out_dir, sprites: None, copied_sprites: HashSet::new() };
    archive.archive_dir(scene_dir)?;
    for scene in &payload.authored.extra_scenes {
        copy_asset_with_meta(&project_dir.join(scene), &out_dir.join(scene))?;
        archive.archive_scene(scene)?;
    }
    let mut startup = payload.authored.startup.clone();
    if project_dir.join(me_project::PROJECT_FILE).is_file() {
        let project = me_project::Project::open(project_dir).map_err(|err| err.to_string())?;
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
    payload.stage(project_dir, out_dir, &summary)?;
    fonts.stage(out_dir)?;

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
        animation_assets: payload.authored.animation_payload_files(),
        fonts_packaged: summary.fonts_packaged,
        font_bytes: summary.font_bytes,
        font_sources: fonts.sources(),
        font_payload: fonts.payload_hashes(),
    };
    let manifest_path = out_dir.join("build-manifest.ron");
    let ron_str = ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(&manifest_path, ron_str).map_err(|e| e.to_string())?;
    Ok((summary, manifest_path))
}

fn copy_scene_assets(source: &Path, output: &Path) -> Result<(), String> {
    if !source.is_dir() { return Ok(()); }
    for entry in std::fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        if !me_project::asset_entry_visible(&entry) { continue; }
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        let path = entry.path();
        let target = output.join(entry.file_name());
        if kind.is_dir() {
            copy_scene_assets(&path, &target)?;
        } else if kind.is_file() && [".mscene", ".mscene.bin", ".mscene.ron"].iter().any(|suffix| is_scene_file(&path, suffix)) {
            copy_asset_with_meta(&path, &target)?;
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path, exclude: &BTreeSet<PathBuf>) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let from = entry.path();
        if exclude.contains(&from) { continue; }
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to, exclude)?;
        } else if from.is_file() && !is_loose_font(&from) {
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
        let mut paths = BTreeSet::new();
        scene_paths(self.project, relative, &mut paths)?;
        for path in paths { self.archive_scene(&path)?; }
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

pub(crate) fn copy_script_with_meta(project: &Path, source: &Path, output: &Path) -> Result<(), String> {
    let meta = AssetMeta::sidecar_path(source);
    if meta.is_file() && !meta.canonicalize().is_ok_and(|path| path.starts_with(project)) {
        return Err(format!("script sidecar resolves outside the project: {}", meta.display()));
    }
    copy_asset_with_meta(source, output)
}

pub(crate) fn copy_asset_with_meta(source: &Path, output: &Path) -> Result<(), String> {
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
