use me_nav::{NavMeshArchiveV1, NavMeshFormatError, bake_navmesh_3d, decode_navmesh, decode_navmesh_with_areas, encode_navmesh, encode_navmesh_with_areas};

const HEADER_SIZE: usize = 40;
const GEOMETRY_START: usize = HEADER_SIZE + size_of::<u64>();

fn archive() -> NavMeshArchiveV1 {
    let a = [0.0, 0.0, 0.0];
    let b = [0.0, 0.0, 10.0];
    let c = [20.0, 0.0, 10.0];
    let d = [20.0, 0.0, 0.0];
    NavMeshArchiveV1::from_baked(bake_navmesh_3d(&[[a, b, c], [a, c, d]], Default::default()).unwrap(), [17; 32])
}

fn rehash(bytes: &mut [u8]) {
    let checksum = blake3::hash(&bytes[HEADER_SIZE..]);
    bytes[8..HEADER_SIZE].copy_from_slice(checksum.as_bytes());
}

fn assert_corrupt(bytes: &[u8], context: &str) {
    assert!(matches!(decode_navmesh_with_areas(bytes), Err(NavMeshFormatError::CorruptNavMesh(reason)) if reason.contains(context)), "{context}");
}

#[test]
fn area_archive_preserves_legacy_bytes_and_roundtrips_marker_ids() {
    let archive = archive();
    let mut areas = vec![0; archive.polygons.len()];
    let old = encode_navmesh(&archive).unwrap();
    assert_eq!(encode_navmesh_with_areas(&archive, &areas).unwrap(), old);
    assert_eq!(decode_navmesh_with_areas(&old).unwrap(), (archive.clone(), areas.clone()));

    areas[0] = 31;
    let marked = encode_navmesh_with_areas(&archive, &areas).unwrap();
    assert_eq!(&marked[..8], b"MENAVM02");
    assert_eq!(decode_navmesh(&marked), Err(NavMeshFormatError::UnsupportedVersion(2)));
    let mut unaligned = vec![0xff];
    unaligned.extend_from_slice(&marked);
    assert_eq!(decode_navmesh_with_areas(&unaligned[1..]).unwrap(), (archive, areas));

    let empty = NavMeshArchiveV1::from_baked(bake_navmesh_3d(&[], Default::default()).unwrap(), [0; 32]);
    let bytes = encode_navmesh_with_areas(&empty, &[]).unwrap();
    assert_eq!(bytes, encode_navmesh(&empty).unwrap());
    assert_eq!(decode_navmesh_with_areas(&bytes).unwrap(), (empty, Vec::new()));
}

#[test]
fn area_archive_rejects_bad_lengths_region_ids_and_checksums() {
    let archive = archive();
    let mut areas = vec![1; archive.polygons.len()];
    assert!(encode_navmesh_with_areas(&archive, &areas[..areas.len() - 1]).is_err());
    areas[0] = 32;
    assert!(encode_navmesh_with_areas(&archive, &areas).is_err());
    areas[0] = 1;

    let marked = encode_navmesh_with_areas(&archive, &areas).unwrap();
    let last = marked.len() - 1;
    for offset in [8, HEADER_SIZE, GEOMETRY_START, last] {
        let mut damaged = marked.clone();
        damaged[offset] ^= 1;
        assert_corrupt(&damaged, "checksum mismatch");
    }
    assert_corrupt(&marked[..HEADER_SIZE - 1], "truncated navmesh header");

    let mut bad_length = marked.clone();
    bad_length[HEADER_SIZE..GEOMETRY_START].copy_from_slice(&u64::MAX.to_le_bytes());
    rehash(&mut bad_length);
    assert_corrupt(&bad_length, "geometry length");

    let mut short = marked.clone();
    short.pop();
    rehash(&mut short);
    assert_corrupt(&short, "area count");
    let mut long = marked.clone();
    long.push(1);
    rehash(&mut long);
    assert_corrupt(&long, "area count");

    let mut invalid_area = marked.clone();
    invalid_area[last] = 32;
    rehash(&mut invalid_area);
    assert_corrupt(&invalid_area, "area ID");

    let mut bad_geometry = marked.clone();
    bad_geometry[GEOMETRY_START + 8] ^= 1;
    rehash(&mut bad_geometry);
    assert_corrupt(&bad_geometry, "checksum mismatch");

    let mut unmarked = marked;
    let area_start = unmarked.len() - areas.len();
    unmarked[area_start..].fill(0);
    rehash(&mut unmarked);
    assert_corrupt(&unmarked, "requires a nonzero");
}
