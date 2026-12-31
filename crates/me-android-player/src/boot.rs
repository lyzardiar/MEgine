use std::{collections::{BTreeMap, BTreeSet}, io::Read, sync::Arc};

use me_base::AssetGuid;
use me_platform::{Vfs, VfsError, VfsMount, vfs::normalize_virtual_path};
use me_project::{PROJECT_FILE, ProjectManifest};
use me_project::frame_pacing::{FRAME_PACING_PATH, ProjectFramePacing};
use serde::{Deserialize, Serialize};

use crate::{BootError, BootStage, ErrorCode};

pub const ASSET_INDEX: &str = "asset-index.ron";
const BUILD_MANIFEST: &str = "build-manifest.ron";
use me_project::android_permissions::{ANDROID_SETTINGS_PATH as ANDROID_SETTINGS, validate_android_permissions};
const FALLBACK_FONT: &str = "assets/fonts/me-ui-fallback.ttf";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AndroidAssetIndex {
    pub schema_version: u32,
    pub startup_scene: String,
    pub files: Vec<AndroidAssetEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AndroidAssetEntry {
    pub vfs_path: String,
    pub bytes: u64,
    pub blake3: String,
}

#[derive(Deserialize)]
struct BuildManifest {
    schema_version: u32,
    target: String,
    #[serde(default)]
    build_id: String,
    startup_scene: String,
    scenes: Vec<RuntimeScene>,
    #[serde(default)]
    texture_payload: BTreeMap<String, String>,
}

#[derive(Deserialize)]
pub struct RuntimeScene {
    pub build_index: u32,
    pub guid: AssetGuid,
    pub short_name: String,
    pub source_path: String,
    pub bundle_path: String,
}

#[derive(Deserialize)]
struct AndroidSettings {
    schema_version: u32,
    version_code: u32,
    #[serde(default)]
    permissions: Vec<String>,
}

pub struct BootAssets {
    pub index: AndroidAssetIndex,
    pub project: ProjectManifest,
    pub build_id: String,
    pub texture_payload: BTreeMap<String, String>,
    pub scenes: Vec<RuntimeScene>,
    pub permissions: Vec<String>,
    pub frame_pacing: ProjectFramePacing,
    pub vfs: Vfs,
}

/// Keep only the verified APK catalog as the source of project textures. A
/// scene without maps can still spawn a textured Prefab later in the session.
#[cfg(any(target_os = "android", test))]
pub(crate) enum MeshTextureIndex {
    Pending(Arc<Vfs>, Vec<String>),
    Ready(me_asset::mesh_texture::Index),
}

#[cfg(any(target_os = "android", test))]
impl MeshTextureIndex {
    pub(crate) fn for_world(&mut self, world: &me_ecs::World) -> Result<Option<&me_asset::mesh_texture::Index>, String> {
        if !me_scene::mesh_textures::runtime::has_references(world) { return Ok(None); }
        if let Self::Pending(vfs, paths) = self {
            *self = Self::Ready(me_asset::mesh_texture::Index::from_vfs(vfs, paths.iter())?);
        }
        let Self::Ready(index) = self else { unreachable!() };
        Ok(Some(index))
    }
}

impl BootAssets {
    /// Verify the packaged payload before exposing it to the scene and script loaders.
    pub fn load(apk: Arc<dyn VfsMount>) -> Result<Self, BootError> {
        let index = AndroidAssetIndex::load(apk.as_ref())?;
        let paths: BTreeSet<_> = index.files.iter().map(|entry| entry.vfs_path.as_str()).collect();
        for path in [PROJECT_FILE, BUILD_MANIFEST, ANDROID_SETTINGS, FALLBACK_FONT, index.startup_scene.as_str()] {
            if !paths.contains(path) {
                return Err(asset_error(path, false, "required path is absent from the APK asset index"));
            }
        }
        for entry in &index.files { entry.verify(apk.as_ref())?; }
        let mut vfs = Vfs::new();
        let mount = IndexedMount { apk, paths: paths.into_iter().map(str::to_owned).collect() };
        vfs.mount(0, Arc::new(mount));
        let project = ProjectManifest::from_ron_bytes(&vfs.read_bytes(PROJECT_FILE).map_err(|e| manifest_error(PROJECT_FILE, e))?)
            .map_err(|error| manifest_error(PROJECT_FILE, error))?;
        let build: BuildManifest = read_ron(&vfs, BUILD_MANIFEST)?;
        let settings: AndroidSettings = read_ron(&vfs, ANDROID_SETTINGS)?;
        if project.startup_scene != index.startup_scene {
            return Err(manifest_error(PROJECT_FILE, "startup_scene disagrees with the asset index"));
        }
        if build.schema_version != 1 || build.target != "android-apk" || build.startup_scene != index.startup_scene {
            return Err(manifest_error(BUILD_MANIFEST, "unsupported schema, target or inconsistent startup scene"));
        }
        let mut unique_paths = BTreeSet::new();
        let mut unique_guids = BTreeSet::new();
        for (position, scene) in build.scenes.iter().enumerate() {
            if scene.build_index as usize != position || !scene.bundle_path.ends_with(".mscene.bin") || !vfs.exists(&scene.bundle_path)
                || !package_path(&scene.bundle_path) || !package_path(&scene.source_path) || scene.short_name.is_empty()
                || scene.guid.is_zero() || !unique_guids.insert(scene.guid) || !unique_paths.insert(&scene.bundle_path) {
                return Err(manifest_error(BUILD_MANIFEST, format!("invalid scene catalog entry at build index {position}")));
            }
        }
        if !unique_paths.contains(&index.startup_scene) {
            return Err(manifest_error(BUILD_MANIFEST, "startup scene is absent from the catalog"));
        }
        if settings.schema_version != 1 || settings.version_code == 0 {
            return Err(manifest_error(ANDROID_SETTINGS, "unsupported schema or zero version_code"));
        }
        validate_android_permissions(&settings.permissions).map_err(|error| manifest_error(ANDROID_SETTINGS, error))?;
        let frame_pacing = if vfs.exists(FRAME_PACING_PATH) {
            let bytes = vfs.read_bytes(FRAME_PACING_PATH).map_err(|error| manifest_error(FRAME_PACING_PATH, error))?;
            ProjectFramePacing::from_ron(&bytes).map_err(|error| manifest_error(FRAME_PACING_PATH, error))?
        } else { ProjectFramePacing::default() };
        Ok(Self { index, project, build_id: build.build_id, texture_payload: build.texture_payload, scenes: build.scenes,
            permissions: settings.permissions, frame_pacing, vfs })
    }
}

impl AndroidAssetIndex {
    fn load(apk: &dyn VfsMount) -> Result<Self, BootError> {
        let error = |message: &str| BootError::new(BootStage::VfsMount, ErrorCode::VfsMountFailed, message).at(ASSET_INDEX);
        let mut bytes = Vec::new();
        const MAX_INDEX_BYTES: u64 = 16 << 20;
        apk.open_reader(ASSET_INDEX).and_then(|asset| asset.take(MAX_INDEX_BYTES + 1).read_to_end(&mut bytes).map_err(Into::into))
            .map_err(|cause| error(&cause.to_string()))?;
        if bytes.len() as u64 > MAX_INDEX_BYTES { return Err(error("asset index exceeds 16 MiB")); }
        let index: Self = ron::de::from_bytes(&bytes).map_err(|cause| error(&cause.to_string()))?;
        if index.schema_version != 1 || !index.startup_scene.ends_with(".mscene.bin") || !package_path(&index.startup_scene) {
            return Err(error("unsupported index schema or invalid startup_scene"));
        }
        let mut seen = BTreeSet::new();
        for entry in &index.files {
            if !package_path(&entry.vfs_path) || !seen.insert(&entry.vfs_path) {
                return Err(error(&format!("invalid or duplicate indexed path: {}", entry.vfs_path)));
            }
            if blake3::Hash::from_hex(&entry.blake3).is_err() {
                return Err(error(&format!("invalid BLAKE3 for {}", entry.vfs_path)));
            }
        }
        Ok(index)
    }
}

impl AndroidAssetEntry {
    fn verify(&self, apk: &dyn VfsMount) -> Result<(), BootError> {
        let path = self.vfs_path.as_str();
        let io_error = |error: VfsError| asset_error(path, false, error);
        let stamp = apk.stamp(path).map_err(io_error)?;
        if stamp.len != self.bytes {
            return Err(asset_error(path, true, format!("expected {} bytes, found {}", self.bytes, stamp.len)));
        }
        let mut source = apk.open_reader(path).map_err(io_error)?;
        let mut hash = blake3::Hasher::new();
        if path.ends_with(".mcook") {
            let mut magic = [0; 8];
            source.read_exact(&mut magic).map_err(|error| asset_error(path, true, error))?;
            hash.update(&magic);
            if &magic == me_base::MEBIN_MAGIC && path.strip_prefix(me_project::web_bundle::STATIC_MESH_DIR).is_some_and(|suffix| suffix.starts_with('/')) {
                source.read_exact(&mut magic).map_err(|error| asset_error(path, true, error))?;
                hash.update(&magic);
                if &magic != b"GLTFMAT2" { return Err(asset_error(path, true, "expected GLTFMAT2 model payload")); }
            } else if &magic != b"MECOOK2R" {
                return Err(asset_error(path, true, "expected MECOOK2R cooked payload"));
            }
        }
        hash.update_reader(source).map_err(|error| io_error(error.into()))?;
        let digest = hash.finalize().to_hex();
        if !digest.as_str().eq_ignore_ascii_case(&self.blake3) {
            return Err(asset_error(path, true, format!("BLAKE3 expected {}, found {}", &self.blake3[..12], &digest.as_str()[..12])));
        }
        Ok(())
    }
}

fn package_path(path: &str) -> bool {
    path != ASSET_INDEX && !path.starts_with("Save/") && path != "Save"
        && !path.chars().any(char::is_control) && normalize_virtual_path(path).is_ok_and(|norm| norm == path)
}

fn read_ron<T: for<'de> Deserialize<'de>>(vfs: &Vfs, path: &str) -> Result<T, BootError> {
    let bytes = vfs.read_bytes(path).map_err(|e| manifest_error(path, e))?;
    ron::de::from_bytes(&bytes).map_err(|error| manifest_error(path, error))
}

fn manifest_error(path: &str, error: impl std::fmt::Display) -> BootError {
    BootError::new(BootStage::ManifestCheck, ErrorCode::ManifestLoadFailed, error).at(path)
}

fn asset_error(path: &str, mismatch: bool, error: impl std::fmt::Display) -> BootError {
    if matches!(path, PROJECT_FILE | BUILD_MANIFEST | ANDROID_SETTINGS) && !mismatch { return manifest_error(path, error); }
    let code = if mismatch { ErrorCode::AssetIntegrityMismatch } else { ErrorCode::AssetMissing };
    BootError::new(BootStage::ManifestCheck, code, error).at(path)
}

struct IndexedMount { apk: Arc<dyn VfsMount>, paths: BTreeSet<String> }

impl IndexedMount {
    fn require(&self, path: &str) -> Result<(), VfsError> {
        if self.paths.contains(path) { Ok(()) } else { Err(VfsError::NotFound(path.into())) }
    }
}

impl VfsMount for IndexedMount {
    fn read_bytes(&self, path: &str) -> Result<Vec<u8>, VfsError> { self.require(path)?; self.apk.read_bytes(path) }
    fn read_shared_bytes(&self, path: &str) -> Result<Arc<[u8]>, VfsError> { self.require(path)?; self.apk.read_shared_bytes(path) }
    fn open_reader(&self, path: &str) -> Result<Box<dyn Read + '_>, VfsError> { self.require(path)?; self.apk.open_reader(path) }
    fn exists(&self, path: &str) -> bool { self.paths.contains(path) }
    fn stamp(&self, path: &str) -> Result<me_platform::FileStamp, VfsError> { self.require(path)?; self.apk.stamp(path) }
    fn list_paths(&self) -> Result<Vec<String>, VfsError> { Ok(self.paths.iter().cloned().collect()) }
}

#[cfg(test)]
mod tests;
