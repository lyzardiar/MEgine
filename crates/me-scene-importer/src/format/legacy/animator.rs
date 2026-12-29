//! Inline Animator Controller stored through MSCENE98.

use crate::format::SerializedAnimatorController;
use me_anim::controller::{AnimatorParam, AnimatorTransition, SubStateMachine2D, legacy::{AnimatorStateNodeV98, OverrideLayer2DV98}};
use rkyv::{Archive, Deserialize};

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
            parameters: graph.parameters, sub_state_machine_2d: graph.sub_state_machine_2d, override_layer_2d: graph.override_layer_2d.map(Into::into) }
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
