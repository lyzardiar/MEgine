//! Inline Animator Controller stored through MSCENE98.

use crate::format::SerializedAnimatorController;
use me_anim::controller::{AnimatorParam, AnimatorStateNode, AnimatorTransition, OverrideLayer2D, SubStateMachine2D, legacy::{AnimatorStateNodeV98, OverrideLayer2DV98}};
use rkyv::{Archive, Deserialize};

/// Inline Animator Controller stored in MSCENE99 and MSCEN100 archives.
#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(in crate::format) struct SerializedAnimatorControllerV99 {
    controller_name: String,
    entry_pos: [f32; 2],
    any_state_pos: [f32; 2],
    exit_pos: [f32; 2],
    default_state: String,
    states: Vec<AnimatorStateNode>,
    transitions: Vec<AnimatorTransition>,
    parameters: Vec<AnimatorParam>,
    sub_state_machine_2d: Option<SubStateMachine2D>,
    override_layer_2d: Option<OverrideLayer2D>,
}

impl From<SerializedAnimatorControllerV99> for SerializedAnimatorController {
    fn from(graph: SerializedAnimatorControllerV99) -> Self {
        Self { controller_name: graph.controller_name, entry_pos: graph.entry_pos, any_state_pos: graph.any_state_pos, exit_pos: graph.exit_pos,
            default_state: graph.default_state, states: graph.states, transitions: graph.transitions,
            parameters: graph.parameters, sub_state_machine_2d: graph.sub_state_machine_2d, override_layer_2d: graph.override_layer_2d,
            layers_3d: Vec::new() }
    }
}

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(in crate::format) struct SerializedAnimatorControllerV98 {
    controller_name: String,
    entry_pos: [f32; 2],
    any_state_pos: [f32; 2],
    exit_pos: [f32; 2],
    default_state: String,
    states: Vec<AnimatorStateNodeV98>,
    transitions: Vec<AnimatorTransition>,
    parameters: Vec<AnimatorParam>,
    sub_state_machine_2d: Option<SubStateMachine2D>,
    override_layer_2d: Option<OverrideLayer2DV98>,
}

impl From<SerializedAnimatorControllerV98> for SerializedAnimatorController {
    fn from(graph: SerializedAnimatorControllerV98) -> Self {
        Self { controller_name: graph.controller_name, entry_pos: graph.entry_pos, any_state_pos: graph.any_state_pos, exit_pos: graph.exit_pos,
            default_state: graph.default_state, states: graph.states.into_iter().map(Into::into).collect(), transitions: graph.transitions,
            parameters: graph.parameters, sub_state_machine_2d: graph.sub_state_machine_2d, override_layer_2d: graph.override_layer_2d.map(Into::into),
            layers_3d: Vec::new() }
    }
}

#[cfg(test)]
impl TryFrom<SerializedAnimatorController> for SerializedAnimatorControllerV98 {
    type Error = String;

    fn try_from(graph: SerializedAnimatorController) -> Result<Self, Self::Error> {
        Ok(Self { controller_name: graph.controller_name, entry_pos: graph.entry_pos, any_state_pos: graph.any_state_pos, exit_pos: graph.exit_pos,
            default_state: graph.default_state, states: graph.states.iter().map(TryInto::try_into).collect::<Result<_, _>>()?, transitions: graph.transitions,
            parameters: graph.parameters, sub_state_machine_2d: graph.sub_state_machine_2d,
            override_layer_2d: graph.override_layer_2d.as_ref().map(TryInto::try_into).transpose()? })
    }
}
