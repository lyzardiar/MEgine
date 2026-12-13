use super::*;
use crate::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use std::{collections::BTreeMap, path::PathBuf};

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("me-physics-material-{}", crate::file::unique_name()));
        fs::create_dir_all(root.join("assets")).unwrap();
        Self(root)
    }

    fn material(&self, path: &str, guid: AssetGuid) -> PathBuf {
        let source = self.0.join(path);
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, encode(&PhysicsMaterial2DAsset::default()).unwrap()).unwrap();
        let mut meta = AssetMeta::for_path(path, ImporterKind::PhysicsMaterial2D);
        meta.guid = guid;
        meta.write(&source).unwrap();
        source
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn physics_material_2d_strict_ron_and_canonical_zero() {
    use PhysicsMaterialCombine2D::{Maximum, Minimum};
    let default = from_bytes(b"(schema_version:1)").unwrap();
    assert_eq!(default, PhysicsMaterial2DAsset::default());
    assert_eq!(default.friction, 0.4);
    let asset = from_bytes(br#"(schema_version:1, name:"Ice", friction:-0.0,
        restitution:1.0, friction_combine:Min, restitution_combine:Max)"#).unwrap();
    assert_eq!(asset.friction.to_bits(), 0);
    assert_eq!((asset.friction_combine, asset.restitution_combine), (Minimum, Maximum));
    assert_eq!(from_bytes(&encode(&asset).unwrap()).unwrap(), asset);
    for invalid in ["(schema_version:1, friction:100.1)", "(schema_version:1, friction:-1.0)",
        "(schema_version:1, friction:NaN)", "(schema_version:1, restitution:inf)",
        "(schema_version:1, restitution:1.01)", "(schema_version:1, unknown:1)",
        "(schema_version:1, name:\"bad\\nname\")", "(friction:0.4)"] {
        assert!(from_bytes(invalid.as_bytes()).is_err(), "{invalid}");
    }
    let future = from_bytes(b"(schema_version:2, future_field:1)").unwrap_err();
    assert!(future.contains("UnsupportedVersion"), "{future}");
    assert!(from_bytes(&vec![b' '; MAX_PHYSICS_MATERIAL_2D_BYTES + 1]).is_err());
    assert!(encode(&PhysicsMaterial2DAsset { name: "x".repeat(MAX_PHYSICS_MATERIAL_2D_BYTES), ..default }).is_err());
}

#[test]
fn physics_material_2d_index_guid_path_resolution_and_snapshot() {
    const OLD: &str = "assets/Old.pmat2d.ron";
    const MOVED: &str = "assets/Sub/Moved.pmat2d.ron";
    const OTHER: &str = "assets/Other.pmat2d.ron";
    let project = Project::new();
    let a = AssetGuid::from_hash(b"a");
    let b = AssetGuid::from_hash(b"b");
    let first = project.material(MOVED, a);
    let second = project.material(OTHER, b);
    let loaded = MaterialIndex::scan(&project.0).unwrap();
    let catalog = MaterialIndex::from_paths(&project.0, [first.as_path(), second.as_path()]).unwrap();
    assert_eq!(loaded.entries().collect::<Vec<_>>(), catalog.entries().collect::<Vec<_>>());
    assert_eq!(loaded.resolve(Some(a), OLD).unwrap().1, MOVED);
    assert_eq!(loaded.resolve(None, MOVED).unwrap().0, a);
    assert_eq!(loaded.resolve(Some(AssetGuid::ZERO), MOVED).unwrap().0, a);
    assert_eq!(loaded.resolve(Some(AssetGuid::from_hash(b"stale")), OTHER).unwrap().0, b);
    for unsafe_path in ["assets/../assets/Other.pmat2d.ron", "C:/Other.pmat2d.ron", "/Other.pmat2d.ron"] {
        assert!(loaded.resolve(None, unsafe_path).is_err(), "{unsafe_path}");
    }
    fs::write(&first, "(schema_version:46)").unwrap();
    assert!(loaded.resolve(Some(a), OTHER).is_ok());
    let corrupt = MaterialIndex::scan(&project.0).unwrap();
    assert!(corrupt.resolve(Some(a), OTHER).unwrap_err().contains("UnsupportedVersion"));
    assert_eq!(corrupt.identity_for_path(MOVED).unwrap(), a);
    assert_eq!(corrupt.entries().collect::<Vec<_>>(), vec![(b, OTHER)]);
    let duplicate = project.material(OLD, a);
    let duplicate_index = MaterialIndex::scan(&project.0).unwrap();
    for (guid, hint) in [(Some(a), OTHER), (None, OLD)] {
        let error = duplicate_index.resolve(guid, hint).unwrap_err();
        assert!(error.contains("DuplicateGuid") && error.contains(OLD) && error.contains(MOVED));
    }
    assert!(duplicate_index.contains_guid(a));
    assert!(duplicate_index.identity_for_path(OLD).is_err());
    fs::remove_file(duplicate).unwrap();
    assert!(MaterialIndex::scan(&project.0).unwrap().resolve(Some(a), OTHER).unwrap_err().contains("DuplicateGuid"));
}

#[test]
fn physics_material_2d_project_snapshot_retains_orphan_identity_and_duplicate_claims() {
    const OLD: &str = "assets/Old.pmat2d.ron";
    const MOVED: &str = "assets/Sub/Moved.pmat2d.ron";
    let project = Project::new();
    let claimant = AssetGuid::from_hash(b"moved");
    let replacement = AssetGuid::from_hash(b"replacement");
    let moved = project.material(MOVED, claimant);
    project.material(OLD, replacement);
    fs::remove_file(&moved).unwrap();
    let catalog = |identities| {
        crate::project_scan::scan(&project.0, &project.0.join("assets"), &project.0.join("excluded"),
            identities, || false).unwrap().physics_materials_2d.unwrap()
    };
    for identities in [false, true] {
        let index = catalog(identities);
        assert_eq!(index.unique_path(claimant).unwrap(), MOVED);
        assert!(index.resolve(Some(claimant), OLD).is_err());
        assert_eq!(index.resolve(None, OLD).unwrap().0, replacement);
    }
    project.material("assets/Copy.pmat2d.ron", claimant);
    for index in [catalog(false), catalog(true), MaterialIndex::scan(&project.0).unwrap()] {
        assert!(index.resolve(Some(claimant), OLD).unwrap_err().contains("DuplicateGuid"));
    }
}

#[test]
fn physics_material_2d_invalid_sidecar_preserves_claim_without_guessing() {
    let project = Project::new();
    const BAD: &str = "assets/Bad.pmat2d.ron";
    const GOOD: &str = "assets/Good.pmat2d.ron";
    let id = AssetGuid::from_hash(b"bad");
    let source = project.material(BAD, id);
    project.material(GOOD, AssetGuid::from_hash(b"good"));
    let mut meta = AssetMeta::for_path(BAD, ImporterKind::Raw);
    meta.guid = id;
    meta.write(&source).unwrap();
    let index = MaterialIndex::scan(&project.0).unwrap();
    assert!(index.contains_guid(id));
    assert!(index.resolve(Some(id), GOOD).unwrap_err().contains("sidecar"));
    assert!(index.identity_for_path(BAD).is_err());
    fs::remove_file(AssetMeta::sidecar_path(&source)).unwrap();
    assert!(MaterialIndex::scan(&project.0).unwrap().resolve(None, BAD).is_err());
}

#[test]
fn physics_material_2d_table_is_deterministic_and_rejects_corrupt_records() {
    let first = AssetGuid([1; 16]);
    let second = AssetGuid([2; 16]);
    let mut entries = BTreeMap::new();
    let rubber = PhysicsMaterial2DData { friction: 100.0, restitution: 1.0,
        friction_combine: PhysicsMaterialCombine2D::Multiply, restitution_combine: PhysicsMaterialCombine2D::Maximum };
    entries.insert(second, rubber);
    entries.insert(first, PhysicsMaterial2DData { friction: -0.0, ..Default::default() });
    let bytes = cook::encode_table(&entries).unwrap();
    let decoded = cook::decode_table(&bytes).unwrap();
    assert_eq!(decoded, entries);
    assert_eq!(decoded[&first].friction.to_bits(), 0);
    assert_eq!(cook::encode_table(&decoded).unwrap(), bytes);
    assert!(cook::decode_table(&bytes[..bytes.len() - 1]).is_err());
    let mut corrupt = bytes.clone();
    corrupt[8] ^= 1;
    assert!(cook::decode_table(&corrupt).unwrap_err().contains("checksum"));
    for (offset, data) in [(44, vec![0u8; 16]), (70, vec![1; 16]), (44 + 16, f32::NAN.to_le_bytes().to_vec()),
        (44 + 25, vec![4])] {
        let mut forged = bytes.clone();
        forged[offset..offset + data.len()].copy_from_slice(&data);
        let hash = blake3::hash(&forged[40..]);
        forged[8..40].copy_from_slice(hash.as_bytes());
        assert!(cook::decode_table(&forged).is_err());
    }
    assert_eq!(cook::decode_table(&cook::encode_table(&BTreeMap::new()).unwrap()).unwrap(), BTreeMap::new());
    entries.insert(AssetGuid::ZERO, rubber);
    assert!(cook::encode_table(&entries).is_err());
}

#[cfg(unix)]
#[test]
fn physics_material_2d_rejects_linked_sources_sidecars_and_directories() {
    use std::os::unix::fs::symlink;
    let project = Project::new();
    let outside = Project::new();
    let id = AssetGuid::from_hash(b"outside");
    let target = outside.material("assets/Ice.pmat2d.ron", id);
    let file = project.0.join("assets/Ice.pmat2d.ron");
    symlink(&target, &file).unwrap();
    symlink(AssetMeta::sidecar_path(&target), AssetMeta::sidecar_path(&file)).unwrap();
    symlink(target.parent().unwrap(), project.0.join("assets/Linked")).unwrap();
    assert!(load(&file).is_err());
    assert!(load(&project.0.join("assets/Linked/Ice.pmat2d.ron")).is_err());
    let index = MaterialIndex::scan(&project.0).unwrap();
    assert!(index.resolve(Some(id), "assets/Linked/Ice.pmat2d.ron").is_err());
    assert!(index.entries().next().is_none());
}
