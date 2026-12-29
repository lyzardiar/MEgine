use super::*;
use crate::asset_db::relocation::move_asset;

fn project() -> (me_project::StagingDir, EditorState) {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/me-editor/data-asset");
    fs::create_dir_all(&scratch).unwrap();
    let stage = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    fs::write(stage.path().join(me_project::PROJECT_FILE), r#"(name: "Data Test", engine_version: "1.0.0", startup_scene: "Scene.mscene.ron")"#).unwrap();
    let state = EditorState::for_project(stage.path().to_owned(), assets);
    (stage, state)
}

fn read_meta(path: &Path) -> AssetMeta {
    AssetMeta::parse_bytes(&fs::read(AssetMeta::sidecar_path(path)).unwrap()).unwrap()
}

#[test]
fn project_menu_and_creation_are_read_only_while_playing() {
    let (_stage, mut state) = project();
    for playing in [false, true] {
        let entries = crate::context_menus::create_asset_entries(playing);
        assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { id, label, enabled, .. }
            if id == COMMAND && label == "Data Asset" && *enabled != playing)));
    }
    state.is_playing = true;
    state.create_asset_file("data_asset");
    assert!(!state.assets_root.join("Data").exists());
}

#[test]
fn creates_and_reveals_a_registered_asset_and_reserves_schema_and_sidecar_names() {
    let (_stage, mut state) = project();
    state.create_asset_file("data_asset");
    let root = state.assets_root.join("Data");
    let first = root.join("NewData.data.json");
    assert_eq!(state.selected_asset.as_ref(), Some(&first));
    assert_eq!(state.current_dir, root);
    assert_eq!(state.focus_panel, FocusPanel::Project);
    let asset = DataAsset::parse(&fs::read(&first).unwrap()).unwrap();
    assert_eq!(asset.schema, "NewData");
    assert_eq!(asset.fields["active"], DataKind::Bool);
    assert_eq!(asset.values["active"], serde_json::Value::Bool(true));
    let first_meta = read_meta(&first);
    assert_eq!(first_meta.importer, ImporterKind::Raw);
    assert!(!first_meta.guid.is_zero());

    let nested = root.join("Shared");
    fs::create_dir(&nested).unwrap();
    state.open_folder(nested.clone());
    let orphan = nested.join("NewData_2.data.json.meta");
    fs::write(&orphan, b"reserved").unwrap();
    state.create_asset_file("data_asset");
    let second = nested.join("NewData_3.data.json");
    assert_eq!(state.selected_asset.as_ref(), Some(&second));
    assert_eq!(fs::read(orphan).unwrap(), b"reserved");
    assert_ne!(read_meta(&second).guid, first_meta.guid);
    let entries = typed::catalog(&state.project_root).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[1].asset.schema, "NewData_3");
}

#[test]
fn duplicate_and_inline_rename_preserve_schema_and_pair_identity() {
    let (_stage, mut state) = project();
    let source = create(&state).unwrap();
    let original = fs::read(&source).unwrap();
    let source_meta = read_meta(&source);
    let orphan = source.with_file_name("NewData_Copy1.data.json.meta");
    fs::write(&orphan, b"reserved").unwrap();
    state.is_playing = true;
    assert!(super::super::duplicate(&state, &source).is_err());
    state.is_playing = false;
    let copy = super::super::duplicate(&state, &source).unwrap();
    assert!(copy.ends_with("NewData_Copy2.data.json"));
    assert_eq!(fs::read(&copy).unwrap(), original);
    assert_eq!(fs::read(orphan).unwrap(), b"reserved");
    let copy_meta = read_meta(&copy);
    assert_ne!(copy_meta.guid, source_meta.guid);
    assert_eq!(copy_meta.importer, ImporterKind::Raw);

    state.selected_asset = Some(copy.clone());
    state.begin_rename_selected_asset();
    assert_eq!(state.asset_rename_draft, "NewData_Copy2");
    state.asset_rename_draft = "SharedStats".into();
    let sidecar = AssetMeta::sidecar_path(&copy);
    let mut updated_sidecar = fs::read(&sidecar).unwrap();
    updated_sidecar.push(b'\n');
    fs::write(&sidecar, &updated_sidecar).unwrap();
    assert!(!state.commit_asset_rename());
    state.begin_rename_selected_asset();
    state.asset_rename_draft = "SharedStats".into();
    assert!(state.commit_asset_rename());
    let renamed = copy.with_file_name("SharedStats.data.json");
    assert!(!copy.exists() && !sidecar.exists());
    assert_eq!(fs::read(&renamed).unwrap(), original);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&renamed)).unwrap(), updated_sidecar);
    assert_eq!(read_meta(&renamed).guid, copy_meta.guid);

    fs::remove_file(AssetMeta::sidecar_path(&renamed)).unwrap();
    assert!(super::super::duplicate(&state, &renamed).is_err());

    let ordinary = state.assets_root.join("ordinary.data.json");
    fs::write(&ordinary, b"{}\n").unwrap();
    let ordinary_copy = super::super::duplicate(&state, &ordinary).unwrap();
    assert!(ordinary_copy.ends_with("ordinary.data_Copy1.json"));
    assert!(!AssetMeta::sidecar_path(&ordinary_copy).exists());
}

#[test]
fn file_moves_keep_data_classification_and_identity() {
    let (_stage, mut state) = project();
    let source = create(&state).unwrap();
    let data = source.parent().unwrap();
    let sibling = data.join("Shared");
    let outside = state.assets_root.join("Ordinary");
    fs::create_dir(&sibling).unwrap();
    fs::create_dir(&outside).unwrap();
    let name = source.file_name().unwrap();
    let outside_target = outside.join(name);
    let source_meta = fs::read(AssetMeta::sidecar_path(&source)).unwrap();
    assert!(move_asset(&mut state, &source, &outside_target, false).unwrap_err().to_string().contains("must remain"));
    assert!(source.is_file() && !outside_target.exists() && !AssetMeta::sidecar_path(&outside_target).exists());
    let moved = sibling.join(name);
    assert!(move_asset(&mut state, &source, &moved, false).unwrap());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&moved)).unwrap(), source_meta);
    assert_eq!(typed::catalog(&state.project_root).unwrap()[0].path, state.rel_path(&moved));

    let ordinary = outside.join("ordinary.DATA.JSON");
    fs::write(&ordinary, b"{}").unwrap();
    assert!(move_asset(&mut state, &ordinary, &sibling.join("ordinary.DATA.JSON"), false).unwrap_err().to_string().contains("treat it as a Data Asset"));
    #[cfg(windows)]
    {
        let alias = state.assets_root.join("data/Shared/ordinary.DATA.JSON");
        assert!(move_asset(&mut state, &ordinary, &alias, false).unwrap_err().to_string().contains("treat it as a Data Asset"));
    }
    let ordinary_target = state.assets_root.join("ordinary.DATA.JSON");
    assert!(move_asset(&mut state, &ordinary, &ordinary_target, false).unwrap());

    let plain = sibling.join("plain.json");
    fs::write(&plain, b"{}").unwrap();
    state.selected_asset = Some(plain.clone());
    state.begin_rename_selected_asset();
    state.asset_rename_draft = "plain.data".into();
    assert!(!state.commit_asset_rename());
    assert!(plain.is_file() && !sibling.join("plain.data.json").exists());
    assert!(move_asset(&mut state, &plain, &outside.join("plain.json"), false).unwrap());
}

#[test]
fn directory_moves_preserve_nested_typed_members() {
    let (_stage, mut state) = project();
    let data = state.assets_root.join("Data");
    let source = data.join("Group");
    let member_dir = source.join("Nested");
    fs::create_dir_all(&member_dir).unwrap();
    state.open_folder(member_dir);
    let member = create(&state).unwrap();
    let original_meta = fs::read(AssetMeta::sidecar_path(&member)).unwrap();
    let assets_root = state.assets_root.clone();

    state.selected_asset = Some(data.clone());
    state.begin_rename_selected_asset();
    state.asset_rename_draft = "Archive".into();
    assert!(!state.commit_asset_rename());
    assert!(member.is_file() && !assets_root.join("Archive").exists());
    let blocked = assets_root.join("Group");
    assert!(move_asset(&mut state, &source, &blocked, true).unwrap_err().to_string().contains("must remain"));
    let target = data.join("Renamed");
    assert!(move_asset(&mut state, &source, &target, true).unwrap());
    let moved = target.join("Nested/NewData.data.json");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&moved)).unwrap(), original_meta);

    let overlong_destination = (0..4).fold(data.clone(), |path, _| path.join("a".repeat(249)));
    assert!(validate_folder_move(&state.project_root, &target, &overlong_destination).is_err());

    let outside = assets_root.join("Ordinary");
    fs::create_dir_all(outside.join("Nested")).unwrap();
    let ordinary = outside.join("Nested/payload.data.json");
    fs::write(&ordinary, b"{}").unwrap();
    let target = data.join("Ordinary");
    assert!(move_asset(&mut state, &outside, &target, true).unwrap_err().to_string().contains("treat it as a Data Asset"));
    fs::rename(&ordinary, ordinary.with_file_name("payload.json")).unwrap();
    assert!(move_asset(&mut state, &outside, &target, true).unwrap());
    assert!(target.join("Nested/payload.json").is_file());
}
