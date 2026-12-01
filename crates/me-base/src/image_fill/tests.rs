use super::*;
use ImageFillMethod::*;

fn geometry(method: ImageFillMethod, origin: u8, amount: f32, clockwise: bool) -> ImageFillGeometry {
    ImageFillConfig { method, origin, amount, clockwise }.build_geometry()
}

fn sectors(method: ImageFillMethod, origin: u8, amount: f32, clockwise: bool) -> UnitPolygonList {
    let ImageFillGeometry::Radial(sectors) = geometry(method, origin, amount, clockwise) else { panic!("expected radial geometry"); };
    sectors
}

fn area(points: &[Vec2]) -> f32 {
    points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| a.perp_dot(*b)).sum::<f32>() * 0.5
}

#[test]
fn image_fill_defaults_and_boundaries() {
    assert!(ImageFillConfig::default().is_default());
    assert_eq!(ImageFillConfig::DEFAULT.build_geometry(), ImageFillGeometry::Full);
    for method in [Horizontal, Vertical, Radial90, Radial180, Radial360] {
        assert_eq!(method.origin_count(), if matches!(method, Horizontal | Vertical) { 2 } else { 4 });
        assert_eq!(method.sanitize_origin(u8::MAX), method.origin_count() - 1);
        for amount in [f32::NEG_INFINITY, -0.0, 0.0, f32::NAN, FILL_EPSILON] {
            assert_eq!(normalize_fill_amount(amount).to_bits(), 0.0_f32.to_bits());
            assert_eq!(geometry(method, 0, amount, true), ImageFillGeometry::Empty);
        }
        for amount in [1.0 - FILL_EPSILON, 1.0, f32::INFINITY] {
            assert_eq!(geometry(method, 0, amount, true), ImageFillGeometry::Full);
        }
        for amount in [FILL_EPSILON.next_up(), (1.0 - FILL_EPSILON).next_down()] {
            assert_ne!(geometry(method, 0, amount, true), ImageFillGeometry::Empty);
            assert_ne!(geometry(method, 0, amount, true), ImageFillGeometry::Full);
        }
    }
}

#[test]
fn image_fill_bars_use_top_down_source_coordinates() {
    for (method, origin, expected) in [
        (Horizontal, 0, [0.0, 0.0, 0.25, 1.0]),
        (Horizontal, 1, [0.75, 0.0, 1.0, 1.0]),
        (Vertical, 0, [0.0, 0.75, 1.0, 1.0]),
        (Vertical, 1, [0.0, 0.0, 1.0, 0.25]),
    ] {
        for clockwise in [true, false] {
            assert_eq!(geometry(method, origin, 0.25, clockwise), ImageFillGeometry::Bar(expected));
        }
    }
}

#[test]
fn image_fill_radial90_maps_exact_diagonals_in_both_directions() {
    let [bl, tl, tr, br] = [Vec2::Y, Vec2::ZERO, Vec2::X, Vec2::ONE];
    for (origin, [pivot, start_cw, diagonal, start_ccw]) in [[bl, tl, tr, br], [tl, tr, br, bl], [tr, br, bl, tl], [br, bl, tl, tr]].into_iter().enumerate() {
        for (clockwise, expected) in [(true, [pivot, start_cw, diagonal]), (false, [pivot, diagonal, start_ccw])] {
            let pieces = sectors(Radial90, origin as u8, 0.5, clockwise);
            assert_eq!(pieces.as_slice().len(), 1);
            assert_eq!(pieces.as_slice()[0].as_slice(), expected);
            let mapped = expected.map(|point| point * Vec2::new(240.0, 80.0));
            assert_eq!(area(&mapped), 9600.0);
            assert_eq!((mapped[0] - if clockwise { mapped[2] } else { mapped[1] }).abs(), Vec2::new(240.0, 80.0));
        }
    }
}

#[test]
fn image_fill_radial180_uses_edge_midpoint_and_correct_half() {
    let pivots = [[0.5, 1.0], [0.0, 0.5], [0.5, 0.0], [1.0, 0.5]];
    let cw_edges = [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
    let ccw_edges = [[1.0, 1.0], [0.0, 1.0], [0.0, 0.0], [1.0, 0.0]];
    let cw_centers = [[0.25, 0.5], [0.5, 0.25], [0.75, 0.5], [0.5, 0.75]];
    for origin in 0..4 {
        let pivot = Vec2::from_array(pivots[origin]);
        for (clockwise, edge) in [(true, cw_edges[origin]), (false, ccw_edges[origin])] {
            let half = sectors(Radial180, origin as u8, 0.5, clockwise);
            let points = half.as_slice()[0].as_slice();
            assert_eq!(half.as_slice().len(), 1);
            assert_eq!(points[0], pivot);
            assert_eq!(area(points), 0.5);
            let cw_center = Vec2::from_array(cw_centers[origin]);
            assert_eq!(points.iter().sum::<Vec2>() * 0.25, if clockwise { cw_center } else { Vec2::ONE - cw_center });
            let first = sectors(Radial180, origin as u8, 0.25, clockwise);
            let triangle = first.as_slice()[0].as_slice();
            assert_eq!(triangle[if clockwise { 1 } else { 2 }], Vec2::from_array(edge));
            let next = sectors(Radial180, origin as u8, 0.75, clockwise);
            let other = next.as_slice()[1].as_slice();
            assert_eq!(other[0], pivot);
            assert_eq!(other[if clockwise { 1 } else { 2 }], Vec2::ONE - pivot);
            assert_eq!(area(other), 0.25);
        }
    }
}

#[test]
fn image_fill_radial360_hits_exact_octants_in_both_directions() {
    let ring = [[0.5, 1.0], [0.0, 1.0], [0.0, 0.5], [0.0, 0.0], [0.5, 0.0], [1.0, 0.0], [1.0, 0.5], [1.0, 1.0]].map(Vec2::from_array);
    for (origin, start) in [0_i32, 6, 4, 2].into_iter().enumerate() {
        for (clockwise, step) in [(true, 1), (false, -1)] {
            for octant in 1..8 {
                let pieces = sectors(Radial360, origin as u8, octant as f32 / 8.0, clockwise);
                assert_eq!(pieces.as_slice().len(), (octant as usize).div_ceil(2));
                let points = pieces.as_slice().last().unwrap().as_slice();
                let end = if clockwise { points.len() - 1 } else { 1 };
                assert_eq!(points[0], Vec2::splat(0.5));
                assert_eq!(points[end], ring[(start + step * octant).rem_euclid(8) as usize]);
                assert_eq!(pieces.iter().map(|polygon| area(polygon.as_slice())).sum::<f32>(), octant as f32 / 8.0);
            }
        }
    }
}

#[test]
fn image_fill_sectors_remain_strictly_convex_near_boundaries() {
    for method in [Radial90, Radial180, Radial360] {
        for origin in 0..method.origin_count() {
            for clockwise in [true, false] {
                for amount in [0.000002, 0.12499, 0.12501, 0.249999, 0.250001, 0.49, 0.51, 0.749999, 0.750001, 0.999998] {
                    let pieces = sectors(method, origin, amount, clockwise);
                    for polygon in &pieces {
                        let points = polygon.as_slice();
                        assert!((3..=4).contains(&points.len()));
                        for (a, b, c) in (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()], points[(i + 2) % points.len()])) {
                            assert!(a.cmpge(Vec2::ZERO).all() && a.cmple(Vec2::ONE).all());
                            assert!((b - a).perp_dot(c - b) > 0.0, "{method:?}/{origin}/{clockwise}/{amount}: {points:?}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn image_fill_world_geometry_matches_simple_and_ignores_border() {
    use crate::{SpriteDrawMode, sprite_geometry::SpriteGeometry};

    let make = |mode| SpriteGeometry::build(mode, [240.0, 80.0], [32, 8], [f32::NAN; 4], [1.0; 2], [false, true]);
    let simple = make(SpriteDrawMode::Simple);
    let filled = make(SpriteDrawMode::Filled);
    assert_eq!(filled.quads.len(), 1);
    assert_eq!(filled.quads, simple.quads);
    assert!(!filled.invalid_border && !filled.tile_limit);
}
