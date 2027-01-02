//! `me-cli new` project scaffolding and `me-cli build` standalone Player packaging.

use crate::{audio_assets, audio_mixer_pack::AudioMixerPack, cook::{CookSummary, RuleTileVariantDependency}};
use crate::sprite_normals::SpritePayload;
use crate::package_scenes::{PackageScenes, is_scene};
use crate::font_pack::{FontPack, is_loose_font};
use crate::package_output::{hash_payload_file, stage_package};
use me_app::App;
use me_asset::{AssetMeta, ScriptAssetIndex, SpriteAtlasCatalog, is_script_asset};
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_project::audio_mixer::PROJECT_AUDIO_MIXER_REL_PATH;
use me_project::frame_pacing::{FRAME_PACING_PATH, ProjectFramePacing};
use me_project::player_settings::{PLAYER_SETTINGS_PATH, ProjectPlayerSettings};
use me_project::physics_layers::{PHYSICS_LAYERS_PATH, ProjectPhysicsLayers};
use me_project::quality_settings::{ProjectQualitySettings, QUALITY_SETTINGS_PATH};
use me_project::script_order::{ProjectScriptOrder, SCRIPT_ORDER_PATH};
use me_render::{Camera3D, DirectionalLight, MeshRenderer};
use me_scene::{SceneName, capture_scene_snapshot};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub(crate) mod windows_package;
pub(crate) mod texture_cache;
pub(crate) use windows_package::WindowsBuildOptions;
use windows_package::{NativeAssets, PlayerFiles};

pub(crate) struct NativePlayer {
    pub(crate) binary: String,
    pub(crate) payload: BTreeMap<String, String>,
    pub(crate) bundle_hash: Option<String>,
    pub(crate) desktop_files: Option<BTreeMap<PathBuf, String>>,
}

#[derive(Serialize)]
struct BuildManifest<'a> {
    project_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    application_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<&'a str>,
    target: String,
    player_binary: String,
    startup_scene: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    scenes: Vec<me_project::BuiltSceneEntry>,
    textures_cooked: usize,
    meshes_cooked: usize,
    total_triangles: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    animation_assets: Vec<String>,
    #[serde(skip_serializing_if = "<[RuleTileVariantDependency]>::is_empty")]
    rule_tile_variants: &'a [RuleTileVariantDependency],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")] rule_tile_payload: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")] shared_sprite_payload: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")] mesh_texture_payload: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")] texture_cache_payload: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")] texture_cache_sources: BTreeMap<&'a str, &'a str>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")] raw_image_payload: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")] navmesh_payload: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")] native_asset_payload: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")] player_payload: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")] bundle_player_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] desktop_files: Option<BTreeMap<PathBuf, String>>,
    fonts_packaged: usize,
    font_bytes: u64,
    font_sources: BTreeMap<&'a str, &'a BTreeSet<String>>,
    font_payload: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")] localization_payload: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    audio_mixer_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    input_actions_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    frame_pacing_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    player_settings_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    window_icon_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    physics_layers_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quality_settings_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    script_order_hash: Option<String>,
}

pub(crate) fn basic_scene(app: &mut App, name: String) -> me_scene::SceneAsset {
    app.world.spawn((
        SceneName("MainCamera".into()), Camera3D::default(),
        LocalTransform::from_trs(Vec3::new(0.0, 2.5, 6.0), me_base::Quat::from_rotation_x(-0.28), Vec3::ONE), WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Sun".into()), DirectionalLight::default(),
        LocalTransform::from_trs(Vec3::ZERO, me_base::Quat::from_rotation_arc(-Vec3::Z, DirectionalLight::default_direction()), Vec3::ONE), WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Ground".into()),
        MeshRenderer { mesh_id: 2, base_color: [0.45, 0.48, 0.52, 1.0], metallic: 0.05, roughness: 0.8, ..Default::default() },
        LocalTransform::from_trs(Vec3::ZERO, me_base::Quat::IDENTITY, Vec3::new(12.0, 1.0, 12.0)), WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("HeroCube".into()),
        MeshRenderer { mesh_id: 1, base_color: [0.9, 0.32, 0.2, 1.0], metallic: 0.2, roughness: 0.3, ..Default::default() },
        LocalTransform::from_translation(Vec3::new(0.0, 1.0, 0.0)), WorldTransform::IDENTITY,
    ));

    capture_scene_snapshot(&mut app.world, name)
}

pub(crate) fn write_starter_scripts(dir: &Path) -> std::io::Result<()> {
    std::fs::write(dir.join("scripts/sdk/mengine.d.ts"), me_scene::project_scripts::declarations())?;
    std::fs::write(dir.join("tsconfig.json"), me_scene::project_scripts::TSCONFIG)?;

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
    std::fs::write(dir.join("scripts/main.js"), starter_js)
}

#[derive(Debug)]
pub(crate) enum BuildError { ScenePreflight(me_project::ProjectError), AnimationPreflight(String), Other(String) }

impl From<String> for BuildError {
    fn from(message: String) -> Self { Self::Other(message) }
}

impl From<BuildError> for String {
    fn from(error: BuildError) -> Self {
        match error { BuildError::ScenePreflight(error) => error.to_string(), BuildError::AnimationPreflight(message) | BuildError::Other(message) => message }
    }
}

/// Cook a native asset package without using a local Player executable.
#[cfg(test)]
pub fn build_project(project_dir: &Path, out_dir: &Path, mixer: AudioMixerPack) -> Result<(CookSummary, PathBuf), BuildError> {
    build_native_project(project_dir, out_dir, mixer, "windows", |_| {
        Ok(NativePlayer { binary: "me-player.exe".into(), payload: BTreeMap::new(), bundle_hash: None, desktop_files: None })
    })
}

pub(crate) fn build_project_with_options(project_dir: &Path, out_dir: &Path, mixer: AudioMixerPack, options: WindowsBuildOptions) -> Result<(CookSummary, PathBuf), BuildError> {
    let player = PlayerFiles::read(options)?;
    build_native_project(project_dir, out_dir, mixer, "windows", |stage| {
        let payload = player.stage(stage)?;
        Ok(NativePlayer { binary: player.name, payload, bundle_hash: None, desktop_files: None })
    })
}

pub(crate) fn build_native_project(project_dir: &Path, out_dir: &Path, mixer: AudioMixerPack, target: &str,
    stage_player: impl FnOnce(&Path) -> Result<NativePlayer, String>) -> Result<(CookSummary, PathBuf), BuildError> {
    let settings_root = crate::editor_scenes::root(project_dir);
    let frame_pacing = ProjectFramePacing::load(settings_root).map_err(BuildError::ScenePreflight)?;
    let player_settings = ProjectPlayerSettings::load(settings_root).map_err(BuildError::ScenePreflight)?;
    let physics_layers = ProjectPhysicsLayers::load(settings_root).map_err(BuildError::ScenePreflight)?;
    let quality_settings = ProjectQualitySettings::load(settings_root).map_err(BuildError::ScenePreflight)?;
    let script_order = ProjectScriptOrder::load(settings_root).map_err(BuildError::ScenePreflight)?;
    let icon = player_settings.window_icon.map(|guid| {
        me_asset::window_icon::from_project(project_dir, guid).and_then(|pixels| me_asset::window_icon::packaged_png(&pixels))
            .map_err(|error| BuildError::ScenePreflight(me_project::ProjectError::at("InvalidWindowIcon", Path::new(PLAYER_SETTINGS_PATH), error)))
    }).transpose()?;
    let mut project_snapshot = None;
    if player_settings.splash.enabled && let Some(guid) = player_settings.splash.logo_guid {
        windows_package::validate_splash_logo_with(project_dir, guid, &mut project_snapshot)
            .map_err(|error| BuildError::ScenePreflight(me_project::ProjectError::at("InvalidSplashLogo", Path::new(PLAYER_SETTINGS_PATH), error)))?;
    }
    // The Editor already compiled before freezing its input snapshot. A normal CLI build owns this step itself.
    let creator_scripts = if crate::editor_scenes::root(project_dir) == project_dir {
        let compiled = me_project::creator_scripts::compile_if_enabled(project_dir).map_err(BuildError::ScenePreflight)?;
        if compiled { project_snapshot = None; }
        compiled
    } else { me_project::creator_scripts::enabled(project_dir).map_err(BuildError::ScenePreflight)? };
    let scenes = PackageScenes::read(project_dir, true)?;
    let mut native_assets = NativeAssets::collect_with(project_dir, &scenes.inputs, scenes.runtime_records(), &mut project_snapshot).map_err(BuildError::ScenePreflight)?;
    native_assets.add_scene_probes(&scenes.inputs, scenes.iter().map(|(path, _)| path)).map_err(BuildError::ScenePreflight)?;
    if scenes.template == Some(me_project::ProjectTemplate::CavernLantern) {
        native_assets.add_sample_notice(project_dir)?;
    }
    native_assets.add_prefabs(project_dir, scenes.runtime_prefabs.keys())?;
    let render_textures = crate::render_texture_pkg::RenderTexturePack::collect(project_dir, scenes.runtime_records()).map_err(BuildError::ScenePreflight)?;
    let mesh_textures = crate::mesh_texture_pkg::MeshTexturePack::collect(project_dir, scenes.runtime_records()).map_err(BuildError::ScenePreflight)?;
    let surface_shaders = crate::surface_shader_pack::SurfaceShaderPack::collect(project_dir, scenes.runtime_records()).map_err(BuildError::ScenePreflight)?;
    let raw_images = crate::raw_image_pkg::RawImagePack::collect(project_dir, scenes.runtime_records())?;
    let fonts = FontPack::collect(project_dir, true, scenes.runtime_records())?;
    let (mut summary, payload) = SpritePayload::cook_for_windows(project_dir, &scenes)?;
    scenes.materials.publish(&project_dir.join("Library/Cache"))?;
    summary.fonts_packaged = fonts.count();
    summary.font_bytes = fonts.bytes();
    Ok(stage_package(out_dir, |stage| {
        stage_player_settings(stage, frame_pacing, &player_settings, &physics_layers, &quality_settings, &script_order)?;
        if let Some(png) = icon {
            let path = stage.join(me_asset::window_icon::PACKAGE_PATH);
            std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| std::fs::write(&path, png)).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        render_textures.stage(stage).map_err(|error| error.to_string())?;
        let staged_shaders = surface_shaders.stage(project_dir, stage)?;
        publish_desktop(project_dir, stage, summary, payload, &fonts, &scenes, mixer, &raw_images, &mesh_textures, creator_scripts, native_assets, staged_shaders, &player_settings, target, stage_player)
    })?)
}

fn publish_desktop(project_dir: &Path, out_dir: &Path, summary: CookSummary, payload: SpritePayload, fonts: &FontPack, scenes: &PackageScenes, mixer: AudioMixerPack, raw_images: &crate::raw_image_pkg::RawImagePack, mesh_textures: &crate::mesh_texture_pkg::MeshTexturePack, creator_scripts: bool, native_assets: NativeAssets, staged_shaders: std::collections::BTreeMap<String, String>, player_settings: &ProjectPlayerSettings, target: &str,
    stage_player: impl FnOnce(&Path) -> Result<NativePlayer, String>) -> Result<(CookSummary, PathBuf), String> {
    let raw_image_payload = raw_images.stage(out_dir)?;
    let textures = raw_images.generic_cache_files(&summary.texture_cache_files);
    let texture_files = textures.values().map(|path| path.to_path_buf()).collect();
    let texture_cache_sources = textures.into_iter().map(|(name, path)| {
        let key = path.file_stem().and_then(|stem| stem.to_str()).ok_or_else(|| format!("Invalid texture cache path: {}", path.display()))?;
        Ok((name, key))
    }).collect::<Result<_, String>>()?;
    let cache_src = project_dir.join("Library").join("Cache");
    if cache_src.exists() || !summary.audio.is_empty() {
        let atlas_cache = SpriteAtlasCatalog::index_path(project_dir);
        let mut excluded: BTreeSet<_> = summary.audio.iter().filter_map(|clip| clip.stream_cache_path(&cache_src)).collect();
        excluded.extend(atlas_cache.parent().map(Path::to_path_buf));
        let material_table = cache_src.join(me_asset::physics_material_2d::cook::TABLE_PATH);
        excluded.insert(material_table.parent().expect("material table directory").to_owned());
        copy_dir_recursive(&cache_src, &out_dir.join("Library/Cache"), &excluded, Some((&cache_src, &texture_files)))?;
        audio_assets::stage_windows(&cache_src, out_dir, &summary.audio)?;
    }
    let scripts = project_dir.join("scripts");
    if scripts.is_dir() {
        copy_dir_recursive(&scripts, &out_dir.join("scripts"), &BTreeSet::new(), None)?;
    }

    let script_root = project_dir.canonicalize().map_err(|error| error.to_string())?;
    let input_actions_hash = stage_input_actions(&script_root, out_dir)?.as_deref().map(hash_payload_file).transpose()?;
    let [frame_pacing_hash, player_settings_hash, physics_layers_hash, quality_settings_hash, script_order_hash] =
        hash_settings_files(out_dir, [FRAME_PACING_PATH, PLAYER_SETTINGS_PATH, PHYSICS_LAYERS_PATH, QUALITY_SETTINGS_PATH, SCRIPT_ORDER_PATH])?;
    let mut script_payload = BTreeMap::new();
    for (relative, source) in ScriptAssetIndex::source_files(&script_root).map_err(|error| error.to_string())? {
        let relative = Path::new(&relative);
        if creator_scripts && relative.starts_with(me_project::creator_scripts::SOURCE_DIR) { continue; }
        if !relative.starts_with("scripts") {
            copy_script_with_meta(&script_root, &source, &out_dir.join(relative))?;
        }
        // Retire both halves of moved scripts. A stale sidecar makes a GUID ambiguous on the next launch.
        if AssetMeta::sidecar_path(&out_dir.join(relative)).is_file() {
            for path in [relative.to_owned(), AssetMeta::sidecar_path(relative)] {
                let key = path.to_string_lossy().replace('\\', "/");
                windows_package::checked_asset_path(&key)?;
                script_payload.insert(key, hash_payload_file(&out_dir.join(path))?);
            }
        }
    }

    scenes.archive(project_dir, out_dir)?;
    let mut startup = scenes.startup.clone();
    if scenes.inputs.join(me_project::PROJECT_FILE).is_file() {
        let project = me_project::Project::open(&scenes.inputs).map_err(|err| err.to_string())?;
        let mut manifest = project.manifest;
        let entry = Path::new(&manifest.script_entry);
        if is_script_asset(entry) {
            if creator_scripts && entry.starts_with(me_project::creator_scripts::SOURCE_DIR) {
                return Err(format!("CreatorScriptsCompileFailed: native Player script entry {} points to uncompiled Creator source", entry.display()));
            }
            let source = me_project::contained_file(&script_root, entry, "ScriptMissing").map_err(|err| err.to_string())?;
            copy_script_with_meta(&script_root, &source, &out_dir.join(entry))?;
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
    let localization_payload = summary.localization.stage(out_dir)?;
    mixer.stage(out_dir).map_err(|error| format!("{PROJECT_AUDIO_MIXER_REL_PATH}: {error}"))?;
    let mixer_path = out_dir.join(PROJECT_AUDIO_MIXER_REL_PATH);
    let audio_mixer_hash = mixer_path.is_file().then(|| hash_payload_file(&mixer_path)).transpose()?;
    let variant_sources: BTreeSet<_> = summary.rule_tile_variant_dependencies.iter().flat_map(|variant| {
        [variant.variant_path.as_str(), variant.base_path.as_str()].into_iter().chain(variant.sprites.iter().map(|dep| dep.sprite_path.as_str()))
    }).collect();
    let mut rule_tile_payload = std::collections::BTreeMap::new();
    for relative in variant_sources {
        for path in [relative.to_owned(), format!("{relative}.meta")] {
            let hash = hash_payload_file(&out_dir.join(&path))?;
            rule_tile_payload.insert(path, hash);
        }
    }

    let mut shared_sprite_payload = std::collections::BTreeMap::new();
    for relative in &payload.authored.shared_sprite_assets {
        for path in [relative.clone(), format!("{relative}.meta")] {
            shared_sprite_payload.insert(path.clone(), hash_payload_file(&out_dir.join(&path))?);
        }
    }

    let project_name = project_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("MEngineApp")
        .to_string();
    let mesh_texture_payload = mesh_textures.stage(project_dir, out_dir)?;
    let mut native_asset_payload = native_assets.stage(project_dir, &scenes.inputs, out_dir)?;
    native_asset_payload.extend(script_payload);
    for (path, hash) in staged_shaders {
        if hash_payload_file(&out_dir.join(&path))? != hash { return Err(format!("Conflicting staged surface shader: {path}")); }
        native_asset_payload.insert(path, hash);
    }
    let material_aliases = format!("Library/Cache/{}", me_scene::physics_material_2d::RUNTIME_PREFAB_ALIASES);
    if out_dir.join(&material_aliases).is_file() {
        let hash = hash_payload_file(&out_dir.join(&material_aliases))?;
        native_asset_payload.insert(material_aliases, hash);
    }
    native_asset_payload.extend(crate::project_data_pack::stage(project_dir, out_dir, crate::project_data_pack::Sidecars::Original)
        .map_err(|error| error.to_string())?);
    let player = stage_player(out_dir)?;
    if script_order_hash.is_some() {
        me_asset::ScriptExecutionOrder::load(out_dir).map_err(|error| error.to_string())?;
    }
    let manifest = BuildManifest {
        project_name,
        application_id: player_settings.application_id.as_deref(),
        version: player_settings.version.as_deref(),
        target: target.into(),
        player_binary: player.binary,
        startup_scene: startup.to_string_lossy().replace('\\', "/"),
        scenes: scenes.catalog.as_ref().map(|catalog| catalog.enabled().iter().enumerate().map(|(index, entry)| me_project::BuiltSceneEntry {
            build_index: index as u32, guid: entry.guid, short_name: entry.short_name.clone(), source_path: entry.path.clone(),
            bundle_path: packaged_scene(out_dir, PathBuf::from(&entry.path)).to_string_lossy().replace('\\', "/"),
        }).collect()).unwrap_or_default(),
        textures_cooked: summary.textures_cooked,
        meshes_cooked: summary.meshes_cooked,
        total_triangles: summary.total_triangles,
        animation_assets: payload.authored.animation_payload_files(),
        rule_tile_variants: &summary.rule_tile_variant_dependencies,
        rule_tile_payload,
        shared_sprite_payload,
        mesh_texture_payload,
        texture_cache_payload: texture_cache::hashes(out_dir, &texture_files)?,
        texture_cache_sources,
        raw_image_payload,
        navmesh_payload: scenes.navigation.hashes(),
        native_asset_payload,
        player_payload: player.payload,
        bundle_player_hash: player.bundle_hash,
        desktop_files: player.desktop_files,
        fonts_packaged: summary.fonts_packaged,
        font_bytes: summary.font_bytes,
        font_sources: fonts.sources(),
        font_payload: fonts.payload_hashes(),
        localization_payload,
        audio_mixer_hash,
        input_actions_hash,
        frame_pacing_hash,
        player_settings_hash,
        window_icon_hash: player_settings.window_icon.map(|_| hash_payload_file(&out_dir.join(me_asset::window_icon::PACKAGE_PATH))).transpose()?,
        physics_layers_hash,
        quality_settings_hash,
        script_order_hash,
    };
    let manifest_path = out_dir.join("build-manifest.ron");
    let ron_str = ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(&manifest_path, ron_str).map_err(|e| e.to_string())?;
    Ok((summary, manifest_path))
}

pub(crate) fn stage_frame_pacing(settings: ProjectFramePacing, output: &Path) -> me_project::Result<()> {
    stage_player_file(&settings, FRAME_PACING_PATH, output)
}

fn stage_player_settings(stage: &Path, frame_pacing: ProjectFramePacing, player_settings: &ProjectPlayerSettings, physics_layers: &ProjectPhysicsLayers, quality_settings: &ProjectQualitySettings, script_order: &ProjectScriptOrder) -> Result<(), String> {
    stage_frame_pacing(frame_pacing, stage)
        .and_then(|()| stage_player_file(player_settings, PLAYER_SETTINGS_PATH, stage))
        .and_then(|()| stage_player_file(physics_layers, PHYSICS_LAYERS_PATH, stage))
        .and_then(|()| stage_player_file(quality_settings, QUALITY_SETTINGS_PATH, stage))
        .and_then(|()| stage_player_file(script_order, SCRIPT_ORDER_PATH, stage))
        .map_err(|error| error.to_string())
}

fn hash_settings_files<const N: usize>(out_dir: &Path, paths: [&str; N]) -> Result<[Option<String>; N], String> {
    let mut hashes = [const { None }; N];
    for (slot, rel) in hashes.iter_mut().zip(paths) {
        let path = out_dir.join(rel);
        if path.is_file() { *slot = Some(hash_payload_file(&path)?); }
    }
    Ok(hashes)
}

fn stage_player_file<T: serde::Serialize + Default + PartialEq>(settings: &T, relative: &str, output: &Path) -> me_project::Result<()> {
    if settings == &T::default() { return Ok(()); }
    let destination = output.join(relative);
    std::fs::create_dir_all(destination.parent().expect("player settings directory"))
        .map_err(|error| me_project::ProjectError::at("WritePlayerSettingsFailed", &destination, error))?;
    me_project::atomic_ron(&destination, settings, false)
}

pub(crate) fn stage_input_actions(project: &Path, output: &Path) -> Result<Option<PathBuf>, String> {
    let relative = Path::new(me_platform::action_model::INPUT_ACTIONS_PATH);
    let Some(source) = crate::font_pack::regular_source(project, relative)? else { return Ok(None); };
    let destination = output.join(relative);
    std::fs::create_dir_all(destination.parent().expect("input settings directory")).map_err(|error| error.to_string())?;
    std::fs::copy(&source, &destination).map_err(|error| format!("{}: {error}", source.display()))?;
    Ok(Some(destination))
}

fn copy_dir_recursive(src: &Path, dst: &Path, exclude: &BTreeSet<PathBuf>, cache: Option<(&Path, &BTreeSet<PathBuf>)>) -> Result<(), String> {
    let src_meta = std::fs::symlink_metadata(src).map_err(|e| format!("{}: {e}", src.display()))?;
    if me_project::cache_paths::is_reparse_or_symlink(&src_meta) || !src_meta.is_dir() {
        return Err(format!("refusing symlink or non-directory while copying: {}", src.display()));
    }
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", src.display()))?;
        let name = entry.file_name();
        if cache.is_some_and(|(root, _)| root == src) && (name == "fast_v4" || cfg!(windows) && name.eq_ignore_ascii_case("fast_v4")) { continue; }
        let from = entry.path();
        if exclude.contains(&from) || crate::physics_material_pack::loose_source(&from) || crate::surface_shader_pack::is_file(&from) { continue; }
        let meta = std::fs::symlink_metadata(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        if me_project::cache_paths::is_reparse_or_symlink(&meta) {
            return Err(format!("refusing symlink or reparse point while copying: {}", from.display()));
        }
        let to = dst.join(name);
        if meta.is_dir() {
            copy_dir_recursive(&from, &to, exclude, cache)?;
        } else if meta.is_file() && !is_loose_font(&from) && !crate::navmesh_pack::is_navmesh_payload(&from) && !crate::render_texture_pkg::loose_render_texture(&from) {
            if cache.is_some_and(|(root, current)| texture_cache::stale(root, current, &from)) { continue; }
            std::fs::copy(&from, &to).map_err(|e| format!("{}: {e}", from.display()))?;
        }
    }
    Ok(())
}

fn packaged_scene(output: &Path, relative: PathBuf) -> PathBuf {
    let binary = relative.with_extension("bin");
    if is_scene(&relative, ".mscene.ron") && output.join(&binary).is_file() { binary } else { relative }
}

pub(crate) fn copy_script_with_meta(project: &Path, source: &Path, output: &Path) -> Result<(), String> {
    stage_script_with_meta(project, source, output, None)
}

pub(crate) fn stage_script_with_meta(project: &Path, source: &Path, output: &Path, javascript: Option<&str>) -> Result<(), String> {
    let meta = AssetMeta::sidecar_path(source);
    if meta.is_file() && !meta.canonicalize().is_ok_and(|path| path.starts_with(project)) {
        return Err(format!("script sidecar resolves outside the project: {}", meta.display()));
    }
    stage_asset_with_meta(source, output, javascript.map(str::as_bytes))
}

pub(crate) fn copy_asset_with_meta(source: &Path, output: &Path) -> Result<(), String> {
    stage_asset_with_meta(source, output, None)
}

fn stage_asset_with_meta(source: &Path, output: &Path, contents: Option<&[u8]>) -> Result<(), String> {
    let copy = |from: &Path, to: &Path| std::fs::copy(from, to).map_err(|err| format!("{}: {err}", from.display()));
    if let Some(parent) = output.parent() { std::fs::create_dir_all(parent).map_err(|err| err.to_string())?; }
    if let Some(bytes) = contents { std::fs::write(output, bytes).map_err(|err| format!("{}: {err}", output.display()))?; }
    else { copy(source, output)?; }
    let meta = AssetMeta::sidecar_path(source);
    if meta.is_file() { copy(&meta, &AssetMeta::sidecar_path(output))?; }
    Ok(())
}

#[cfg(test)]
mod script_package_tests {
    use super::*;

    #[test]
    fn creator_compiler_failure_blocks_windows_build_before_packaging() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path().join("project");
        let package = stage.path().join("package");
        std::fs::create_dir_all(project.join(me_project::creator_scripts::SETTINGS_PATH)).unwrap();
        let mixer = AudioMixerPack::preflight(&project).unwrap();
        let error = build_project(&project, &package, mixer).unwrap_err();
        assert!(matches!(error, BuildError::ScenePreflight(error) if error.code == "CreatorScriptsSettingsUnreadable"));
        assert!(!package.exists());
    }

    #[test]
    fn package_input_actions_preserves_bytes_and_accepts_missing_baseline() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path().join("project");
        let package = stage.path().join("package");
        let relative = me_platform::action_model::INPUT_ACTIONS_PATH;
        let source = project.join(relative);
        assert!(stage_input_actions(&project, &package).unwrap().is_none());
        assert!(!package.exists());
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        let bytes = b"\xef\xbb\xbf(\r\n    // keep authored bytes\r\n    maps: [],\r\n)\r\n";
        std::fs::write(&source, bytes).unwrap();
        assert_eq!(stage_input_actions(&project, &package).unwrap(), Some(package.join(relative)));
        assert_eq!(std::fs::read(package.join(relative)).unwrap(), bytes);
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
    }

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

        let scratch = "Library/Cache/fast_v4/.mengine-stage-fixture/texture.bin";
        let other_cache = "Library/Cache/other/fast_v4/keep.bin";
        let other_script = "scripts/fast_v4/keep.txt";
        for relative in [scratch, other_cache, other_script] {
            let path = project.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, relative.as_bytes()).unwrap();
        }

        build_project(&project, &package, AudioMixerPack::preflight(&project).unwrap()).unwrap();
        assert!(!package.join("Library/Cache/fast_v4").exists());
        assert_eq!(std::fs::read(project.join(scratch)).unwrap(), scratch.as_bytes());
        for relative in [other_cache, other_script] {
            assert_eq!(std::fs::read(package.join(relative)).unwrap(), relative.as_bytes());
        }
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

        let source = me_project::Project::open(&project).unwrap();
        let first = source.scene_list().unwrap().catalog.startup().unwrap().guid;
        let mut manifest = source.manifest;
        let add_scene = |name: &str, enabled: bool| {
            let path = format!("{pack}/scenes/{name}.mscene.ron");
            let guid = me_base::AssetGuid::from_hash(path.as_bytes());
            let absolute = project.join(&path);
            if enabled { std::fs::copy(project.join(&scene), &absolute).unwrap(); }
            else { std::fs::write(&absolute, "invalid disabled scene").unwrap(); }
            std::fs::write(AssetMeta::sidecar_path(&absolute), format!("(guid: {}, importer: Scene)", ron::to_string(&guid).unwrap())).unwrap();
            me_project::ProjectSceneEntry { guid, path, enabled }
        };
        let second = add_scene("ASecond", true);
        let disabled = add_scene("Draft", false);
        manifest.scenes = Some(vec![disabled.clone(), me_project::ProjectSceneEntry { guid: first, path: scene, enabled: true }, second.clone()]);
        me_project::atomic_ron(&project.join(me_project::PROJECT_FILE), &manifest, true).unwrap();
        let listed_package = stage.path().join("listed-package");
        build_project(&project, &listed_package, AudioMixerPack::preflight(&project).unwrap()).unwrap();
        let packaged = me_project::Project::open(&listed_package).unwrap();
        let catalog = me_project::RuntimeSceneCatalog::from_build(&packaged).unwrap().unwrap();
        assert_eq!(catalog.enabled().iter().map(|entry| entry.guid).collect::<Vec<_>>(), [first, second.guid]);
        for entry in catalog.enabled() { assert!(listed_package.join(entry.load_path()).is_file()); }
        assert!(!listed_package.join(&disabled.path).exists());
        assert!(!listed_package.join(&disabled.path).with_extension("bin").exists());
    }
}
