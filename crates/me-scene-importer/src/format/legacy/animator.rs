//! Frozen inline Animator Controller layouts.

use crate::format::SerializedAnimatorController;
use me_anim::anim2d::ClipRef;
use me_anim::controller::{AnimationEvent3D, AnimatorLayer3D, AnimatorMask3D, AnimatorParam, AnimatorStateNode, AnimatorTransition, BlendTree1D, BlendTree2DDirectional, BlendTree3D, LayerBlendMode3D, OverrideLayer2D, SubStateMachine2D, legacy::{AnimatorStateNodeV98, OverrideLayer2DV98}};
use rkyv::{Archive, Deserialize};

/// State layout shared by scenes v99–103, before Freeform Cartesian motion.
#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
struct AnimatorStateNodeV99 {
    name: String,
    motion: String,
    motion_2d: Option<ClipRef>,
    blend_tree_1d: Option<BlendTree1D>,
    blend_tree_2d_directional: Option<BlendTree2DDirectional>,
    speed: f32,
    duration: f32,
    looping: bool,
    position: [f32; 2],
    bob_amp: f32,
    spin_deg: f32,
    blend_tree_3d: Option<Box<BlendTree3D>>,
    events_3d: Vec<AnimationEvent3D>,
}

impl From<AnimatorStateNodeV99> for AnimatorStateNode {
    fn from(state: AnimatorStateNodeV99) -> Self {
        Self { name: state.name, motion: state.motion, motion_2d: state.motion_2d, blend_tree_1d: state.blend_tree_1d,
            blend_tree_2d_directional: state.blend_tree_2d_directional, blend_tree_2d_cartesian: None,
            speed: state.speed, duration: state.duration, looping: state.looping, position: state.position, bob_amp: state.bob_amp,
            spin_deg: state.spin_deg, blend_tree_3d: state.blend_tree_3d, events_3d: state.events_3d }
    }
}

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
struct OverrideLayer2DV99 {
    weight: f32,
    default_state: String,
    states: Vec<AnimatorStateNodeV99>,
    transitions: Vec<AnimatorTransition>,
}

impl From<OverrideLayer2DV99> for OverrideLayer2D {
    fn from(layer: OverrideLayer2DV99) -> Self {
        Self { weight: layer.weight, default_state: layer.default_state, states: layer.states.into_iter().map(Into::into).collect(), transitions: layer.transitions }
    }
}

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
struct AnimatorLayer3DV101 {
    name: String,
    weight: f32,
    blend_mode: LayerBlendMode3D,
    mask: Option<AnimatorMask3D>,
    default_state: String,
    states: Vec<AnimatorStateNodeV99>,
    transitions: Vec<AnimatorTransition>,
}

impl From<AnimatorLayer3DV101> for AnimatorLayer3D {
    fn from(layer: AnimatorLayer3DV101) -> Self {
        Self { name: layer.name, weight: layer.weight, blend_mode: layer.blend_mode, mask: layer.mask, default_state: layer.default_state,
            states: layer.states.into_iter().map(Into::into).collect(), transitions: layer.transitions, sub_state_machine_3d: None }
    }
}

/// 3D Animator layer layout stored in MSCEN104 through MSCEN106 archives.
#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(in crate::format) struct AnimatorLayer3DV106 {
    name: String,
    weight: f32,
    blend_mode: LayerBlendMode3D,
    mask: Option<AnimatorMask3D>,
    default_state: String,
    states: Vec<AnimatorStateNode>,
    transitions: Vec<AnimatorTransition>,
}

impl From<AnimatorLayer3DV106> for AnimatorLayer3D {
    fn from(layer: AnimatorLayer3DV106) -> Self {
        Self { name: layer.name, weight: layer.weight, blend_mode: layer.blend_mode, mask: layer.mask, default_state: layer.default_state,
            states: layer.states, transitions: layer.transitions, sub_state_machine_3d: None }
    }
}

/// Inline Animator Controller stored in MSCEN104 through MSCEN106 archives.
#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(in crate::format) struct SerializedAnimatorControllerV106 {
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
    layers_3d: Vec<AnimatorLayer3DV106>,
}

impl From<SerializedAnimatorControllerV106> for SerializedAnimatorController {
    fn from(graph: SerializedAnimatorControllerV106) -> Self {
        Self { controller_name: graph.controller_name, entry_pos: graph.entry_pos, any_state_pos: graph.any_state_pos, exit_pos: graph.exit_pos,
            default_state: graph.default_state, states: graph.states, transitions: graph.transitions, parameters: graph.parameters,
            sub_state_machine_2d: graph.sub_state_machine_2d, override_layer_2d: graph.override_layer_2d,
            layers_3d: graph.layers_3d.into_iter().map(Into::into).collect(), sub_state_machine_3d: None }
    }
}

/// Inline Animator Controller stored in MSCENE99 and MSCEN100 archives.
#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(in crate::format) struct SerializedAnimatorControllerV99 {
    controller_name: String,
    entry_pos: [f32; 2],
    any_state_pos: [f32; 2],
    exit_pos: [f32; 2],
    default_state: String,
    states: Vec<AnimatorStateNodeV99>,
    transitions: Vec<AnimatorTransition>,
    parameters: Vec<AnimatorParam>,
    sub_state_machine_2d: Option<SubStateMachine2D>,
    override_layer_2d: Option<OverrideLayer2DV99>,
}

impl From<SerializedAnimatorControllerV99> for SerializedAnimatorController {
    fn from(graph: SerializedAnimatorControllerV99) -> Self {
        Self { controller_name: graph.controller_name, entry_pos: graph.entry_pos, any_state_pos: graph.any_state_pos, exit_pos: graph.exit_pos,
            default_state: graph.default_state, states: graph.states.into_iter().map(Into::into).collect(), transitions: graph.transitions,
            parameters: graph.parameters, sub_state_machine_2d: graph.sub_state_machine_2d, override_layer_2d: graph.override_layer_2d.map(Into::into),
            layers_3d: Vec::new(), sub_state_machine_3d: None }
    }
}

/// Inline Animator Controller stored in MSCEN101 through MSCEN103 archives.
#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(in crate::format) struct SerializedAnimatorControllerV101 {
    controller_name: String,
    entry_pos: [f32; 2],
    any_state_pos: [f32; 2],
    exit_pos: [f32; 2],
    default_state: String,
    states: Vec<AnimatorStateNodeV99>,
    transitions: Vec<AnimatorTransition>,
    parameters: Vec<AnimatorParam>,
    sub_state_machine_2d: Option<SubStateMachine2D>,
    override_layer_2d: Option<OverrideLayer2DV99>,
    layers_3d: Vec<AnimatorLayer3DV101>,
}

impl From<SerializedAnimatorControllerV101> for SerializedAnimatorController {
    fn from(graph: SerializedAnimatorControllerV101) -> Self {
        Self { controller_name: graph.controller_name, entry_pos: graph.entry_pos, any_state_pos: graph.any_state_pos, exit_pos: graph.exit_pos,
            default_state: graph.default_state, states: graph.states.into_iter().map(Into::into).collect(), transitions: graph.transitions,
            parameters: graph.parameters, sub_state_machine_2d: graph.sub_state_machine_2d, override_layer_2d: graph.override_layer_2d.map(Into::into),
            layers_3d: graph.layers_3d.into_iter().map(Into::into).collect(), sub_state_machine_3d: None }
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
            layers_3d: Vec::new(), sub_state_machine_3d: None }
    }
}

#[cfg(test)]
impl TryFrom<SerializedAnimatorController> for SerializedAnimatorControllerV98 {
    type Error = String;

    fn try_from(graph: SerializedAnimatorController) -> Result<Self, Self::Error> {
        if graph.sub_state_machine_3d.is_some() { return Err("sub_state_machine_3d cannot be saved to scenes through v106".into()); }
        if !graph.layers_3d.is_empty() { return Err("layers_3d cannot be saved to scenes through v98".into()); }
        Ok(Self { controller_name: graph.controller_name, entry_pos: graph.entry_pos, any_state_pos: graph.any_state_pos, exit_pos: graph.exit_pos,
            default_state: graph.default_state, states: graph.states.iter().map(TryInto::try_into).collect::<Result<_, _>>()?, transitions: graph.transitions,
            parameters: graph.parameters, sub_state_machine_2d: graph.sub_state_machine_2d,
            override_layer_2d: graph.override_layer_2d.as_ref().map(TryInto::try_into).transpose()? })
    }
}

#[cfg(test)]
impl TryFrom<AnimatorStateNode> for AnimatorStateNodeV99 {
    type Error = String;

    fn try_from(state: AnimatorStateNode) -> Result<Self, Self::Error> {
        if state.blend_tree_2d_cartesian.is_some() {
            return Err(format!("state {:?} uses Freeform Cartesian motion, which requires scene v104 or later", state.name));
        }
        Ok(Self { name: state.name, motion: state.motion, motion_2d: state.motion_2d, blend_tree_1d: state.blend_tree_1d,
            blend_tree_2d_directional: state.blend_tree_2d_directional, speed: state.speed, duration: state.duration,
            looping: state.looping, position: state.position, bob_amp: state.bob_amp, spin_deg: state.spin_deg,
            blend_tree_3d: state.blend_tree_3d, events_3d: state.events_3d })
    }
}

#[cfg(test)]
impl TryFrom<OverrideLayer2D> for OverrideLayer2DV99 {
    type Error = String;

    fn try_from(layer: OverrideLayer2D) -> Result<Self, Self::Error> {
        Ok(Self { weight: layer.weight, default_state: layer.default_state,
            states: layer.states.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?, transitions: layer.transitions })
    }
}

#[cfg(test)]
impl TryFrom<AnimatorLayer3D> for AnimatorLayer3DV101 {
    type Error = String;

    fn try_from(layer: AnimatorLayer3D) -> Result<Self, Self::Error> {
        if layer.sub_state_machine_3d.is_some() { return Err("sub_state_machine_3d cannot be saved to scenes through v106".into()); }
        Ok(Self { name: layer.name, weight: layer.weight, blend_mode: layer.blend_mode, mask: layer.mask, default_state: layer.default_state,
            states: layer.states.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?, transitions: layer.transitions })
    }
}

#[cfg(test)]
impl TryFrom<AnimatorLayer3D> for AnimatorLayer3DV106 {
    type Error = String;

    fn try_from(layer: AnimatorLayer3D) -> Result<Self, Self::Error> {
        if layer.sub_state_machine_3d.is_some() { return Err("sub_state_machine_3d cannot be saved to scenes through v106".into()); }
        Ok(Self { name: layer.name, weight: layer.weight, blend_mode: layer.blend_mode, mask: layer.mask, default_state: layer.default_state,
            states: layer.states, transitions: layer.transitions })
    }
}

#[cfg(test)]
impl TryFrom<SerializedAnimatorController> for SerializedAnimatorControllerV99 {
    type Error = String;

    fn try_from(graph: SerializedAnimatorController) -> Result<Self, Self::Error> {
        if graph.sub_state_machine_3d.is_some() { return Err("sub_state_machine_3d cannot be saved to scenes through v106".into()); }
        if !graph.layers_3d.is_empty() { return Err("layers_3d cannot be saved to scenes through v100".into()); }
        Ok(Self { controller_name: graph.controller_name, entry_pos: graph.entry_pos, any_state_pos: graph.any_state_pos, exit_pos: graph.exit_pos,
            default_state: graph.default_state, states: graph.states.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?,
            transitions: graph.transitions, parameters: graph.parameters, sub_state_machine_2d: graph.sub_state_machine_2d,
            override_layer_2d: graph.override_layer_2d.map(TryInto::try_into).transpose()? })
    }
}

#[cfg(test)]
impl TryFrom<SerializedAnimatorController> for SerializedAnimatorControllerV101 {
    type Error = String;

    fn try_from(graph: SerializedAnimatorController) -> Result<Self, Self::Error> {
        if graph.sub_state_machine_3d.is_some() { return Err("sub_state_machine_3d cannot be saved to scenes through v106".into()); }
        Ok(Self { controller_name: graph.controller_name, entry_pos: graph.entry_pos, any_state_pos: graph.any_state_pos, exit_pos: graph.exit_pos,
            default_state: graph.default_state, states: graph.states.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?,
            transitions: graph.transitions, parameters: graph.parameters, sub_state_machine_2d: graph.sub_state_machine_2d,
            override_layer_2d: graph.override_layer_2d.map(TryInto::try_into).transpose()?,
            layers_3d: graph.layers_3d.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()? })
    }
}

#[cfg(test)]
impl TryFrom<SerializedAnimatorController> for SerializedAnimatorControllerV106 {
    type Error = String;

    fn try_from(graph: SerializedAnimatorController) -> Result<Self, Self::Error> {
        if graph.sub_state_machine_3d.is_some() { return Err("sub_state_machine_3d cannot be saved to scenes through v106".into()); }
        Ok(Self { controller_name: graph.controller_name, entry_pos: graph.entry_pos, any_state_pos: graph.any_state_pos, exit_pos: graph.exit_pos,
            default_state: graph.default_state, states: graph.states, transitions: graph.transitions, parameters: graph.parameters,
            sub_state_machine_2d: graph.sub_state_machine_2d, override_layer_2d: graph.override_layer_2d,
            layers_3d: graph.layers_3d.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()? })
    }
}
