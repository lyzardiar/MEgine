use std::{cmp::Ordering, collections::BinaryHeap};

use glam::DVec2;

use super::{
    MAX_BEZIER_SUBDIVISION_DEPTH, MAX_SAMPLED_POLYLINE_VERTICES, MAX_SPLINE_CONTROL_POINTS,
    MIN_OPEN_SPLINE_CONTROL_POINTS, MIN_SPLINE_CONTROL_POINTS,
    SplineControlPoint2D, SplineParamField, SplineShapeError, SplineTangentMode, TANGENT_LINEAR_EPSILON, validate_range,
};

/// Returns effective (incoming, outgoing) offsets for a finite authoring point.
pub fn effective_tangents_2d(point: &SplineControlPoint2D) -> (DVec2, DVec2) {
    let left = DVec2::from(point.left_tangent.map(f64::from));
    let right = DVec2::from(point.right_tangent.map(f64::from));
    match point.mode {
        SplineTangentMode::Linear => (DVec2::ZERO, DVec2::ZERO),
        SplineTangentMode::Broken => (left, right),
        SplineTangentMode::Continuous => {
            let (left_len, right_len) = (left.length(), right.length());
            match (left_len > TANGENT_LINEAR_EPSILON, right_len > TANGENT_LINEAR_EPSILON) {
                (true, true) => {
                    if left.perp_dot(right) == 0.0 && left.dot(right) < 0.0 {
                        return (left, right);
                    }
                    let difference = right - left;
                    let length = difference.length();
                    let direction = if length > TANGENT_LINEAR_EPSILON { difference / length } else { right / right_len };
                    (-left_len * direction, right_len * direction)
                }
                (true, false) => (left, DVec2::ZERO),
                (false, true) => (DVec2::ZERO, right),
                (false, false) => (DVec2::ZERO, DVec2::ZERO),
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplineSegment2D {
    /// Cubic control polygon, with repeated endpoint handles for an exact line.
    pub control_points: [DVec2; 4],
    pub is_linear: bool,
}

impl SplineSegment2D {
    /// Splits the segment at t = 0.5 while preserving its geometry.
    pub fn split_at_midpoint(self) -> [Self; 2] {
        let [a, b, c, d] = self.control_points;
        let points = if self.is_linear {
            let mid = (a + d) * 0.5;
            [[a, a, mid, mid], [mid, mid, d, d]]
        } else {
            let (ab, bc, cd) = ((a + b) * 0.5, (b + c) * 0.5, (c + d) * 0.5);
            let (abc, bcd) = ((ab + bc) * 0.5, (bc + cd) * 0.5);
            let mid = (abc + bcd) * 0.5;
            [[a, ab, abc, mid], [mid, bcd, cd, d]]
        };
        points.map(|control_points| Self { control_points, is_linear: self.is_linear })
    }

    fn error_bound(self) -> f64 {
        if self.is_linear {
            return 0.0;
        }
        let [a, b, c, d] = self.control_points;
        0.75 * distance_to_segment(b, a, d).max(distance_to_segment(c, a, d))
    }
}

fn distance_to_segment(point: DVec2, start: DVec2, end: DVec2) -> f64 {
    let chord = end - start;
    let len2 = chord.length_squared();
    let relative = point - start;
    if len2 == 0.0 {
        return relative.length();
    }
    (relative - chord * (relative.dot(chord) / len2).clamp(0.0, 1.0)).length()
}

/// Resolves a segment between two finite authoring points, including the closing pair.
pub fn spline_segment_2d(start: &SplineControlPoint2D, end: &SplineControlPoint2D) -> SplineSegment2D {
    make_segment(start, end, effective_tangents_2d(start).1, effective_tangents_2d(end).0)
}

fn make_segment(start: &SplineControlPoint2D, end: &SplineControlPoint2D, outgoing: DVec2, incoming: DVec2) -> SplineSegment2D {
    let a = DVec2::from(start.position.map(f64::from));
    let d = DVec2::from(end.position.map(f64::from));
    let is_linear = outgoing.length() <= TANGENT_LINEAR_EPSILON && incoming.length() <= TANGENT_LINEAR_EPSILON;
    let control_points = if is_linear { [a, a, d, d] } else { [a, a + outgoing, d + incoming, d] };
    SplineSegment2D { control_points, is_linear }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampledSplineSpan2D {
    pub segment_index: usize,
    pub t_start: f64,
    pub t_end: f64,
    pub start: DVec2,
    pub end: DVec2,
    pub start_edge_scale: f64,
    pub end_edge_scale: f64,
    pub depth: u8,
    /// Curve-to-chord upper bound. It may exceed tolerance when a budget is exhausted.
    pub error_bound: f64,
}

/// Samples the entire closed spline in authoring order, before deduplication and validation of the contour.
/// The output stays available for invalid contours so the editor can highlight offending segments.
pub fn sample_spline_segments_2d(points: &[SplineControlPoint2D], spline_detail_tolerance: f32) -> Result<Vec<SampledSplineSpan2D>, SplineShapeError> {
    validate_sampling_inputs(points, spline_detail_tolerance, true)?;
    let tangents: Vec<_> = points.iter().map(effective_tangents_2d).collect();
    Ok(sample_segments(points, &tangents, f64::from(spline_detail_tolerance), true))
}

pub(super) fn validate_sampling_inputs(points: &[SplineControlPoint2D], tolerance: f32, closed: bool) -> Result<(), SplineShapeError> {
    let min_points = if closed { MIN_SPLINE_CONTROL_POINTS } else { MIN_OPEN_SPLINE_CONTROL_POINTS };
    if !(min_points..=MAX_SPLINE_CONTROL_POINTS).contains(&points.len()) {
        return Err(SplineShapeError::ControlPointCount(points.len()));
    }
    for (i, point) in points.iter().enumerate() {
        for (value, field) in [
            (point.position, SplineParamField::Position(i)),
            (point.left_tangent, SplineParamField::LeftTangent(i)),
            (point.right_tangent, SplineParamField::RightTangent(i)),
        ] {
            if !value.into_iter().all(f32::is_finite) {
                return Err(SplineShapeError::NonFiniteValue(field));
            }
        }
        validate_range(point.edge_scale, (0.1..=8.0).contains(&point.edge_scale), SplineParamField::EdgeScale(i))?;
    }
    validate_range(tolerance, (0.001..=0.5).contains(&tolerance), SplineParamField::SplineDetailTolerance)
}

#[derive(Clone, Copy)]
struct Leaf {
    curve: SplineSegment2D,
    sample: SampledSplineSpan2D,
}

impl Leaf {
    fn with_curve(mut self, curve: SplineSegment2D) -> Self {
        self.curve = curve;
        self.sample.start = curve.control_points[0];
        self.sample.end = curve.control_points[3];
        self.sample.error_bound = curve.error_bound();
        self
    }

    fn split(self) -> [Self; 2] {
        let [left, right] = self.curve.split_at_midpoint();
        let t_mid = (self.sample.t_start + self.sample.t_end) * 0.5;
        let scale_mid = (self.sample.start_edge_scale + self.sample.end_edge_scale) * 0.5;
        let mut a = self.with_curve(left);
        let mut b = self.with_curve(right);
        a.sample.depth += 1;
        b.sample.depth += 1;
        a.sample.t_end = t_mid;
        b.sample.t_start = t_mid;
        a.sample.end_edge_scale = scale_mid;
        b.sample.start_edge_scale = scale_mid;
        [a, b]
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    leaf_index: usize,
    sample: SampledSplineSpan2D,
}

impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        self.sample.error_bound.total_cmp(&other.sample.error_bound)
            .then_with(|| other.sample.segment_index.cmp(&self.sample.segment_index))
            .then_with(|| other.sample.t_start.total_cmp(&self.sample.t_start))
    }
}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) }
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool { self.cmp(other) == Ordering::Equal }
}

impl Eq for Candidate {}

pub(super) fn sample_segments(points: &[SplineControlPoint2D], tangents: &[(DVec2, DVec2)], tolerance: f64, closed: bool) -> Vec<SampledSplineSpan2D> {
    let segment_count = if closed { points.len() } else { points.len() - 1 };
    let mut leaves = Vec::with_capacity(segment_count);
    let mut heap = BinaryHeap::new();
    let queue = |heap: &mut BinaryHeap<_>, leaf_index, sample: SampledSplineSpan2D| {
        if sample.depth < MAX_BEZIER_SUBDIVISION_DEPTH && sample.error_bound > tolerance {
            heap.push(Candidate { leaf_index, sample });
        }
    };
    for i in 0..segment_count {
        let next = if closed { (i + 1) % points.len() } else { i + 1 };
        let curve = make_segment(&points[i], &points[next], tangents[i].1, tangents[next].0);
        let sample = SampledSplineSpan2D {
            segment_index: i,
            t_start: 0.0,
            t_end: 1.0,
            start: curve.control_points[0],
            end: curve.control_points[3],
            start_edge_scale: f64::from(points[i].edge_scale),
            end_edge_scale: f64::from(points[next].edge_scale),
            depth: 0,
            error_bound: curve.error_bound(),
        };
        queue(&mut heap, i, sample);
        leaves.push(Leaf { curve, sample });
    }
    while leaves.len() < MAX_SAMPLED_POLYLINE_VERTICES {
        let Some(Candidate { leaf_index, .. }) = heap.pop() else { break };
        let [left, right] = leaves[leaf_index].split();
        queue(&mut heap, leaf_index, left.sample);
        queue(&mut heap, leaves.len(), right.sample);
        leaves[leaf_index] = left;
        leaves.push(right);
    }
    let mut samples: Vec<_> = leaves.into_iter().map(|leaf| leaf.sample).collect();
    samples.sort_unstable_by(|a, b| a.segment_index.cmp(&b.segment_index).then_with(|| a.t_start.total_cmp(&b.t_start)));
    samples
}
