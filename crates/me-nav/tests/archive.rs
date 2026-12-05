use me_nav::{NavMeshArchiveV1, NavMeshFormatError, bake_navmesh_3d, decode_navmesh, encode_navmesh};

fn archive() -> NavMeshArchiveV1 {
    let a = [0.0, 0.0, 0.0];
    let b = [0.0, 0.0, 10.0];
    let c = [20.0, 0.0, 10.0];
    let d = [20.0, 0.0, 0.0];
    NavMeshArchiveV1::from_baked(bake_navmesh_3d(&[[a, b, c], [a, c, d]], Default::default()).unwrap(), [17; 32])
}

#[test]
fn archive_checks_magic_length_and_one_bit_changes() {
    let bytes = encode_navmesh(&archive()).unwrap();
    assert_eq!(decode_navmesh(&bytes).unwrap(), archive());
    let mut unaligned = vec![0];
    unaligned.extend_from_slice(&bytes);
    assert_eq!(decode_navmesh(&unaligned[1..]).unwrap(), archive());
    for offset in [8, 39, 40, 48, bytes.len() - 1] {
        let mut corrupt = bytes.clone();
        corrupt[offset] ^= 1;
        assert_eq!(decode_navmesh(&corrupt), Err(NavMeshFormatError::CorruptNavMesh("BLAKE3 checksum mismatch".into())));
    }
    for truncated in [&bytes[..39], &bytes[..bytes.len() - 1]] {
        assert!(matches!(decode_navmesh(truncated), Err(NavMeshFormatError::CorruptNavMesh(_))));
    }
    let mut newer = bytes;
    newer[7] = b'2';
    assert_eq!(decode_navmesh(&newer), Err(NavMeshFormatError::UnsupportedVersion(2)));
    newer[7] = b'A';
    assert!(matches!(decode_navmesh(&newer), Err(NavMeshFormatError::CorruptNavMesh(_))));
}

fn authenticate(payload: &[u8]) -> Vec<u8> {
    let mut bytes = b"MENAVM01".to_vec();
    bytes.extend_from_slice(blake3::hash(payload).as_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

#[test]
fn archive_validates_payload_and_graph_even_with_matching_checksum() {
    type Edit = fn(&mut NavMeshArchiveV1);
    let edits: [Edit; 7] = [
        |a| a.vertices[0][1] = f32::NAN,
        |a| a.polygons[0].vertex_indices[0] = u32::MAX,
        |a| a.polygons[0].neighbors[0] = Some(0),
        |a| a.island_ids[0] = 1,
        |a| a.triangles[0][0] = u32::MAX,
        |a| a.spatial_grid.cell_offsets[0] = 1,
        |a| a.spatial_grid.poly_indices[0] = u32::MAX,
    ];
    for (case, edit) in edits.into_iter().enumerate() {
        let mut archive = archive();
        edit(&mut archive);
        let raw = rkyv::to_bytes::<rkyv::rancor::Error>(&archive).unwrap();
        assert!(matches!(decode_navmesh(&authenticate(&raw)), Err(NavMeshFormatError::CorruptNavMesh(_))), "{case}");
    }
    let mut newer = archive();
    newer.schema_version = 8;
    let raw = rkyv::to_bytes::<rkyv::rancor::Error>(&newer).unwrap();
    assert_eq!(decode_navmesh(&authenticate(&raw)), Err(NavMeshFormatError::UnsupportedVersion(8)));
    assert!(matches!(decode_navmesh(&authenticate(&[0xff; 64])), Err(NavMeshFormatError::CorruptNavMesh(_))));
}
