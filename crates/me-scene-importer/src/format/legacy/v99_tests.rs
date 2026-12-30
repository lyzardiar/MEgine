use super::*;

#[test]
fn navmesh_obstacle_reads_original_mscene99_with_controller_and_rig() {
    // Written by the pre-obstacle v99 CLI from the original v98 rig fixture.
    let bytes = include_bytes!("fixtures/mscene99-before-nav-obstacle.bin");
    assert!(bytes.starts_with(binary::SCENE_BIN_MAGIC_V99));
    let legacy = decode_scene_bin(include_bytes!("fixtures/mscene98-original.bin")).unwrap();
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = decode_scene_bin_with_diagnostics(bytes, &mut diagnostics).unwrap();
    assert_eq!((diagnostics.source_schema_version, scene.schema_version), (99, SCENE_SCHEMA_VERSION));
    assert!(scene.entities.iter().all(|row| row.navmesh_obstacle_3d.is_none()));
    assert_eq!(scene, legacy);
    let preview = read_binary_scene_preview(bytes, 1, || false).unwrap();
    assert_eq!(preview[0].stable_id, scene.entities[0].stable_id);
    assert!(preview[0].unsupported_mesh_components);
    assert!(read_binary_scene_preview(bytes, 0, || false).is_err());
    assert!(decode_scene_bin(&bytes[..bytes.len() / 2]).is_err());
    let upgraded = encode_scene_bin(&scene).unwrap();
    assert!(upgraded.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(me_scene::format::decode_scene_bin(&upgraded).unwrap(), scene);
}
