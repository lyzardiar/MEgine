//! Verifies the pre-LOD ungrouped scene and can generate its MSCENE41 witness.

use me_scene::save_scene_bin;
use me_scene_importer::{load_scene_bin, load_scene_ron};
use std::{env, fs, path::PathBuf};

#[test]
fn legacy41_ungrouped_scene_and_builtin_cube() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/static-mesh-lod-group-history/assets/scenes");
    let ron = root.join("Legacy41.mscene.ron");
    let bin = root.join("Legacy41.mscene.bin");
    assert!(fs::read_to_string(&ron).expect("read RON source").contains("schema_version: 41"));
    let scene = load_scene_ron(&ron).expect("load pre-LOD RON");
    let meshes: Vec<_> = scene.entities.iter().filter_map(|entity| entity.mesh.as_ref().map(|mesh| (entity.stable_id, entity.name.as_str(), mesh.mesh_id, mesh.enabled))).collect();
    assert_eq!(meshes, [(10, "Legacy Ungrouped Mesh", 0, true), (11, "Independent Renderer Control", 0, true)]);
    if env::var_os("ME_LOD_GENERATE_LEGACY41").is_some() {
        let revision = std::process::Command::new("git").args(["rev-parse", "HEAD"]).current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")).output().expect("read source revision");
        assert!(revision.status.success() && String::from_utf8_lossy(&revision.stdout).trim() == "cf3a4ca902a9881d3e0381d671e3e6c7791ff267", "legacy generation requires the recorded pre-LOD revision");
        save_scene_bin(&bin, &scene).expect("write MSCENE41 through scene archive");
    }
    assert_eq!(&fs::read(&bin).expect("read binary witness")[..8], b"MSCENE41");
    assert_eq!(load_scene_bin(&bin).expect("read MSCENE41"), scene);
    let mesh = me_render::create_cube_mesh(0.5);
    assert_eq!((mesh.vertices.len(), mesh.indices.len()), (24, 36));
    if let Some(path) = env::var_os("ME_LOD_MESH_FINGERPRINT_OUTPUT") {
        let mut bytes = Vec::new();
        for vertex in &mesh.vertices {
            for value in vertex.position.into_iter().chain(vertex.normal).chain(vertex.uv).chain(vertex.tangent) { bytes.extend_from_slice(&value.to_le_bytes()); }
        }
        for index in &mesh.indices { bytes.extend_from_slice(&index.to_le_bytes()); }
        fs::write(path, bytes).expect("write canonical vertex and index stream");
    }
}
