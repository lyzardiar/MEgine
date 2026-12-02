use me_asset::{AnimationAssetIndex, AssetMeta, ImporterKind};
use me_platform::{MemoryMount, Vfs};
use std::path::Path;
use std::sync::Arc;

#[test]
fn animation_index_vfs_preserves_guid_identity_and_reports_duplicates() {
    let clip = "assets/Animations/Clip.anim2d.ron";
    let other = "assets/Animations/Other.anim2d.ron";
    let importer = ImporterKind::Animation2DClip;
    let mount = Arc::new(MemoryMount::new());
    let meta = AssetMeta::for_path(clip, importer);
    let sidecar = ron::to_string(&meta).unwrap().into_bytes();
    for path in [clip, other] {
        mount.insert(path, b"()".to_vec()).unwrap();
        mount.insert(&format!("{path}.meta"), sidecar.clone()).unwrap();
    }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let paths = [clip.into(), clip.replace('/', "\\")];
    let index = AnimationAssetIndex::from_vfs(&vfs, &paths).unwrap();
    assert_eq!(index.resolve(meta.guid, other, importer).unwrap(), Path::new(clip));
    let unknown = AssetMeta::for_path(other, importer).guid;
    assert!(index.resolve(unknown, clip, importer).unwrap_err().contains("identity conflict"));

    let index = AnimationAssetIndex::from_vfs(&vfs, &[clip.into(), other.into()]).unwrap();
    let error = index.resolve(meta.guid, "", importer).unwrap_err();
    assert!(error.contains("duplicate 2D motion GUID") && error.contains(clip) && error.contains(other));
}
