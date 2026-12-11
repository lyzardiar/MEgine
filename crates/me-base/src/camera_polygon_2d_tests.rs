use super::*;

const DIAMOND: [[f32; 2]; 4] = [[-6., 0.], [0., -6.], [6., 0.], [0., 6.]];

fn view(half: [f64; 2]) -> PolygonViewport2D {
    PolygonViewport2D { half, right: [1., 0.], up: [0., 1.] }
}

fn near(actual: [f64; 2], expected: [f64; 2]) {
    assert!(DVec2::from_array(actual).distance(DVec2::from_array(expected)) <= 1e-5, "{actual:?} != {expected:?}");
}

#[test]
fn cpc_slopes_corners_winding_and_aspect() {
    for ring in [DIAMOND, [DIAMOND[2], DIAMOND[1], DIAMOND[0], DIAMOND[3]]] {
        let polygon = ConvexPolygon2D::new(&ring).unwrap();
        for (candidate, half, expected) in [
            ([4., 2.], [2., 1.], [2.5, 0.5]), ([2.5, 0.5], [2., 1.], [2.5, 0.5]),
            ([6., 1.], [2., 1.], [3., 0.]), ([6., 0.], [2., 1.], [3., 0.]),
            ([2., 0.], [2., 1.], [2., 0.]), ([2.5, 0.5], [4., 1.], [1., 0.]),
            ([2.5, 0.5], [1., 1.], [2.5, 0.5]), ([2.5, 0.5], [4., 2.], [0., 0.]),
        ] {
            let result = polygon.solve(view(half), candidate);
            near(result.center, expected);
            assert!(!result.too_large && result.max_overflow < 1e-5, "{result:?}");
        }
    }
}

#[test]
fn cpc_degenerate_feasible_sets_and_minimax() {
    let polygon = ConvexPolygon2D::new(&[[-2., -4.], [2., -4.], [2., 4.], [-2., 4.]]).unwrap();
    for (half, expected) in [([2., 1.], [0., 3.]), ([2., 4.], [0., 0.])] {
        let result = polygon.solve(view(half), [2., 5.]);
        near(result.center, expected);
        assert!(!result.too_large);
    }
    let polygon = ConvexPolygon2D::new(&[[0., 0.], [6., 0.], [0., 6.]]).unwrap();
    let t = 6. / (2. + 2_f64.sqrt());
    for candidate in [[0., 0.], [10., 10.]] {
        let result = polygon.solve(view([4., 2.]), candidate);
        near(result.center, [4. - t, 2. - t]);
        assert!(result.too_large && (result.max_overflow - t).abs() < 1e-5, "{result:?}");
    }
    let result = polygon.solve(view([1., 1.]), [2., 2.]);
    assert!(!result.too_large);
    near(result.center, [2., 2.]);
}

#[test]
fn cpc_rotated_footprint() {
    let polygon = ConvexPolygon2D::new(&DIAMOND).unwrap();
    let a = 0.5_f64.sqrt();
    let result = polygon.solve(PolygonViewport2D { half: [2., 1.], right: [a, a], up: [-a, a] }, [5., 5.]);
    near(result.center, [3. - 2_f64.sqrt(); 2]);
    assert!(!result.too_large && result.max_overflow < 1e-5);
}

#[test]
fn cpc_invalid_rings_keep_author_indices() {
    let invalid: &[&[[f32; 2]]] = &[
        &[[0.,0.],[4.,0.],[2.,1.],[4.,4.],[0.,4.]],
        &[[0.,0.],[4.,4.],[0.,4.],[4.,0.]],
        &[[0.,0.],[4.,0.],[4.,4.],[0.,0.]],
        &[[0.,0.],[4.,0.],[4.,4.],[4.,0.]],
        &[[0.,0.],[2.,0.],[4.,0.],[4.,4.],[0.,4.]],
        &[[0.,0.],[2.,0.],[4.,0.]],
        &[[0.,0.],[4.,0.],[f32::NAN,4.]],
        &[[0.,0.],[4.,0.]],
        &[[0.,0.]; 65],
    ];
    for (points, expected) in invalid.iter().zip([
        PolygonError::Concave(2), PolygonError::IntersectingEdges { first: 0, second: 2, count: 4 },
        PolygonError::Duplicate { first: 0, second: 3 }, PolygonError::Duplicate { first: 1, second: 3 },
        PolygonError::Collinear(1), PolygonError::ZeroArea, PolygonError::NonFinite { vertex: 2, axis: 0 },
        PolygonError::VertexCount(2), PolygonError::VertexCount(65),
    ]) {
        assert_eq!(ConvexPolygon2D::new(points).unwrap_err(), expected);
    }
}
