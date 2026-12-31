use super::*;

fn png(w: u32, h: u32, pixels: &[u16]) -> Vec<u8> {
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes).write_image(bytemuck::cast_slice(pixels), w, h, image::ExtendedColorType::L16).unwrap();
    bytes
}

fn bare() -> Settings { Settings { size: [8.0, 12.0], height: 8.0, trees: 0, cells: 4, ..Settings::default() } }

#[test]
fn terrain_png_honors_pixel_orientation_sub_byte_precision_and_bilinear_resampling() {
    let src = png(2, 3, &[0, 65535, 32767, 32768, 65535, 0]);
    let baked = bake_png(&src, bare()).unwrap();
    let p = &baked.vertices;
    assert_eq!((p.len(), baked.triangles.len(), baked.trees), (25, 32, 0));
    assert_eq!(p[0], [-4.0, 0.0, -6.0]);
    assert_eq!(p[4], [4.0, 8.0, -6.0]);
    assert_eq!(p[20], [-4.0, 8.0, 6.0]);
    assert_eq!(p[24], [4.0, 0.0, 6.0]);
    assert_eq!(p[12], [0.0, 4.0, 0.0]);
    assert_eq!(p[2][1], 4.0);
    assert!(p[10][1] < 4.0 && p[14][1] > 4.0 && p[14][1] - p[10][1] < 0.001);
    assert!((p[5][1] - p[10][1] * 0.5).abs() < 1e-6);
    for tri in &baked.triangles {
        let [a, b, c] = tri.map(|i| Vec3::from_array(p[i as usize]));
        assert!((b - a).cross(c - a).y > 0.0);
    }
}

#[test]
fn terrain_static_cook_matches_ground_collision_and_retains_embedded_color() {
    let image = png(2, 2, &[0, 8192, 0, 8192]);
    for settings in [bare(), Settings::default()] {
        let baked = bake_png(&image, settings).unwrap();
        assert_eq!(baked.glb, bake_png(&image, settings).unwrap().glb);
        let model = crate::cook_glb_static_model(&baked.glb).unwrap();
        assert!(model.skin.is_none() && model.warnings.is_empty() && model.valid_material_sections());
        assert!(model.material.notes.is_empty(), "{:?}", model.material.notes);
        let texture = model.material.albedo.as_ref().unwrap().decode().unwrap();
        assert_eq!(texture.dimensions(), (settings.cells + 1, settings.cells + 1));
        assert_ne!(texture.get_pixel(0, 0), texture.get_pixel(settings.cells, 0));
        let ground_count = baked.triangles.len() * 3;
        assert_eq!(&model.mesh.indices[..ground_count], baked.triangles.as_flattened());
        let ground = &model.mesh.vertices[..baked.vertices.len()];
        for (v, expected) in ground.iter().zip(baked.vertices) {
            assert_eq!(v.position, expected);
            let n = Vec3::from_array(v.normal);
            assert!(n.x < 0.0 && n.y > 0.0 && n.z.abs() < 1e-5 && (n.length() - 1.0).abs() < 1e-5);
            assert!(v.uv.iter().all(|&a| 0.0 < a && a < 1.0));
        }
        if settings.trees == 0 {
            assert!(model.sections.is_empty());
            assert_eq!(model.mesh.indices.len(), ground_count);
        } else {
            assert!(baked.trees > 0 && baked.trees <= settings.trees);
            assert_eq!(model.sections.len(), 3);
            assert_eq!(model.sections[0].index_count as usize, ground_count);
            assert_ne!(model.materials[1].base_color, model.materials[2].base_color);
            assert!(model.materials.iter().all(|m| !m.blend && m.metallic == 0.0 && m.notes.is_empty()));
            assert!(model.mesh.aabb_max[1] > settings.height * 0.13);
        }
    }
}

#[test]
fn terrain_rejects_invalid_settings_and_oversized_or_non_png_inputs() {
    let ok = png(2, 2, &[0; 4]);
    for settings in [
        Settings { size: [0.0, 4.0], ..bare() }, Settings { size: [4.0, f32::NAN], ..bare() },
        Settings { height: f32::INFINITY, ..bare() }, Settings { height: -1.0, ..bare() },
        Settings { cells: 3, ..bare() }, Settings { cells: 129, ..bare() }, Settings { trees: 513, ..bare() },
    ] { assert!(bake_png(&ok, settings).is_err()); }
    for bad in [b"not a png".as_slice(), &ok[..24], &png(1, 3, &[0; 3]), &png(2049, 2, &[0; 4098]), &vec![0; MAX_INPUT_BYTES + 1]] {
        assert!(bake_png(bad, bare()).is_err());
    }
}

#[test]
fn terrain_flat_at_zero_height_has_up_normals_and_finite_tangents() {
    let b = bake_png(&png(2, 2, &[0, 0, 0, 65535]), Settings { height: 0.0, cells: 128, ..bare() }).unwrap();
    let model = crate::cook_glb_static_model(&b.glb).unwrap();
    assert_eq!(model.mesh.vertices.len(), 129 * 129);
    assert!(model.mesh.vertices.iter().all(|v| v.position[1] == 0.0 && v.normal == [0.0, 1.0, 0.0] && v.tangent.iter().all(|n| n.is_finite())));
}

#[test]
fn terrain_brush_has_local_falloff_clips_edges_and_rejects_invalid_strokes() {
    let src = png(2, 2, &[0; 4]);
    let field = HeightField::from_png(&src, 4).unwrap();
    let hill = field.sculpt(Brush::Raise, [0, 0], 2, 1.0).unwrap();
    assert_eq!(&hill.samples()[..6], &[1.0, 0.5, 0.0, 0.0, 0.0, 0.5]);
    assert!(hill.samples()[6] > 0.0 && hill.samples()[6] < 0.5);
    assert!(hill.samples()[7..].iter().all(|&h| h == 0.0));
    assert!(hill.sculpt(Brush::Raise, [0, 0], 1, 0.1).is_none());
    let valley = hill.sculpt(Brush::Lower, [1, 0], 1, 0.8).unwrap();
    assert_eq!(&valley.samples()[..2], &[1.0, 0.0]);
    assert_eq!(hill.samples()[1], 0.5);
    assert!(field.samples().iter().all(|&h| h == 0.0));
    for (center, radius, strength) in [([5, 0], 1, 1.0), ([0, u32::MAX], 1, 1.0), ([0; 2], 0, 1.0), ([0; 2], u32::MAX, 1.0),
        ([0; 2], 1, f32::NAN), ([0; 2], 1, -1.0), ([0; 2], 1, 1.01)] {
        assert!(field.sculpt(Brush::Raise, center, radius, strength).is_none());
    }
    assert!(HeightField::from_png(&src, u32::MAX).is_err());
    assert!(hill.bake(Settings { cells: 8, ..bare() }).is_err());
    assert!(hill.bake(Settings { height: f32::NAN, ..bare() }).is_err());
}

#[test]
fn terrain_smoothing_uses_a_symmetric_snapshot_and_clipped_corner_mean() {
    let field = HeightField::from_png(&png(2, 2, &[0; 4]), 4).unwrap();
    assert!(field.sculpt(Brush::Smooth, [2; 2], 4, 1.0).is_none());
    let corner = field.sculpt(Brush::Raise, [4; 2], 1, 1.0).unwrap();
    assert_eq!(corner.sculpt(Brush::Smooth, [4; 2], 1, 1.0).unwrap().samples()[24], 0.25);
    let spike = field.sculpt(Brush::Raise, [2; 2], 1, 1.0).unwrap();
    let smooth = spike.sculpt(Brush::Smooth, [2; 2], 2, 1.0).unwrap();
    assert!((smooth.samples()[12] - 1.0 / 9.0).abs() < 1e-6);
    for i in [7, 11, 13, 17] { assert_eq!(smooth.samples()[i], 0.5 / 9.0); }
    assert_eq!(smooth.samples()[10], 0.0);
}

#[test]
fn terrain_edited_surface_drives_cooked_vertices_normals_texture_and_collision_together() {
    let src = png(2, 3, &[8192; 6]);
    let settings = Settings { cells: 32, trees: 16, ..bare() };
    let field = HeightField::from_png(&src, settings.cells).unwrap();
    let before = bake_png(&src, settings).unwrap();
    assert_eq!(before.glb, field.bake(settings).unwrap().glb);
    let hill = field.sculpt(Brush::Raise, [6, 11], 3, 0.5).unwrap();
    let after = hill.bake(settings).unwrap();
    assert_eq!(before.triangles, after.triangles);
    let i = 11 * 33 + 6;
    assert_eq!(after.vertices[i][1], before.vertices[i][1] + 4.0);
    assert_eq!(before.vertices[6 * 33 + 11], after.vertices[6 * 33 + 11]);
    let model = crate::cook_glb_static_model(&after.glb).unwrap();
    assert_eq!(&model.mesh.indices[..after.triangles.len() * 3], after.triangles.as_flattened());
    for (v, p) in model.mesh.vertices.iter().zip(&after.vertices) { assert_eq!(v.position, *p); }
    assert!(model.mesh.vertices[i + 1].normal[0] > 0.0);
    let map = model.material.albedo.as_ref().unwrap().decode().unwrap();
    assert_ne!(map.get_pixel(6, 11), map.get_pixel(0, 0));
    assert_eq!(after.glb, hill.bake(settings).unwrap().glb);
}
