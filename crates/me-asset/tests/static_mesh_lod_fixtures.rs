use me_asset::{ModelAssetIndex, gltf_skin::cook_gltf_model};
use std::path::Path;

#[test]
fn lod_fixtures_keep_indexed_static_geometry_through_import() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/static-mesh-lod-group");
    let sources = ModelAssetIndex::scan(&project).expect("scan fixture models");
    let expected = [
        (120, "b43641ed-62b3-5265-b6a9-c9044da717bd"),
        (48, "d4c697c2-9828-54f6-8249-4b7048fb12f3"),
        (12, "4b745820-ad04-5576-aacb-fb051f82cfc3"),
    ];
    for (level, (triangles, guid)) in expected.into_iter().enumerate() {
        let path = format!("assets/meshes/CubeLOD{level}.glb");
        let source = sources.resolve(None, &path).expect("resolve fixture model");
        let asset_guid = source.guid.expect("read model GUID from sidecar");
        assert_eq!(asset_guid.to_string(), guid);
        assert_eq!(sources.resolve(Some(asset_guid), "").unwrap().relative, path);

        let raw = gltf::Gltf::open(&source.path).expect("read fixture GLB");
        let mut primitives = raw.meshes().flat_map(|mesh| mesh.primitives());
        let primitive = primitives.next().expect("one primitive");
        assert!(primitives.next().is_none());
        assert_eq!(primitive.mode(), gltf::mesh::Mode::Triangles);
        assert_eq!(primitive.material().alpha_mode(), gltf::material::AlphaMode::Opaque);
        let reader = primitive.reader(|_| raw.blob.as_deref());
        let source_indices: Vec<_> = reader.read_indices().expect("explicit indices").into_u32().collect();
        let cooked = cook_gltf_model(&source.path, 0).expect("cook via shared GLB importer");
        assert!(cooked.skin.is_none());
        assert_eq!(cooked.mesh.indices.len(), triangles * 3);
        assert_eq!(cooked.mesh.indices, source_indices);
        assert_eq!(cooked.mesh.aabb_min, [-0.5; 3]);
        assert_eq!(cooked.mesh.aabb_max, [0.5; 3]);
        assert!(cooked.mesh.vertices.iter().all(|vertex| vertex.position.iter().map(|p| p * p).sum::<f32>() <= 1.0));
        for triangle in cooked.mesh.indices.chunks_exact(3) {
            let [a, b, c] = [triangle[0], triangle[1], triangle[2]].map(|index| &cooked.mesh.vertices[index as usize]);
            // All triangles face outwards and have nonzero area.
            let [ux, uy, uz] = std::array::from_fn(|i| b.position[i] - a.position[i]);
            let [vx, vy, vz] = std::array::from_fn(|i| c.position[i] - a.position[i]);
            let cross = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx];
            assert!(cross.into_iter().zip(a.normal).map(|(x, n)| x * n).sum::<f32>() > 0.0);
        }
    }
}
