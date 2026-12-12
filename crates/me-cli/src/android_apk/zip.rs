use super::{AndroidAssetEntry, AndroidBuildError, AndroidNativeLibInfo, Result};
use std::{fs::File, path::Path};
use me_project::android_apk::audit_signed;

pub(super) fn verify(apk: &Path, libraries: &[AndroidNativeLibInfo], assets: &[AndroidAssetEntry]) -> Result<()> {
    File::open(apk).and_then(|mut file| audit_signed(&mut file, libraries, assets)).map_err(|error| AndroidBuildError::new(
        5, "ApkContentsInvalid", format!("{}: {error}", apk.display()),
        "Check the Gradle APK inventory, uncompressed native libraries and androidResources.noCompress extensions."))
}
