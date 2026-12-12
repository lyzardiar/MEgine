use super::*;
use crate::asset_db::trash::move_pair;
use me_project::StagingDir;

fn project() -> (StagingDir, EditorState) {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/assetcopy/tests");
    fs::create_dir_all(&scratch).unwrap();
    let stage = StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let state = EditorState::for_project(stage.path().to_owned(), assets);
    (stage, state)
}

fn read(path: &Path, kind: Kind) -> AssetMeta {
    let meta = AssetMeta::read(path, "", kind).unwrap();
    assert_eq!(meta.importer, kind);
    assert!(!meta.guid.is_zero());
    meta
}

#[test]
fn creation_and_export_must_stay_inside_the_project_mount() {
    let (_project, mut state) = project();
    let (_other, external) = project();
    assert!(export_folder(&state, "../Animations").is_err());
    let animations = export_folder(&state, "Animations").unwrap();
    assert_eq!(animations, state.assets_root.join("Animations"));
    state.assets_root = external.assets_root;
    let outside = state.assets_root.join("foreign.timeline.ron");
    assert!(create(&state, &outside, b"()", Kind::Raw).is_err());
    assert!(export_folder(&state, "Animations").is_err());
    assert!(!outside.exists() && !AssetMeta::sidecar_path(&outside).exists());
    assert!(!state.assets_root.join("Animations").exists());
}

#[test]
fn compound_names_keep_type_and_never_replace_orphan_sidecars() {
    let (_stage, state) = project();
    for &(suffix, kind) in COMPOUND {
        let source = state.assets_root.join(format!("角色.v2{suffix}"));
        fs::write(&source, b"original payload").unwrap();
        let orphan = state.assets_root.join(format!("角色.v2_Copy1{suffix}.meta"));
        fs::write(&orphan, b"reserved").unwrap();
        let copy = duplicate(&state, &source).unwrap();
        assert_eq!(copy, state.assets_root.join(format!("角色.v2_Copy2{suffix}")));
        assert_eq!(fs::read(&copy).unwrap(), b"original payload");
        assert_eq!(fs::read(&orphan).unwrap(), b"reserved");
        assert!(!AssetMeta::sidecar_path(&source).exists());
        if let Some(kind) = kind { read(&copy, kind); }
        else { assert!(!AssetMeta::sidecar_path(&copy).exists()); }
    }
    let file = state.assets_root.join("notes.v1.txt");
    fs::write(&file, b"notes").unwrap();
    let copy = duplicate(&state, &file).unwrap();
    assert!(copy.ends_with("notes.v1_Copy1.txt"));
    assert!(!AssetMeta::sidecar_path(&copy).exists());
}

#[test]
fn sprite_duplicate_preserves_settings_and_assigns_fresh_identity_on_name_reuse() {
    let (_stage, mut state) = project();
    let source = state.assets_root.join("sheet.png");
    fs::write(&source, b"source").unwrap();
    let mut meta = AssetMeta::for_path("assets/sheet.png", Kind::Sprite);
    meta.texture.max_size = 1024;
    meta.sprite.mode = me_asset::SpriteMode::Multiple;
    meta.sprite.add_slice("Head".into(), [0, 0, 32, 32]).unwrap();
    meta.sprite.normal_map_guid = Some(AssetGuid::from_hash(b"normal"));
    meta.write(&source).unwrap();
    let before = fs::read(AssetMeta::sidecar_path(&source)).unwrap();
    state.selected_asset = Some(source.clone());
    state.project_sprite_slice = 1;
    state.duplicate_selected_asset();
    assert!(!state.assets_root.join("sheet_Copy1.png").exists());
    assert_eq!(state.selected_asset.as_ref(), Some(&source));
    state.project_sprite_slice = 0;
    state.duplicate_selected_asset();
    let copy = state.selected_asset.clone().unwrap();
    assert!(copy.ends_with("sheet_Copy1.png"));
    let first = read(&copy, Kind::Sprite);
    assert_ne!(first.guid, meta.guid);
    assert_eq!(first.sprite, meta.sprite);
    assert_eq!(first.texture, meta.texture);
    assert_eq!(state.project_sprite_sources[&copy].guid, first.guid);
    let moved = state.assets_root.join("moved.png");
    move_pair(&copy, &moved, true).unwrap();
    let next = duplicate(&state, &source).unwrap();
    assert_eq!(next, copy);
    let second = read(&next, Kind::Sprite);
    assert_ne!(second.guid, first.guid);
    assert_ne!(second.guid, meta.guid);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&source)).unwrap(), before);
}

#[test]
fn importer_settings_survive_and_damaged_sidecar_blocks_the_copy() {
    let (_stage, state) = project();
    for (name, kind) in [("track.wav", Kind::Audio), ("font.ttc", Kind::Font), ("normal.png", Kind::TextureNormal)] {
        let source = state.assets_root.join(name);
        fs::write(&source, b"data").unwrap();
        let mut original = AssetMeta::for_path(name, kind);
        if kind == Kind::Audio { original.audio.force_to_mono = true; }
        if kind == Kind::Font { original.font.face_index = 2; }
        original.write(&source).unwrap();
        let copy = read(&duplicate(&state, &source).unwrap(), kind);
        assert_ne!(copy.guid, original.guid);
        assert_eq!(copy.audio, original.audio);
        assert_eq!(copy.font, original.font);
        assert_eq!(copy.texture, original.texture);
    }
    let broken = state.assets_root.join("bad.mat.ron");
    fs::write(&broken, b"data").unwrap();
    fs::write(AssetMeta::sidecar_path(&broken), b"(schema_version: 2, guid: ???)").unwrap();
    assert!(duplicate(&state, &broken).is_err());
    assert!(!state.assets_root.join("bad_Copy1.mat.ron").exists());
    assert!(!state.assets_root.join("bad_Copy1.mat.ron.meta").exists());
    assert!(duplicate(&state, &AssetMeta::sidecar_path(&broken)).is_err());
}

#[test]
fn templates_and_scene_copies_are_new_pairs_and_leave_existing_assets_unchanged() {
    let (_stage, mut state) = project();
    for (action, name, importer) in [
        ("scene", "NewScene", Kind::Scene), ("prefab", "NewPrefab", Kind::Prefab),
        ("material", "NewMaterial", Kind::Material), ("shader", "CustomSurface", Kind::Shader),
        ("physmat", "NewPhysicsMaterial", Kind::Raw), ("timeline", "NewTimeline", Kind::Raw),
        ("script", "NewBehaviour", Kind::Script), ("scene2d", "NewScene2D", Kind::Scene),
    ] {
        let suffix = match action {
            "scene" | "scene2d" => "mscene.ron", "prefab" => "prefab.ron", "material" => "mat.ron",
            "shader" => "wgsl", "physmat" => "physmat.ron", "timeline" => "timeline.ron", _ => "js",
        };
        let orphan = state.assets_root.join(format!("{name}.{suffix}.meta"));
        fs::write(&orphan, b"untouched").unwrap();
        if action == "scene2d" { state.create_2d_scene_asset(); } else { state.create_asset_file(action); }
        let path = state.selected_asset.clone().unwrap();
        assert_eq!(path, state.assets_root.join(format!("{name}_2.{suffix}")), "{}", state.status_message);
        let original = read(&path, importer);
        assert_eq!(fs::read(&orphan).unwrap(), b"untouched");
        let copy = duplicate(&state, &path).unwrap();
        assert_ne!(read(&copy, importer).guid, original.guid);
        assert_eq!(fs::read(&path).unwrap(), fs::read(&copy).unwrap());
        if importer == Kind::Scene {
            assert!(crate::scene_document::is_scene_document(&copy));
            assert_eq!(me_scene::load_scene_ron(&copy).unwrap().name, format!("{name}_2"));
        }
        if importer == Kind::Prefab {
            let index = me_asset::PrefabAssetIndex::scan(&state.project_root).unwrap();
            assert_eq!(index.resolve_strict(Some(original.guid), &state.rel_path(&path)).unwrap().path, path);
        }
    }
}

#[test]
fn publish_does_not_replace_either_half_or_leave_partial_staging_files() {
    let (_stage, state) = project();
    let path = state.assets_root.join("file.wgsl");
    let sidecar = AssetMeta::sidecar_path(&path);
    fs::write(&path, b"payload").unwrap();
    assert!(create(&state, &path, b"wrong", Kind::Shader).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"payload");
    assert!(!sidecar.exists());
    fs::remove_file(&path).unwrap();
    fs::write(&sidecar, b"reserved").unwrap();
    assert!(create(&state, &path, b"wrong", Kind::Shader).is_err());
    assert!(!path.exists());
    assert_eq!(fs::read(&sidecar).unwrap(), b"reserved");
    fs::remove_file(&sidecar).unwrap();
    struct Interrupted;
    impl Read for Interrupted {
        fn read(&mut self, _: &mut [u8]) -> Result<usize> { Err(Error::other("simulated read failure")) }
    }
    assert!(publish(&path, Interrupted, Some(b"metadata")).is_err());
    assert_eq!(fs::read_dir(&state.assets_root).unwrap().count(), 0);
}

#[test]
fn legacy_identity_is_replaced_without_rewriting_the_original_or_dependency_guids() {
    let (_stage, state) = project();
    let original = AssetGuid::from_hash(b"source").to_string();
    let dependency = AssetGuid::from_hash(b"normal").to_string();
    let path = state.assets_root.join("icons.png");
    fs::write(&path, b"image").unwrap();
    let meta = serde_json::json!({ "schemaVersion": 1, "guid": original, "settings": { "normal": dependency, "slices": [1, 4] } });
    let source = AssetMeta::sidecar_path(&path);
    fs::write(&source, meta.to_string()).unwrap();
    let copied: serde_json::Value = serde_json::from_slice(&fs::read(AssetMeta::sidecar_path(&duplicate(&state, &path).unwrap())).unwrap()).unwrap();
    assert_ne!(copied["guid"], meta["guid"]);
    assert_eq!(copied["settings"], meta["settings"]);
    assert_eq!(fs::read_to_string(source).unwrap(), meta.to_string());
    let scene = state.assets_root.join("Map.mscene.bin");
    fs::write(&scene, b"scene bytes").unwrap();
    fs::write(AssetMeta::sidecar_path(&scene), serde_json::json!({ "guid": original }).to_string()).unwrap();
    let copied_scene = duplicate(&state, &scene).unwrap();
    assert_ne!(read(&copied_scene, Kind::Scene).guid.to_string(), original);
}

#[test]
fn atlas_guard_competing_payload_or_meta_during_staging_survives() {
    struct Competitor<'a> { target: &'a Path, fired: bool }
    impl Read for Competitor<'_> {
        fn read(&mut self, dst: &mut [u8]) -> Result<usize> {
            if self.fired { return Ok(0); }
            self.fired = true;
            fs::write(self.target, b"external")?;
            dst[0] = 1;
            Ok(1)
        }
    }
    let (_stage, state) = project();
    let asset = state.assets_root.join("candidate.spriteatlas.ron");
    let meta = AssetMeta::sidecar_path(&asset);
    for (competing, vacant) in [(&asset, &meta), (&meta, &asset)] {
        let source = Competitor { target: competing, fired: false };
        assert!(publish(&asset, source, Some(b"own metadata")).is_err());
        assert_eq!(fs::read(competing).unwrap(), b"external");
        assert!(!vacant.exists());
        assert_eq!(fs::read_dir(&state.assets_root).unwrap().count(), 1);
        fs::remove_file(competing).unwrap();
    }
}

#[test]
fn atlas_guard_rollback_restores_replaced_and_in_place_edited_sidecars() {
    let (_stage, state) = project();
    let meta = state.assets_root.join("candidate.spriteatlas.ron.meta");
    let recovery = state.assets_root.join(".recovery");
    fs::write(&meta, b"ours").unwrap();
    let owner = File::open(&meta).unwrap();
    fs::write(&meta, b"edited").unwrap();
    rollback_sidecar(&meta, &recovery, &owner, b"ours").unwrap();
    assert_eq!(fs::read(&meta).unwrap(), b"edited");
    fs::rename(&meta, state.assets_root.join("moved")).unwrap();
    fs::write(&meta, b"ours").unwrap();
    let replacement = File::open(&meta).unwrap();
    rollback_sidecar(&meta, &recovery, &owner, b"ours").unwrap();
    assert!(me_project::same_open_file(&replacement, &File::open(&meta).unwrap()).unwrap());
    assert!(!recovery.exists());
}

#[test]
fn render_texture_string_table_and_clip_commands_preserve_occupied_pairs_and_renew_identity() {
    const FOREIGN_META: &[u8] = b"reserved external metadata";
    const FOREIGN_ASSET: &[u8] = b"reserved external asset";
    for (command, kind, first, next, third) in [
        ("AssetCreate_RenderTexture", Kind::RenderTexture, "New Render Texture.rendertexture.ron", "New Render Texture 1.rendertexture.ron", "New Render Texture 2.rendertexture.ron"),
        ("Menu_CreateStringTable", Kind::StringTable, "NewStringTable.loctable.ron", "NewStringTable 1.loctable.ron", "NewStringTable 2.loctable.ron"),
        ("ProjCreate_Anim2dClip", Kind::Animation2DClip, "NewAnimation2D.anim2d.ron", "NewAnimation2D_2.anim2d.ron", "NewAnimation2D_3.anim2d.ron"),
    ] {
        let (_stage, mut state) = project();
        let mut app = crate::build_editor_shell_app(true);
        let first = state.assets_root.join(first);
        let orphan = AssetMeta::sidecar_path(&first);
        let existing = state.assets_root.join(next);
        let expected = state.assets_root.join(third);
        fs::write(&orphan, FOREIGN_META).unwrap();
        fs::write(&existing, FOREIGN_ASSET).unwrap();
        let execute = |state: &mut EditorState, app: &mut me_app::App| {
            assert!(crate::control_actions::handle_unity_command(command, state, app, None));
            assert_eq!(state.selected_asset.as_deref(), Some(expected.as_path()));
            assert_eq!(fs::read(&orphan).unwrap(), FOREIGN_META);
            assert!(!first.exists());
            assert_eq!(fs::read(&existing).unwrap(), FOREIGN_ASSET);
            assert!(!AssetMeta::sidecar_path(&existing).exists());
            assert!(fs::metadata(&expected).unwrap().len() > 0);
            read(&expected, kind).guid
        };
        let original = execute(&mut state, &mut app);
        fs::remove_file(&expected).unwrap();
        fs::remove_file(AssetMeta::sidecar_path(&expected)).unwrap();
        state.selected_asset = None;
        assert_ne!(execute(&mut state, &mut app), original);
    }
}
