//! macOS keeps a signed app's data in Contents/Resources, separate from Mach-O binaries.
use std::path::{Path, PathBuf};

pub(super) fn resolve(directory: &Path) -> PathBuf {
    if directory.ends_with("Contents/MacOS") && let Some(contents) = directory.parent() {
        let resources = contents.join("Resources");
        if resources.join("build-manifest.ron").is_file() { return resources; }
    }
    directory.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_bundle_uses_packaged_resources_only_when_present() {
        let base = std::env::temp_dir().join(format!("me-player-{}-bundle.app", std::process::id()));
        std::fs::create_dir(&base).unwrap();
        let bin = base.join("Contents/MacOS");
        let data = base.join("Contents/Resources");
        std::fs::create_dir_all(&data).unwrap();
        assert_eq!(resolve(&bin), bin);
        std::fs::write(data.join("build-manifest.ron"), "()").unwrap();
        assert_eq!(resolve(&bin), data);
        assert_eq!(resolve(&base), base);
        std::fs::remove_dir_all(base).unwrap();
    }
}
