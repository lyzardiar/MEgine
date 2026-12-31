//! Android runtime VFS preflight and staging, independent of the APK toolchain.

mod scripts;
mod settings;
mod audio;
mod prefabs;
#[cfg(test)]
mod tests;

pub(crate) use settings::validate_package;
pub(crate) use settings::Orientation;

use crate::{audio_mixer_pack::AudioMixerPack, build_cmd::copy_script_with_meta, cook::CookSummary, font_pack::{FontPack, regular_source},
    sprite_normals::SpritePayload, web_build::WebBuildError as BuildError, web_manifest::{ScenePlan, slash}};
use serde::Serialize;
use me_project::frame_pacing::ProjectFramePacing;
use settings::Settings;
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

const FALLBACK_FONT: &str = "assets/fonts/me-ui-fallback.ttf";
const FALLBACK_FONT_BYTES: &[u8] = include_bytes!("../../me-ui/assets/fonts/engine-builtin-sans.ttf");

pub(crate) struct AndroidPayload {
    pub(crate) scenes: ScenePlan,
    pub(crate) settings: Settings,
    pub(crate) package_id: String,
    pub(crate) app_slug: String,
    frame_pacing: ProjectFramePacing,
    sprites: SpritePayload,
    mesh_textures: crate::mesh_texture_pkg::MeshTexturePack,
    surface_shaders: crate::surface_shader_pack::SurfaceShaderPack,
    render_textures: crate::render_texture_pkg::RenderTexturePack,
    prefabs: prefabs::Prefabs,
    skinned: crate::web_build::SkinnedMeshes,
    static_meshes: crate::web_build::StaticMeshes,
    scripts: BTreeMap<String, PathBuf>,
    fonts: FontPack,
    input_settings: Option<PathBuf>,
    audio: audio::Audio,
    mixer: AudioMixerPack,
}

impl AndroidPayload {
    pub(crate) fn preflight(root: &Path, startup: Option<&Path>, package_id: Option<&str>) -> Result<Self, BuildError> {
        let mixer = AudioMixerPack::preflight(root)?;
        let mut scenes = ScenePlan::read_android(root, startup)?;
        let prefabs = prefabs::Prefabs::collect(root, &mut scenes)?;
        let records = || scenes.records().chain(prefabs.records());
        let assets = || scenes.assets().chain(prefabs.records().map(|(_, prefab)| prefab));
        let render_textures = crate::render_texture_pkg::RenderTexturePack::collect(root, records())
            .map_err(|error| BuildError::scene(&error.code, error.message))?;
        let mesh_textures = crate::mesh_texture_pkg::MeshTexturePack::collect(root, records())
            .map_err(|error| BuildError::scene(&error.code, error.message))?;
        let surface_shaders = crate::surface_shader_pack::SurfaceShaderPack::collect(root, records())
            .map_err(|error| BuildError::scene(&error.code, error.message))?;
        let skinned = crate::web_build::SkinnedMeshes::collect(root, records()).map_err(asset_error)?;
        let static_meshes = crate::web_build::StaticMeshes::collect(root, records()).map_err(asset_error)?;
        let mut settings = Settings::load(root)?;
        let frame_pacing = ProjectFramePacing::load(root).map_err(|error| BuildError::new(3, "InvalidFramePacing",
            error.to_string(), "Fix or remove ProjectSettings/FramePacing.ron and rebuild."))?;
        let slug = settings::slug(scenes.project_name());
        let package_id = package_id.map(str::to_owned).or_else(|| settings.package_id.clone()).unwrap_or_else(|| format!("com.mengine.{slug}"));
        settings.package_id = Some(package_id.clone());
        let app_slug = slug.replace('_', "-");
        let sprites = SpritePayload::preflight_android(root, scenes.startup(), records()).map_err(asset_error)?;
        let scripts = scripts::collect(root, scenes.script_entry(), assets()).map_err(|error| {
            BuildError::new(3, "ScriptPreflightFailed", error, "Check the configured scripts and their relative imports.")
        })?;
        let fonts = FontPack::collect(root, true, records()).map_err(asset_error)?;
        let input_settings = regular_source(root, Path::new("ProjectSettings/InputActions.ron")).map_err(asset_error)?;
        let audio = audio::Audio::collect(root, assets()).map_err(asset_error)?;
        Ok(Self { scenes, settings, package_id, app_slug, frame_pacing, sprites, render_textures, mesh_textures, surface_shaders, prefabs, skinned, static_meshes, scripts, fonts, input_settings, audio, mixer })
    }

    pub(crate) fn stage(self, root: &Path, payload: &Path, cache: PathBuf) -> Result<StagedPayload, BuildError> {
        let Self { mut scenes, settings, package_id, app_slug, frame_pacing, sprites, render_textures, mesh_textures, surface_shaders, prefabs, skinned, static_meshes, scripts, fonts, input_settings, audio, mixer } = self;
        let (mut summary, sprites) = sprites.cook_mobile(root, cache.clone()).map_err(asset_error)?;
        scenes.materials.publish(&cache).map_err(asset_error)?;
        let cooked_sprites = sprites.stage_assets(root, payload, &summary).map_err(asset_error)?;
        audio.stage(&cache, payload).map_err(asset_error)?;
        for (relative, source) in scripts {
            copy_script_with_meta(root, &source, &payload.join(relative)).map_err(asset_error)?;
        }
        fonts.stage(payload).map_err(BuildError::io)?;
        summary.fonts_packaged = fonts.count();
        summary.font_bytes = fonts.bytes();
        if stage_fallback_font(payload)? {
            summary.fonts_packaged += 1;
            summary.font_bytes += FALLBACK_FONT_BYTES.len() as u64;
        }
        let settings_path = payload.join(settings::SETTINGS_PATH);
        fs::create_dir_all(settings_path.parent().expect("Android settings has a parent")).map_err(BuildError::io)?;
        me_project::atomic_ron(&settings_path, &settings, false).map_err(BuildError::io)?;
        if let Some(source) = input_settings {
            fs::copy(source, payload.join("ProjectSettings/InputActions.ron")).map_err(BuildError::io)?;
        }
        let startup = scenes.archive_android(root, payload, cooked_sprites)?;
        prefabs.stage(payload)?;
        skinned.stage(root, payload).map_err(asset_error)?;
        static_meshes.stage(root, payload).map_err(asset_error)?;
        mixer.stage(payload).map_err(BuildError::io)?;
        render_textures.stage(payload).map_err(BuildError::io)?;
        mesh_textures.stage(root, payload).map_err(BuildError::io)?;
        surface_shaders.stage(root, payload).map_err(BuildError::io)?;
        crate::project_data_pack::stage(root, payload, crate::project_data_pack::Sidecars::Portable).map_err(|error| asset_error(error.to_string()))?;
        crate::build_cmd::stage_frame_pacing(frame_pacing, payload).map_err(BuildError::io)?;
        write_index(payload, &startup)?;
        Ok(StagedPayload { startup, settings, package_id, app_slug, scenes, summary })
    }
}

fn stage_fallback_font(payload: &Path) -> Result<bool, BuildError> {
    let target = payload.join(FALLBACK_FONT);
    if target.is_file() { return Ok(false); }
    fs::create_dir_all(target.parent().expect("fallback font parent")).map_err(BuildError::io)?;
    fs::write(&target, FALLBACK_FONT_BYTES).map_err(BuildError::io)?;
    me_asset::AssetMeta::for_path(FALLBACK_FONT, me_asset::ImporterKind::Font).write(&target).map_err(BuildError::io)?;
    Ok(true)
}

pub(crate) struct StagedPayload {
    pub(crate) startup: String,
    pub(crate) settings: Settings,
    pub(crate) package_id: String,
    pub(crate) app_slug: String,
    pub(crate) scenes: ScenePlan,
    pub(crate) summary: CookSummary,
}

fn asset_error(error: String) -> BuildError {
    if let Some(error) = crate::web_build::animation_error(&error) { return error; }
    BuildError::new(3, "AssetCookFailed", error, "Inspect the reported project asset and sidecar.")
}

const INDEX: &str = "asset-index.ron";

#[derive(Serialize)]
struct Index<'a> { schema_version: u32, startup_scene: &'a str, files: Vec<FileEntry> }

#[derive(Serialize)]
struct FileEntry { vfs_path: String, bytes: u64, blake3: String }

fn write_index(payload: &Path, startup: &str) -> Result<(), BuildError> {
    let mut files = BTreeMap::new();
    index_directory(payload, payload, &mut files).map_err(BuildError::io)?;
    let value = Index { schema_version: 1, startup_scene: startup, files: files.into_values().collect() };
    me_project::atomic_ron(&payload.join(INDEX), &value, false).map_err(BuildError::io)
}

fn index_directory(root: &Path, directory: &Path, files: &mut BTreeMap<String, FileEntry>) -> std::io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if crate::font_pack::reparse(&meta) { return Err(std::io::Error::other(format!("unexpected staged link {}", path.display()))); }
        if meta.is_dir() {
            index_directory(root, &path, files)?;
        } else if meta.is_file() {
            let relative = slash(path.strip_prefix(root).expect("indexed file is in payload"));
            if relative == INDEX { continue; }
            if crate::physics_material_pack::loose_source(&path) { return Err(std::io::Error::other(format!("PhysicsMaterial2DSourceInPackage: {relative}"))); }
            if relative == "Save" || relative.starts_with("Save/") || relative.contains(':') || relative.chars().any(char::is_control) {
                return Err(std::io::Error::other(format!("invalid Android VFS path {relative:?}")));
            }
            let mut hash = blake3::Hasher::new();
            hash.update_reader(fs::File::open(&path)?)?;
            files.insert(relative.clone(), FileEntry { vfs_path: relative, bytes: meta.len(), blake3: hash.finalize().to_hex().to_string() });
        }
    }
    Ok(())
}
