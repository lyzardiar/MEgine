use super::{AnimatorParam, ClipRef, blend_tree_1d::{clip_ref_is_empty, finite_float_parameter}};
use serde::{Deserialize, Serialize, Serializer};
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(bound(deserialize = "C: Deserialize<'de>"))]
pub struct BlendTree2DDirectional<C = ClipRef> {
    pub parameter_x: String,
    pub parameter_y: String,
    pub directions: Vec<BlendTreeDirection2D<C>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<C>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct BlendTreeDirection2D<C = ClipRef> {
    #[serde(serialize_with = "serialize_coordinate")]
    pub x: f32,
    #[serde(serialize_with = "serialize_coordinate")]
    pub y: f32,
    pub clip: C,
}

fn serialize_coordinate<S: Serializer>(value: &f32, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f32(*value + 0.0)
}

type Vector = [f64; 2];

fn cross([x, y]: Vector, [u, v]: Vector) -> f64 { x * v - y * u }
fn dot([x, y]: Vector, [u, v]: Vector) -> f64 { x * u + y * v }
fn half([x, y]: Vector) -> bool { !(y > 0.0 || (y == 0.0 && x > 0.0)) }
fn order(a: Vector, b: Vector) -> Ordering {
    half(a).cmp(&half(b)).then_with(|| cross(b, a).total_cmp(&0.0))
}
fn arc(a: Vector, b: Vector) -> f64 {
    let angle = cross(a, b).atan2(dot(a, b));
    if angle < 0.0 { angle + std::f64::consts::TAU } else { angle }
}

impl<C> BlendTreeDirection2D<C> {
    fn vector(&self) -> Vector { [f64::from(self.x), f64::from(self.y)] }
}

enum RowError<'a> {
    SharedParameter,
    Parameter(&'static str, &'a str),
    TooFewDirections,
    NonFinite(usize),
    ZeroVector(usize),
    EmptyCenter,
    EmptyDirection(usize),
}

impl RowError<'_> {
    fn message(self) -> String {
        match self {
            Self::SharedParameter => "parameter_x and parameter_y must be distinct".into(),
            Self::Parameter(field, name) => format!("{field} ({name:?}) must name one Float with a finite author default"),
            Self::TooFewDirections => "directions must contain at least two rows".into(),
            Self::NonFinite(row) => format!("directions[{row}] coordinates must be finite"),
            Self::ZeroVector(row) => format!("directions[{row}] has a zero vector"),
            Self::EmptyCenter => "center is empty".into(),
            Self::EmptyDirection(row) => format!("directions[{row}].clip is empty"),
        }
    }
}

impl BlendTree2DDirectional {
    pub fn references(&self) -> impl Iterator<Item = (String, &ClipRef)> {
        self.center.iter().map(|clip| ("center".into(), clip)).chain(
            self.directions.iter().enumerate().map(|(row, direction)| (format!("directions[{row}].clip"), &direction.clip)))
    }

    pub fn validate(&self, parameters: &[AnimatorParam]) -> Result<[f32; 2], String> {
        self.validate_clips(parameters, clip_ref_is_empty)
    }

    pub fn canonicalize(&mut self, parameters: &[AnimatorParam]) -> Result<Vec<usize>, String> {
        self.canonicalize_clips(parameters, clip_ref_is_empty)
    }
}

impl<C> BlendTree2DDirectional<C> {
    fn validate_rows(&self, parameters: &[AnimatorParam], clip_is_empty: impl Fn(&C) -> bool) -> Result<[f32; 2], RowError<'_>> {
        if self.parameter_x == self.parameter_y { return Err(RowError::SharedParameter); }
        let x = finite_float_parameter(parameters, &self.parameter_x).ok_or(RowError::Parameter("parameter_x", &self.parameter_x))?;
        let y = finite_float_parameter(parameters, &self.parameter_y).ok_or(RowError::Parameter("parameter_y", &self.parameter_y))?;
        if self.directions.len() < 2 { return Err(RowError::TooFewDirections); }
        for (row, child) in self.directions.iter().enumerate() {
            if !child.x.is_finite() || !child.y.is_finite() { return Err(RowError::NonFinite(row)); }
            if child.x == 0.0 && child.y == 0.0 { return Err(RowError::ZeroVector(row)); }
        }
        if self.center.as_ref().is_some_and(&clip_is_empty) { return Err(RowError::EmptyCenter); }
        if let Some(row) = self.directions.iter().position(|child| clip_is_empty(&child.clip)) {
            return Err(RowError::EmptyDirection(row));
        }
        Ok([x, y])
    }

    fn canonical_order(&self) -> Result<Vec<usize>, String> {
        let mut rows: Vec<_> = (0..self.directions.len()).collect();
        rows.sort_by(|&a, &b| order(self.directions[a].vector(), self.directions[b].vector()));
        for pair in rows.windows(2) {
            let [a, b] = [self.directions[pair[0]].vector(), self.directions[pair[1]].vector()];
            if cross(a, b) == 0.0 && dot(a, b) > 0.0 {
                return Err(format!("directions[{}] duplicates the ray of directions[{}]", pair[1], pair[0]));
            }
        }
        Ok(rows)
    }

    pub(super) fn validate_clips(&self, parameters: &[AnimatorParam], clip_is_empty: impl Fn(&C) -> bool) -> Result<[f32; 2], String> {
        let defaults = self.validate_rows(parameters, clip_is_empty).map_err(RowError::message)?;
        if let Some(row) = self.canonical_order()?.into_iter().enumerate().position(|(a, b)| a != b) {
            return Err(format!("directions[{row}] is out of counterclockwise order"));
        }
        Ok(defaults)
    }

    pub(super) fn canonicalize_clips(&mut self, parameters: &[AnimatorParam], clip_is_empty: impl Fn(&C) -> bool) -> Result<Vec<usize>, String> where C: Clone {
        self.validate_rows(parameters, clip_is_empty).map_err(RowError::message)?;
        let rows = self.canonical_order()?;
        self.directions = rows.iter().map(|&row| {
            let mut child = self.directions[row].clone();
            child.x += 0.0;
            child.y += 0.0;
            child
        }).collect();
        Ok(rows)
    }

    pub(super) fn validated_input(&self, parameters: &[AnimatorParam], clip_is_empty: impl Fn(&C) -> bool) -> Option<[f32; 2]> {
        let input = self.validate_rows(parameters, clip_is_empty).ok()?;
        self.directions.windows(2).all(|pair| order(pair[0].vector(), pair[1].vector()).is_lt()).then_some(input)
    }

    /// Occupied slots appear in center-first, stored-direction order.
    pub(super) fn weight_slots(&self, input: [f32; 2]) -> [Option<(usize, f64)>; 3] {
        let p = input.map(f64::from);
        let offset = usize::from(self.center.is_some());
        if p == [0.0; 2] { return [Some((0, 1.0)), None, None]; }
        let radius = if offset == 0 { 1.0 } else { p[0].hypot(p[1]).min(1.0) };
        let center = (offset != 0).then_some((0, 1.0 - radius));
        let upper = self.directions.partition_point(|child| order(child.vector(), p).is_lt());
        let right = upper % self.directions.len();
        let right_vector = self.directions[right].vector();
        if cross(p, right_vector) == 0.0 && dot(p, right_vector) > 0.0 {
            return [center, Some((right + offset, radius)), None];
        }
        let left = upper.checked_sub(1).unwrap_or(self.directions.len() - 1);
        let a = arc(self.directions[left].vector(), p);
        let b = arc(p, right_vector);
        let left_slot = Some((left + offset, radius * (b / (a + b))));
        let right_slot = Some((right + offset, radius * (a / (a + b))));
        if left <= right { [center, left_slot, right_slot] } else { [center, right_slot, left_slot] }
    }

    /// Center first when present, then every direction in stored order, writing into `out`.
    pub fn weights_into(&self, input: [f32; 2], out: &mut [f64]) -> usize {
        let len = self.directions.len() + usize::from(self.center.is_some());
        let weights = &mut out[..len];
        weights.fill(0.0);
        for (index, weight) in self.weight_slots(input).into_iter().flatten() { weights[index] = weight; }
        (1..len).fold(0, |best, index| if weights[index] > weights[best] { index } else { best })
    }

    /// Center first when present, then every direction in stored order.
    pub fn weights(&self, input: [f32; 2]) -> (Vec<f64>, usize) {
        let len = self.directions.len() + usize::from(self.center.is_some());
        if len <= 32 {
            let mut buf = [0.0_f64; 32];
            let dominant = self.weights_into(input, &mut buf[..len]);
            (buf[..len].to_vec(), dominant)
        } else {
            let mut weights = vec![0.0; len];
            let dominant = self.weights_into(input, &mut weights);
            (weights, dominant)
        }
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;
    use crate::{AnimatorController, AnimatorParamValue};

    fn tree(points: &[[f32; 2]], center: bool) -> BlendTree2DDirectional {
        let clip = ClipRef { guid: Default::default(), path: "test.anim2d.ron".into() };
        BlendTree2DDirectional { parameter_x: "X".into(), parameter_y: "Y".into(),
            directions: points.iter().map(|&[x, y]| BlendTreeDirection2D { x, y, clip: clip.clone() }).collect(),
            center: center.then_some(clip) }
    }

    fn parameters() -> Vec<AnimatorParam> {
        ["X", "Y"].into_iter().map(|name| AnimatorParam { name: name.into(), value: AnimatorParamValue::Float(0.0) }).collect()
    }

    #[test]
    fn directional_weights_cover_center_seam_and_wide_sector() {
        let cardinal = tree(&[[2.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -3.0]], true);
        for (xy, expected, dominant) in [
            ([0.0, -0.0], [1.0, 0.0, 0.0, 0.0, 0.0], 0),
            ([0.5, 0.0], [0.5, 0.5, 0.0, 0.0, 0.0], 0),
            ([1.0, 1.0], [0.0, 0.5, 0.5, 0.0, 0.0], 1),
            ([1.0, -1.0], [0.0, 0.5, 0.0, 0.0, 0.5], 1),
            ([-f32::MAX, 0.0], [0.0, 0.0, 0.0, 1.0, 0.0], 3),
        ] {
            let (weights, actual) = cardinal.weights(xy);
            assert_eq!(weights, expected);
            assert_eq!(actual, dominant);
        }
        let (positive, _) = cardinal.weights([1.0, 1e-6]);
        let (negative, _) = cardinal.weights([1.0, -1e-6]);
        assert!(positive[2] > 0.0 && positive[4] == 0.0);
        assert!(negative[4] > 0.0 && negative[2] == 0.0);
        assert_ne!(cardinal.weights([1.0, 1.0 - 1e-6]).1, cardinal.weights([1.0, 1.0 + 1e-6]).1);
        let tiny = f32::from_bits(1);
        assert!(cardinal.weights([tiny, 0.0]).0[1] > 0.0);
        let wide = tree(&[[2.0, 0.0], [0.0, 1.0]], false);
        assert_eq!(wide.weights([0.0, -0.0]), (vec![1.0, 0.0], 0));
        assert_eq!(wide.weights([-1.0, -1.0]), (vec![0.5, 0.5], 0));
    }

    #[test]
    fn directional_validation_is_atomic_and_old_controller_omits_key() {
        let params = parameters();
        let mut draft = tree(&[[0.0, 1.0], [2.0, -0.0], [-1.0, 0.0]], true);
        assert!(draft.validate(&params).unwrap_err().contains("order"));
        assert_eq!(draft.canonicalize(&params).unwrap(), [1, 0, 2]);
        assert_eq!(draft.directions[0].y.to_bits(), 0);
        let mut duplicate = draft.clone();
        duplicate.directions[1].x = 4.0;
        duplicate.directions[1].y = 0.0;
        let before = duplicate.clone();
        assert!(duplicate.canonicalize(&params).unwrap_err().contains("duplicates"));
        assert_eq!(duplicate, before);
        duplicate.directions[1].x = 0.0;
        assert!(duplicate.validate(&params).unwrap_err().contains("zero vector"));
        assert!(draft.validate(&params[..1]).unwrap_err().contains("parameter_y"));
        let mut controller = AnimatorController::default();
        let old = ron::to_string(&controller).unwrap();
        assert!(!old.contains("blend_tree_2d_directional"));
        assert!(ron::from_str::<AnimatorController>(&old).unwrap().states[0].blend_tree_2d_directional.is_none());
        controller.states[0].blend_tree_2d_directional = Some(draft.clone());
        let saved: AnimatorController = ron::from_str(&ron::to_string(&controller).unwrap()).unwrap();
        assert_eq!(saved.states[0].blend_tree_2d_directional, Some(draft));
    }
}
