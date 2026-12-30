use super::*;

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
