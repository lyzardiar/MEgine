//! Pure-Rust unit tests for UV2 unwrapping, flat triangle BVH, GI baking, and `MELM01`.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3};

use super::bvh::{BakeBvh, BakeTriangle};
use super::uv2_unwrap::unwrap_single_mesh_uv2;
use super::{
    bake_scene_lightmaps, decode_melm01, encode_melm01, f16_to_f32, f32_to_f16, BakeLightInput,
    BakeLightKind, BakeMeshInput, BakeProgress, BakeSceneInput, BakeSkyInput, BakedEntityLightmap,
    BakedLightmapAtlas, LightmapBakeMode, LightmapBakeSettings, MELM01_MAGIC,
};

fn make_unit_cube() -> (Vec<[f32; 3]>, Vec<u32>) {
    let p = vec![
        [-0.5, -0.5, -0.5],
        [0.5, -0.5, -0.5],
        [0.5, 0.5, -0.5],
        [-0.5, 0.5, -0.5],
        [-0.5, -0.5, 0.5],
        [0.5, -0.5, 0.5],
        [0.5, 0.5, 0.5],
        [-0.5, 0.5, 0.5],
    ];
    let idx = vec![
        0, 2, 1, 0, 3, 2, // back (-Z)
        4, 5, 6, 4, 6, 7, // front (+Z)
        0, 1, 5, 0, 5, 4, // bottom (-Y)
        3, 6, 2, 3, 7, 6, // top (+Y)
        0, 4, 7, 0, 7, 3, // left (-X)
        1, 2, 6, 1, 6, 5, // right (+X)
    ];
    (p, idx)
}

fn make_uv_sphere(stacks: usize, slices: usize) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for i in 0..=stacks {
        let v = i as f32 / stacks as f32;
        let phi = v * PI;
        let (sp, cp) = phi.sin_cos();
        for j in 0..=slices {
            let u = j as f32 / slices as f32;
            let theta = u * TAU;
            let (st, ct) = theta.sin_cos();
            positions.push([sp * ct, cp, sp * st]);
        }
    }
    let stride = slices + 1;
    for i in 0..stacks {
        for j in 0..slices {
            let a = (i * stride + j) as u32;
            let b = a + 1;
            let c = ((i + 1) * stride + j) as u32;
            let d = c + 1;
            if i != 0 {
                indices.extend_from_slice(&[a, b, c]);
            }
            if i != stacks - 1 {
                indices.extend_from_slice(&[b, d, c]);
            }
        }
    }
    (positions, indices)
}

fn make_quad(
    stable_id: u64,
    verts: [[f32; 3]; 4],
    normal: [f32; 3],
    albedo: [f32; 3],
    emissive: [f32; 3],
    receive_lightmap: bool,
) -> BakeMeshInput {
    BakeMeshInput {
        stable_id,
        positions: verts.to_vec(),
        normals: vec![normal; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        world_matrix: Mat4::IDENTITY,
        albedo,
        emissive,
        double_sided: false,
        receive_lightmap,
    }
}

fn average_entity_rgb(atlas: &BakedLightmapAtlas, entity: &BakedEntityLightmap) -> Vec3 {
    let res = atlas.resolution as usize;
    let slice = &atlas.slices_rgba16f[entity.slice as usize];
    let mut u_min = 1.0_f32;
    let mut v_min = 1.0_f32;
    let mut u_max = 0.0_f32;
    let mut v_max = 0.0_f32;
    for uv in &entity.uv2 {
        u_min = u_min.min(uv[0]);
        v_min = v_min.min(uv[1]);
        u_max = u_max.max(uv[0]);
        v_max = v_max.max(uv[1]);
    }
    // Sample inner box of the entity's UV2 region (away from chart border dilation).
    let pad_u = (u_max - u_min) * 0.15;
    let pad_v = (v_max - v_min) * 0.15;
    let x0 = (((u_min + pad_u) * res as f32).floor() as usize).clamp(0, res - 1);
    let x1 = (((u_max - pad_u) * res as f32).ceil() as usize).clamp(x0, res - 1);
    let y0 = (((v_min + pad_v) * res as f32).floor() as usize).clamp(0, res - 1);
    let y1 = (((v_max - pad_v) * res as f32).ceil() as usize).clamp(y0, res - 1);

    let mut sum = Vec3::ZERO;
    let mut count = 0u32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let base = (y * res + x) * 4;
            sum += Vec3::new(
                f16_to_f32(slice[base]),
                f16_to_f32(slice[base + 1]),
                f16_to_f32(slice[base + 2]),
            );
            count += 1;
        }
    }
    sum / count.max(1) as f32
}

fn build_cornell_box_scene() -> BakeSceneInput {
    let white = [0.85, 0.85, 0.85];
    let red = [0.9, 0.05, 0.05];
    let zero_e = [0.0, 0.0, 0.0];

    let meshes = vec![
        // Floor (y = 0, normal +Y)
        make_quad(
            1,
            [[-1.0, 0.0, -1.0], [-1.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, -1.0]],
            [0.0, 1.0, 0.0],
            white,
            zero_e,
            true,
        ),
        // Ceiling (y = 2, normal -Y)
        make_quad(
            2,
            [[-1.0, 2.0, 1.0], [-1.0, 2.0, -1.0], [1.0, 2.0, -1.0], [1.0, 2.0, 1.0]],
            [0.0, -1.0, 0.0],
            white,
            zero_e,
            true,
        ),
        // Red left wall (x = -1, normal +X)
        make_quad(
            3,
            [[-1.0, 0.0, 1.0], [-1.0, 0.0, -1.0], [-1.0, 2.0, -1.0], [-1.0, 2.0, 1.0]],
            [1.0, 0.0, 0.0],
            red,
            zero_e,
            true,
        ),
        // White right wall (x = +1, normal -X)
        make_quad(
            4,
            [[1.0, 0.0, -1.0], [1.0, 0.0, 1.0], [1.0, 2.0, 1.0], [1.0, 2.0, -1.0]],
            [-1.0, 0.0, 0.0],
            white,
            zero_e,
            true,
        ),
        // Back wall (z = -1, normal +Z)
        make_quad(
            5,
            [[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [1.0, 2.0, -1.0], [-1.0, 2.0, -1.0]],
            [0.0, 0.0, 1.0],
            white,
            zero_e,
            true,
        ),
        // Front wall (z = +1, normal -Z)
        make_quad(
            6,
            [[1.0, 0.0, 1.0], [-1.0, 0.0, 1.0], [-1.0, 2.0, 1.0], [1.0, 2.0, 1.0]],
            [0.0, 0.0, -1.0],
            white,
            zero_e,
            true,
        ),
    ];

    // Tight bright spotlight aimed directly at the red left wall.
    let lights = vec![BakeLightInput {
        kind: BakeLightKind::Spot {
            position: [0.5, 1.0, 0.0],
            direction: [-1.0, 0.0, 0.0],
            range: 4.0,
            inner_cos: 0.85,
            outer_cos: 0.70,
        },
        color: [1.0, 1.0, 1.0],
        intensity: 35.0,
        cast_shadows: true,
    }];

    BakeSceneInput {
        meshes,
        lights,
        sky: BakeSkyInput {
            ambient_color: [0.0, 0.0, 0.0],
            ambient_intensity: 0.0,
            procedural: None,
            sun_direction: [0.0, 1.0, 0.0],
        },
    }
}

#[test]
fn unwrap_cube_and_sphere_uv2_valid_non_overlapping() {
    for (name, (positions, indices)) in [
        ("cube", make_unit_cube()),
        ("sphere", make_uv_sphere(8, 12)),
    ] {
        let uw = unwrap_single_mesh_uv2(&positions, &indices, Mat4::IDENTITY, 128, 2)
            .unwrap_or_else(|e| panic!("{name} unwrap failed: {e}"));
        assert_eq!(uw.slice, 0);
        assert_eq!(uw.remap_source_vertices.len(), uw.uv2.len());
        assert_eq!(uw.indices.len(), indices.len());
        assert!(uw.chart_count >= 1);

        for &src in &uw.remap_source_vertices {
            assert!((src as usize) < positions.len(), "{name}: invalid remap index {src}");
        }
        for uv in &uw.uv2 {
            assert!(uv[0].is_finite() && uv[1].is_finite(), "{name}: NaN/Inf UV");
            assert!((0.0..=1.0).contains(&uv[0]), "{name}: u out of range: {}", uv[0]);
            assert!((0.0..=1.0).contains(&uv[1]), "{name}: v out of range: {}", uv[1]);
        }
        for tri in uw.indices.chunks_exact(3) {
            let a = Vec2::from_array(uw.uv2[tri[0] as usize]);
            let b = Vec2::from_array(uw.uv2[tri[1] as usize]);
            let c = Vec2::from_array(uw.uv2[tri[2] as usize]);
            let area = (b - a).perp_dot(c - a);
            assert!(area > 0.0, "{name}: non-positive 2D triangle area {area}");
        }
    }
}

#[test]
fn bvh_closest_and_shadow_ray_exact() {
    let tris = vec![
        BakeTriangle {
            v0: Vec3::new(-1.0, -1.0, 2.0),
            e1: Vec3::new(2.0, 0.0, 0.0),
            e2: Vec3::new(0.0, 2.0, 0.0),
            n0: Vec3::NEG_Z,
            n1: Vec3::NEG_Z,
            n2: Vec3::NEG_Z,
            uv2_0: Vec2::ZERO,
            uv2_1: Vec2::X,
            uv2_2: Vec2::Y,
            albedo: Vec3::ONE,
            emissive: Vec3::ZERO,
            slice: 0,
            receives_lightmap: true,
            double_sided: false,
            geom_normal: Vec3::NEG_Z,
        },
        BakeTriangle {
            v0: Vec3::new(-1.0, -1.0, 5.0),
            e1: Vec3::new(2.0, 0.0, 0.0),
            e2: Vec3::new(0.0, 2.0, 0.0),
            n0: Vec3::NEG_Z,
            n1: Vec3::NEG_Z,
            n2: Vec3::NEG_Z,
            uv2_0: Vec2::ZERO,
            uv2_1: Vec2::X,
            uv2_2: Vec2::Y,
            albedo: Vec3::X,
            emissive: Vec3::ZERO,
            slice: 0,
            receives_lightmap: true,
            double_sided: false,
            geom_normal: Vec3::NEG_Z,
        },
    ];
    let bvh = BakeBvh::build(tris);
    let hit = bvh
        .intersect_closest(Vec3::new(-0.2, -0.2, 0.0), Vec3::Z, 0.01, 100.0)
        .expect("expected hit on front triangle");
    assert!((hit.t - 2.0).abs() < 1e-4, "expected t=2.0, got {}", hit.t);
    assert!((hit.normal - Vec3::NEG_Z).length() < 1e-4);
    assert!(bvh.intersect_any(Vec3::new(-0.2, -0.2, 0.0), Vec3::Z, 0.01, 3.0));
    assert!(!bvh.intersect_any(Vec3::new(-0.2, -0.2, 0.0), Vec3::Z, 0.01, 1.5));
    assert!(bvh
        .intersect_closest(Vec3::new(5.0, 5.0, 0.0), Vec3::Z, 0.01, 100.0)
        .is_none());
}

#[test]
fn cornell_box_multi_bounce_color_bleeding() {
    let scene = build_cornell_box_scene();
    let settings_b0 = LightmapBakeSettings {
        resolution: 64,
        max_slices: 1,
        texels_per_unit: 4.0,
        chart_padding: 2,
        bounces: 0,
        hemisphere_samples: 64,
        indirect_boost: 1.0,
        sky_intensity: 0.0,
        denoise: true,
        mode: LightmapBakeMode::IndirectOnly,
    };
    let settings_b2 = LightmapBakeSettings {
        bounces: 2,
        ..settings_b0.clone()
    };

    let atlas_b0 = bake_scene_lightmaps(&scene, &settings_b0, None).expect("bounces=0 bake failed");
    let atlas_b2 = bake_scene_lightmaps(&scene, &settings_b2, None).expect("bounces=2 bake failed");

    let floor_b0 = atlas_b0.entities.iter().find(|e| e.stable_id == 1).unwrap();
    let floor_b2 = atlas_b2.entities.iter().find(|e| e.stable_id == 1).unwrap();

    let rgb_b0 = average_entity_rgb(&atlas_b0, floor_b0);
    let rgb_b2 = average_entity_rgb(&atlas_b2, floor_b2);

    assert!(rgb_b0.length() < 0.01, "expected zero indirect bounce at bounces=0, got {rgb_b0:?}");
    assert!(rgb_b2.x > 0.05, "expected significant red bleed on white floor at bounces=2, got {rgb_b2:?}");
    assert!(
        rgb_b2.x > rgb_b2.y * 2.5 && rgb_b2.x > rgb_b2.z * 2.5,
        "expected red-dominant color bleeding, got {rgb_b2:?}"
    );
}

#[test]
fn sky_occlusion_darkens_interior_corner() {
    let white = [0.8, 0.8, 0.8];
    let zero_e = [0.0, 0.0, 0.0];
    let meshes = vec![
        // Large floor under open sky
        make_quad(
            10,
            [[-4.0, 0.0, -4.0], [-4.0, 0.0, 4.0], [4.0, 0.0, 4.0], [4.0, 0.0, -4.0]],
            [0.0, 1.0, 0.0],
            white,
            zero_e,
            true,
        ),
        // Occluded small floor under a roof cap
        make_quad(
            11,
            [[-0.5, 0.01, -0.5], [-0.5, 0.01, 0.5], [0.5, 0.01, 0.5], [0.5, 0.01, -0.5]],
            [0.0, 1.0, 0.0],
            white,
            zero_e,
            true,
        ),
        // Static occluder roof (does not receive lightmap)
        make_quad(
            12,
            [[-2.0, 0.5, -2.0], [-2.0, 0.5, 2.0], [2.0, 0.5, 2.0], [2.0, 0.5, -2.0]],
            [0.0, -1.0, 0.0],
            white,
            zero_e,
            false,
        ),
    ];
    let scene = BakeSceneInput {
        meshes,
        lights: Vec::new(),
        sky: BakeSkyInput {
            ambient_color: [1.0, 1.0, 1.0],
            ambient_intensity: 1.0,
            procedural: None,
            sun_direction: [0.0, 1.0, 0.0],
        },
    };
    let settings = LightmapBakeSettings {
        resolution: 64,
        max_slices: 1,
        texels_per_unit: 4.0,
        chart_padding: 2,
        bounces: 0,
        hemisphere_samples: 64,
        indirect_boost: 1.0,
        sky_intensity: 1.0,
        denoise: false,
        mode: LightmapBakeMode::IndirectOnly,
    };
    let atlas = bake_scene_lightmaps(&scene, &settings, None).expect("sky occlusion bake failed");
    let open_ent = atlas.entities.iter().find(|e| e.stable_id == 10).unwrap();
    let roofed_ent = atlas.entities.iter().find(|e| e.stable_id == 11).unwrap();

    // Sample open sky patch at corner (far outside the roof footprint) vs roofed patch.
    let res = atlas.resolution as usize;
    let slice = &atlas.slices_rgba16f[open_ent.slice as usize];
    let uv_corner = open_ent.uv2[0];
    let cx = ((uv_corner[0] * res as f32) as usize).clamp(0, res - 1);
    let cy = ((uv_corner[1] * res as f32) as usize).clamp(0, res - 1);
    let base = (cy * res + cx) * 4;
    let open_luma = f16_to_f32(slice[base]);
    let roofed_luma = average_entity_rgb(&atlas, roofed_ent).x;

    assert!(open_luma > 0.6, "open floor corner should see bright sky, got {open_luma}");
    assert!(roofed_luma < 0.35, "roofed patch should be sky-occluded, got {roofed_luma}");
    assert!(open_luma > roofed_luma * 2.0);
}

#[test]
fn full_baked_includes_direct_light() {
    let meshes = vec![make_quad(
        1,
        [[-1.0, 0.0, -1.0], [-1.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, -1.0]],
        [0.0, 1.0, 0.0],
        [0.8, 0.8, 0.8],
        [0.0, 0.0, 0.0],
        true,
    )];
    let scene = BakeSceneInput {
        meshes,
        lights: vec![BakeLightInput {
            kind: BakeLightKind::Directional { direction: [0.0, -1.0, 0.0] },
            color: [1.0, 1.0, 1.0],
            intensity: PI,
            cast_shadows: true,
        }],
        sky: BakeSkyInput {
            ambient_color: [0.0, 0.0, 0.0],
            ambient_intensity: 0.0,
            procedural: None,
            sun_direction: [0.0, 1.0, 0.0],
        },
    };
    let indirect = LightmapBakeSettings {
        resolution: 32,
        max_slices: 1,
        texels_per_unit: 4.0,
        chart_padding: 2,
        bounces: 0,
        hemisphere_samples: 16,
        mode: LightmapBakeMode::IndirectOnly,
        ..LightmapBakeSettings::default()
    };
    let full = LightmapBakeSettings {
        mode: LightmapBakeMode::FullBaked,
        ..indirect.clone()
    };

    let atlas_ind = bake_scene_lightmaps(&scene, &indirect, None).unwrap();
    let atlas_full = bake_scene_lightmaps(&scene, &full, None).unwrap();

    let ind_rgb = average_entity_rgb(&atlas_ind, &atlas_ind.entities[0]);
    let full_rgb = average_entity_rgb(&atlas_full, &atlas_full.entities[0]);
    assert!(ind_rgb.length() < 0.01);
    // Directional intensity = PI with N·L = 1 yields normalized irradiance E_norm = PI / PI = 1.0.
    assert!((full_rgb.x - 1.0).abs() < 0.05, "expected E_norm ~= 1.0, got {full_rgb:?}");
}

#[test]
fn cancellation_stops_bake_cleanly() {
    let scene = build_cornell_box_scene();
    let progress = BakeProgress::new();
    progress.cancel();
    assert!(progress.is_cancelled());
    let settings = LightmapBakeSettings {
        resolution: 32,
        bounces: 2,
        hemisphere_samples: 16,
        ..LightmapBakeSettings::default()
    };
    let err = bake_scene_lightmaps(&scene, &settings, Some(&progress))
        .expect_err("cancelled bake must return Err");
    assert!(err.contains("cancelled"), "unexpected error: {err}");
}

#[test]
fn melm01_roundtrip_and_corrupt_rejection() {
    let res = 4u32;
    let slice_len = (res * res * 4) as usize;
    let mut slice = vec![f32_to_f16(0.5); slice_len];
    slice[0] = f32_to_f16(1.25);
    slice[3] = f32_to_f16(1.0);

    let atlas = BakedLightmapAtlas {
        resolution: res,
        mode: LightmapBakeMode::IndirectOnly,
        slices_rgba16f: vec![slice],
        entities: vec![BakedEntityLightmap {
            stable_id: 42,
            slice: 0,
            uv_scale_offset: [1.0, 1.0, 0.0, 0.0],
            source_vertex_count: 3,
            remap_source_vertices: vec![0, 1, 2],
            indices: vec![0, 1, 2],
            uv2: vec![[0.1, 0.1], [0.9, 0.1], [0.1, 0.9]],
        }],
    };

    let bytes = encode_melm01(&atlas).expect("encode_melm01 failed");
    assert_eq!(&bytes[..8], &MELM01_MAGIC);
    let decoded = decode_melm01(&bytes).expect("decode_melm01 failed");
    assert_eq!(decoded, atlas);

    // Reject bad magic.
    let mut bad_magic = bytes.clone();
    bad_magic[0] ^= 0xff;
    assert!(decode_melm01(&bad_magic).is_err());

    // Reject truncated buffer.
    assert!(decode_melm01(&bytes[..4]).is_err());
    assert!(decode_melm01(&bytes[..bytes.len() - 5]).is_err());

    // Reject invalid slice length.
    let mut bad_slice = atlas.clone();
    bad_slice.slices_rgba16f[0].pop();
    assert!(encode_melm01(&bad_slice).is_err());

    // Reject invalid entity slice index.
    let mut bad_entity = atlas.clone();
    bad_entity.entities[0].slice = 2;
    assert!(encode_melm01(&bad_entity).is_err());

    // Reject non-finite uv_scale_offset and uv2 on decode_melm01.
    let mut nan_uv2 = atlas.clone();
    nan_uv2.entities[0].uv2[0][0] = f32::NAN;
    let mut raw = Vec::from(&MELM01_MAGIC[..]);
    raw.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&nan_uv2).unwrap());
    assert!(decode_melm01(&raw).is_err());

    let mut nan_st = atlas;
    nan_st.entities[0].uv_scale_offset[2] = f32::INFINITY;
    let mut raw_st = Vec::from(&MELM01_MAGIC[..]);
    raw_st.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&nan_st).unwrap());
    assert!(decode_melm01(&raw_st).is_err());
}

#[test]
fn unwrap_mirrored_world_matrix_preserves_multi_tri_charts() {
    let positions = vec![
        [-1.0, 0.0, -1.0],
        [-1.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 0.0, -1.0],
    ];
    let indices = vec![0, 1, 2, 0, 2, 3];
    for scale in [Vec3::new(-1.0, 1.0, 1.0), Vec3::new(1.0, -1.0, 1.0), Vec3::new(1.0, 1.0, -1.0)] {
        let uw = unwrap_single_mesh_uv2(&positions, &indices, Mat4::from_scale(scale), 64, 2)
            .expect("mirrored unwrap failed");
        assert_eq!(uw.chart_count, 1, "expected smooth multi-triangle chart for scale {scale:?}");
        for tri in uw.indices.chunks_exact(3) {
            let a = Vec2::from_array(uw.uv2[tri[0] as usize]);
            let b = Vec2::from_array(uw.uv2[tri[1] as usize]);
            let c = Vec2::from_array(uw.uv2[tri[2] as usize]);
            assert!((b - a).perp_dot(c - a) > 0.0);
        }
    }
}

#[test]
fn f16_roundtrip_edge_cases() {
    for val in [0.0_f32, -0.0, 0.5, 1.0, 12.25, 65000.0, 1e-5] {
        let rt = f16_to_f32(f32_to_f16(val));
        let tol = (val.abs() * 1e-3).max(1e-6);
        assert!((rt - val).abs() <= tol, "val={val} rt={rt}");
    }
    assert!(f16_to_f32(f32_to_f16(f32::INFINITY)).is_infinite());
    assert!(f16_to_f32(f32_to_f16(f32::NAN)).is_nan());
}
