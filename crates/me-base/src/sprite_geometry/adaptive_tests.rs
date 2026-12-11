use super::*;

const BORDER: [f32; 4] = [2.0, 3.0, 4.0, 1.0];
const SOURCE: [u32; 2] = [16, 12];

fn adaptive(target: [f32; 2], threshold: f32) -> SpriteGeometry {
    SpriteGeometry::build_adaptive(target, SOURCE, BORDER, 1.0, [false; 2], threshold)
}

// Each axis lists the target range, directed source range and unclipped sample range.
type Edges = ([f32; 2], [f32; 2], [f32; 2]);
fn segment(target: [f32; 2], source: [f32; 2]) -> Edges { (target, source, source) }

fn expected(cols: &[Edges], rows: &[Edges]) -> Vec<SpriteQuadRegion> {
    let rect = |x: [f32; 2], y: [f32; 2]| [x[0], y[0], x[1], y[1]];
    rows.iter().flat_map(|&(dy, sy, cy)| cols.iter().map(move |&(dx, sx, cx)| SpriteQuadRegion {
        target: rect(dx, dy), source: rect(sx, sy), sample: rect(cx, cy)
    })).collect()
}

fn x_stretch(width: f32) -> [Edges; 3] {
    [segment([0., 2.], [0., 2.]), segment([2., width - 4.], [2., 12.]), segment([width - 4., width], [12., 16.])]
}

fn y_stretch(height: f32) -> [Edges; 3] {
    [segment([0., 1.], [0., 1.]), segment([1., height - 3.], [1., 9.]), segment([height - 3., height], [9., 12.])]
}

fn x_tile(width: f32) -> [Edges; 4] {
    [segment([0., 2.], [0., 2.]), segment([2., 12.], [2., 12.]), ([12., width - 4.], [2., width - 14.], [2., 12.]), segment([width - 4., width], [12., 16.])]
}

fn y_tile(height: f32) -> [Edges; 4] {
    [segment([0., 1.], [0., 1.]), segment([1., 9.], [1., 9.]), ([9., height - 3.], [1., height - 11.], [1., 9.]), segment([height - 3., height], [9., 12.])]
}

#[test]
fn adaptive_sat_01_to_04_threshold_equality_and_axis_independence() {
    use SpriteCenterMode::{Stretch, Tile};
    assert_eq!(adaptive([20.5, 14.], 0.5).quads, expected(&x_stretch(20.5), &y_stretch(14.)));
    for width in [21., 21.5] {
        let geometry = adaptive([width, 14.], 0.5);
        assert_eq!(geometry.center_modes, [Tile, Stretch]);
        assert_eq!(geometry.quads, expected(&x_tile(width), &y_stretch(14.)));
    }
    let width = 21.0_f32;
    assert_eq!(adaptive([width.next_down(), 14.], 0.5).quads.len(), 9);
    assert_eq!(adaptive([width.next_up(), 14.], 0.5).quads.len(), 12);

    assert_eq!(adaptive([17., 15.5], 0.5).quads, expected(&x_stretch(17.), &y_stretch(15.5)));
    for height in [16., 16.5] {
        let geometry = adaptive([17., height], 0.5);
        assert_eq!(geometry.center_modes, [Stretch, Tile]);
        assert_eq!(geometry.quads, expected(&x_stretch(17.), &y_tile(height)));
    }
    let height = 16.0_f32;
    assert_eq!(adaptive([17., height.next_down()], 0.5).quads.len(), 9);
    assert_eq!(adaptive([17., height.next_up()], 0.5).quads.len(), 12);
}

#[test]
fn adaptive_sat_05_to_06_squeezed_borders_and_flipped_tails() {
    let x_narrow = [segment([0., 1.], [0., 2.]), segment([1., 3.], [12., 16.])];
    let y_narrow = [segment([0., 0.5], [0., 1.]), segment([0.5, 2.], [9., 12.])];
    let x_exact_border = [segment([0., 2.], [0., 2.]), segment([2., 6.], [12., 16.])];
    assert_eq!(adaptive([3., 2.], 0.5).quads, expected(&x_narrow, &y_narrow));
    assert_eq!(adaptive([6., 14.], 0.5).quads, expected(&x_exact_border, &y_stretch(14.)));
    assert_eq!(adaptive([3., 16.5], 0.5).quads, expected(&x_narrow, &y_tile(16.5)));
    assert!(adaptive([0., 14.], 0.5).quads.is_empty());
    assert!(adaptive([3., 0.], 0.5).quads.is_empty());

    let flip = |axis: [Edges; 4], size| axis.map(|([a, b], [c, d], sample)| ([size - b, size - a], [d, c], sample));
    let x = x_tile(21.5);
    let y = y_tile(16.5);
    let mut x_flipped = flip(x, 21.5);
    let mut y_flipped = flip(y, 16.5);
    x_flipped.reverse();
    y_flipped.reverse();
    for (fx, cols) in [(false, x), (true, x_flipped)] {
        for (fy, rows) in [(false, y), (true, y_flipped)] {
            let geometry = SpriteGeometry::build_adaptive([21.5, 16.5], SOURCE, BORDER, 1.0, [fx, fy], 0.5);
            assert_eq!(geometry.quads, expected(&cols, &rows));
        }
    }
}

#[test]
fn adaptive_sat_08_to_10_endpoints_ppu_limits_and_invalid_values() {
    assert_eq!(adaptive([16., 14.], 0.).quads, expected(&x_stretch(16.), &y_tile(14.)));
    let cols = [segment([0., 2.], [0., 2.]), segment([2., 12.], [2., 12.]), segment([12., 22.], [2., 12.]), segment([22., 26.], [12., 16.])];
    assert_eq!(adaptive([26., 14.], 1.).quads, expected(&cols, &y_stretch(14.)));
    let geometry = SpriteGeometry::build_adaptive([21. / 8., 14. / 8.], SOURCE, BORDER, 8., [false; 2], 0.5);
    let scaled: Vec<_> = expected(&x_tile(21.), &y_stretch(14.)).into_iter().map(|quad| SpriteQuadRegion { target: quad.target.map(|v| v / 8.), ..quad }).collect();
    assert_eq!(geometry.quads, scaled);

    let fit = |size, border| SpriteGeometry::build_adaptive(size, [1; 2], border, 1., [false; 2], 0.5);
    let full = [0., 0., 1., 1.];
    let exact = fit([64.; 2], [0.; 4]);
    assert!(!exact.tile_limit);
    assert_eq!(exact.quads.len(), 4096);
    for (i, quad) in exact.quads.into_iter().enumerate() {
        let (x, y) = ((i % 64) as f32, (i / 64) as f32);
        assert_eq!(quad, SpriteQuadRegion { target: [x, y, x + 1., y + 1.], source: full, sample: full });
    }
    let over = fit([65., 64.], [0.; 4]);
    assert!(over.tile_limit);
    assert_eq!(over.quads, vec![SpriteQuadRegion { target: [0., 0., 65., 64.], source: full, sample: full }]);
    assert_eq!(fit([64.; 2], [f32::NAN; 4]).quads, fit([64.; 2], [0.; 4]).quads);
    assert!(fit([64.; 2], [f32::NAN; 4]).invalid_border);

    let corners = SpriteGeometry::build_adaptive([20.; 2], [2; 2], [1.; 4], 1., [false; 2], 0.5);
    let axis = [segment([0., 1.], [0., 1.]), segment([19., 20.], [1., 2.])];
    assert_eq!(corners.quads, expected(&axis, &axis));
    assert_eq!(corners.center_modes, [SpriteCenterMode::NoCenter; 2]);
    for (size, value, normalized) in [([16., 14.], -1., 0.), ([26., 14.], 2., 1.), ([21., 14.], f32::NAN, 0.5)] {
        assert_eq!(adaptive(size, value).quads, adaptive(size, normalized).quads);
    }
}

#[test]
fn adaptive_sat_09_and_12_over_limit_reuses_sliced_regions() {
    let size = [180., 200.];
    let flip = [true, false];
    let ppu = 3.0;
    let sliced = SpriteGeometry::build(SpriteDrawMode::Sliced, size, SOURCE, BORDER, [1.0 / ppu; 2], flip);
    let geometry = SpriteGeometry::build_adaptive(size, SOURCE, BORDER, ppu, flip, 0.5);
    assert!(geometry.tile_limit);
    assert_eq!(geometry.quads, sliced.quads);

    let sliced = SpriteGeometry::build(SpriteDrawMode::Sliced, [31., 21.], SOURCE, BORDER, [1.; 2], [false; 2]);
    let expected: Vec<_> = expected(&x_stretch(31.), &y_stretch(21.)).into_iter().map(|quad| SpriteQuadRegion { sample: [0., 0., 16., 12.], ..quad }).collect();
    assert_eq!(sliced.quads, expected);
}
