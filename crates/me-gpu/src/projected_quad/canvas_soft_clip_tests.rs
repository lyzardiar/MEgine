use super::*;
use crate::OrderedQuadSpace;

fn clip(authored: [u32; 2]) -> CanvasSoftClip {
    CanvasSoftClip::new([40.0, 32.0], [104.0, 80.0], authored).unwrap()
}

fn coverage(point: [f32; 2], clips: &[CanvasSoftClip]) -> f32 {
    clips.iter().map(|clip| {
        let [edges, softness] = clip.shader_rows();
        [0, 1].into_iter().map(|axis| {
            if softness[axis] == 0.0 { return 1.0; }
            let distance = (point[axis] - edges[axis]).min(edges[axis + 2] - point[axis]);
            (distance / softness[axis]).clamp(0.0, 1.0)
        }).product::<f32>()
    }).product()
}

#[test]
fn canvas_soft_clip_ms_01_zero_and_empty_keep_hard_projection() {
    assert!(CanvasSoftClip::new([40.0, 32.0], [104.0, 80.0], [0, 0]).is_none());
    assert!(CanvasSoftClip::new([40.0, 32.0], [40.0, 80.0], [1, 1]).is_none());
    assert!(CanvasSoftClip::new([40.0, 80.0], [104.0, 32.0], [1, 1]).is_none());
    assert!(CanvasSoftClip::new([f32::NAN, 32.0], [104.0, 80.0], [1, 1]).is_none());
    assert!(CanvasSoftClip::new([40.0, 32.0], [f32::INFINITY, 80.0], [1, 1]).is_none());

    let quad = OrderedQuad::solid([0.0, 0.0, 120.0, 100.0], [1.0; 4], 0.0, None);
    let hard = OrientedClip::new([40.0, 32.0, 64.0, 48.0], Mat4::IDENTITY);
    let target = [10.0, 10.0, 200.0, 100.0];
    let projected = ProjectedQuad::new(quad, Mat4::IDENTITY, OrderedQuadSpace::Screen([320, 180]).view_proj(), &[hard], Some(target)).unwrap();
    assert!(projected.canvas_soft_clip_parameters().is_none());
    let attached = projected.clone().with_canvas_soft_clips(Arc::from([clip([9, 0])]));
    let cleared = attached.clone().with_canvas_soft_clips(Arc::from([]));
    assert!(cleared.canvas_soft_clip_parameters().is_none());
    for variant in [&attached, &cleared] {
        assert_eq!(variant.unit_bounds(), projected.unit_bounds());
        assert_eq!(variant.triangles().count(), projected.triangles().count());
        for (new, old) in variant.triangles().zip(projected.triangles()) {
            assert_eq!(bytemuck::bytes_of(&new), bytemuck::bytes_of(&old));
        }
    }
}

#[test]
fn canvas_soft_clip_ms_02_axis_corner_and_caps() {
    let x = clip([9, 0]);
    let y = clip([0, 9]);
    let xy = clip([9, 9]);
    assert_eq!(x.shader_rows(), [[40.0, 32.0, 104.0, 80.0], [9.0, 0.0, 0.0, 0.0]]);
    assert_eq!(coverage([44.5, 56.5], &[x]), 0.5);
    assert_eq!(coverage([99.5, 56.5], &[x]), 0.5);
    assert_eq!(coverage([72.5, 32.5], &[x]), 1.0);
    assert_eq!(coverage([72.5, 36.5], &[y]), 0.5);
    assert_eq!(coverage([72.5, 75.5], &[y]), 0.5);
    assert_eq!(coverage([40.5, 56.5], &[y]), 1.0);
    assert_eq!(coverage([44.5, 36.5], &[xy]), 0.25);
    assert_eq!(coverage([49.5, 49.5], &[xy]), 1.0);
    assert_eq!(coverage([55.5, 56.5], &[clip([1024, 0])]), 15.5 / 32.0);
    assert_eq!(clip([u32::MAX, u32::MAX]).shader_rows()[1], [32.0, 24.0, 0.0, 0.0]);
    let wide = CanvasSoftClip::new([-f32::MAX, 0.0], [f32::MAX, 4096.0], [u32::MAX, 2048]).unwrap();
    assert_eq!(wide.shader_rows()[1], [1024.0, 1024.0, 0.0, 0.0]);
    let padded = CanvasSoftClip::new([48.0, 32.0], [104.0, 80.0], [9, 0]).unwrap();
    assert_eq!(coverage([52.5, 56.5], &[padded]), 0.5);
}

#[test]
fn canvas_soft_clip_ms_03_multiplies_four_layers_in_shared_chain() {
    let quad = OrderedQuad::solid([0.0, 0.0, 120.0, 100.0], [1.0; 4], 0.0, None);
    let clips: Arc<[CanvasSoftClip]> = Arc::from([clip([9, 0]); 4]);
    let projected = ProjectedQuad::new(quad, Mat4::IDENTITY, OrderedQuadSpace::Screen([320, 180]).view_proj(), &[], None).unwrap()
        .with_canvas_soft_clips(Arc::clone(&clips));
    let (_, parameters) = projected.canvas_soft_clip_parameters().unwrap();
    assert!(std::ptr::eq(parameters, clips.as_ref()));
    assert_eq!(parameters.len(), 4);
    assert_eq!(coverage([44.5, 56.5], parameters), 1.0 / 16.0);

    let outer = CanvasSoftClip::new([56.0, 32.0], [120.0, 80.0], [11, 0]).unwrap();
    let inner = CanvasSoftClip::new([61.0, 46.0], [83.0, 66.0], [1, 0]).unwrap();
    assert_eq!(coverage([61.5, 56.5], &[outer, inner]), 0.25);
}

fn canvas_point([origin, x_axis, y_axis]: [[f32; 2]; 3], [x, y]: [f32; 2]) -> Vec2 {
    Vec2::from_array(origin) + x * Vec2::from_array(x_axis) + y * Vec2::from_array(y_axis)
}

fn interpolate_unit_corner(polygon: &[ProjectedCorner], point: Vec2) -> Option<[f32; 2]> {
    polygon[1..].windows(2).find_map(|edge| {
        let corners = [polygon[0], edge[0], edge[1]];
        let [a, b, c] = corners.map(ProjectedCorner::ndc_xy);
        let denominator = (b - a).perp_dot(c - a);
        let beta = (point - a).perp_dot(c - a) / denominator;
        let gamma = (b - a).perp_dot(point - a) / denominator;
        let weights = [1.0 - beta - gamma, beta, gamma];
        if !weights.iter().all(|&weight| weight >= -1.0e-6) { return None; }
        let [a, b, c] = std::array::from_fn(|index| weights[index] / corners[index].position[3]);
        let [p, q, r] = corners.map(|corner| Vec2::from_array(corner.corner));
        Some(((a * p + b * q + c * r) / (a + b + c)).to_array())
    })
}

#[test]
fn canvas_soft_clip_ms_04_keeps_canvas_points_after_clipping_and_perspective() {
    let quad = OrderedQuad::solid([-6.0, -6.0, 32.0, 16.0], [1.0; 4], 0.0, None);
    let local_to_canvas = Mat4::from_cols(2.0 * Vec4::X, 3.0 * Vec4::Y, Vec4::Z, Vec4::new(4.0, -6.0, 0.0, 1.0));
    // XY and W follow the fixture projection. Z also cuts the hard-clipped polygon at v = -2.
    let projection = Mat4::from_cols(Vec4::new(1.0, 0.0, 0.0, 0.5), Vec4::new(0.0, 16.0 / 9.0, 1.0, 0.0), Vec4::Z, Vec4::new(0.0, 0.0, 2.0, 80.0));
    let hard = OrientedClip::new([0.0, -12.0, 40.0, 24.0], Mat4::IDENTITY);
    let soft = CanvasSoftClip::new([0.0, -12.0], [40.0, 12.0], [8, 0]).unwrap();
    let projected = ProjectedQuad::new(quad, local_to_canvas, projection, &[hard], None).unwrap().with_canvas_soft_clips(Arc::from([soft]));
    let (basis, clips) = projected.canvas_soft_clip_parameters().unwrap();
    assert_eq!(basis, [[-8.0, -24.0], [64.0, 0.0], [0.0, 48.0]]);
    assert!(projected.polygon.iter().any(|corner| corner.position[2].abs() < 1.0e-5));
    for vertex in &projected.polygon {
        assert!(!FULL_UNIT_CORNERS.contains(&Vec2::from_array(vertex.corner)));
        let p = canvas_point(basis, vertex.corner);
        let [x, y, _, w] = vertex.position;
        assert!(p.abs_diff_eq(Vec2::new(x, y * 9.0 / 16.0), 1.0e-5));
        assert!((w - (80.0 + 0.5 * p.x)).abs() < 1.0e-5);
    }

    let sample = |x: f32| interpolate_unit_corner(&projected.polygon, Vec2::new(x * (2.0 / 320.0) - 1.0, 1.0 - 89.5 * (2.0 / 180.0)));
    let point = canvas_point(basis, sample(167.5).unwrap());
    assert!((point.x - 3.84).abs() < 1.0e-5, "{point:?}");
    assert!((coverage(point.to_array(), clips) - 0.48).abs() < 1.0e-5);
    assert!(sample(159.5).is_none());
    assert_eq!(coverage(canvas_point(basis, sample(179.5).unwrap()).to_array(), clips), 1.0);

    let quad = OrderedQuad::solid([10.0, 20.0, 4.0, 8.0], [1.0; 4], 0.0, None);
    let shear = Mat4::from_cols(Vec4::new(2.0, 1.0, 0.0, 0.0), Vec4::new(-1.0, 3.0, 0.0, 0.0), Vec4::Z, Vec4::new(40.0, -50.0, 0.0, 1.0));
    let corners = [Vec2::splat(0.25), Vec2::new(0.75, 0.25), Vec2::new(0.5, 0.75)];
    let subpolygon = ProjectedQuad::from_unit_corners(quad, &corners, shear, OrderedQuadSpace::Screen([320, 180]).view_proj(), &[], None)
        .unwrap().with_canvas_soft_clips(Arc::from([clip([9, 0])]));
    assert_eq!(subpolygon.canvas_soft_clip_parameters().unwrap().0, [[40.0, 20.0], [8.0, 4.0], [-8.0, 24.0]]);
}
