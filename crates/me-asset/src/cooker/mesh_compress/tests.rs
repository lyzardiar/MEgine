use super::*;
use crate::cooker::{CookKey, decode_cooked_mesh_bytes, encode_cooked_mesh_bytes_with_compression, envelope, mesh_cook_key};
use crate::meta::{AssetMeta, ImporterKind, MeshCompression, MeshImportSettings, MeshPlatformCompression, MeshPlatformTarget};

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sample_sphere_mesh(rings: usize, segments: usize) -> CookedMesh {
    let mut vertices = Vec::with_capacity((rings + 1) * (segments + 1));
    let mut indices = Vec::with_capacity(rings * segments * 6);
    let mut aabb_min = [f32::INFINITY; 3];
    let mut aabb_max = [f32::NEG_INFINITY; 3];

    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = v * std::f32::consts::PI;
        for s in 0..=segments {
            let u = s as f32 / segments as f32;
            let theta = u * std::f32::consts::TAU;
            let n = [phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin()];
            let p = [n[0] * 10.0 + 3.0, n[1] * 8.0 - 1.5, n[2] * 12.0 + 0.5];
            let handedness = if (r + s) % 2 == 0 { 1.0 } else { -1.0 };
            let tan_dir = normalize_or([-theta.sin(), 0.0, theta.cos()], FALLBACK_TANGENT);
            for axis in 0..3 {
                aabb_min[axis] = aabb_min[axis].min(p[axis]);
                aabb_max[axis] = aabb_max[axis].max(p[axis]);
            }
            vertices.push(CookedVertex {
                position: p,
                normal: n,
                uv: [u * 4.0 - 1.0, v * 3.0 - 0.5],
                tangent: [tan_dir[0], tan_dir[1], tan_dir[2], handedness],
            });
        }
    }
    let row = (segments + 1) as u32;
    for r in 0..rings as u32 {
        for s in 0..segments as u32 {
            let a = r * row + s;
            let b = a + 1;
            let c = a + row;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let sphere_center = [(aabb_min[0] + aabb_max[0]) * 0.5, (aabb_min[1] + aabb_max[1]) * 0.5, (aabb_min[2] + aabb_max[2]) * 0.5];
    let sphere_radius = vertices.iter().map(|v| {
        let dx = v.position[0] - sphere_center[0];
        let dy = v.position[1] - sphere_center[1];
        let dz = v.position[2] - sphere_center[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }).fold(0.0f32, f32::max);
    CookedMesh { vertices, indices, aabb_min, aabb_max, sphere_center, sphere_radius }
}

#[test]
fn roundtrip_accuracy_and_strict_size_ordering() {
    let mesh = sample_sphere_mesh(20, 24);
    assert!(mesh.vertices.len() > 400);
    let extents = [
        mesh.aabb_max[0] - mesh.aabb_min[0],
        mesh.aabb_max[1] - mesh.aabb_min[1],
        mesh.aabb_max[2] - mesh.aabb_min[2],
    ];

    let levels = [
        (MeshCompression::Off, 1e-6f32, 0.999999f32, 1e-6f32),
        (MeshCompression::Low, 1.0 / 65_535.0, 0.999f32, 0.01f32),
        (MeshCompression::Medium, 1.0 / 65_535.0, 0.99f32, 0.01f32),
        (MeshCompression::High, 1.0 / 1023.0, 0.99f32, 0.01f32),
    ];

    let mut sizes = Vec::new();
    for (level, pos_rel_tol, dir_dot_min, uv_tol) in levels {
        let encoded = encode_cooked_mesh_bytes_with_compression(&mesh, level).unwrap();
        assert_eq!(&encoded[..8], b"MECOOK2R");
        let parts = envelope::decode(&encoded).unwrap();
        assert_eq!(is_quantized_header(parts.header), level != MeshCompression::Off);
        sizes.push(encoded.len());

        let decoded = decode_cooked_mesh_bytes(&encoded).unwrap();
        assert_eq!(decoded.vertices.len(), mesh.vertices.len());
        assert_eq!(decoded.indices, mesh.indices);
        assert_eq!(decoded.aabb_min, mesh.aabb_min);
        assert_eq!(decoded.aabb_max, mesh.aabb_max);

        for (src, dst) in mesh.vertices.iter().zip(decoded.vertices.iter()) {
            for axis in 0..3 {
                let err = (src.position[axis] - dst.position[axis]).abs();
                let limit = extents[axis] * pos_rel_tol + 1e-5;
                assert!(err <= limit, "{level:?} axis {axis} err {err} > {limit}");
            }
            assert!(dot3(src.normal, dst.normal) >= dir_dot_min, "{level:?} normal dot too low");
            let st = [src.tangent[0], src.tangent[1], src.tangent[2]];
            let dt = [dst.tangent[0], dst.tangent[1], dst.tangent[2]];
            assert!(dot3(st, dt) >= dir_dot_min, "{level:?} tangent dot too low");
            assert_eq!(dst.tangent[3], src.tangent[3], "{level:?} tangent handedness changed");
            assert!((src.uv[0] - dst.uv[0]).abs() <= uv_tol, "{level:?} uv.x mismatch");
            assert!((src.uv[1] - dst.uv[1]).abs() <= uv_tol, "{level:?} uv.y mismatch");
        }
    }

    assert!(sizes[3] < sizes[2], "High ({}) must be < Medium ({})", sizes[3], sizes[2]);
    assert!(sizes[2] < sizes[1], "Medium ({}) must be < Low ({})", sizes[2], sizes[1]);
    assert!(sizes[1] < sizes[0], "Low ({}) must be < Off ({})", sizes[1], sizes[0]);
}

#[test]
fn u16_and_u32_index_paths_roundtrip_exact_indices() {
    let small = sample_sphere_mesh(4, 4);
    let small_bytes = encode_cooked_mesh_bytes_with_compression(&small, MeshCompression::High).unwrap();
    let small_parts = envelope::decode(&small_bytes).unwrap();
    assert_eq!(small_parts.header[7] & FLAG_INDICES_U16, FLAG_INDICES_U16);

    let vertex_count = (u16::MAX as usize) + 2;
    let vertices = vec![CookedVertex {
        position: [1.0, 2.0, 3.0],
        normal: [0.0, 1.0, 0.0],
        uv: [0.5, 0.25],
        tangent: [1.0, 0.0, 0.0, -1.0],
    }; vertex_count];
    let large = CookedMesh {
        vertices,
        indices: vec![0, (u16::MAX as u32), (u16::MAX as u32) + 1],
        aabb_min: [1.0, 2.0, 3.0],
        aabb_max: [1.0, 2.0, 3.0],
        sphere_center: [1.0, 2.0, 3.0],
        sphere_radius: 0.0,
    };
    let large_bytes = encode_cooked_mesh_bytes_with_compression(&large, MeshCompression::Low).unwrap();
    let large_parts = envelope::decode(&large_bytes).unwrap();
    assert_eq!(large_parts.header[7] & FLAG_INDICES_U16, 0);
    let decoded = decode_cooked_mesh_bytes(&large_bytes).unwrap();
    assert_eq!(decoded.indices, [0, u16::MAX as u32, (u16::MAX as u32) + 1]);
    assert_eq!(decoded.vertices.last().unwrap().tangent[3], -1.0);
}

#[test]
fn handles_degenerate_aabb_non_unit_vectors_and_extreme_uvs() {
    let mesh = CookedMesh {
        vertices: vec![
            CookedVertex { position: [-2.0, 5.0, -3.0], normal: [0.0, 0.0, 0.0], uv: [f32::NAN, f32::INFINITY], tangent: [0.0, 0.0, 0.0, -1.0] },
            CookedVertex { position: [4.0, 5.0, 1.0], normal: [0.0, 50.0, 0.0], uv: [1e9, -1e9], tangent: [10.0, 0.0, 0.0, 1.0] },
            CookedVertex { position: [0.0, 5.0, 2.0], normal: [0.0, 0.0, -3.0], uv: [1e-6, -1e-7], tangent: [0.0, 0.0, -1.0, -1.0] },
        ],
        indices: vec![0, 1, 2],
        aabb_min: [-2.0, 5.0, -3.0],
        aabb_max: [4.0, 5.0, 2.0],
        sphere_center: [1.0, 5.0, -0.5],
        sphere_radius: 4.0,
    };

    for level in [MeshCompression::Low, MeshCompression::Medium, MeshCompression::High] {
        let bytes = encode_cooked_mesh_bytes_with_compression(&mesh, level).unwrap();
        let decoded = decode_cooked_mesh_bytes(&bytes).unwrap();
        for v in &decoded.vertices {
            assert_eq!(v.position[1], 5.0);
            assert!(v.position.into_iter().chain(v.normal).chain(v.uv).chain(v.tangent).all(f32::is_finite));
        }
        assert_eq!(decoded.vertices[0].tangent[3], -1.0);
        assert_eq!(decoded.vertices[1].tangent[3], 1.0);
        assert_eq!(decoded.vertices[2].tangent[3], -1.0);
        assert_eq!(decoded.vertices[1].uv, [65_504.0, -65_504.0]);
    }
}

#[test]
fn rejects_truncated_and_corrupt_quantized_payloads() {
    let mesh = sample_sphere_mesh(2, 3);
    let encoded = encode_cooked_mesh_bytes_with_compression(&mesh, MeshCompression::Medium).unwrap();
    let parts = envelope::decode(&encoded).unwrap();

    // Truncated payload.
    let short = envelope::encode_raw(parts.header, &parts.payload[..parts.payload.len() - 1]).unwrap();
    assert!(matches!(decode_cooked_mesh_bytes(&short), Err(AssetError::CorruptCooked(_))));

    // Invalid compression level byte.
    let mut bad_hdr = parts.header.to_vec();
    bad_hdr[6] = 0;
    let bad_level = envelope::encode_raw(&bad_hdr, &parts.payload).unwrap();
    assert!(matches!(decode_cooked_mesh_bytes(&bad_level), Err(AssetError::CorruptCooked(_))));

    // Unknown header flag bit.
    let mut bad_flags = parts.header.to_vec();
    bad_flags[7] |= 0x02;
    let bad_flag_bytes = envelope::encode_raw(&bad_flags, &parts.payload).unwrap();
    assert!(matches!(decode_cooked_mesh_bytes(&bad_flag_bytes), Err(AssetError::CorruptCooked(_))));

    // Out-of-bounds index.
    let mut bad_payload = parts.payload.to_vec();
    let last_idx = bad_payload.len() - 2;
    bad_payload[last_idx..].copy_from_slice(&999u16.to_le_bytes());
    let bad_idx = envelope::encode_raw(parts.header, &bad_payload).unwrap();
    assert!(matches!(decode_cooked_mesh_bytes(&bad_idx), Err(AssetError::CorruptCooked(_))));
}

#[test]
fn cook_key_preserves_legacy_off_and_distinguishes_levels() {
    let sample = b"fake-glb-bytes";
    assert_eq!(mesh_cook_key(sample, MeshCompression::Off), CookKey::compute(sample, &[], b"gltf_mesh_v3"));
    let k_off = mesh_cook_key(sample, MeshCompression::Off);
    let k_low = mesh_cook_key(sample, MeshCompression::Low);
    let k_med = mesh_cook_key(sample, MeshCompression::Medium);
    let k_high = mesh_cook_key(sample, MeshCompression::High);
    assert_eq!([k_off, k_low, k_med, k_high].into_iter().collect::<std::collections::HashSet<_>>().len(), 4);
}

#[cfg(feature = "ron-format")]
#[test]
fn asset_meta_mesh_ron_and_binary_roundtrip_and_platform_overrides() {
    let mut meta = AssetMeta::for_path("assets/hero.glb", ImporterKind::GltfMesh);
    assert!(meta.mesh.is_none());
    let ron_without = ron::to_string(&meta).unwrap();
    assert!(!ron_without.contains("mesh:"));
    let parsed_without: AssetMeta = ron::from_str(&ron_without).unwrap();
    assert!(parsed_without.mesh.is_none());

    let settings = MeshImportSettings {
        compression: MeshCompression::Medium,
        platform_overrides: MeshPlatformCompression {
            desktop: Some(MeshCompression::Off),
            web: Some(MeshCompression::High),
            android: None,
            ios: Some(MeshCompression::Low),
        },
    };
    assert!(!settings.is_default());
    assert!(MeshImportSettings::default().is_default());
    assert_eq!(settings.effective_compression(MeshPlatformTarget::Desktop), MeshCompression::Off);
    assert_eq!(settings.effective_compression(MeshPlatformTarget::Web), MeshCompression::High);
    assert_eq!(settings.effective_compression(MeshPlatformTarget::Android), MeshCompression::Medium);
    assert_eq!(settings.effective_compression(MeshPlatformTarget::Ios), MeshCompression::Low);

    meta.mesh = Some(settings);
    let ron_with = ron::to_string(&meta).unwrap();
    let parsed_with: AssetMeta = ron::from_str(&ron_with).unwrap();
    assert_eq!(parsed_with.mesh, Some(settings));

    let bin = meta.encode_bin().unwrap();
    let decoded_bin = AssetMeta::parse_bytes(&bin).unwrap();
    assert_eq!(decoded_bin.mesh, Some(settings));
}
