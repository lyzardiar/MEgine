use super::*;

#[test]
fn scene_glyph_raster_scale_matches_target_pixels_without_tracking_pixel_phase() {
    let target = Vec2::new(1200.0, 640.0);
    let transform = |x: f32, y: f32| Mat4::from_scale(Vec3::new(2.0 * x / target.x, 2.0 * y / target.y, 1.0));
    for (x, y, expected) in [(0.72, 0.74, 1.0), (1.22, 1.23, 1.25), (1.25, 1.25, 1.25), (1.48, 1.5, 1.5), (3.9, 4.0, 2.0)] {
        let panned = Mat4::from_translation(Vec3::new(0.013, 0.021, 0.0)) * transform(x, y);
        assert_eq!(quantized_scene_glyph_scale(panned, target), Some(expected));
    }
    assert_eq!(quantized_scene_glyph_scale(transform(1.25, 1.25) * Mat4::from_rotation_z(0.01), target), None);
    assert_eq!(quantized_scene_glyph_scale(transform(-1.25, 1.25), target), None);
    let mut perspective = transform(1.25, 1.25);
    perspective.x_axis.w = 0.25;
    assert_eq!(quantized_scene_glyph_scale(perspective, target), None);
}
