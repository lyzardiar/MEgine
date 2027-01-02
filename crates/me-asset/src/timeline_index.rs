//! GUID lookup for `.mtimeline.ron` timeline assets with identity-bearing sidecars.

use crate::ImporterKind;
use crate::sidecar_index::GuidAssetIndex;
use crate::sprite_index::project_asset_files;
use me_base::AssetGuid;
use me_platform::vfs::Vfs;
use std::path::Path;

pub struct TimelineAssetIndex {
    index: GuidAssetIndex<ImporterKind>,
}

impl TimelineAssetIndex {
    pub fn scan(project_root: &Path) -> Result<Self, String> {
        let (_, files) = project_asset_files(project_root).map_err(|e| e.to_string())?;
        Ok(Self::from_files(&files))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_snapshot(snapshot: &crate::ProjectFileSnapshot) -> Self {
        Self::from_files(snapshot.files())
    }

    fn from_files(files: &[(String, std::path::PathBuf)]) -> Self {
        Self { index: GuidAssetIndex::from_files(files, |r, _| is_timeline_path(r).then_some(ImporterKind::Timeline), |_| true, |_, _, m| m.importer, "timeline") }
    }

    pub fn from_vfs(vfs: &Vfs, mounted_paths: &[String]) -> Result<Self, String> {
        Ok(Self { index: GuidAssetIndex::from_vfs(vfs, mounted_paths, is_timeline_path, |m| m.importer, "timeline")? })
    }

    pub fn resolve(&self, guid: AssetGuid) -> Result<&Path, String> {
        self.index.resolve_importer(guid, ImporterKind::Timeline, "timeline")
    }

    pub fn len(&self) -> usize { self.index.len() }
    pub fn is_empty(&self) -> bool { self.index.is_empty() }
}

fn is_timeline_path(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".mtimeline.ron")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AssetMeta;
    use me_platform::MemoryMount;
    use std::sync::Arc;

    #[test]
    fn scans_and_resolves_only_mtimeline_assets() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts")
            .join(format!("timeline-index-{}", crate::file::unique_name()));
        let assets = dir.join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let tl = assets.join("Intro.mtimeline.ron");
        std::fs::write(&tl, b"()").unwrap();
        let meta = AssetMeta::for_path("assets/Intro.mtimeline.ron", ImporterKind::Timeline);
        let guid = meta.guid;
        meta.write(&tl).unwrap();

        // Legacy .timeline.ron must be ignored by TimelineAssetIndex.
        let legacy = assets.join("Old.timeline.ron");
        std::fs::write(&legacy, b"()").unwrap();
        let legacy_meta = AssetMeta::for_path("assets/Old.timeline.ron", ImporterKind::Raw);
        let legacy_guid = legacy_meta.guid;
        legacy_meta.write(&legacy).unwrap();

        let index = TimelineAssetIndex::scan(&dir).unwrap();
        assert_eq!(index.len(), 1);
        assert!(index.resolve(guid).unwrap().ends_with("Intro.mtimeline.ron"));
        assert!(index.resolve(legacy_guid).is_err());

        // Also test from_vfs.
        let mount = Arc::new(MemoryMount::new());
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        let sidecar = ron::to_string(&meta).unwrap().into_bytes();
        mount.insert("Timelines/Intro.mtimeline.ron", b"()".to_vec()).unwrap();
        mount.insert("Timelines/Intro.mtimeline.ron.meta", sidecar).unwrap();
        mount.insert("Timelines/Old.timeline.ron", b"()".to_vec()).unwrap();
        mount.insert("Timelines/Old.timeline.ron.meta", ron::to_string(&legacy_meta).unwrap().into_bytes()).unwrap();
        let vfs_index = TimelineAssetIndex::from_vfs(
            &vfs,
            &["Timelines/Intro.mtimeline.ron".into(), "Timelines/Old.timeline.ron".into()],
        ).unwrap();
        assert_eq!(vfs_index.resolve(guid).unwrap(), Path::new("Timelines/Intro.mtimeline.ron"));
        assert!(vfs_index.resolve(legacy_guid).is_err());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
