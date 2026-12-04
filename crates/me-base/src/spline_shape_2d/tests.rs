use super::*;

fn linear<const N: usize>(positions: [[f32; 2]; N]) -> [SplineControlPoint2D; N] {
    positions.map(|position| SplineControlPoint2D { position, ..Default::default() })
}

fn assert_distance_to_chords(points: &[SplineControlPoint2D], tolerance: f32, expected_counts: [usize; 3], verify_tolerance: bool) {
    let samples = sample_spline_segments_2d(points, tolerance).unwrap();
    let first: Vec<_> = samples.iter().take_while(|span| span.segment_index == 0).collect();
    assert_eq!(first.len(), expected_counts[0]);
    assert_eq!(usize::from(first.iter().map(|span| span.depth).max().unwrap()), expected_counts[1]);
    assert_eq!(first.iter().filter(|span| span.error_bound > f64::from(tolerance)).count(), expected_counts[2]);
    let [a, b, c, d] = spline_segment_2d(&points[0], &points[1]).control_points;
    for span in first {
        assert_eq!(span.start_edge_scale, 1.0 + 2.0 * span.t_start);
        assert_eq!(span.end_edge_scale, 1.0 + 2.0 * span.t_end);
        for k in 0..=64 {
            let t = span.t_start + (span.t_end - span.t_start) * f64::from(k) / 64.0;
            let s = 1.0 - t;
            let p = s.powi(3) * a + 3.0 * s * s * t * b + 3.0 * s * t * t * c + t.powi(3) * d;
            let chord = span.end - span.start;
            let from_start = p - span.start;
            let nearest = (from_start.dot(chord) / chord.length_squared()).clamp(0.0, 1.0) * chord;
            let distance = (from_start - nearest).length();
            assert!(distance <= span.error_bound + 1.0e-12);
            if verify_tolerance {
                assert!(distance <= f64::from(tolerance));
            }
        }
    }
}

#[test]
fn bezier_flatness_respects_tolerance_and_s_inflection() {
    let mut circle = linear([[2.0, 0.0], [0.0, 2.0], [0.0, 0.0]]);
    circle[0].mode = SplineTangentMode::Broken;
    circle[0].right_tangent = [0.0, 1.104_569_6];
    circle[1].mode = SplineTangentMode::Broken;
    circle[1].left_tangent = [1.104_569_6, 0.0];
    circle[1].edge_scale = 3.0;
    for (tolerance, count, depth) in [(0.1, 4, 2), (0.01, 10, 4), (0.002, 32, 5), (0.001, 32, 5)] {
        assert_distance_to_chords(&circle, tolerance, [count, depth, 0], true);
    }

    let mut s_curve = linear([[0.0, 0.0], [4.0, 0.0], [0.0, -4.0]]);
    s_curve[0].mode = SplineTangentMode::Broken;
    s_curve[0].right_tangent = [2.0, 3.0];
    s_curve[1].mode = SplineTangentMode::Broken;
    s_curve[1].left_tangent = [-2.0, -3.0];
    s_curve[1].edge_scale = 3.0;
    let [left, right] = spline_segment_2d(&s_curve[0], &s_curve[1]).split_at_midpoint();
    assert_eq!(left.control_points[3], DVec2::new(2.0, 0.0));
    assert_eq!(left.control_points[3], right.control_points[0]);
    for (tolerance, count, depth) in [(0.1, 8, 3), (0.01, 26, 5), (0.005, 28, 5)] {
        assert_distance_to_chords(&s_curve, tolerance, [count, depth, 0], true);
    }
    assert_distance_to_chords(&s_curve, 0.001, [32, 5, 26], false);

    let mut point = SplineControlPoint2D { mode: SplineTangentMode::Continuous, left_tangent: [0.0, 3.0], right_tangent: [4.0, 0.0], ..Default::default() };
    let (incoming, outgoing) = effective_tangents_2d(&point);
    assert!(incoming.abs_diff_eq(DVec2::new(-2.4, 1.8), 1.0e-12));
    assert!(outgoing.abs_diff_eq(DVec2::new(3.2, -2.4), 1.0e-12));
    point.left_tangent = point.right_tangent;
    assert_eq!(effective_tangents_2d(&point), (-DVec2::X * 4.0, DVec2::X * 4.0));
    point.left_tangent = [0.0, 0.0];
    assert_eq!(effective_tangents_2d(&point), (DVec2::ZERO, DVec2::X * 4.0));
    point.mode = SplineTangentMode::Linear;
    assert_eq!(effective_tangents_2d(&point), (DVec2::ZERO, DVec2::ZERO));

    let crowded: Vec<_> = (0..64).map(|i| SplineControlPoint2D {
        position: [i as f32 * 4.0, 0.0],
        mode: SplineTangentMode::Broken,
        left_tangent: [-2.0, -200.0],
        right_tangent: [2.0, 200.0],
        ..Default::default()
    }).collect();
    let samples = sample_spline_segments_2d(&crowded, 0.001).unwrap();
    assert_eq!(samples.len(), MAX_SAMPLED_POLYLINE_VERTICES);
    assert_eq!(samples, sample_spline_segments_2d(&crowded, 0.001).unwrap());
    assert_eq!(samples.first().unwrap().start, samples.last().unwrap().end);
    assert!(samples.windows(2).all(|pair| pair[0].end == pair[1].start));
    for i in 0..crowded.len() {
        let spans: Vec<_> = samples.iter().filter(|span| span.segment_index == i).collect();
        assert!((2..=32).contains(&spans.len()), "segment {i} has {} spans", spans.len());
        assert_eq!(spans.first().unwrap().t_start, 0.0);
        assert_eq!(spans.last().unwrap().t_end, 1.0);
        assert!(spans.windows(2).all(|pair| pair[0].t_end == pair[1].t_start));
    }
}

#[test]
fn winding_normalizes_cw_anchoring_q0_and_ear_clips_concave() {
    let mut points = linear([[0.0, 0.0], [0.0, 3.0], [1.0, 3.0], [1.0, 1.0], [3.0, 1.0], [3.0, 0.0], [2.0, 0.0], [0.000001, 0.0]]);
    points[0].edge_scale = 1.5;
    points[7].edge_scale = 7.0;
    let shape = prepare_spline_shape_2d(&points, SplineShapeParams2D { edge_offset: 1.0, ..Default::default() }).unwrap();
    let ring = &shape.ring;
    assert_eq!(ring.len(), 7);
    assert_eq!(ring[0].position, DVec2::ZERO);
    assert_eq!(ring[0].edge_scale, 1.5);
    assert_eq!(ring.iter().map(|vertex| vertex.segment_index).collect::<Vec<_>>(), [6, 5, 4, 3, 2, 1, 0]);
    assert_eq!(shape.fill_triangles.len(), ring.len() - 2);
    assert_eq!(shape.area, 5.0);
    assert_eq!(shape.arc_lengths[0], 0.0);
    assert_eq!(shape.arc_lengths.last(), Some(&12.0));
    let mut total_area = 0.0;
    let mut mesh_edges = std::collections::BTreeMap::new();
    for &[a, b, c] in &shape.fill_triangles {
        let area2 = orient(ring[a].position, ring[b].position, ring[c].position);
        assert!(area2 > 0.0);
        total_area += area2 * 0.5;
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *mesh_edges.entry((from, to)).or_insert(0) += 1;
        }
    }
    assert_eq!(total_area, shape.area);
    for i in 0..ring.len() {
        let j = (i + 1) % ring.len();
        assert_eq!(mesh_edges.remove(&(i, j)), Some(1));
        assert_eq!(shape.stroke_edges[i].start.inner, ring[i].position);
        assert_eq!(shape.stroke_edges[i].end.inner, ring[j].position);
    }
    assert!(mesh_edges.iter().all(|(&(a, b), &count)| count == 1 && mesh_edges.get(&(b, a)) == Some(&1)));
}

#[test]
fn stroke_joins_cover_exact_miter_inner_clamp_bevel_and_closed_seam() {
    let bits = |p: DVec2| p.as_vec2().to_array().map(f32::to_bits);
    let square = linear([[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
    for (edge_width, mode, expected_inner) in [
        (0.4, CornerJoinMode2D::ExactMiter, 0.2),
        (4.0, CornerJoinMode2D::InnerClampedMiter, 1.0),
    ] {
        let shape = prepare_spline_shape_2d(&square, SplineShapeParams2D { edge_width, ..Default::default() }).unwrap();
        assert!(shape.corner_joins.iter().all(|join| join.mode == mode && join.patches.is_none()));
        let first = shape.corner_joins[0];
        assert!(first.incoming.inner.abs_diff_eq(DVec2::splat(expected_inner), 1.0e-8));
        assert_eq!(shape.stroke_edges.first().unwrap().start, first.outgoing);
        assert_eq!(shape.stroke_edges.last().unwrap().end, first.incoming);
        let start = shape.stroke_edges.first().unwrap().start;
        let end = shape.stroke_edges.last().unwrap().end;
        assert_eq!(bits(start.inner), bits(end.inner));
        assert_eq!(bits(start.outer), bits(end.outer));
        let edge = shape.stroke_edges[0];
        assert_eq!(edge.triangles.iter().flatten().count(), if edge_width > 1.0 { 1 } else { 2 });
    }

    let triangle = linear([[0.0, 0.0], [4.0, 0.0], [0.5, 0.8]]);
    let shape = prepare_spline_shape_2d(&triangle, SplineShapeParams2D { edge_width: 0.4, ..Default::default() }).unwrap();
    assert_eq!(shape.corner_joins.iter().map(|join| join.mode).collect::<Vec<_>>(), [CornerJoinMode2D::Bevel, CornerJoinMode2D::Bevel, CornerJoinMode2D::ExactMiter]);
    assert!(shape.corner_joins[0].outgoing.outer.abs_diff_eq(DVec2::new(0.0, -0.2), 1.0e-8));
    assert!(shape.corner_joins[1].incoming.outer.abs_diff_eq(DVec2::new(4.0, -0.2), 1.0e-8));
    assert!(shape.corner_joins[2].incoming.outer.abs_diff_eq(DVec2::new(0.4058, 1.0267), 1.0e-4));
    for (i, join) in shape.corner_joins.iter().enumerate().take(2) {
        let [incoming, outgoing] = join.patches.unwrap();
        assert_eq!(bits(incoming.positions[1]), bits(shape.stroke_edges[(i + 2) % 3].end.outer));
        assert_eq!(bits(outgoing.positions[2]), bits(shape.stroke_edges[i].start.outer));
        assert_eq!(incoming.positions[2], outgoing.positions[1]);
        assert_eq!(incoming.positions[0], outgoing.positions[0]);
        for patch in [incoming, outgoing] {
            let [a, b, c] = patch.positions;
            assert!(orient(a, b, c) > 0.0);
            assert_eq!(patch.v, [1.0, 0.0, 0.0]);
        }
    }
    let concave = linear([[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [2.0, 1.0], [0.0, 4.0]]);
    let shape = prepare_spline_shape_2d(&concave, SplineShapeParams2D { miter_limit: 1.0, ..Default::default() }).unwrap();
    let join = shape.corner_joins[3];
    for patch in join.patches.unwrap() {
        let [a, b, c] = patch.positions;
        assert!(orient(a, b, c) > 0.0);
        assert_eq!(patch.v, [0.0, 1.0, 1.0]);
    }
}

#[test]
fn self_intersection_catches_bowtie_foldback_and_single_segment_loop() {
    let check = |points: &[SplineControlPoint2D], first_segment, second_segment| {
        assert_eq!(prepare_spline_shape_2d(points, SplineShapeParams2D::default()), Err(SplineShapeError::SelfIntersecting { first_segment, second_segment }));
    };
    check(&linear([[0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]]), 0, 2);
    check(&linear([[0.0, 0.0], [2.0, 0.0], [1.0, 0.0], [1.0, 2.0], [0.0, 2.0]]), 0, 1);
    check(&linear([[0.0, 0.0], [0.000001, 0.0], [2.0, 0.0], [1.0, 0.0], [1.0, 2.0]]), 1, 2);
    check(&linear([[0.0, 0.0], [3.0, 0.0], [3.0, 3.0], [1.5, 0.0], [0.0, 3.0]]), 0, 2);

    let mut shape = linear([[0.0, 0.0], [4.0, 0.0], [4.0, -2.0], [0.0, -2.0]]);
    shape[0].mode = SplineTangentMode::Broken;
    shape[0].right_tangent = [8.0, 8.0];
    shape[1].mode = SplineTangentMode::Broken;
    shape[1].left_tangent = [-8.0, 8.0];
    check(&shape, 0, 0);
    shape[0].mode = SplineTangentMode::Linear;
    shape[0].right_tangent[0] = f32::NAN;
    assert_eq!(prepare_spline_shape_2d(&shape, SplineShapeParams2D::default()), Err(SplineShapeError::NonFiniteValue(SplineParamField::RightTangent(0))));
}
