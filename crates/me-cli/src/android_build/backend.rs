use super::{Abi, Options};
use crate::{android_payload::{AndroidPayload, Orientation}, package_output::stage_android_package,
    web_build::{Profile, WebBuildError as BuildError}, web_cook::raw_cache_root};
use me_cli::android_apk::{self, AndroidAbi, AndroidBuildError, AndroidOrientation, AndroidPackageRequest, AndroidPackageSettings, AndroidProfile, AndroidSceneEntry};
use me_project::{StagingDir, active_lock::{ActiveRole, SharedProjectLock}};
use std::{fs, path::Path};

pub(super) fn run(root: &Path, output: &Path, options: &Options, plan: AndroidPayload) -> Result<(), BuildError> {
    let abis: Vec<_> = options.abis.iter().map(|abi| match abi { Abi::Arm64V8a => AndroidAbi::Arm64V8a, Abi::X86_64 => AndroidAbi::X86_64 }).collect();
    let profile = match options.profile { Profile::Debug => AndroidProfile::Debug, Profile::Release => AndroidProfile::Release };
    profile.validate_signing().map_err(build_error)?;
    let toolchain = android_apk::preflight_for_cli(root, &abis).map_err(build_error)?;
    let _lock = SharedProjectLock::acquire(root, ActiveRole::Cli, "Android APK Build")
        .map_err(|error| BuildError::new(5, "ProjectActivityLock", error.to_string(), "Retry after the project cache operation finishes."))?;
    let cache = raw_cache_root(root, "AndroidCache").map_err(BuildError::io)?;
    fs::create_dir_all(&cache).map_err(BuildError::io)?;
    let temporary = StagingDir::new(&cache).map_err(BuildError::io)?;
    let payload = temporary.path().join("assets/mengine");
    fs::create_dir_all(&payload).map_err(BuildError::io)?;
    let staged = plan.stage(root, &payload, cache)?;
    let scenes: Vec<_> = staged.scenes.android_scenes().map(|(build_index, guid, source_path, bundle_path)| {
        AndroidSceneEntry { build_index, guid: guid.to_string(), source_path, bundle_path }
    }).collect();
    let mut asset_count = 0;
    let manifest = stage_android_package(output, |stage| {
        let request = AndroidPackageRequest {
            project: root, payload: &payload, stage, project_name: staged.scenes.project_name(), app_slug: &staged.app_slug, package_id: &staged.package_id, abis: &abis, profile,
            settings: AndroidPackageSettings { app_label: staged.settings.app_label.as_deref().unwrap_or_else(|| staged.scenes.project_name()),
                version_code: staged.settings.version_code, version_name: &staged.settings.version_name, screen_orientation: match staged.settings.screen_orientation {
                    Orientation::Landscape => AndroidOrientation::Landscape,
                    Orientation::Portrait => AndroidOrientation::Portrait,
                    Orientation::AutoRotate => AndroidOrientation::AutoRotate,
                }, permissions: &staged.settings.permissions },
            startup_scene: &staged.startup, startup_build_index: staged.scenes.startup_build_index(),
            script_entry: Some(staged.scenes.script_entry()).filter(|entry| !entry.is_empty()), scenes: &scenes,
        };
        let package = android_apk::package(&toolchain, &request).map_err(build_error)?;
        asset_count = package.manifest.assets.len();
        Ok::<_, BuildError>(package.manifest_path)
    })?;
    println!("Built Android APK package at {} ({} scenes, {asset_count} packaged assets, {} textures cooked, manifest: {})",
        output.display(), scenes.len(), staged.summary.textures_cooked, manifest.display());
    Ok(())
}

fn build_error(error: AndroidBuildError) -> BuildError {
    BuildError::with_hint(error.exit, error.code, error.message, error.hint)
}
