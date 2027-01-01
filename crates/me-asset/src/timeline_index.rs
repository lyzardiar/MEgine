//! GUID lookup for `.mtimeline.ron` timeline assets with identity-bearing sidecars.

use crate::sprite_index::{project_asset_files, regular_file};
use crate::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_platform::vfs::{Vfs, normalize_virtual_path};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub struct TimelineAssetIndex {
    sources: BTreeMap<AssetGuid, Vec<TimelineSource>>,
}

struct TimelineSource {
    path: PathBuf,
    relative: String,
    importer: ImporterKind,
}

impl TimelineAssetIndex {
    pub fn scan(project_root: &Path) -> Result<Self, String> {
        let (_, files) = project_asset_files(project_root).map_err(|error| error.to_string())?;
        let mut sources = BTreeMap::<_, Vec<_>>::new();
        for (relative, path) in files {
            if !is_timeline_path(&relative) || !regular_file(&AssetMeta::sidecar_path(&path)) {
                continue;
            }
            match AssetMeta::read(&path, &relative, ImporterKind::Timeline) {
                Ok(meta) => sources.entry(meta.guid).or_default().push(TimelineSource {
                    path,
                    relative,
                    importer: meta.importer,
                }),
                Err(error) => tracing::debug!(%relative, %error, "Invalid timeline sidecar"),
            }
        }
        Ok(Self { sources })
    }

    /// Index the mounted timeline list without filesystem access or sidecar creation.
    pub fn from_vfs(vfs: &Vfs, mounted_paths: &[String]) -> Result<Self, String> {
        let mut paths = BTreeSet::new();
        for path in mounted_paths.iter().filter(|path| is_timeline_path(path)) {
            paths.insert(normalize_virtual_path(path).map_err(|error| error.to_string())?);
        }
        let mut sources = BTreeMap::<_, Vec<_>>::new();
        for relative in paths {
            let sidecar = format!("{relative}.meta");
            let meta = vfs
                .read_shared_bytes(&sidecar)
                .map_err(|error| error.to_string())
                .and_then(|bytes| {
                    AssetMeta::parse_bytes_with_legacy(&bytes, &relative, ImporterKind::Timeline)
                        .map_err(|error| error.to_string())
                });
            match meta {
                Ok(meta) => sources.entry(meta.guid).or_default().push(TimelineSource {
                    path: PathBuf::from(&relative),
                    relative,
                    importer: meta.importer,
                }),
                Err(error) => tracing::debug!(%relative, %error, "Invalid or missing VFS timeline sidecar"),
            }
        }
        Ok(Self { sources })
    }

    /// Resolve a timeline GUID to a native path or mounted virtual path.
    pub fn resolve(&self, guid: AssetGuid) -> Result<&Path, String> {
        match self.sources.get(&guid).map(Vec::as_slice) {
            Some([source]) if source.importer == ImporterKind::Timeline => Ok(&source.path),
            Some([source]) => Err(format!(
                "timeline {guid} has importer {:?}, expected Timeline: {}",
                source.importer, source.relative
            )),
            Some(paths) => Err(format!(
                "duplicate timeline GUID {guid}: {}",
                paths.iter().map(|s| s.relative.as_str()).collect::<Vec<_>>().join(", ")
            )),
            None => Err(format!("missing timeline asset or sidecar: {guid}")),
        }
    }

    pub fn len(&self) -> usize {
        self.sources.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }
}

fn is_timeline_path(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".mtimeline.ron")
}

#[cfg(test)]
mod tests {
    use super::*;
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
