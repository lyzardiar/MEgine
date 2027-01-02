//! GUID lookup for `.mbt.ron` behavior tree assets with identity-bearing sidecars.

use crate::ImporterKind;
use crate::sidecar_index::GuidAssetIndex;
use crate::sprite_index::project_asset_files;
use me_base::AssetGuid;
use me_platform::vfs::Vfs;
use std::path::Path;

pub struct BehaviorTreeAssetIndex {
    index: GuidAssetIndex<ImporterKind>,
}

impl BehaviorTreeAssetIndex {
    pub fn scan(project_root: &Path) -> Result<Self, String> {
        let (_, files) = project_asset_files(project_root).map_err(|e| e.to_string())?;
        Ok(Self::from_files(&files))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_snapshot(snapshot: &crate::ProjectFileSnapshot) -> Self {
        Self::from_files(snapshot.files())
    }

    fn from_files(files: &[(String, std::path::PathBuf)]) -> Self {
        Self { index: GuidAssetIndex::from_files(files, |r, _| is_behavior_tree_path(r).then_some(ImporterKind::BehaviorTree), |_| true, |_, _, m| m.importer, "behavior tree") }
    }

    pub fn from_vfs(vfs: &Vfs, mounted_paths: &[String]) -> Result<Self, String> {
        Ok(Self { index: GuidAssetIndex::from_vfs(vfs, mounted_paths, is_behavior_tree_path, |m| m.importer, "behavior tree")? })
    }

    pub fn resolve(&self, guid: AssetGuid) -> Result<&Path, String> {
        self.index.resolve_importer(guid, ImporterKind::BehaviorTree, "behavior tree")
    }

    pub fn len(&self) -> usize { self.index.len() }
    pub fn is_empty(&self) -> bool { self.index.is_empty() }
}

pub fn is_behavior_tree_path(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".mbt.ron")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AssetMeta;
    use me_platform::MemoryMount;
    use std::sync::Arc;

    #[test]
    fn scans_and_resolves_only_mbt_assets() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts")
            .join(format!("bt-index-{}", crate::file::unique_name()));
        let assets = dir.join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let bt = assets.join("Guard.mbt.ron");
        std::fs::write(&bt, b"()").unwrap();
        let meta = AssetMeta::for_path("assets/Guard.mbt.ron", ImporterKind::BehaviorTree);
        let guid = meta.guid;
        meta.write(&bt).unwrap();

        // Legacy .bt.ron must be ignored by BehaviorTreeAssetIndex.
        let legacy = assets.join("Old.bt.ron");
        std::fs::write(&legacy, b"()").unwrap();
        let legacy_meta = AssetMeta::for_path("assets/Old.bt.ron", ImporterKind::Raw);
        let legacy_guid = legacy_meta.guid;
        legacy_meta.write(&legacy).unwrap();

        let index = BehaviorTreeAssetIndex::scan(&dir).unwrap();
        assert_eq!(index.len(), 1);
        assert!(index.resolve(guid).unwrap().ends_with("Guard.mbt.ron"));
        assert!(index.resolve(legacy_guid).is_err());

        // Also test from_vfs.
        let mount = Arc::new(MemoryMount::new());
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        let sidecar = ron::to_string(&meta).unwrap().into_bytes();
        mount.insert("AI/Guard.mbt.ron", b"()".to_vec()).unwrap();
        mount.insert("AI/Guard.mbt.ron.meta", sidecar).unwrap();
        mount.insert("AI/Old.bt.ron", b"()".to_vec()).unwrap();
        mount.insert("AI/Old.bt.ron.meta", ron::to_string(&legacy_meta).unwrap().into_bytes()).unwrap();
        let vfs_index = BehaviorTreeAssetIndex::from_vfs(
            &vfs,
            &["AI/Guard.mbt.ron".into(), "AI/Old.bt.ron".into()],
        ).unwrap();
        assert_eq!(vfs_index.resolve(guid).unwrap(), Path::new("AI/Guard.mbt.ron"));
        assert!(vfs_index.resolve(legacy_guid).is_err());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
