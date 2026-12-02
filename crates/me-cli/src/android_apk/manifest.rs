use super::{ACTIVITY, AGP_VERSION, AndroidAbi, AndroidBuildError, AndroidPackageRequest, AndroidProfile,
    GRADLE_VERSION, MIN_SDK, NDK_VERSION, PAGE_SIZE, Result, TARGET_SDK, sha256};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AndroidAssetEntry {
    pub vfs_path: String,
    pub bytes: u64,
    pub blake3: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AndroidNativeLibInfo {
    pub abi: String,
    pub apk_entry: String,
    pub bytes: u64,
    pub blake3: String,
    pub min_pt_load_align: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AndroidSceneEntry {
    pub build_index: u32,
    pub guid: String,
    pub source_path: String,
    pub bundle_path: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AndroidBuildManifest {
    pub schema_version: u32,
    pub project_name: String,
    pub engine_version: String,
    pub build_id: String,
    pub target: String,
    pub cargo_profile: String,
    pub debuggable: bool,
    pub package_id: String,
    pub activity_class: String,
    pub launch_component: String,
    pub version_code: u32,
    pub version_name: String,
    pub min_sdk: u32,
    pub target_sdk: u32,
    pub compile_sdk: u32,
    pub ndk_version: String,
    pub gradle_version: String,
    pub agp_version: String,
    pub abis: Vec<String>,
    pub apk_file: String,
    pub apk_bytes: u64,
    pub apk_sha256: String,
    pub signing_schemes: Vec<String>,
    pub page_align_bytes: u64,
    pub startup_scene: String,
    pub startup_build_index: Option<u32>,
    pub script_entry: Option<String>,
    pub native_libs: Vec<AndroidNativeLibInfo>,
    pub scenes: Vec<AndroidSceneEntry>,
    pub assets: Vec<AndroidAssetEntry>,
}

pub(super) fn describe(request: &AndroidPackageRequest<'_>, abis: &[AndroidAbi], apk_file: String, apk: &Path,
    native_libs: Vec<AndroidNativeLibInfo>, assets: Vec<AndroidAssetEntry>) -> Result<AndroidBuildManifest> {
    let mut digest = blake3::Hasher::new();
    let mut file = fs::File::open(apk).map_err(AndroidBuildError::io)?;
    let (apk_bytes, apk_sha256) = sha256::hash(&mut file, &mut digest).map_err(AndroidBuildError::io)?;
    let identity = digest.finalize().to_hex();
    let mut scenes = request.scenes.to_vec();
    scenes.sort_by_key(|scene| scene.build_index);
    Ok(AndroidBuildManifest {
        schema_version: 1, target: "android-apk".into(), project_name: request.project_name.into(),
        engine_version: me_project::ENGINE_VERSION.into(), build_id: format!("android-apk-{}-{}", request.profile.name(), &identity[..16]),
        cargo_profile: request.profile.name().into(), debuggable: request.profile == AndroidProfile::Debug,
        package_id: request.package_id.into(), activity_class: ACTIVITY.into(), launch_component: format!("{}/{ACTIVITY}", request.package_id),
        version_code: request.settings.version_code, version_name: request.settings.version_name.into(),
        min_sdk: MIN_SDK, compile_sdk: TARGET_SDK, target_sdk: TARGET_SDK, ndk_version: NDK_VERSION.into(),
        gradle_version: GRADLE_VERSION.into(), agp_version: AGP_VERSION.into(), abis: abis.iter().map(|abi| abi.name().into()).collect(),
        apk_file, apk_bytes, apk_sha256, signing_schemes: vec!["v1".into(), "v2".into()], page_align_bytes: PAGE_SIZE,
        startup_scene: request.startup_scene.into(), startup_build_index: request.startup_build_index,
        script_entry: request.script_entry.filter(|entry| !entry.is_empty()).map(str::to_owned), native_libs, scenes, assets,
    })
}

pub(super) fn collect_assets(root: &Path) -> Result<Vec<AndroidAssetEntry>> {
    let mut files = Vec::new();
    collect(root, root, &mut files).map_err(AndroidBuildError::io)?;
    files.sort_by(|a, b| a.vfs_path.cmp(&b.vfs_path));
    Ok(files)
}

fn collect(root: &Path, directory: &Path, files: &mut Vec<AndroidAssetEntry>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect(root, &path, files)?;
            continue;
        }
        let relative = path.strip_prefix(root).expect("walk stays inside payload");
        let pieces: Option<Vec<_>> = relative.iter().map(|piece| piece.to_str().filter(|piece| !piece.contains('\\'))).collect();
        let vfs_path = pieces.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("invalid VFS path {}", path.display())))?.join("/");
        let file = fs::File::open(&path)?;
        let bytes = file.metadata()?.len();
        let mut hash = blake3::Hasher::new();
        hash.update_reader(file)?;
        files.push(AndroidAssetEntry { vfs_path, bytes, blake3: hash.finalize().to_hex().to_string() });
    }
    Ok(())
}
