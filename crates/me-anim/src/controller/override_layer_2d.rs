use super::{AnimatorController, AnimatorParam, AnimatorStateNode, AnimatorTransition, valid_graph_name_2d};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// An independent, flat 2D graph that shares the owning Controller's parameters.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct OverrideLayer2D {
    #[serde(default)]
    pub weight: f32,
    pub default_state: String,
    pub states: Vec<AnimatorStateNode>,
    pub transitions: Vec<AnimatorTransition>,
}

impl OverrideLayer2D {
    /// Validate and canonicalize an author weight.
    pub fn validate_weight(weight: f32) -> Result<f32, &'static str> {
        if !weight.is_finite() { return Err("Enter a finite number."); }
        if !(0.0..=1.0).contains(&weight) { return Err("Weight must be between 0 and 1."); }
        Ok(if weight == 0.0 { 0.0 } else { weight })
    }

    /// Invalid graph data disables this layer independently of its authored weight.
    pub fn validate_graph(&self, parameters: &[AnimatorParam]) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for (index, state) in self.states.iter().enumerate() {
            if !valid_graph_name_2d(&state.name) || !names.insert(state.name.as_str()) {
                return Err(format!("states[{index}].name {:?}: invalid or duplicate state", state.name));
            }
            if state.has_motion_3d() || state.blend_tree_1d.is_some() || state.blend_tree_2d_directional.is_some() || state.blend_tree_2d_cartesian.is_some() {
                return Err(format!("states[{index}].motion {:?}: only Clip and empty Motion are supported", state.name));
            }
            if state.motion_2d.is_none() && !state.motion.is_empty() {
                return Err(format!("states[{index}].motion {:?}: no 2D Clip reference", state.name));
            }
        }
        if !(names.contains(self.default_state.as_str()) || names.is_empty() && self.default_state.is_empty()) {
            return Err(format!("default_state {:?}: missing state", self.default_state));
        }
        for (index, edge) in self.transitions.iter().enumerate() {
            if edge.from_state != "Any State" && !names.contains(edge.from_state.as_str()) {
                return Err(format!("transitions[{index}].from_state {:?}: missing state in this layer", edge.from_state));
            }
            if !names.contains(edge.to_state.as_str()) {
                return Err(format!("transitions[{index}].to_state {:?}: missing state in this layer", edge.to_state));
            }
            if edge.has_exit_time && (!edge.exit_time.is_finite() || edge.exit_time < 0.0) {
                return Err(format!("transitions[{index}].exit_time: invalid Exit Time"));
            }
            if let Some(condition) = &edge.condition && !super::sub_state_machine_2d::valid_condition(parameters, condition) {
                return Err(format!("transitions[{index}].condition: invalid parameter, operation or threshold"));
            }
        }
        Ok(())
    }

    pub fn as_controller(&self, base: &AnimatorController) -> AnimatorController {
        AnimatorController {
            controller_name: base.controller_name.clone(), entry_pos: base.entry_pos, any_state_pos: base.any_state_pos, exit_pos: base.exit_pos,
            default_state: self.default_state.clone(), states: self.states.clone(), transitions: self.transitions.clone(), parameters: base.parameters.clone(),
            sub_state_machine_2d: None, override_layer_2d: None, sub_state_machine_3d: None, layers_3d: Vec::new(), current_state: self.default_state.clone(), state_time: 0.0, normalized_time: 0.0,
            active_transition: None, base_y: None, last_bob_y: 0.0, precise_state_time: 0.0,
        }
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;
    use crate::controller::{AnimatorParamValue, BlendTree1D, ConditionOp, ParamCondition};

    const LEGACY: &str = include_str!("../../../../assets/sprite-canvas-animation/Animations/Animation.controller.ron");

    #[test]
    fn override_layer_archive_preserves_legacy_controller_and_order() {
        let original: AnimatorController = ron::from_str(LEGACY).unwrap();
        let old_form = ron::to_string(&original).unwrap();
        assert!(original.override_layer_2d.is_none());
        assert!(!old_form.contains("override_layer_2d") && !old_form.contains("blend_2d"));
        assert_eq!(original.transitions[0].duration, 0.25);

        let mut controller = original.clone();
        let mut layer = OverrideLayer2D { weight: 0.4999, default_state: original.default_state.clone(), states: original.states.clone(), transitions: original.transitions.clone() };
        let mut any = layer.transitions[0].clone();
        any.from_state = "Any State".into();
        any.to_state = layer.default_state.clone();
        layer.transitions.insert(0, any);
        controller.override_layer_2d = Some(layer.clone());
        let mut restored: AnimatorController = ron::from_str(&ron::to_string(&controller).unwrap()).unwrap();
        assert_eq!(restored.override_layer_2d.take(), Some(layer));
        assert_eq!(ron::to_string(&restored).unwrap(), old_form);

        let omitted: OverrideLayer2D = ron::from_str(r#"(default_state:"",states:[],transitions:[])"#).unwrap();
        assert_eq!(omitted, OverrideLayer2D::default());
        assert!(omitted.validate_graph(&[]).is_ok());
    }

    #[test]
    fn override_layer_validation_checks_local_edges_and_shared_parameters() {
        let base: AnimatorController = ron::from_str(LEGACY).unwrap();
        let mut layer = OverrideLayer2D { default_state: "Idle".into(), states: vec![base.states[0].clone()], ..Default::default() };
        layer.transitions = vec![base.transitions[0].clone()];
        assert!(layer.validate_graph(&[]).unwrap_err().contains("transitions[0].to_state"));
        layer.transitions[0].to_state = "Idle".into();
        layer.transitions[0].condition = Some(ParamCondition { param: "Go".into(), op: ConditionOp::IfTrue, threshold: 0.0 });
        assert!(layer.validate_graph(&[]).unwrap_err().contains("transitions[0].condition"));
        let params = [AnimatorParam { name: "Go".into(), value: AnimatorParamValue::Trigger(false) }];
        assert!(layer.validate_graph(&params).is_ok());

        layer.states[0].blend_tree_1d = Some(BlendTree1D { parameter: "Speed".into(), children: Vec::new() });
        assert!(layer.validate_graph(&params).unwrap_err().contains("states[0].motion"));
        layer.states[0].blend_tree_1d = None;
        layer.states.push(layer.states[0].clone());
        assert!(layer.validate_graph(&params).unwrap_err().contains("states[1].name"));
        assert_eq!(OverrideLayer2D::validate_weight(-0.0).unwrap().to_bits(), 0);
        assert!(OverrideLayer2D::validate_weight(f32::NAN).is_err());
        assert!(OverrideLayer2D::validate_weight(2.0).is_err());
    }
}
