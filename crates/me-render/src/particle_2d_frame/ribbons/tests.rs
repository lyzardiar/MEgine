use super::*;

const OPAQUE: [ParticleColorKey; 1] = [ParticleColorKey { t: 0.0, value: [1.0; 4] }];

fn segments(points: &[Vec3], width: f32, gradient: &[ParticleColorKey], tint: [f32; 4], pose: Mat4) -> Vec<([Vec3; 4], [[f32; 4]; 2])> {
    let mut output = Vec::new();
    visit_segments(points.iter().copied(), width, gradient, tint, pose, |vertices, colors| output.push((vertices, colors)));
    output
}

#[test]
fn particle_ribbon_caps_and_miters_share_vertices_in_simulation_space() {
    let points = [Vec3::ZERO, 3.0 * Vec3::X, Vec3::new(3.0, 3.0, 0.0)];
    let baseline = segments(&points, 2.0, &OPAQUE, [1.0; 4], Mat4::IDENTITY);
    assert_eq!(baseline.len(), 2);
    let ([a, b, c, d], _) = baseline[0];
    let ([e, f, g, h], _) = baseline[1];
    assert_eq!([a, b, g, h], [Vec3::Y, Vec3::NEG_Y, Vec3::new(2.0, 3.0, 0.0), Vec3::new(4.0, 3.0, 0.0)]);
    assert_eq!([c, d], [e, f]);
    assert!(c.abs_diff_eq(Vec3::new(2.0, 1.0, 0.0), 1e-6));
    assert!(d.abs_diff_eq(Vec3::new(4.0, -1.0, 0.0), 1e-6));

    let pose = Mat4::from_translation(Vec3::new(20.0, 30.0, 2.0)) * Mat4::from_rotation_z(0.3) * Mat4::from_scale(Vec3::new(-2.0, 3.0, 1.0));
    assert_eq!(segments(&points, 2.0, &OPAQUE, [1.0; 4], pose),
        baseline.iter().map(|(vertices, colors)| (vertices.map(|v| pose.transform_point3(v)), *colors)).collect::<Vec<_>>());

    let acute = left_normal(Vec3::ZERO, Vec3::new(-10.0, 1.0, 0.0)).unwrap();
    assert!((miter(Vec2::Y, acute, 1.0).unwrap().length() - 2.0).abs() <= 1e-6);
    let almost_reversed = left_normal(Vec3::ZERO, Vec3::new(-1.0, 0.01, 0.0)).unwrap();
    assert!(miter(Vec2::Y, almost_reversed, 1.0).is_none());
}

#[test]
fn particle_ribbon_splits_reversals_and_rejects_degenerate_segments() {
    let render = |points: &[Vec3], width| segments(points, width, &OPAQUE, [1.0; 4], Mat4::IDENTITY);
    let folded = render(&[Vec3::ZERO, Vec3::X, Vec3::ZERO], 2.0);
    assert_eq!(folded.len(), 2);
    assert_eq!([folded[0].0[2], folded[0].0[3]], [Vec3::X + Vec3::Y, Vec3::X - Vec3::Y]);
    assert_eq!([folded[1].0[0], folded[1].0[1]], [Vec3::X - Vec3::Y, Vec3::X + Vec3::Y]);

    assert_eq!(render(&[Vec3::ZERO, Vec3::X, Vec3::X, 2.0 * Vec3::X], 1.0).len(), 2);
    assert_eq!(render(&[Vec3::ZERO, Vec3::NAN, Vec3::X, 2.0 * Vec3::X], 1.0).len(), 1);
    assert!(render(&[Vec3::ZERO, Vec3::Z], 1.0).is_empty());
    assert!(render(&[Vec3::ZERO], 1.0).is_empty());
    assert!(render(&[Vec3::ZERO, Vec3::X], 0.0).is_empty());
    assert!(segments(&[Vec3::ZERO, Vec3::X], 1.0, &OPAQUE, [1.0; 4], Mat4::from_scale(Vec3::X)).is_empty());
}

#[test]
fn particle_ribbon_samples_linear_color_by_retained_index_and_omits_clear_segments() {
    let gradient = [ParticleColorKey { t: 0.0, value: [1.0, 0.5, 0.0, 0.0] }, ParticleColorKey { t: 1.0, value: [0.0, 1.0, 1.0, 1.0] }];
    let tint = [0.5, 0.5, 0.25, 0.5];
    let points = [Vec3::ZERO, Vec3::X, 10.0 * Vec3::X];
    let output = segments(&points, 1.0, &gradient, tint, Mat4::IDENTITY);
    assert_eq!(output.iter().map(|(_, rgba)| *rgba).collect::<Vec<_>>(), [
        [[0.5, 0.25, 0.0, 0.0], [0.25, 0.375, 0.125, 0.25]],
        [[0.25, 0.375, 0.125, 0.25], [0.0, 0.5, 0.25, 0.5]],
    ]);
    let clear_tail = [gradient[0], ParticleColorKey { t: 0.5, ..gradient[0] }, gradient[1]];
    assert_eq!(segments(&points, 1.0, &clear_tail, tint, Mat4::IDENTITY).len(), 1);
    assert!(segments(&points, 1.0, &gradient, [1.0, 1.0, 1.0, 0.0], Mat4::IDENTITY).is_empty());
}
