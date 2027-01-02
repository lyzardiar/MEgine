//! Authored 3D Animator layer stack definitions, masks, and validation.

use super::{AnimatorController, AnimatorParam, AnimatorStateNode, AnimatorTransition, valid_graph_name_2d};
use crate::{AvatarMask, Skeleton};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Controls how a 3D Animator layer combines its sampled local pose with underlying layers.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum LayerBlendMode3D {
    #[default]
    Override,
    Additive,
}

/// Authored joint-subtree mask resolved against a runtime `Skeleton`.
///
/// Leaving `AnimatorLayer3D::mask` as `None` affects the full skeleton.
/// Supplying `Some(AnimatorMask3D { roots: [], inverted: false })` affects no joints.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct AnimatorMask3D {
    /// Joint names or `/`-separated paths from a root joint. Each matched joint includes its descendants.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roots: Vec<String>,
    #[serde(default)]
    pub inverted: bool,
}

impl AnimatorMask3D {
    /// Build the `/`-separated joint path from a skeleton root to `index`.
    pub fn joint_path(skeleton: &Skeleton, index: usize) -> Option<String> {
        let mut segments = Vec::new();
        let mut cursor = Some(index);
        while let Some(idx) = cursor {
            let joint = skeleton.joints.get(idx)?;
            segments.push(joint.name.as_str());
            cursor = joint.parent.filter(|&parent| parent < idx);
        }
        segments.reverse();
        Some(segments.join("/"))
    }

    pub fn validate(&self) -> Result<(), String> {
        for (index, root) in self.roots.iter().enumerate() {
            if root.trim().is_empty() || root.split('/').any(|seg| seg.trim().is_empty()) {
                return Err(format!("mask.roots[{index}] {:?}: invalid joint name or path", root));
            }
        }
        Ok(())
    }

    pub(crate) fn fingerprint(&self) -> (u64, u64) {
        use std::hash::Hasher;
        let mut h1 = std::collections::hash_map::DefaultHasher::new();
        let mut h2 = 0xcbf2_9ce4_8422_2325_u64;
        let mut mix = |bytes: &[u8]| {
            h1.write(bytes);
            for &b in bytes {
                h2 ^= u64::from(b);
                h2 = h2.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        mix(&[u8::from(self.inverted)]);
        mix(&(self.roots.len() as u64).to_le_bytes());
        for root in &self.roots {
            mix(&(root.len() as u64).to_le_bytes());
            mix(root.as_bytes());
        }
        (h1.finish(), h2)
    }

    pub(crate) fn skeleton_fingerprint(skeleton: &Skeleton) -> (u64, u64) {
        use std::hash::Hasher;
        let mut h1 = std::collections::hash_map::DefaultHasher::new();
        let mut h2 = 0xcbf2_9ce4_8422_2325_u64;
        let mut mix = |bytes: &[u8]| {
            h1.write(bytes);
            for &b in bytes {
                h2 ^= u64::from(b);
                h2 = h2.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        mix(&(skeleton.joints.len() as u64).to_le_bytes());
        for joint in &skeleton.joints {
            match joint.parent {
                None => mix(&[0]),
                Some(p) => { mix(&[1]); mix(&(p as u64).to_le_bytes()); }
            }
            mix(&(joint.name.len() as u64).to_le_bytes());
            mix(joint.name.as_bytes());
        }
        (h1.finish(), h2)
    }

    /// Resolve this mask into per-joint weights in skeleton order, reusing `weights`.
    pub fn resolve_into(&self, skeleton: &Skeleton, weights: &mut Vec<f32>) {
        let count = skeleton.joints.len();
        weights.clear();
        weights.resize(count, 0.0);
        if !self.roots.is_empty() {
            let needs_paths = self.roots.iter().any(|entry| entry.contains('/'));
            if needs_paths {
                let mut paths = Vec::with_capacity(count);
                for (index, joint) in skeleton.joints.iter().enumerate() {
                    let path = match joint.parent.filter(|&parent| parent < index) {
                        Some(parent) => format!("{}/{}", paths[parent], joint.name),
                        None => joint.name.clone(),
                    };
                    if self.roots.iter().any(|entry| if entry.contains('/') { entry == &path } else { entry == &joint.name }) {
                        weights[index] = 1.0;
                    }
                    paths.push(path);
                }
            } else {
                for (index, joint) in skeleton.joints.iter().enumerate() {
                    if self.roots.iter().any(|entry| entry == &joint.name) {
                        weights[index] = 1.0;
                    }
                }
            }
            for (index, joint) in skeleton.joints.iter().enumerate() {
                if let Some(parent) = joint.parent.filter(|&parent| parent < index) && weights[parent] == 1.0 {
                    weights[index] = 1.0;
                }
            }
        }
        if self.inverted {
            for weight in weights.iter_mut() {
                *weight = 1.0 - *weight;
            }
        }
    }

    /// Resolve this mask into an `AvatarMask`.
    pub fn resolve(&self, skeleton: &Skeleton) -> AvatarMask {
        let mut weights = Vec::new();
        self.resolve_into(skeleton, &mut weights);
        AvatarMask { weights }
    }
}

fn default_layer_weight() -> f32 { 1.0 }

/// An independent 3D Animator layer that shares the owning Controller's parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct AnimatorLayer3D {
    pub name: String,
    #[serde(default = "default_layer_weight")]
    pub weight: f32,
    #[serde(default)]
    pub blend_mode: LayerBlendMode3D,
    /// `None` evaluates every joint in the skeleton.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<AnimatorMask3D>,
    pub default_state: String,
    pub states: Vec<AnimatorStateNode>,
    #[serde(default)]
    pub transitions: Vec<AnimatorTransition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_state_machine_3d: Option<super::SubStateMachine3D>,
}

impl Default for AnimatorLayer3D {
    fn default() -> Self {
        Self {
            name: "Layer".into(),
            weight: 1.0,
            blend_mode: LayerBlendMode3D::Override,
            mask: None,
            default_state: String::new(),
            states: Vec::new(),
            transitions: Vec::new(),
            sub_state_machine_3d: None,
        }
    }
}

impl AnimatorLayer3D {
    /// Validate and canonicalize an authored layer weight.
    pub fn validate_weight(weight: f32) -> Result<f32, &'static str> {
        if !weight.is_finite() { return Err("Enter a finite number."); }
        if !(0.0..=1.0).contains(&weight) { return Err("Weight must be between 0 and 1."); }
        Ok(if weight == 0.0 { 0.0 } else { weight })
    }

    /// Check layer identity, mask, states, 3D motions/events, and transitions against shared parameters.
    pub fn validate(&self, parameters: &[AnimatorParam]) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("name: layer name must not be empty".into());
        }
        Self::validate_weight(self.weight).map_err(|err| format!("weight: {err}"))?;
        if let Some(mask) = &self.mask {
            mask.validate()?;
        }
        let mut names = BTreeSet::new();
        for (index, state) in self.states.iter().enumerate() {
            if !valid_graph_name_2d(&state.name) || !names.insert(state.name.as_str()) {
                return Err(format!("states[{index}].name {:?}: invalid or duplicate state", state.name));
            }
            if state.duration < 0.0 || !state.position.into_iter().chain([state.speed, state.duration, state.bob_amp, state.spin_deg]).all(f32::is_finite) {
                return Err(format!("states[{index}] {:?}: invalid timing or transform field", state.name));
            }
            if state.has_motion_2d() {
                return Err(format!("states[{index}] {:?}: 3D layer cannot use 2D clips or blend trees", state.name));
            }
            state.validate_motion_3d(parameters).map_err(|error| format!("states[{index}] {:?}: {error}", state.name))?;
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
            if !edge.duration.is_finite() || edge.duration < 0.0 || !edge.exit_time.is_finite() || edge.exit_time < 0.0 {
                return Err(format!("transitions[{index}]: invalid duration or exit_time"));
            }
            if let Some(condition) = &edge.condition && (!condition.threshold.is_finite() || !super::sub_state_machine_2d::valid_condition(parameters, condition)) {
                return Err(format!("transitions[{index}].condition: invalid parameter, operation or threshold"));
            }
        }
        if let Some(graph) = &self.sub_state_machine_3d {
            graph.validate(&self.states, parameters)?;
        }
        Ok(())
    }

    /// Project this layer into a standalone controller carrying a snapshot of `parameters`.
    pub fn as_controller(&self, parameters: &[AnimatorParam]) -> AnimatorController {
        AnimatorController {
            controller_name: self.name.clone(),
            entry_pos: [12.0, 96.0],
            any_state_pos: [12.0, 224.0],
            exit_pos: [568.0, 224.0],
            default_state: self.default_state.clone(),
            states: self.states.clone(),
            transitions: self.transitions.clone(),
            parameters: parameters.to_vec(),
            sub_state_machine_2d: None,
            override_layer_2d: None,
            sub_state_machine_3d: self.sub_state_machine_3d.clone(),
            layers_3d: Vec::new(),
            current_state: self.default_state.clone(),
            state_time: 0.0,
            normalized_time: 0.0,
            active_transition: None,
            base_y: None,
            last_bob_y: 0.0,
            precise_state_time: 0.0,
        }
    }
}

/// Validate a stack of additional 3D layers together with the base controller.
pub fn validate_layers_3d(base: &AnimatorController, layers: &[AnimatorLayer3D]) -> Result<(), String> {
    if layers.is_empty() { return Ok(()); }
    if let Some(field) = base.incompatible_3d_extension() {
        return Err(format!("3D animator layers cannot use {field}"));
    }
    if let Some(state) = base.states.iter().find(|state| state.has_motion_2d()) {
        return Err(format!("Base state {:?}: 3D animator layers cannot share a controller with 2D clips", state.name));
    }
    let mut names = BTreeSet::new();
    for (index, layer) in layers.iter().enumerate() {
        layer.validate(&base.parameters).map_err(|err| format!("layers_3d[{index}].{err}"))?;
        if !names.insert(layer.name.as_str()) {
            return Err(format!("layers_3d[{index}].name {:?}: duplicate layer name", layer.name));
        }
    }
    Ok(())
}
