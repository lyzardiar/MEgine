use me_asset::AssetMeta;
use std::{fs, path::Path};

pub(super) fn check_runtime_prefab(project: &Path, package: &Path, relative: &str) {
    let original = project.join(relative);
    let published = package.join(relative);
    assert_eq!(fs::read(&published).unwrap(), fs::read(&original).unwrap(), "{relative}");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&published)).unwrap(), fs::read(AssetMeta::sidecar_path(&original)).unwrap(), "{relative}.meta");
}
