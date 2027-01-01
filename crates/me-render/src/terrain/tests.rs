use super::*;
use crate::pbr_resources::pbr_forward_wgsl;
use me_gpu::wgpu;
use wgpu::naga::{ShaderStage, front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

#[test]
fn terrain_height_normal_splat_and_resize_roundtrip() {
    let mut t = Terrain3D::default();
    t.generate_rolling_hills(12.0, 42);
    let h_center = t.sample_height_local(0.0, 0.0);
    assert!(h_center >= 0.0 && h_center <= t.max_height);
    let n = t.sample_normal_local(0.0, 0.0);
    assert!((n.length() - 1.0).abs() < 1e-3 && n.y > 0.0);
    let s = t.sample_splat_local(0.0, 0.0);
    let s_sum: f32 = s.iter().sum();
    assert!((s_sum - 1.0).abs() < 0.05);

    let prev_rev = t.revision;
    t.resize_resolution(33);
    assert_eq!(t.resolution, 33);
    assert_eq!(t.heights.len(), 33 * 33);
    assert_eq!(t.splat_weights.len(), 33 * 33);
    assert!(t.revision > prev_rev);
    assert!((t.sample_height_local(0.0, 0.0) - h_center).abs() < 2.0);
}

#[test]
fn terrain_brush_sculpts_paints_splat_and_scatters_foliage() {
    let mut t = Terrain3D::default();
    t.ensure_buffers();
    let rev0 = t.revision;
    let raise = TerrainBrush3D { mode: TerrainBrushMode::Raise, radius: 8.0, strength: 2.0, falloff: 0.5, seed: 1 };
    assert!(apply_terrain_brush(&mut t, &raise, [0.0, 0.0], 0.1));
    assert!(t.revision > rev0);
    assert!(t.sample_height_local(0.0, 0.0) > 0.1);

    let splat = TerrainBrush3D { mode: TerrainBrushMode::PaintSplat { layer: 1 }, radius: 6.0, strength: 4.0, falloff: 0.4, seed: 2 };
    assert!(apply_terrain_brush(&mut t, &splat, [0.0, 0.0], 0.1));
    let w = t.sample_splat_local(0.0, 0.0);
    assert!(w[1] > 0.25);

    t.foliage_prototypes.push(TerrainFoliagePrototype3D::default());
    let paint_f = TerrainBrush3D { mode: TerrainBrushMode::PaintFoliage { prototype_index: 0, density: 4.0 }, radius: 10.0, strength: 2.0, falloff: 0.5, seed: 7 };
    assert!(apply_terrain_brush(&mut t, &paint_f, [0.0, 0.0], 0.2));
    assert!(!t.foliage_instances.is_empty());

    let erase_f = TerrainBrush3D { mode: TerrainBrushMode::EraseFoliage, radius: 12.0, strength: 1.0, falloff: 0.0, seed: 7 };
    assert!(apply_terrain_brush(&mut t, &erase_f, [0.0, 0.0], 0.1));
    assert!(t.foliage_instances.is_empty());
}

#[test]
fn terrain_raycast_and_quadtree_lod_frustum_culling() {
    let mut t = Terrain3D::default();
    t.ensure_buffers();
    let hit = t.raycast_world(Mat4::IDENTITY, Vec3::new(0.0, 20.0, 0.0), Vec3::NEG_Y, 100.0).expect("hit");
    assert!((hit.world_pos.y - 0.0).abs() < 0.05);
    assert!((hit.normal.y - 1.0).abs() < 1e-3);

    let miss = t.raycast_world(Mat4::IDENTITY, Vec3::new(100.0, 20.0, 100.0), Vec3::NEG_Y, 100.0);
    assert!(miss.is_none());

    let vp = glam::camera::rh::proj::directx::perspective(60f32.to_radians(), 16.0 / 9.0, 0.1, 200.0)
        * glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 10.0, 20.0), Vec3::ZERO, Vec3::Y);
    let chunks = select_terrain_chunks(&t, Mat4::IDENTITY, Vec3::new(0.0, 10.0, 20.0), vp, true);
    assert!(!chunks.is_empty());
    assert!(chunks.len() <= 1024);

    let (verts, indices) = build_terrain_patch_mesh(16);
    assert_eq!(verts.len(), 17 * 17 + 4 * 17);
    assert_eq!(indices.len(), 16 * 16 * 6 + 4 * 16 * 6);
}

#[test]
fn non_square_terrain_normal_and_collider_sanitization() {
    let mut t = Terrain3D { size_x: 128.0, size_z: 32.0, max_height: 40.0, resolution: 17, ..Default::default() };
    t.ensure_buffers();
    let (sx, sz, base) = (0.125f32, 0.25f32, 16.0f32);
    let r = t.resolution;
    for iz in 0..r {
        let lz = (iz as f32 / (r - 1) as f32 - 0.5) * t.size_z;
        for ix in 0..r {
            let lx = (ix as f32 / (r - 1) as f32 - 0.5) * t.size_x;
            t.heights[(iz * r + ix) as usize] = (base + sx * lx + sz * lz).clamp(0.0, t.max_height);
        }
    }
    let expected = Vec3::new(-sx, 1.0, -sz).normalize();
    let got = t.sample_normal_local(0.0, 0.0);
    assert!(got.dot(expected) > 0.9999, "expected {expected:?}, got {got:?}");

    let mut bad = Terrain3D { size_x: f32::NAN, size_z: -5.0, max_height: -10.0, resolution: 9, ..Default::default() };
    bad.heights = vec![f32::NAN; 81];
    bad.heights[0] = f32::INFINITY;
    bad.heights[1] = f32::NEG_INFINITY;
    bad.heights[2] = 500.0;
    let (nr, nc, hs, scale) = bad.collider_heightfield_data();
    assert_eq!((nr, nc), (9, 9));
    assert_eq!(scale, [64.0, 1.0, 4.0]);
    assert!(hs.iter().all(|h| h.is_finite() && *h >= 0.0 && *h <= 0.1));
    assert_eq!(hs[0], 0.0);
    assert_eq!(hs[1], 0.0);
    assert!((hs[2] - 0.1).abs() < 1e-6);

    // Ray starting below terrain from outside AABB must not hit the underside AABB wall.
    let mut flat = Terrain3D { max_height: 10.0, resolution: 9, ..Default::default() };
    flat.ensure_buffers();
    flat.heights.fill(5.0);
    assert!(flat.raycast_world(Mat4::IDENTITY, Vec3::new(0.0, 2.0, -80.0), Vec3::Z, 200.0).is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn terrain_and_lightmapped_shaders_validate_and_translate_gles310() {
    use wgpu::naga::back::{glsl, pipeline_constants::process_overrides};
    let options = glsl::Options { version: glsl::Version::Embedded { version: 310, is_webgl: false }, ..Default::default() };

    for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
        let src = crate::passes::terrain_forward_wgsl(backend);
        let module = wgsl::parse_str(&src).unwrap_or_else(|e| panic!("terrain {backend:?}: {}", e.emit_to_string(&src)));
        let info = Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("terrain {backend:?}: {}", e.emit_to_string(&src)));

        // Verify ZERO storage buffers in terrain shader.
        for (_, g) in module.global_variables.iter() {
            assert!(!matches!(g.space, wgpu::naga::AddressSpace::Storage { .. }), "terrain shader must have 0 storage buffers");
        }
        // Verify FrameGlobals and ShadowPassUniform sizes match Rust.
        let (_, fg) = module.types.iter().find(|(_, ty)| ty.name.as_deref() == Some("FrameGlobals")).unwrap();
        let wgpu::naga::TypeInner::Struct { span, .. } = &fg.inner else { panic!() };
        assert_eq!(*span as usize, std::mem::size_of::<crate::pbr_resources::FrameGlobals>());
        let (_, su) = module.types.iter().find(|(_, ty)| ty.name.as_deref() == Some("ShadowPassUniform")).unwrap();
        let wgpu::naga::TypeInner::Struct { span, .. } = &su.inner else { panic!() };
        assert_eq!(*span as usize, std::mem::size_of::<crate::pbr_resources::ShadowPassUniform>());
        let (_, tu) = module.types.iter().find(|(_, ty)| ty.name.as_deref() == Some("TerrainUniform")).unwrap();
        let wgpu::naga::TypeInner::Struct { span, .. } = &tu.inner else { panic!() };
        assert_eq!(*span as usize, 320);

        if backend == wgpu::Backend::Gl {
            for (stage, entry) in [(ShaderStage::Vertex, "vs_terrain"), (ShaderStage::Fragment, "fs_terrain"), (ShaderStage::Vertex, "vs_terrain_shadow")] {
                let (m, i) = process_overrides(&module, &info, Some((stage, entry)), &Default::default()).unwrap();
                let pipe = glsl::PipelineOptions { shader_stage: stage, entry_point: entry.into(), multiview: None };
                glsl::Writer::new(String::new(), &m, &i, &options, &pipe, Default::default())
                    .unwrap()
                    .write()
                    .unwrap_or_else(|e| panic!("terrain::{entry}: {e}"));
            }
        }
    }

    let fwd_src = pbr_forward_wgsl(wgpu::Backend::Gl);
    let module = wgsl::parse_str(&fwd_src).unwrap_or_else(|e| panic!("fwd: {}", e.emit_to_string(&fwd_src)));
    let info = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap();
    let (m, i) = process_overrides(&module, &info, Some((ShaderStage::Vertex, "vs_main_lightmapped")), &Default::default()).unwrap();
    let pipe = glsl::PipelineOptions { shader_stage: ShaderStage::Vertex, entry_point: "vs_main_lightmapped".into(), multiview: None };
    glsl::Writer::new(String::new(), &m, &i, &options, &pipe, Default::default())
        .unwrap()
        .write()
        .unwrap_or_else(|e| panic!("vs_main_lightmapped: {e}"));
}
