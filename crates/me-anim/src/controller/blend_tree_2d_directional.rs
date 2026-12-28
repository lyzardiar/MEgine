use super::{AnimatorParam, AnimatorParamValue, ClipRef};
use serde::{Deserialize, Serialize, Serializer};
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct BlendTree2DDirectional {
    pub parameter_x: String,
    pub parameter_y: String,
    pub directions: Vec<BlendTreeDirection2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<ClipRef>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct BlendTreeDirection2D {
    #[serde(serialize_with = "serialize_coordinate")]
    pub x: f32,
    #[serde(serialize_with = "serialize_coordinate")]
    pub y: f32,
    pub clip: ClipRef,
}

fn serialize_coordinate<S: Serializer>(value: &f32, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f32(*value + 0.0)
}

type Vector = [f64; 2];

fn cross([x, y]: Vector, [u, v]: Vector) -> f64 { x * v - y * u }
fn dot([x, y]: Vector, [u, v]: Vector) -> f64 { x * u + y * v }
fn half([x, y]: Vector) -> bool { !(y > 0.0 || (y == 0.0 && x > 0.0)) }
fn order(a: Vector, b: Vector) -> Ordering {
    half(a).cmp(&half(b)).then_with(|| cross(b, a).partial_cmp(&0.0).unwrap())
}
fn arc(a: Vector, b: Vector) -> f64 {
    let angle = cross(a, b).atan2(dot(a, b));
    if angle < 0.0 { angle + std::f64::consts::TAU } else { angle }
}

impl BlendTreeDirection2D {
    fn vector(&self) -> Vector { [f64::from(self.x), f64::from(self.y)] }
}

impl BlendTree2DDirectional {
    pub fn references(&self) -> impl Iterator<Item = (String, &ClipRef)> {
        self.center.iter().map(|clip| ("center".into(), clip)).chain(
            self.directions.iter().enumerate().map(|(row, direction)| (format!("directions[{row}].clip"), &direction.clip)))
    }

    fn validate_rows(&self, parameters: &[AnimatorParam]) -> Result<[f32; 2], String> {
        if self.parameter_x == self.parameter_y { return Err("parameter_x and parameter_y must be distinct".into()); }
        let find_default = |field: &str, name: &str| {
            let mut matches = parameters.iter().filter(|param| param.name == name);
            match matches.next().map(|param| &param.value) {
                Some(AnimatorParamValue::Float(value)) if !name.is_empty() && value.is_finite() && matches.next().is_none() => Ok(*value),
                _ => Err(format!("{field} ({name:?}) must name one Float with a finite author default")),
            }
        };
        let defaults = [find_default("parameter_x", &self.parameter_x)?, find_default("parameter_y", &self.parameter_y)?];
        if self.directions.len() < 2 { return Err("directions must contain at least two rows".into()); }
        for (row, child) in self.directions.iter().enumerate() {
            if !child.x.is_finite() || !child.y.is_finite() { return Err(format!("directions[{row}] coordinates must be finite")); }
            if child.x == 0.0 && child.y == 0.0 { return Err(format!("directions[{row}] has a zero vector")); }
        }
        for (field, clip) in self.references() {
            if clip.guid.is_zero() && clip.path.trim().is_empty() { return Err(format!("{field} is empty")); }
        }
        Ok(defaults)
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

    pub fn validate(&self, parameters: &[AnimatorParam]) -> Result<[f32; 2], String> {
        let defaults = self.validate_rows(parameters)?;
        if let Some(row) = self.canonical_order()?.into_iter().enumerate().position(|(a, b)| a != b) {
            return Err(format!("directions[{row}] is out of counterclockwise order"));
        }
        Ok(defaults)
    }

    pub fn canonicalize(&mut self, parameters: &[AnimatorParam]) -> Result<Vec<usize>, String> {
        self.validate_rows(parameters)?;
        let rows = self.canonical_order()?;
        self.directions = rows.iter().map(|&row| {
            let mut child = self.directions[row].clone();
            child.x += 0.0;
            child.y += 0.0;
            child
        }).collect();
        Ok(rows)
    }

    /// Center first when present, then every direction in stored order.
    pub fn weights(&self, input: [f32; 2]) -> (Vec<f64>, usize) {
        let p = input.map(f64::from);
        let offset = usize::from(self.center.is_some());
        let mut weights = vec![0.0; self.directions.len() + offset];
        if p == [0.0; 2] {
            weights[0] = 1.0;
            return (weights, 0);
        }
        let radius = if offset == 0 { 1.0 } else { p[0].hypot(p[1]).min(1.0) };
        if offset != 0 { weights[0] = 1.0 - radius; }
        let upper = self.directions.partition_point(|child| order(child.vector(), p).is_lt());
        let right = upper % self.directions.len();
        let right_vector = self.directions[right].vector();
        if cross(p, right_vector) == 0.0 && dot(p, right_vector) > 0.0 {
            weights[right + offset] = radius;
        } else {
            let left = (right + self.directions.len() - 1) % self.directions.len();
            let a = arc(self.directions[left].vector(), p);
            let b = arc(p, right_vector);
            weights[left + offset] = radius * (b / (a + b));
            weights[right + offset] = radius * (a / (a + b));
        }
        let dominant = (1..weights.len()).fold(0, |best, index| if weights[index] > weights[best] { index } else { best });
        (weights, dominant)
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;
    use crate::AnimatorController;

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
