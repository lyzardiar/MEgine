use super::*;
use crate::{AssetMeta, ImporterKind, project_data::{mounted_entries, scan, validate, visit}};
use me_platform::MemoryMount;
use serde_json::json;
use std::fs;

const PATH: &str = "assets/Data/Stats/Bow.data.json";
const OTHER: &str = "assets/Data/Stats/Sword.DATA.JSON";
const SOURCE: &str = r#"{"version":1,"schema":"WeaponStats","fields":{"count":"i32"},"values":{"count":3}}"#;

fn put(root: &Path, path: &str, text: &str, meta: &AssetMeta) {
    let source = root.join(path);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(&source, text).unwrap();
    fs::write(AssetMeta::sidecar_path(&source), meta.encode_bin().unwrap()).unwrap();
}

#[test]
fn typed_envelope_rejects_bad_shape_duplicate_keys_and_unsupported_versions() {
    let bom = format!("\u{feff}  {SOURCE}");
    let parsed = DataAsset::parse(bom.as_bytes()).unwrap();
    assert_eq!(DataAsset::parse(&parsed.encode().unwrap()).unwrap(), parsed);
    for bad in [
        r#"[1,"WeaponStats",{"count":"i32"},{"count":3}]"#.into(),
        SOURCE.replace("1,", "2,"),
        SOURCE.replace("1,", r#"1,"version":1,"#),
        SOURCE.replace("1,", r#"1,"extra":0,"#),
        SOURCE.replace(r#""i32""#, r#""i32","c\u006funt":"i32""#),
        SOURCE.replace(":3", r#":3,"count":4"#),
        SOURCE.replace(":3", r#":3,"other":4"#),
        SOURCE.replace(r#""count":3"#, ""),
        SOURCE.replace(r#""count":3"#, r#""other":3"#),
        SOURCE.replace(r#""i32""#, r#"{"i32":null}"#),
        SOURCE.replace(r#""i32""#, r#""u32""#),
        SOURCE.replace("WeaponStats", "__proto__"),
        SOURCE.replace("count", "constructor"),
        SOURCE.replace("count", "0stats"),
        SOURCE.replace("count", &"x".repeat(65)),
        SOURCE.replace("count", "a b"),
        SOURCE.replace("count", "数量"),
        SOURCE.replace(":3", ":3.0"),
        SOURCE.replace(":3", ":2147483648"),
        SOURCE.replace(":3", ":-2147483649"),
        SOURCE.replace(":3", ":true"),
        SOURCE.replace(":3", ":null"),
        SOURCE.replace(":3", ":[3]"),
        format!("{SOURCE} {{}}"),
    ] {
        assert!(DataAsset::parse(bad.as_bytes()).is_err(), "{bad}");
    }
    assert!(DataAsset::parse(&vec![b' '; MAX_BYTES + 1]).unwrap_err().contains("1 MiB"));
    assert!(!valid_name("prototype"));
    assert!(valid_name(&"_".repeat(64)));
    assert!(is_typed_path(OTHER));
    for path in ["assets/Other/a.data.json", "assets/Data/../a.data.json", "assets/Data/a.json", "assets/Data/.data.json", "assets/Data/a.data.json.meta"] {
        assert!(!is_typed_path(path), "{path}");
    }
}

#[test]
fn typed_scalar_limits_apply_to_both_reads_and_writes() {
    let mut data = DataAsset::parse(SOURCE.as_bytes()).unwrap();
    for (kind, accepted, refused) in [
        (DataKind::Bool, json!(true), json!(1)),
        (DataKind::I32, json!(i32::MIN), json!(2147483648i64)),
        (DataKind::F32, json!(1.25), json!(1e39)),
        (DataKind::F32, json!(0), json!(1e-47)),
        (DataKind::String, json!("弓".repeat(1365) + "!"), json!("弓".repeat(1366))),
    ] {
        data.fields.insert("count".into(), kind);
        data.values.insert("count".into(), accepted);
        assert_eq!(DataAsset::parse(&data.encode().unwrap()).unwrap(), data);
        data.values.insert("count".into(), refused);
        assert!(data.encode().is_err());
        assert!(DataSchemas::default().register(&data).is_err());
        assert!(DataAsset::parse(&serde_json::to_vec(&data).unwrap()).is_err());
    }
    data.fields.clear();
    data.values.clear();
    assert!(data.encode().is_err());
    for i in 0..=MAX_FIELDS {
        data.fields.insert(format!("f{i}"), DataKind::Bool);
        data.values.insert(format!("f{i}"), json!(true));
        assert_eq!(data.encode().is_ok(), i < MAX_FIELDS);
    }
    assert!(DataAsset::parse(&serde_json::to_vec(&data).unwrap()).is_err());
}

#[test]
fn typed_identity_survives_move_but_refuses_replaced_or_missing_sidecar() {
    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = project.path();
    let meta = AssetMeta::for_path(PATH, ImporterKind::Raw);
    let data = DataAsset::parse(SOURCE.as_bytes()).unwrap();
    put(root, PATH, SOURCE, &meta);
    validate_edit(root, PATH, meta.guid, &data).unwrap();
    fs::rename(root.join(PATH), root.join(OTHER)).unwrap();
    fs::rename(root.join(format!("{PATH}.meta")), root.join(format!("{OTHER}.meta"))).unwrap();
    let entry = catalog(root).unwrap().pop().unwrap();
    assert_eq!((entry.guid, entry.path.as_str(), &entry.asset), (meta.guid, OTHER, &data));
    assert!(validate_edit(root, PATH, meta.guid, &data).is_err());
    validate_edit(root, OTHER, meta.guid, &data).unwrap();
    put(root, OTHER, SOURCE, &AssetMeta::for_path(OTHER, ImporterKind::Raw));
    assert!(validate_edit(root, OTHER, meta.guid, &data).is_err());
    put(root, OTHER, SOURCE, &AssetMeta::for_path(OTHER, ImporterKind::Script));
    assert!(catalog(root).unwrap().is_empty());
    assert!(validate(root).is_err());
    fs::remove_file(root.join(format!("{OTHER}.meta"))).unwrap();
    assert!(catalog(root).unwrap().is_empty());
    assert!(scan(root).is_err());
    assert!(validate(root).is_err());
}

#[test]
fn typed_schema_shape_is_checked_before_save_and_packaging_but_plain_json_stays_lazy() {
    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = project.path();
    let first = AssetMeta::for_path(PATH, ImporterKind::Raw);
    let second = AssetMeta::for_path(OTHER, ImporterKind::Raw);
    put(root, PATH, SOURCE, &first);
    put(root, OTHER, &SOURCE.replace(":3", ":9"), &second);
    let mut packaged = Vec::new();
    visit(root, |path, bytes, sidecar, meta| {
        assert_eq!(AssetMeta::parse_bytes(sidecar).unwrap().guid, meta.guid);
        packaged.push((path.to_owned(), DataAsset::parse(bytes).unwrap().values["count"].clone()));
        Ok(())
    }).unwrap();
    assert_eq!(packaged, [(PATH.into(), json!(3)), (OTHER.into(), json!(9))]);
    let conflict = SOURCE.replace("count", "damage");
    let mut update = DataAsset::parse(conflict.as_bytes()).unwrap();
    assert!(validate_edit(root, PATH, first.guid, &update).is_err());
    put(root, PATH, &conflict, &first);
    assert!(validate(root).unwrap_err().to_string().contains("WeaponStats"));
    assert!(catalog(root).is_err());
    update.schema = "OtherStats".into();
    validate_edit(root, PATH, first.guid, &update).unwrap();
    put(root, PATH, SOURCE, &first);
    let plain = "assets/Data/legacy.json";
    put(root, plain, "{", &AssetMeta::for_path(plain, ImporterKind::Raw));
    assert_eq!(scan(root).unwrap().len(), 3);
    assert_eq!(catalog(root).unwrap().len(), 2);
    assert!(validate(root).unwrap_err().to_string().contains(plain));
}

#[test]
fn typed_mount_requires_raw_sidecar_and_unique_guid() {
    let mount = MemoryMount::new();
    let meta = AssetMeta::for_path(PATH, ImporterKind::Raw);
    let mut paths = vec![PATH.to_owned(), "assets/Data/plain.json".into()];
    mount.insert(PATH, SOURCE.as_bytes().to_vec()).unwrap();
    assert!(mounted_entries(&mount, &paths).is_err());
    mount.insert(&format!("{PATH}.meta"), AssetMeta::for_path(PATH, ImporterKind::Script).encode_bin().unwrap()).unwrap();
    assert!(mounted_entries(&mount, &paths).is_err());
    mount.insert(&format!("{PATH}.meta"), meta.encode_bin().unwrap()).unwrap();
    assert_eq!(mounted_entries(&mount, &paths).unwrap(), [(meta.guid, PATH.to_owned())]);
    paths.push(OTHER.into());
    mount.insert(OTHER, SOURCE.as_bytes().to_vec()).unwrap();
    mount.insert(&format!("{OTHER}.meta"), meta.encode_bin().unwrap()).unwrap();
    assert!(mounted_entries(&mount, &paths).is_err());
}
