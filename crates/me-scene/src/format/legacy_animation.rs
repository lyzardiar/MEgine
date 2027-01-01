//! Author data for entity-local Transform timelines and ECS controller graphs.
//! The separate AnimationPlayer2D component owns its own asset references and bindings.

use bevy_ecs::prelude::World;
use me_anim::{
    AnimatorController, AnimatorLayer3D, AnimatorParam, AnimatorParamValue, AnimatorStateNode, AnimatorTransition,
    CurveInterpMode, TimelinePlayer,
    controller::{OverrideLayer2D, SubStateMachine2D, SubStateMachine3D},
};
use me_base::{Quat, Vec3};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedTimelinePlayer {
    pub duration: f32,
    pub looping: bool,
    #[serde(default)]
    pub curve_mode: CurveInterpMode,
    #[serde(default)]
    pub translation_keys: Vec<(f32, [f32; 3])>,
    #[serde(default)]
    pub rotation_keys: Vec<(f32, [f32; 4])>,
    #[serde(default)]
    pub scale_keys: Vec<(f32, [f32; 3])>,
    #[serde(default, skip_serializing_if = "me_anim::TimelineKeyCurves::is_empty")]
    pub key_curves: me_anim::TimelineKeyCurves,
}

impl From<&TimelinePlayer> for SerializedTimelinePlayer {
    fn from(player: &TimelinePlayer) -> Self {
        Self {
            duration: player.duration,
            looping: player.looping,
            curve_mode: player.curve_mode,
            translation_keys: player.translation_keys.iter().map(|(time, value)| (*time, value.to_array())).collect(),
            rotation_keys: player.rotation_keys.iter().map(|(time, value)| (*time, value.to_array())).collect(),
            scale_keys: player.scale_keys.iter().map(|(time, value)| (*time, value.to_array())).collect(),
            key_curves: player.key_curves.clone(),
        }
    }
}

impl SerializedTimelinePlayer {
    pub(crate) fn validate_key_curves(&self) -> Result<(), String> {
        self.key_curves.validate(&self.translation_keys, &self.scale_keys)
    }

    /// Opening an editable scene always starts with a stopped preview.
    pub fn resolve(&self) -> TimelinePlayer {
        TimelinePlayer {
            duration: self.duration,
            looping: self.looping,
            curve_mode: self.curve_mode,
            translation_keys: self.translation_keys.iter().map(|&(time, value)| (time, Vec3::from_array(value))).collect(),
            rotation_keys: self.rotation_keys.iter().map(|&(time, value)| (time, Quat::from_array(value))).collect(),
            scale_keys: self.scale_keys.iter().map(|&(time, value)| (time, Vec3::from_array(value))).collect(),
            key_curves: self.key_curves.clone(),
            time: 0.0,
            playing: false,
        }
    }
}

pub(crate) fn validate_timeline_curves(records: &[super::EntityRecord]) -> Result<(), super::SceneFormatError> {
    for record in records {
        if let Some(timeline) = &record.timeline_player {
            timeline.validate_key_curves().map_err(|reason| super::SceneFormatError::InvalidTimelineCurves { entity: record.stable_id, reason })?;
        }
    }
    Ok(())
}

/// Match editor Play on standalone hosts. Do not restart existing timelines on additive loads.
pub fn start_scene_timelines(world: &mut World) {
    for mut timeline in world.query::<&mut TimelinePlayer>().iter_mut(world) {
        timeline.playing = true;
    }
    for mut director in world.query::<&mut crate::TimelineDirector>().iter_mut(world) {
        if director.play_on_awake {
            director.playing = true;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedAnimatorController {
    pub controller_name: String,
    pub entry_pos: [f32; 2],
    pub any_state_pos: [f32; 2],
    pub exit_pos: [f32; 2],
    pub default_state: String,
    pub states: Vec<AnimatorStateNode>,
    pub transitions: Vec<AnimatorTransition>,
    pub parameters: Vec<AnimatorParam>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_state_machine_2d: Option<SubStateMachine2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_layer_2d: Option<OverrideLayer2D>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers_3d: Vec<AnimatorLayer3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_state_machine_3d: Option<SubStateMachine3D>,
}

fn initial_parameters(source: &[AnimatorParam]) -> Vec<AnimatorParam> {
    let mut params = source.to_vec();
    for param in &mut params {
        if let AnimatorParamValue::Trigger(fired) = &mut param.value {
            *fired = false;
        }
    }
    params
}

impl From<&AnimatorController> for SerializedAnimatorController {
    fn from(graph: &AnimatorController) -> Self {
        Self {
            controller_name: graph.controller_name.clone(),
            entry_pos: graph.entry_pos,
            any_state_pos: graph.any_state_pos,
            exit_pos: graph.exit_pos,
            default_state: graph.default_state.clone(),
            states: graph.states.clone(),
            transitions: graph.transitions.clone(),
            parameters: initial_parameters(&graph.parameters),
            sub_state_machine_2d: graph.sub_state_machine_2d.clone(),
            override_layer_2d: graph.override_layer_2d.clone(),
            layers_3d: graph.layers_3d.clone(),
            sub_state_machine_3d: graph.sub_state_machine_3d.clone(),
        }
    }
}

impl SerializedAnimatorController {
    pub(crate) fn validate_motion_3d(&self) -> Result<(), String> {
        Self::validate_graph(&self.states, &self.parameters, self.sub_state_machine_2d.is_some(), self.override_layer_2d.as_ref(), &self.layers_3d, self.sub_state_machine_3d.as_ref())
    }

    pub(crate) fn validate_live_motion_3d(graph: &AnimatorController) -> Result<(), String> {
        Self::validate_graph(&graph.states, &graph.parameters, graph.sub_state_machine_2d.is_some(), graph.override_layer_2d.as_ref(), &graph.layers_3d, graph.sub_state_machine_3d.as_ref())
    }

    fn validate_graph(states: &[AnimatorStateNode], parameters: &[AnimatorParam], subgraph: bool, layer: Option<&OverrideLayer2D>, layers_3d: &[AnimatorLayer3D], sub_state_machine_3d: Option<&SubStateMachine3D>) -> Result<(), String> {
        for state in states { state.validate_cartesian_motion(parameters)?; }
        if layer.is_some_and(|layer| layer.states.iter().any(|state| state.blend_tree_2d_cartesian.is_some())) {
            return Err("A 2D override layer only supports clips and empty motions".into());
        }
        if layer.is_some_and(|layer| layer.states.iter().any(AnimatorStateNode::has_motion_3d)) {
            return Err("3D motion cannot be used in a 2D override layer".into());
        }
        if let Some(ssm) = sub_state_machine_3d {
            if layer.is_some() || subgraph {
                return Err("3D sub-state machine cannot use 2D subgraphs or override layers".into());
            }
            if let Some(state) = states.iter().find(|s| s.has_motion_2d()) {
                return Err(format!("Base state {:?}: 3D sub-state machine cannot share a controller with 2D clips", state.name));
            }
            ssm.validate(states, parameters)?;
        }
        if !layers_3d.is_empty() {
            if layer.is_some() || subgraph {
                return Err("3D animator layers cannot use 2D subgraphs or override layers".into());
            }
            if let Some(state) = states.iter().find(|s| s.has_motion_2d()) {
                return Err(format!("Base state {:?}: 3D animator layers cannot share a controller with 2D clips", state.name));
            }
            let mut names = std::collections::BTreeSet::new();
            for (index, layer_3d) in layers_3d.iter().enumerate() {
                layer_3d.validate(parameters).map_err(|err| format!("layers_3d[{index}].{err}"))?;
                if !names.insert(layer_3d.name.as_str()) {
                    return Err(format!("layers_3d[{index}].name {:?}: duplicate layer name", layer_3d.name));
                }
            }
        }
        for state in states.iter().filter(|state| state.has_motion_3d()) {
            if layer.is_some() || subgraph {
                return Err("3D motion cannot use 2D subgraphs or override layers".into());
            }
            state.validate_motion_3d(parameters).map_err(|error| format!("State '{}': {error}", state.name))?;
        }
        Ok(())
    }

    pub fn resolve(&self) -> AnimatorController {
        AnimatorController {
            controller_name: self.controller_name.clone(),
            entry_pos: self.entry_pos,
            any_state_pos: self.any_state_pos,
            exit_pos: self.exit_pos,
            default_state: self.default_state.clone(),
            states: self.states.clone(),
            transitions: self.transitions.clone(),
            parameters: initial_parameters(&self.parameters),
            sub_state_machine_2d: self.sub_state_machine_2d.clone(),
            override_layer_2d: self.override_layer_2d.clone(),
            layers_3d: self.layers_3d.clone(),
            sub_state_machine_3d: self.sub_state_machine_3d.clone(),
            current_state: self.default_state.clone(),
            state_time: 0.0,
            precise_state_time: 0.0,
            normalized_time: 0.0,
            active_transition: None,
            base_y: None,
            last_bob_y: 0.0,
        }
    }
}

pub(super) fn validate_motions(records: &[super::EntityRecord]) -> Result<(), super::SceneFormatError> {
    for record in records {
        if let Some(controller) = &record.animator_controller {
            controller.validate_motion_3d().map_err(|reason| super::SceneFormatError::InvalidAnimatorMotion { entity: record.stable_id, reason })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
