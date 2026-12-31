#![cfg(all(feature = "navigation", feature = "ron-format"))]

use me_asset::{AssetMeta, navmesh::{NavMeshAssetIndex, NavMeshAssetSource, publish_navmesh_area_revision, publish_navmesh_revision}};
use me_base::AssetGuid;
use me_nav::{NavMeshArchiveV1, bake_navmesh_3d, encode_navmesh};
use std::{fs, path::Path};

fn fixture() -> (me_project::StagingDir, NavMeshArchiveV1) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711_editor_runtime");
    fs::create_dir_all(&base).unwrap();
    let directory = me_project::StagingDir::new(&base).unwrap();
    let a = [0.0, 0.0, 0.0];
    let b = [0.0, 0.0, 10.0];
    let c = [20.0, 0.0, 10.0];
    let d = [20.0, 0.0, 0.0];
    let baked = bake_navmesh_3d(&[[a, b, c], [a, c, d]], Default::default()).unwrap();
    (directory, NavMeshArchiveV1::from_baked(baked, [17; 32]))
}

fn read_source(root: &Path, guid: AssetGuid, path: &str) -> NavMeshAssetSource {
    NavMeshAssetIndex::scan(root).unwrap().resolve(Some(guid), path).unwrap().unwrap()
}

#[test]
fn navmesh_area_revision_preserves_history_and_reuses_identical_bakes() {
    let (dir, archive) = fixture();
    let root = dir.path();
    let (guid, path) = publish_navmesh_revision(root, None, "", "Main", "Surface", &archive).unwrap();
    let original = read_source(root, guid, &path);
    assert_eq!(original.binary.as_ref(), encode_navmesh(&archive).unwrap());
    let zeros = vec![0; archive.polygons.len()];
    assert_eq!(publish_navmesh_area_revision(root, &original, "Main", "Surface", &zeros).unwrap(), (guid, path.clone()));

    let mut areas = zeros.clone();
    areas[0] = 31;
    let (marked_guid, marked_path) = publish_navmesh_area_revision(root, &original, "Main", "Surface", &areas).unwrap();
    assert_ne!(marked_path, path);
    assert_ne!(marked_guid, guid);
    let marked = read_source(root, marked_guid, &marked_path);
    assert_eq!(marked.decode().unwrap(), archive);
    assert_eq!(marked.decode_with_areas().unwrap(), (archive.clone(), areas.clone()));
    assert_eq!(publish_navmesh_area_revision(root, &marked, "Main", "Surface", &areas).unwrap(), (marked_guid, marked_path.clone()));
    assert_eq!(publish_navmesh_revision(root, Some(marked_guid), &marked_path, "Main", "Surface", &archive).unwrap(), (marked_guid, marked_path.clone()));

    let changed = NavMeshArchiveV1 { source_geometry_blake3: [18; 32], ..archive.clone() };
    let (rebaked_guid, rebaked_path) = publish_navmesh_revision(root, Some(marked_guid), &marked_path, "Main", "Surface", &changed).unwrap();
    assert_ne!(rebaked_path, marked_path);
    assert_ne!(rebaked_guid, marked_guid);
    assert_eq!(read_source(root, rebaked_guid, &rebaked_path).decode_with_areas().unwrap(), (changed, zeros.clone()));

    let cleared = publish_navmesh_area_revision(root, &marked, "Main", "Surface", &zeros).unwrap();
    assert_ne!(cleared.0, marked_guid);
    let unmarked = read_source(root, cleared.0, &cleared.1);
    assert_eq!(unmarked.binary, original.binary);
    let saved_original = read_source(root, guid, &path);
    assert_eq!(saved_original.binary, original.binary);
    assert_eq!(saved_original.sidecar, original.sidecar);
    let saved_marked = read_source(root, marked_guid, &marked_path);
    assert_eq!(saved_marked.binary, marked.binary);
    assert_eq!(saved_marked.sidecar, marked.sidecar);
}

#[test]
fn navmesh_area_revision_rejects_stale_binary_sidecar_or_guid() {
    let (dir, archive) = fixture();
    let root = dir.path();
    let (guid, path) = publish_navmesh_revision(root, None, "", "Main", "Surface", &archive).unwrap();
    let original = read_source(root, guid, &path);
    let areas = vec![1; archive.polygons.len()];
    let full = root.join(&path);
    let sidecar = AssetMeta::sidecar_path(&full);
    let publish = |source: &NavMeshAssetSource| publish_navmesh_area_revision(root, source, "Main", "Surface", &areas);

    let changed_binary = encode_navmesh(&NavMeshArchiveV1 { source_geometry_blake3: [18; 32], ..archive }).unwrap();
    fs::write(&full, &changed_binary).unwrap();
    assert!(publish(&original).is_err());
    assert_eq!(fs::read(&full).unwrap(), changed_binary);
    fs::write(&full, &original.binary).unwrap();

    let modified = [&*original.sidecar, b"\n"].concat();
    fs::write(&sidecar, &modified).unwrap();
    assert!(publish(&original).is_err());
    assert_eq!(fs::read(&sidecar).unwrap(), modified);
    fs::write(&sidecar, &original.sidecar).unwrap();

    let other_identity = NavMeshAssetSource { guid: AssetGuid::from_hash(b"other-navmesh"), ..original };
    assert!(publish(&other_identity).is_err());
    assert_eq!(fs::read_dir(full.parent().unwrap()).unwrap().count(), 2);
}
