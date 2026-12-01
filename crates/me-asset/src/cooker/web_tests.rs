use super::*;
use crate::AssetError;

#[test]
fn web_rgba8_roundtrips_from_unaligned_bytes_with_npot_mips() {
    let scratch = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let cache = CookCache::new(scratch.path(), 1 << 20).unwrap();
    let pixels: Vec<_> = (0..3 * 5 * 4).collect();
    for srgb in [false, true] {
        let tag = if srgb { b"web_rgba8_srgb".as_slice() } else { b"web_rgba8_unorm".as_slice() };
        let key = CookKey::compute(&pixels, &[], tag);
        let cooked = cook_texture_rgba8(&cache, key, 3, 5, &pixels, srgb, true).unwrap();
        let path = cache.path_for(key);
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], b"MECOOK2R");
        let mut unaligned = rkyv::util::AlignedVec::<16>::new();
        unaligned.push(0);
        unaligned.extend_from_slice(&bytes);
        let decoded = decode_cooked_texture_bytes(&unaligned[1..]).unwrap();
        assert_eq!(&decoded.data[..pixels.len()], pixels);
        assert_eq!(decoded.data, cooked.data);
        assert_eq!(decoded.format, if srgb { CookedTextureFormat::Rgba8Srgb } else { CookedTextureFormat::Rgba8Unorm });
        assert_eq!(decoded.mips.iter().map(|mip| (mip.width, mip.height, mip.offset, mip.byte_len)).collect::<Vec<_>>(),
            [(3, 5, 0, 60), (1, 2, 60, 8), (1, 1, 68, 4)]);
        assert_eq!(load_cooked_texture(&path).unwrap().data, decoded.data);

        let mut damaged = bytes.clone();
        *damaged.last_mut().unwrap() ^= 1;
        assert!(matches!(decode_cooked_texture_bytes(&damaged), Err(AssetError::CorruptCooked(detail)) if detail.contains("checksum")));
        let parts = envelope::decode(&bytes).unwrap();
        let short = envelope::encode_raw(parts.header, &parts.payload[..parts.payload.len() - 1]).unwrap();
        assert!(matches!(decode_cooked_texture_bytes(&short), Err(AssetError::CorruptCooked(detail)) if detail.contains("byte count")));
    }
}

#[test]
fn web_mesh_roundtrips_and_validates_index_ranges() {
    let vertex = |x| CookedVertex { position: [x, 0., 0.], normal: [0., 1., 0.], uv: [0.; 2], tangent: [1., 0., 0., 1.] };
    let mut mesh = CookedMesh {
        vertices: vec![vertex(0.), vertex(1.), vertex(2.)], indices: vec![0, 1, 2], aabb_min: [0.; 3], aabb_max: [2., 0., 0.], sphere_center: [1., 0., 0.], sphere_radius: 1.,
    };
    let bytes = encode_cooked_mesh_bytes(&mesh).unwrap();
    let mut unaligned = vec![0];
    unaligned.extend_from_slice(&bytes);
    let decoded = decode_cooked_mesh_bytes(&unaligned[1..]).unwrap();
    assert_eq!(decoded.vertices[2].position, [2., 0., 0.]);
    assert_eq!(decoded.indices, [0, 1, 2]);
    mesh.indices[2] = u32::MAX;
    assert!(matches!(decode_cooked_mesh_bytes(&encode_cooked_mesh_bytes(&mesh).unwrap()),
        Err(AssetError::CorruptCooked(detail)) if detail.contains("outside the vertex array")));
}
