use super::contour::{CH_B, CH_G, CH_R, ShapeBuilder, Vec2};
use super::{CANONICAL_EM_HEIGHT, SDF_PADDING, SDF_PX_RANGE, coloring, generate_mtsdf_glyph, render};
use ttf_parser::OutlineBuilder;

fn median3_u8(r: u8, g: u8, b: u8) -> u8 {
    r.min(g).max(r.max(g).min(b))
}

fn sample_rgba(bmp: &super::SdfGlyphBitmap, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * bmp.width + x) * 4) as usize;
    [bmp.rgba[i], bmp.rgba[i + 1], bmp.rgba[i + 2], bmp.rgba[i + 3]]
}

#[test]
fn box_contour_mtsdf_interior_exterior_and_sharp_corners() {
    let mut b = ShapeBuilder::new(1.0, 0.1);
    // 20x20 square centered at (10, 10) in canonical texels (CCW).
    b.move_to(0.0, 0.0);
    b.line_to(20.0, 0.0);
    b.line_to(20.0, 20.0);
    b.line_to(0.0, 20.0);
    b.close();
    let mut shape = b.build();
    coloring::color_shape(&mut shape);

    // Every pair of adjacent edges on a 4-corner square must have distinct colors.
    let edges = &shape.contours[0].edges;
    assert_eq!(edges.len(), 4);
    for i in 0..4 {
        assert_ne!(edges[i].color, edges[(i + 1) % 4].color);
        assert!(edges[i].color == (CH_R | CH_G) || edges[i].color == (CH_G | CH_B) || edges[i].color == (CH_R | CH_B));
    }

    let bmp = render::render_mtsdf(&shape, false).expect("box MTSDF");
    assert_eq!(bmp.width, 20 + 2 * SDF_PADDING);
    assert_eq!(bmp.height, 20 + 2 * SDF_PADDING);
    assert_eq!(bmp.px_range, SDF_PX_RANGE);
    assert_eq!(bmp.em_scale, CANONICAL_EM_HEIGHT);

    // Deep interior pixel must encode > 0.5 (128).
    let center = sample_rgba(&bmp, bmp.width / 2, bmp.height / 2);
    assert!(median3_u8(center[0], center[1], center[2]) > 220, "center RGB={center:?}");
    assert!(center[3] > 220, "center A={center:?}");

    // Far exterior corner pixel must encode < 0.5 (128).
    let outside = sample_rgba(&bmp, 0, 0);
    assert!(median3_u8(outside[0], outside[1], outside[2]) < 32, "outside RGB={outside:?}");
    assert!(outside[3] < 32, "outside A={outside:?}");

    // True-SDF alpha must increase monotonically moving from outside edge toward interior center.
    let mid_y = bmp.height / 2;
    let mut prev = 0u8;
    for x in 0..=bmp.width / 2 {
        let a = sample_rgba(&bmp, x, mid_y)[3];
        assert!(a >= prev, "non-monotonic alpha at x={x}: {a} < {prev}");
        prev = a;
    }

    // Just outside top-right corner tip (1px diag outside), median must stay crisp & negative.
    let corner_out = sample_rgba(&bmp, SDF_PADDING + 20, SDF_PADDING.saturating_sub(1));
    let med_out = median3_u8(corner_out[0], corner_out[1], corner_out[2]);
    assert!(med_out < 128, "corner outside should be < 0.5, got {corner_out:?}");

    // Just inside top-right corner (1px diag inside), median must stay crisp & positive.
    let corner_in = sample_rgba(&bmp, SDF_PADDING + 19, SDF_PADDING);
    let med_in = median3_u8(corner_in[0], corner_in[1], corner_in[2]);
    assert!(med_in > 128, "corner inside should be > 0.5, got {corner_in:?}");
}

#[test]
fn l_shape_cw_truetype_orientation_matches_ccw() {
    let mut cw = ShapeBuilder::new(1.0, 0.1);
    // Clockwise L-shape (TrueType outer contour convention).
    cw.move_to(0.0, 0.0);
    cw.line_to(0.0, 24.0);
    cw.line_to(8.0, 24.0);
    cw.line_to(8.0, 8.0);
    cw.line_to(24.0, 8.0);
    cw.line_to(24.0, 0.0);
    cw.close();
    let mut shape = cw.build();
    assert!(shape.contours[0].signed_area_2x() > 0.0, "orientation should be normalized to CCW");
    coloring::color_shape(&mut shape);
    let bmp = render::render_mtsdf(&shape, false).expect("L-shape MTSDF");

    // Vertical stem interior (x=4, y=18 in Y-up -> py = padding + 6).
    let stem = sample_rgba(&bmp, SDF_PADDING + 4, SDF_PADDING + 6);
    assert!(median3_u8(stem[0], stem[1], stem[2]) > 200, "stem should be inside: {stem:?}");

    // Concave cutout exterior (x=18, y=18 in Y-up -> py = padding + 6).
    let cutout = sample_rgba(&bmp, SDF_PADDING + 18, SDF_PADDING + 6);
    assert!(median3_u8(cutout[0], cutout[1], cutout[2]) < 50, "cutout should be outside: {cutout:?}");
}

#[test]
fn cubic_and_quadratic_curved_contour_generates_valid_mtsdf() {
    let mut b = ShapeBuilder::new(1.0, 0.1);
    // Closed circle-like loop using 4 cubic Bézier arcs.
    let k = 0.552_284_75_f32 * 12.0;
    b.move_to(12.0, 24.0);
    b.curve_to(12.0 + k, 24.0, 24.0, 12.0 + k, 24.0, 12.0);
    b.curve_to(24.0, 12.0 - k, 12.0 + k, 0.0, 12.0, 0.0);
    b.curve_to(12.0 - k, 0.0, 0.0, 12.0 - k, 0.0, 12.0);
    b.curve_to(0.0, 12.0 + k, 12.0 - k, 24.0, 12.0, 24.0);
    b.close();
    let mut shape = b.build();
    assert!(!shape.is_empty());
    assert!(shape.contours[0].edges.len() >= 4);
    assert_eq!(shape.winding_number(Vec2::new(12.0, 12.0)), 1);
    assert_eq!(shape.winding_number(Vec2::new(-5.0, 12.0)), 0);

    coloring::color_shape(&mut shape);
    let bmp = render::render_mtsdf(&shape, false).expect("circle MTSDF");
    let center = sample_rgba(&bmp, SDF_PADDING + 12, SDF_PADDING + 12);
    assert!(center[3] > 230 && median3_u8(center[0], center[1], center[2]) > 230, "center={center:?}");
    let edge = sample_rgba(&bmp, SDF_PADDING + 24, SDF_PADDING + 12);
    assert!((100..=156).contains(&edge[3]), "boundary pixel should be near 0.5: {edge:?}");
    let out = sample_rgba(&bmp, 0, 0);
    assert!(out[3] < 20, "far corner should be outside: {out:?}");
}

#[test]
fn synthetic_bold_dilates_signed_distance() {
    let mut b = ShapeBuilder::new(1.0, 0.1);
    b.move_to(0.0, 0.0);
    b.line_to(16.0, 0.0);
    b.line_to(16.0, 16.0);
    b.line_to(0.0, 16.0);
    b.close();
    let mut shape = b.build();
    coloring::color_shape(&mut shape);
    let regular = render::render_mtsdf(&shape, false).expect("regular");
    let bold = render::render_mtsdf(&shape, true).expect("bold");
    let edge_px = (SDF_PADDING, SDF_PADDING + 8);
    let r_a = sample_rgba(&regular, edge_px.0, edge_px.1)[3];
    let b_a = sample_rgba(&bold, edge_px.0, edge_px.1)[3];
    assert!(b_a > r_a, "bold alpha ({b_a}) should exceed regular ({r_a}) at edge");
}

#[test]
fn empty_and_invalid_sfnt_return_none() {
    let empty = ShapeBuilder::new(1.0, 0.1).build();
    assert!(empty.is_empty());
    assert!(render::render_mtsdf(&empty, false).is_none());
    assert!(generate_mtsdf_glyph(&[], 0, 0, false).is_none());

    let face = ttf_parser::Face::parse(crate::font_loader::BUILTIN_TTF, 0).expect("builtin font parses");
    if let Some(space_id) = face.glyph_index(' ') {
        assert!(generate_mtsdf_glyph(crate::font_loader::BUILTIN_TTF, 0, space_id.0, false).is_none());
    }
    let a_id = face.glyph_index('A').expect("builtin font has 'A'");
    let bmp = generate_mtsdf_glyph(crate::font_loader::BUILTIN_TTF, 0, a_id.0, false).expect("MTSDF for 'A'");
    assert!(bmp.width > 2 * SDF_PADDING && bmp.height > 2 * SDF_PADDING);
    assert_eq!(bmp.rgba.len(), (bmp.width * bmp.height * 4) as usize);
    assert!(bmp.rgba.chunks_exact(4).any(|p| p[3] > 180));
    assert!(bmp.rgba.chunks_exact(4).any(|p| p[3] < 40));
}

#[test]
fn overlapping_ccw_contours_keep_solid_positive_interior_median() {
    let mut b = ShapeBuilder::new(1.0, 0.1);
    // Horizontal bar [0, 6] x [24, 14] (CCW) overlapping vertical bar [8, 0] x [16, 20] (CCW).
    b.move_to(0.0, 6.0);
    b.line_to(24.0, 6.0);
    b.line_to(24.0, 14.0);
    b.line_to(0.0, 14.0);
    b.close();
    b.move_to(8.0, 0.0);
    b.line_to(16.0, 0.0);
    b.line_to(16.0, 20.0);
    b.line_to(8.0, 20.0);
    b.close();
    let mut shape = b.build();
    assert_eq!(shape.contours.len(), 2);
    coloring::color_shape(&mut shape);
    let bmp = render::render_mtsdf(&shape, false).expect("overlapping CCW MTSDF");

    // Check every interior pixel of both bars and the overlap region (including 0.5px inside edges).
    for py in 0..bmp.height {
        let sy = 20.0 + SDF_PADDING as f64 - (f64::from(py) + 0.5);
        for px in 0..bmp.width {
            let sx = -(SDF_PADDING as f64) + (f64::from(px) + 0.5);
            let in_h = sx > 0.5 && sx < 23.5 && sy > 6.5 && sy < 13.5;
            let in_v = sx > 8.5 && sx < 15.5 && sy > 0.5 && sy < 19.5;
            if in_h || in_v {
                let p = sample_rgba(&bmp, px, py);
                let med = median3_u8(p[0], p[1], p[2]);
                assert!(med > 128, "hole carved at ({sx:.1}, {sy:.1}) px=({px},{py}): rgba={p:?}");
                assert!(p[3] > 128, "alpha hole at ({sx:.1}, {sy:.1}) px=({px},{py}): rgba={p:?}");
            }
        }
    }
}

/// Unpruned reference MTSDF evaluator used only in tests to prove exact equivalence.
fn reference_render_mtsdf(shape: &super::contour::Shape) -> super::SdfGlyphBitmap {
    use super::contour::SignedDistance;
    let (min_b, max_b) = shape.bounds().expect("bounds");
    let px_range = f64::from(SDF_PX_RANGE);
    let pad = px_range.ceil().max(2.0);
    let left_px = min_b.x.floor() - pad;
    let right_px = max_b.x.ceil() + pad;
    let bottom_px = min_b.y.floor() - pad;
    let top_px = max_b.y.ceil() + pad;
    let width = (right_px - left_px).round().max(1.0) as u32;
    let height = (top_px - bottom_px).round().max(1.0) as u32;
    let is_outer: Vec<bool> = shape.contours.iter().map(|c| c.signed_area_2x() >= 0.0).collect();
    let median3 = |a: f64, b: f64, c: f64| a.min(b).max(a.max(b).min(c));
    let mut field = vec![[0.0f64; 4]; (width * height) as usize];

    for py in 0..height {
        let sy = top_px - (f64::from(py) + 0.5);
        for px in 0..width {
            let sx = left_px + (f64::from(px) + 0.5);
            let origin = Vec2::new(sx, sy);
            let inside = shape.winding_number(origin) != 0;
            let mut global_a = (SignedDistance::INFINITE, 0.0, usize::MAX, usize::MAX);
            let mut best_outer: Option<(f64, [f64; 4])> = None;
            let mut best_hole: Option<(f64, [f64; 4])> = None;
            let mut closest_matching: Option<(f64, [f64; 4])> = None;
            let eval_pseudo = |w: (SignedDistance, f64, usize, usize)| -> f64 {
                if w.2 == usize::MAX { return f64::NEG_INFINITY; }
                shape.contours[w.2].edges[w.3].to_pseudo_distance(w.0, origin, w.1)
            };

            for (ci, contour) in shape.contours.iter().enumerate() {
                let mut r = (SignedDistance::INFINITE, 0.0, usize::MAX, usize::MAX);
                let mut g = r;
                let mut b = r;
                let mut a = r;
                for (ei, edge) in contour.edges.iter().enumerate() {
                    let (dist, param) = edge.signed_distance(origin);
                    let w = (dist, param, ci, ei);
                    if dist.is_closer_than(a.0) { a = w; }
                    if edge.color & CH_R != 0 && dist.is_closer_than(r.0) { r = w; }
                    if edge.color & CH_G != 0 && dist.is_closer_than(g.0) { g = w; }
                    if edge.color & CH_B != 0 && dist.is_closer_than(b.0) { b = w; }
                }
                if a.0.is_closer_than(global_a.0) { global_a = a; }
                let ca = a.0.distance;
                if !ca.is_finite() { continue; }
                let mut cr = eval_pseudo(r);
                let mut cg = eval_pseudo(g);
                let mut cb = eval_pseudo(b);
                if !cr.is_finite() { cr = ca; }
                if !cg.is_finite() { cg = ca; }
                if !cb.is_finite() { cb = ca; }
                let c_med = median3(cr, cg, cb);
                let sample = [cr, cg, cb, ca];
                if (c_med >= 0.0) == inside && closest_matching.is_none_or(|(best, _)| ca.abs() < best) {
                    closest_matching = Some((ca.abs(), sample));
                }
                if is_outer[ci] {
                    if best_outer.is_none_or(|(best, _)| c_med > best) { best_outer = Some((c_med, sample)); }
                } else if best_hole.is_none_or(|(best, _)| c_med < best) {
                    best_hole = Some((c_med, sample));
                }
            }
            let combined = match (best_outer, best_hole) {
                (Some((om, os)), Some((hm, hs))) => if om <= hm { os } else { hs },
                (Some((_, os)), None) => os,
                (None, Some((_, hs))) => hs,
                (None, None) => [global_a.0.distance; 4],
            };
            let [mut sr, mut sg, mut sb, mut sa] = combined;
            if (sa >= 0.0) != inside && global_a.0.distance.is_finite() {
                sa = if inside { global_a.0.distance.abs() } else { -global_a.0.distance.abs() };
            }
            if (median3(sr, sg, sb) >= 0.0) != inside {
                if let Some((_, matching)) = closest_matching {
                    [sr, sg, sb, sa] = matching;
                } else {
                    sr = sa;
                    sg = sa;
                    sb = sa;
                }
            }
            field[(py * width + px) as usize] = [sr, sg, sb, sa];
        }
    }
    let mut flagged = vec![false; field.len()];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let idx = y * width as usize + x;
            let a = field[idx];
            for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if nx >= width as usize || ny >= height as usize { continue; }
                let b = field[ny * width as usize + nx];
                for (i, j) in [(0, 1), (1, 2), (0, 2)] {
                    let da = a[i] - a[j];
                    let db = b[i] - b[j];
                    let denom = da - db;
                    if denom.abs() < 1e-6 { continue; }
                    let t = da / denom;
                    if !(0.05..=0.95).contains(&t) { continue; }
                    let mid_med = median3(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t);
                    let mid_true = a[3] + (b[3] - a[3]) * t;
                    if mid_med * mid_true < 0.0 && (mid_med - mid_true).abs() > 0.35 {
                        flagged[idx] = true;
                        break;
                    }
                }
                if flagged[idx] { break; }
            }
        }
    }
    let mut rgba = Vec::with_capacity(field.len() * 4);
    for (p, is_flagged) in field.into_iter().zip(flagged) {
        let [r, g, b, a] = if is_flagged { [p[3]; 4] } else { p };
        for v in [r, g, b, a] {
            rgba.push(((0.5 + v / px_range).clamp(0.0, 1.0) * 255.0 + 0.5).clamp(0.0, 255.0) as u8);
        }
    }
    super::SdfGlyphBitmap {
        width, height,
        left: (left_px / f64::from(CANONICAL_EM_HEIGHT)) as f32,
        top: (top_px / f64::from(CANONICAL_EM_HEIGHT)) as f32,
        em_scale: CANONICAL_EM_HEIGHT, px_range: SDF_PX_RANGE, rgba,
    }
}

fn assert_matches_reference(shape: &super::contour::Shape, name: &str) {
    let fast = render::render_mtsdf(shape, false).expect(name);
    let expected = reference_render_mtsdf(shape);
    assert_eq!((fast.width, fast.height), (expected.width, expected.height), "{name} dims");
    for (i, (&a, &b)) in fast.rgba.iter().zip(&expected.rgba).enumerate() {
        assert!((i16::from(a) - i16::from(b)).abs() <= 1, "{name} pixel byte {i}: fast={a} ref={b}");
    }
}

#[test]
fn optimized_mtsdf_matches_reference_for_nested_and_curved_shapes() {
    // Nested '回'-like shape: outer CCW, hole CW, inner island CCW.
    let mut nested = ShapeBuilder::new(1.0, 0.1);
    let push_rect = |b: &mut ShapeBuilder, x0: f32, y0: f32, x1: f32, y1: f32, cw: bool| {
        b.move_to(x0, y0);
        if cw {
            b.line_to(x0, y1); b.line_to(x1, y1); b.line_to(x1, y0);
        } else {
            b.line_to(x1, y0); b.line_to(x1, y1); b.line_to(x0, y1);
        }
        b.close();
    };
    push_rect(&mut nested, 0.0, 0.0, 28.0, 28.0, false);
    push_rect(&mut nested, 4.0, 4.0, 24.0, 24.0, true);
    push_rect(&mut nested, 9.0, 9.0, 19.0, 19.0, false);
    let mut nested_shape = nested.build();
    coloring::color_shape(&mut nested_shape);
    assert_matches_reference(&nested_shape, "nested 回");

    let bmp = render::render_mtsdf(&nested_shape, false).expect("nested");
    assert!(sample_rgba(&bmp, SDF_PADDING + 14, SDF_PADDING + 14)[3] > 200, "inner island solid");
    assert!(sample_rgba(&bmp, SDF_PADDING + 6, SDF_PADDING + 14)[3] < 80, "middle ring empty");
    assert!(sample_rgba(&bmp, SDF_PADDING + 2, SDF_PADDING + 14)[3] > 170, "outer ring solid");

    // Complex curved glyph from builtin font.
    let face = ttf_parser::Face::parse(crate::font_loader::BUILTIN_TTF, 0).expect("builtin font");
    for ch in ['B', 'g', '@', 'S', '8'] {
        if let Some(gid) = face.glyph_index(ch) {
            let scale = f64::from(CANONICAL_EM_HEIGHT) / f64::from(face.units_per_em());
            let mut b = ShapeBuilder::new(scale, 0.1);
            if face.outline_glyph(gid, &mut b).is_some() {
                let mut s = b.build();
                if !s.is_empty() {
                    coloring::color_shape(&mut s);
                    assert_matches_reference(&s, &format!("glyph '{ch}'"));
                }
            }
        }
    }
}

#[test]
fn complex_glyph_mtsdf_rasterizes_quickly() {
    let face = ttf_parser::Face::parse(crate::font_loader::BUILTIN_TTF, 0).expect("builtin font");
    let gid = face.glyph_index('@').or_else(|| face.glyph_index('B')).expect("complex glyph");
    let start = std::time::Instant::now();
    let bmp = generate_mtsdf_glyph(crate::font_loader::BUILTIN_TTF, 0, gid.0, false).expect("bmp");
    let elapsed = start.elapsed();
    assert!(bmp.width > 0 && bmp.height > 0);
    #[cfg(not(debug_assertions))]
    assert!(elapsed.as_millis() < 50, "release MTSDF took {elapsed:?}");
    #[cfg(debug_assertions)]
    assert!(elapsed.as_millis() < 2000, "debug MTSDF took {elapsed:?}");
}
