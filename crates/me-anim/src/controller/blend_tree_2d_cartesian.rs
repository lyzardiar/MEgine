use super::{AnimatorParam, AnimatorStateNode, BlendTreeDirection2D, ClipRef, blend_tree_1d::{clip_ref_is_empty, finite_float_parameter}};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct BlendTree2DFreeformCartesian {
    pub parameter_x: String,
    pub parameter_y: String,
    pub points: Vec<BlendTreeDirection2D>,
}

impl BlendTree2DFreeformCartesian {
    pub fn references(&self) -> impl Iterator<Item = (String, &ClipRef)> {
        self.points.iter().enumerate().map(|(row, point)| (format!("points[{row}].clip"), &point.clip))
    }

    pub fn validate(&self, parameters: &[AnimatorParam]) -> Result<[f32; 2], String> {
        if self.parameter_x == self.parameter_y { return Err("parameter_x and parameter_y must be distinct".into()); }
        let x = finite_float_parameter(parameters, &self.parameter_x).ok_or_else(|| format!("parameter_x ({:?}) must name one Float with a finite author default", self.parameter_x))?;
        let y = finite_float_parameter(parameters, &self.parameter_y).ok_or_else(|| format!("parameter_y ({:?}) must name one Float with a finite author default", self.parameter_y))?;
        if !(2..=32).contains(&self.points.len()) { return Err("points must contain 2 to 32 rows".into()); }
        for (row, point) in self.points.iter().enumerate() {
            if !point.x.is_finite() || !point.y.is_finite() { return Err(format!("points[{row}] coordinates must be finite")); }
            if clip_ref_is_empty(&point.clip) { return Err(format!("points[{row}].clip is empty")); }
            if let Some(previous) = self.points[..row].iter().position(|other| point.x == other.x && point.y == other.y) {
                return Err(format!("points[{row}] duplicates the coordinates of points[{previous}]"));
            }
        }
        Ok([x, y])
    }

    /// Evaluate a validated tree into `out` without heap allocation when `out.len() >= self.points.len()`.
    pub fn weights_into(&self, x: f32, y: f32, out: &mut [f64]) {
        let n = self.points.len();
        let weights = &mut out[..n];
        weights.fill(0.0);
        if let Some(hit) = self.points.iter().position(|point| x == point.x && y == point.y) {
            weights[hit] = 1.0;
            return;
        }
        let (x, y) = (f64::from(x), f64::from(y));
        for (row, point) in self.points.iter().enumerate() {
            let mut weight = 1.0_f64;
            for (other_row, other) in self.points.iter().enumerate() {
                if row == other_row { continue; }
                let (other_x, other_y) = (f64::from(other.x), f64::from(other.y));
                let dx = other_x - f64::from(point.x);
                let dy = other_y - f64::from(point.y);
                let (projected_x, projected_y) = ((other_x - x) * dx, (other_y - y) * dy);
                let mut projected = projected_x + projected_y;
                // Large opposing components can erase the authored offset before the sum.
                if projected.abs() <= f64::EPSILON * (projected_x.abs() + projected_y.abs()) {
                    projected = (other_x * dx + other_y * dy) - (x * dx + y * dy);
                }
                weight = weight.min(projected / (dx * dx + dy * dy));
            }
            weights[row] = weight.max(0.0);
        }
        let sum: f64 = weights.iter().sum();
        if sum > 0.0 {
            for weight in weights.iter_mut() { *weight /= sum; }
        } else {
            let distance = |point: &BlendTreeDirection2D| (x - f64::from(point.x)).hypot(y - f64::from(point.y));
            if let Some((nearest, _)) = self.points.iter().enumerate().min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b))) {
                weights[nearest] = 1.0;
            }
        }
    }

    /// Evaluate a validated tree with finite effective Float parameters, in author order.
    pub fn weights(&self, x: f32, y: f32) -> Vec<f64> {
        let n = self.points.len();
        if n <= 32 {
            let mut buf = [0.0_f64; 32];
            self.weights_into(x, y, &mut buf[..n]);
            buf[..n].to_vec()
        } else {
            let mut weights = vec![0.0_f64; n];
            self.weights_into(x, y, &mut weights);
            weights
        }
    }
}

impl AnimatorStateNode {
    pub fn has_motion_2d(&self) -> bool {
        self.motion_2d.is_some() || self.blend_tree_1d.is_some() || self.blend_tree_2d_directional.is_some() || self.blend_tree_2d_cartesian.is_some()
    }

    pub fn validate_cartesian_motion(&self, parameters: &[AnimatorParam]) -> Result<(), String> {
        let Some(tree) = &self.blend_tree_2d_cartesian else { return Ok(()); };
        if self.blend_tree_1d.is_some() || self.blend_tree_2d_directional.is_some() || self.has_motion_3d() {
            return Err(format!("State '{}': Cartesian motion cannot share a state with another blend tree or 3D motion", self.name));
        }
        tree.validate(parameters).map_err(|error| format!("State '{}': {error}", self.name))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{AnimationEvent3D, AnimatorController, AnimatorParamValue, AnimatorStateNode, BlendTree2DDirectional, OverrideLayer2D, legacy};

    fn tree(points: &[[f32; 2]]) -> BlendTree2DFreeformCartesian {
        BlendTree2DFreeformCartesian { parameter_x: "X".into(), parameter_y: "Y".into(), points: points.iter().enumerate().map(|(i, &[x, y])| {
            BlendTreeDirection2D { x, y, clip: ClipRef { guid: Default::default(), path: format!("clip{i}.anim2d.ron") } }
        }).collect() }
    }

    fn controller() -> AnimatorController {
        let mut controller = AnimatorController::idle();
        controller.parameters = ["X", "Y"].into_iter().zip([0.25, -0.5]).map(|(name, value)| AnimatorParam {
            name: name.into(), value: AnimatorParamValue::Float(value),
        }).collect();
        controller.states[0].blend_tree_2d_cartesian = Some(tree(&[[2.0, 0.0], [0.0, 0.0], [1.0, 0.0]]));
        controller
    }

    #[test]
    fn cartesian_blend_weights_cover_exact_hits_and_four_positive_points() {
        let line = tree(&[[2.0, 0.0], [0.0, 0.0], [1.0, 0.0]]);
        assert_eq!(line.weights(-0.0, 0.0), [0.0, 1.0, 0.0]);
        assert_eq!(line.weights(0.25, 0.0), [0.0, 0.75, 0.25]);
        assert_eq!(line.weights(9.0, 1.0), [1.0, 0.0, 0.0]);
        assert!(line.weights(f32::from_bits(1), 0.0)[2] > 0.0);
        let square = tree(&[[-1.0, 1.0], [1.0, -1.0], [-1.0, -1.0], [1.0, 1.0]]);
        assert_eq!(square.weights(0.0, 0.0), [0.25; 4]);
        assert_eq!(square.weights(1.0, 1.0), [0.0, 0.0, 0.0, 1.0]);
        let diagonal = tree(&[[1.0, 1.0], [0.0, 0.0]]);
        assert_eq!(diagonal.weights(f32::MAX, -f32::MAX), [0.0, 1.0]);
    }

    #[test]
    fn cartesian_blend_validation_checks_points_clips_and_parameters() {
        let controller = controller();
        let parameters = &controller.parameters;
        let mut tree = controller.states[0].blend_tree_2d_cartesian.clone().unwrap();
        assert_eq!(tree.validate(parameters).unwrap(), [0.25, -0.5]);
        assert_eq!(tree.references().map(|(field, clip)| (field, clip.path.as_str())).collect::<Vec<_>>(),
            [("points[0].clip".to_owned(), "clip0.anim2d.ron"), ("points[1].clip".to_owned(), "clip1.anim2d.ron"), ("points[2].clip".to_owned(), "clip2.anim2d.ron")]);
        assert!(tree.validate(&parameters[..1]).unwrap_err().contains("parameter_y"));
        tree.points[2].x = -0.0;
        assert!(tree.validate(parameters).unwrap_err().contains("duplicates"));
        tree.points[2].x = f32::NAN;
        assert!(tree.validate(parameters).unwrap_err().contains("finite"));
        tree.points[2].x = 1.0;
        tree.points[2].clip.path.clear();
        assert!(tree.validate(parameters).unwrap_err().contains("points[2].clip"));
        tree.points.truncate(1);
        assert!(tree.validate(parameters).unwrap_err().contains("2 to 32"));
        tree.points.resize(33, tree.points[0].clone());
        assert!(tree.validate(parameters).unwrap_err().contains("2 to 32"));
    }

    #[test]
    fn cartesian_blend_validates_base_motion_and_override() {
        let mut controller = controller();
        let state = &mut controller.states[0];
        state.motion_2d = Some(state.blend_tree_2d_cartesian.as_ref().unwrap().points[0].clip.clone());
        assert!(controller.validate_asset().is_ok());
        let state = &mut controller.states[0];
        let tree = state.blend_tree_2d_cartesian.as_ref().unwrap();
        state.blend_tree_2d_directional = Some(BlendTree2DDirectional { parameter_x: tree.parameter_x.clone(), parameter_y: tree.parameter_y.clone(),
            directions: vec![tree.points[0].clone(), BlendTreeDirection2D { x: 0.0, y: 1.0, clip: tree.points[0].clip.clone() }], center: None });
        assert!(controller.validate_asset().unwrap_err().contains("another blend tree"));
        controller.states[0].blend_tree_2d_directional = None;
        controller.states[0].events_3d.push(AnimationEvent3D { tick: 0, slot: 0, function: "Start".into(), param: Default::default() });
        assert!(controller.validate_asset().unwrap_err().contains("3D motion"));
        controller.states[0].events_3d.clear();
        controller.override_layer_2d = Some(OverrideLayer2D { weight: 0.5, default_state: "Idle".into(), states: controller.states.clone(), transitions: Vec::new() });
        assert!(controller.validate_asset().unwrap_err().contains("only Clip and empty Motion"));
        assert!(legacy::encode_controller_bin(&controller).unwrap_err().contains("override_layer_2d"));
    }

    #[test]
    fn cartesian_blend_controller_binary_selects_version_and_preserves_states() {
        let mut controller = controller();
        controller.states.insert(0, AnimatorStateNode::empty("Spare".into(), [40.0, 60.0]));
        let bytes = legacy::encode_controller_bin(&controller).unwrap();
        assert!(bytes.starts_with(b"MEBIN02\0") && legacy::is_controller_binary(&bytes));
        assert_eq!(legacy::decode_controller_bin(&bytes).unwrap(), controller);
        assert!(legacy::decode_controller_bin(&bytes[..bytes.len() / 2]).is_err());
        assert!(legacy::AnimatorStateNodeV98::try_from(&controller.states[1]).is_err());
        controller.states[1].blend_tree_2d_cartesian = None;
        let bytes = legacy::encode_controller_bin(&controller).unwrap();
        assert!(bytes.starts_with(b"MEBIN01\0") && legacy::is_controller_binary(&bytes));
        assert_eq!(legacy::decode_controller_bin(&bytes).unwrap(), controller);
        assert!(!legacy::is_controller_binary(b"MEBIN02"));
    }

    #[cfg(feature = "ron-format")]
    #[test]
    fn cartesian_blend_ron_omits_absent_tree_and_round_trips_authored_order() {
        let controller = controller();
        let text = ron::to_string(&controller).unwrap();
        assert!(text.contains("blend_tree_2d_cartesian"));
        assert_eq!(ron::from_str::<AnimatorController>(&text).unwrap(), controller);
        let mut old = controller;
        old.states[0].blend_tree_2d_cartesian = None;
        let text = ron::to_string(&old).unwrap();
        assert!(!text.contains("blend_tree_2d_cartesian"));
        assert_eq!(ron::from_str::<AnimatorController>(&text).unwrap(), old);
    }
}
