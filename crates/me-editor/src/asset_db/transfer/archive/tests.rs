use super::*;

fn workspace() -> StagingDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().join("tmp/docs-artifacts/hub_32826711_editor_runtime");
    fs::create_dir_all(&root).unwrap();
    StagingDir::new(&root).unwrap()
}

fn asset(path: &str) -> Entry {
    let importer = expected_importer(Path::new(path)).unwrap_or(ImporterKind::Prefab);
    let meta = AssetMeta::for_path(path, importer);
    Entry { path: path.into(), guid: meta.guid, bytes: vec![0, 42, 255], meta: meta.encode_bin().unwrap() }
}

fn install_fixture(root: &Path, entry: &Entry) {
    let path = root.join(&entry.path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(AssetMeta::sidecar_path(&path), &entry.meta).unwrap();
    fs::write(path, &entry.bytes).unwrap();
}

#[test]
fn asset_transfer_archive_preserves_bytes_and_orders_entries() {
    let root = workspace();
    let mut second = asset("assets/图形/z.png");
    second.meta = format!("schema: 1\r\nguid: {}\r\nimporter: texture\r\n", second.guid).into_bytes();
    let mut first = asset("assets/a.prefab.ron");
    first.meta = format!("\u{feff}guid: \"{}\"\r\n", first.guid).into_bytes();
    install_fixture(root.path(), &first);
    install_fixture(root.path(), &second);

    let one = root.path().join("exports/new/one.mepkg");
    let two = root.path().join("exports/two.mepkg");
    let paths = [second.path.clone(), first.path.clone()];
    let entries = collect(root.path(), &paths).unwrap();
    write(&one, &entries).unwrap();
    write(&two, &[second, first]).unwrap();
    let original = fs::read(&one).unwrap();
    assert_eq!(fs::read(&two).unwrap(), original);
    assert_eq!(read(&one).unwrap(), entries);
    assert!(write(&one, &[]).is_err());
    assert_eq!(fs::read(&one).unwrap(), original);
}

#[test]
fn asset_transfer_archive_rejects_path_and_sidecar_collisions() {
    for path in ["../assets/a", "assets//a", "assets/a\\b", "assets/../a", "assets/Packages/a", "assets/pACKageS/a", "assets/a/.hidden",
        "assets/NUL.txt", "assets/COM¹", "assets/a. ", "assets/a.meta", "assets/a:stream", "assets/tmp/a", "Assets/a"]
    {
        assert!(validate_path(path).is_err(), "{path}");
    }
    for paths in [["assets/Folder/a", "assets/folder/b"], ["assets/a", "assets/A"], ["assets/a", "assets/a/b"],
        ["assets/a", "assets/a.meta/b"], ["assets/ß/a", "assets/ss/b"]]
    {
        assert!(validate_paths(paths).is_err(), "{paths:?}");
    }
    assert!(validate_paths(["assets/folder/a", "assets/folder/b"]).is_ok());
}

#[test]
fn asset_transfer_archive_rejects_invalid_and_duplicate_guids() {
    let root = workspace();
    let archive = root.path().join("invalid.mepkg");
    let entry = asset("assets/a.prefab.ron");
    let guid = entry.guid;
    let duplicate = Entry { path: "assets/b.prefab.ron".into(), guid, bytes: vec![], meta: entry.meta.clone() };
    assert!(write(&archive, &[entry, duplicate]).unwrap_err().contains("duplicate GUID"));
    for (entry_guid, meta) in [
        (guid, format!("(guid: \"{guid}\", importer: Broken)")),
        (guid, format!("{{\"guid\":\"{guid}\",\"schema_version\":2,\"unknown\":true}}")),
        (guid, format!("guid: {guid}\nbroken: true")),
        (guid, format!("guid: {}", AssetGuid::ZERO)),
        (AssetGuid::ZERO, format!("guid: {guid}")),
    ] {
        let entry = Entry { path: "assets/a.prefab.ron".into(), guid: entry_guid, meta: meta.into_bytes(), bytes: vec![] };
        assert!(write(&archive, &[entry]).is_err());
        assert!(!archive.exists());
    }
}

#[test]
fn asset_transfer_archive_rejects_bad_framing_and_checksum() {
    let root = workspace();
    let archive = root.path().join("invalid.mepkg");
    write(&archive, &[asset("assets/a.prefab.ron")]).unwrap();
    let original = fs::read(&archive).unwrap();

    let mut corrupted = original.clone();
    let final_byte = corrupted.last_mut().unwrap();
    *final_byte ^= 1;
    fs::write(&archive, corrupted).unwrap();
    assert!(read(&archive).unwrap_err().contains("checksum mismatch"));

    let mut malformed = original.clone();
    malformed[HEADER_BYTES + 8..HEADER_BYTES + 16].copy_from_slice(&u64::MAX.to_le_bytes());
    let (prefix, checksum) = malformed.split_at_mut(original.len() - HASH_BYTES);
    checksum.copy_from_slice(blake3::hash(prefix).as_bytes());
    fs::write(&archive, malformed).unwrap();
    assert!(read(&archive).unwrap_err().contains("entry length"));

    fs::write(&archive, &original[..HEADER_BYTES]).unwrap();
    assert!(read(&archive).unwrap_err().contains("truncated"));
}

#[test]
fn asset_transfer_archive_rejects_missing_and_linked_sources() {
    let root = workspace();
    let entry = asset("assets/a.prefab.ron");
    let paths = [entry.path.clone()];
    let source = root.path().join(&entry.path);
    install_fixture(root.path(), &entry);
    fs::remove_file(AssetMeta::sidecar_path(&source)).unwrap();
    assert!(collect(root.path(), &paths).is_err());

    install_fixture(root.path(), &entry);
    fs::hard_link(source, root.path().join("linked-source")).unwrap();
    assert!(collect(root.path(), &paths).unwrap_err().contains("hard links"));

    let archive = root.path().join("source.mepkg");
    write(&archive, &[entry]).unwrap();
    fs::hard_link(&archive, root.path().join("linked-archive")).unwrap();
    assert!(read(&archive).unwrap_err().contains("hard links"));
}

#[cfg(any(windows, unix))]
#[test]
fn asset_transfer_archive_rejects_linked_output_parent() {
    let root = workspace();
    let outside = root.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let link = root.path().join("link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    #[cfg(windows)]
    super::super::junction(root.path(), "link", "outside");
    assert!(write(&link.join("new/file.mepkg"), &[asset("assets/a.prefab.ron")]).is_err());
    assert!(!outside.join("new").exists());
}
