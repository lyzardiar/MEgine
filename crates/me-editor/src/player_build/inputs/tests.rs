use super::*;

#[test]
fn desktop_player_settings_snapshot_freezes_files_and_detects_change() {
    use me_project::{frame_pacing::FRAME_PACING_PATH, physics_layers::PHYSICS_LAYERS_PATH, player_settings::PLAYER_SETTINGS_PATH};
    let work = super::super::tests::staging();
    let root = work.path().join("project");
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let root = root.canonicalize().unwrap();
    fs::write(root.join(PROJECT_FILE), b"manifest").unwrap();
    let capture = || Snapshot::capture_desktop(&root, work.path(), b"manifest", &[]);
    let defaults = capture().unwrap();
    let files = [(PLAYER_SETTINGS_PATH, "(title:\"Project\")"), (FRAME_PACING_PATH, "(vsync:false)"), (PHYSICS_LAYERS_PATH, "(schema_version:1)"),
        (me_project::script_order::SCRIPT_ORDER_PATH, "(schema_version:1,entries:[])")];
    assert!(files.iter().all(|(path, _)| !defaults.path().join(path).exists()));
    fs::create_dir(root.join("ProjectSettings")).unwrap();
    for (path, value) in files { fs::write(root.join(path), value).unwrap(); }
    assert!(defaults.verify(&root).is_err());
    let snapshot = capture().unwrap();
    snapshot.verify(&root).unwrap();
    for (path, value) in files {
        fs::write(root.join(path), "()").unwrap();
        assert_eq!(fs::read_to_string(snapshot.path().join(path)).unwrap(), value);
        assert!(snapshot.verify(&root).unwrap_err().contains(Path::new(path).file_name().unwrap().to_str().unwrap()));
        fs::write(root.join(path), value).unwrap();
    }
    snapshot.verify(&root).unwrap();
}

#[test]
fn desktop_probe_snapshot_checks_pair_and_captures_optional_metadata() {
    let work = super::super::tests::staging();
    let root = work.path().join("project");
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let root = root.canonicalize().unwrap();
    let scene = "assets/scenes/Main.mscene.ron";
    let scene_meta = AssetMeta::for_path(scene, ImporterKind::Scene);
    let row = ProjectSceneEntry { path: scene.into(), guid: scene_meta.guid, enabled: true };
    fs::write(root.join(PROJECT_FILE), b"manifest").unwrap();
    fs::write(root.join(scene), b"scene").unwrap();
    scene_meta.write(&root.join(scene)).unwrap();
    let [config, hdr] = me_render::reflection_probe::reflection_probe_paths(Path::new(scene));
    let config_meta = AssetMeta::sidecar_path(&config);
    let hdr_meta = AssetMeta::sidecar_path(&hdr);
    let capture = || Snapshot::capture_desktop(&root, work.path(), b"manifest", std::slice::from_ref(&row));
    assert!(!capture().unwrap().path().join(&hdr).exists());
    fs::write(root.join(&hdr), b"radiance").unwrap();
    assert!(capture().err().unwrap().contains("Missing reflection probe descriptor"));
    fs::write(root.join(&config), b"descriptor").unwrap();
    fs::write(root.join(&config_meta), b"metadata").unwrap();
    let snapshot = capture().unwrap();
    for path in [&config, &hdr, &config_meta] {
        assert_eq!(fs::read(snapshot.path().join(path)).unwrap(), fs::read(root.join(path)).unwrap());
    }
    assert!(!snapshot.path().join(&hdr_meta).exists());
    fs::write(root.join(&config_meta), b"changed").unwrap();
    assert!(snapshot.verify(&root).unwrap_err().contains("lighting.ron.meta"));
    fs::remove_file(root.join(&hdr)).unwrap();
    assert!(capture().err().unwrap().contains("Missing reflection probe radiance"));
    fs::write(root.join(&hdr), b"radiance").unwrap();
    fs::create_dir(root.join(&hdr_meta)).unwrap();
    assert!(capture().err().unwrap().contains("lighting.hdr.meta"));
}
