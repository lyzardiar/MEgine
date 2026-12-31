//! Assemble a verified Android APK inside the dispatcher's publication transaction.

mod bindgen;
mod gradle;
mod manifest;
mod native;
mod process;
mod sha256;
mod signing;
mod toolchain;
mod zip;

pub use manifest::{AndroidAssetEntry, AndroidBuildManifest, AndroidNativeLibInfo, AndroidSceneEntry};
pub use toolchain::{AndroidToolchain, preflight, preflight_for_cli, preflight_for_project, probe_host_libclang};

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, fs, io, path::{Path, PathBuf}};

const ACTIVITY: &str = "com.mengine.player.MEngineActivity";
const PLAYER_LIB: &str = "libme_android_player.so";
const MANIFEST_FILE: &str = "mengine-android-manifest.json";
const MIN_SDK: u32 = 26;
const TARGET_SDK: u32 = 35;
const NDK_VERSION: &str = "27.2.12479018";
const GRADLE_VERSION: &str = "8.10.2";
const AGP_VERSION: &str = "8.7.2";
use me_project::android_apk::PAGE_SIZE;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum AndroidAbi { Arm64V8a, X86_64 }

impl AndroidAbi {
    pub const fn name(self) -> &'static str {
        match self { Self::Arm64V8a => "arm64-v8a", Self::X86_64 => "x86_64" }
    }

    pub const fn triple(self) -> &'static str {
        match self { Self::Arm64V8a => "aarch64-linux-android", Self::X86_64 => "x86_64-linux-android" }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AndroidProfile { Debug, Release }

impl AndroidProfile {
    pub const fn name(self) -> &'static str {
        match self { Self::Debug => "debug", Self::Release => "release" }
    }

    pub fn validate_signing(self) -> Result<()> {
        match self {
            Self::Debug => Ok(()),
            Self::Release => signing::ReleaseSigning::load().map(|_| ()),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum AndroidOrientation { Landscape, Portrait, AutoRotate }

/// Packaging projection of the resolved project settings. The same settings must be
/// serialized into the cooked payload at `ProjectSettings/AndroidSettings.ron`.
pub struct AndroidPackageSettings<'a> {
    pub app_label: &'a str,
    pub version_code: u32,
    pub version_name: &'a str,
    pub screen_orientation: AndroidOrientation,
    pub permissions: &'a [String],
}

pub struct AndroidPackageRequest<'a> {
    pub project: &'a Path,
    /// Complete runtime VFS tree, including the build manifest and asset index.
    pub payload: &'a Path,
    /// Empty, private, same-volume directory owned by the caller's publish transaction.
    pub stage: &'a Path,
    pub project_name: &'a str,
    /// Normalized filename stem derived from the project name, independent of application ID.
    pub app_slug: &'a str,
    pub package_id: &'a str,
    pub abis: &'a [AndroidAbi],
    pub profile: AndroidProfile,
    pub settings: AndroidPackageSettings<'a>,
    pub startup_scene: &'a str,
    pub startup_build_index: Option<u32>,
    pub script_entry: Option<&'a str>,
    pub scenes: &'a [AndroidSceneEntry],
}

pub struct AndroidPackage {
    pub apk: PathBuf,
    pub manifest_path: PathBuf,
    pub manifest: AndroidBuildManifest,
}

#[derive(Debug)]
pub struct AndroidBuildError {
    pub exit: i32,
    pub code: &'static str,
    pub message: String,
    pub hint: String,
}

impl AndroidBuildError {
    pub fn new(exit: i32, code: &'static str, message: impl fmt::Display, hint: impl Into<String>) -> Self {
        Self { exit, code, message: message.to_string(), hint: hint.into() }
    }

    fn io(error: impl fmt::Display) -> Self {
        Self::new(5, "OutputPublishIoFailed", error, "Ensure the private staging and project Library directories are writable and retry.")
    }
}

impl fmt::Display for AndroidBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "me-cli error [{}]: {}\n  hint: {}", self.code, self.message, self.hint)
    }
}

impl std::error::Error for AndroidBuildError {}

type Result<T> = std::result::Result<T, AndroidBuildError>;

fn canonical_abis(abis: &[AndroidAbi]) -> Result<Vec<AndroidAbi>> {
    if abis.is_empty() {
        return Err(AndroidBuildError::new(2, "UnsupportedAndroidAbi", "no ABI selected", "Select arm64-v8a or x86_64."));
    }
    let mut abis = abis.to_vec();
    abis.sort_unstable();
    abis.dedup();
    Ok(abis)
}

/// The caller publishes the entire stage only after this function succeeds.
pub fn package(toolchain: &AndroidToolchain, request: &AndroidPackageRequest<'_>) -> Result<AndroidPackage> {
    let abis = canonical_abis(request.abis)?;
    if abis != toolchain.abis() {
        return Err(AndroidBuildError::new(4, "AndroidRustTargetMissing", "requested ABIs differ from preflight", "Run preflight with the same ABIs before packaging."));
    }
    validate_stage(request)?;
    let release_signing = match request.profile {
        AndroidProfile::Debug => None,
        AndroidProfile::Release => Some(signing::ReleaseSigning::load()?),
    };
    let ktx2 = uses_ktx2(request.payload)?;
    let gradle = gradle::project_root(request.project)?;
    let _lock = build_lock(&gradle.join(".mengine-build.lock"))?;
    let (assets, jni_libs) = gradle::prepare(&gradle, toolchain, request)?;
    let native_libs = native::build(toolchain, &abis, request.profile, &jni_libs, ktx2)?;
    let apk_assets = manifest::collect_assets(&assets)?;
    let unsigned = gradle::assemble(&gradle, toolchain, request.profile)?;

    let pending = me_project::StagingDir::new(request.stage).map_err(AndroidBuildError::io)?;
    let apk_file = format!("{}-{}.apk", request.app_slug, request.profile.name());
    let apk = pending.path().join(&apk_file);
    signing::align_and_sign(toolchain, &gradle, &unsigned, &apk, release_signing.as_ref())?;
    zip::verify(&apk, &native_libs, &apk_assets)?;
    let manifest = manifest::describe(request, &abis, apk_file, &apk, native_libs, apk_assets)?;
    write_manifest(pending.path(), &manifest)?;

    let staged_apk = request.stage.join(&manifest.apk_file);
    let staged_manifest = request.stage.join(MANIFEST_FILE);
    fs::rename(&apk, &staged_apk).map_err(AndroidBuildError::io)?;
    if let Err(error) = fs::rename(pending.path().join(MANIFEST_FILE), &staged_manifest) {
        let _ = fs::remove_file(&staged_apk);
        return Err(AndroidBuildError::io(error));
    }
    Ok(AndroidPackage { apk: staged_apk, manifest_path: staged_manifest, manifest })
}

fn uses_ktx2(payload: &Path) -> Result<bool> {
    #[derive(Deserialize)]
    struct Manifest { #[serde(default)] texture_payload: BTreeMap<String, String> }
    let path = payload.join("build-manifest.ron");
    let text = fs::read_to_string(&path).map_err(AndroidBuildError::io)?;
    let manifest: Manifest = ron::from_str(&text).map_err(|error| AndroidBuildError::io(format!("{}: {error}", path.display())))?;
    Ok(manifest.texture_payload.values().any(|path| path.ends_with(".ktx2")))
}

fn validate_stage(request: &AndroidPackageRequest<'_>) -> Result<()> {
    let bad_slug = request.app_slug.is_empty() || request.app_slug.len() > 64
        || !request.app_slug.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if bad_slug {
        return Err(AndroidBuildError::new(2, "InvalidCliArguments", "invalid Android APK filename stem", "Derive the stem from the normalized project name."));
    }
    let stage = fs::read_dir(request.stage).map_err(AndroidBuildError::io)?;
    if stage.into_iter().next().is_some() {
        return Err(AndroidBuildError::io("Android APK publication requires a fresh, empty staging directory"));
    }
    Ok(())
}

fn write_manifest(directory: &Path, manifest: &impl Serialize) -> Result<()> {
    let file = fs::File::create(directory.join(MANIFEST_FILE)).map_err(AndroidBuildError::io)?;
    serde_json::to_writer_pretty(&file, manifest).map_err(AndroidBuildError::io)?;
    file.sync_all().map_err(AndroidBuildError::io)
}

fn build_lock(path: &Path) -> Result<fs::File> {
    let file = fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path).map_err(AndroidBuildError::io)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err(AndroidBuildError::new(5, "ProjectActivityLock",
            format!("Android build lock held at {}", path.display()), "Retry after the concurrent Android build finishes.")),
        Err(std::fs::TryLockError::Error(error)) => Err(AndroidBuildError::io(error)),
    }
}

fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
