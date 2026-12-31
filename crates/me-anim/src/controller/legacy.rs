//! Frozen state and controller layouts for existing scene and MEBIN01 archives.

use super::{AnimatorController, AnimatorParam, AnimatorStateNode, AnimatorTransition, BlendTree1D, BlendTree2DDirectional, OverrideLayer2D, SubStateMachine2D};
use crate::anim2d::ClipRef;
use me_base::MEBIN_MAGIC;
use rkyv::{Archive, Deserialize, Serialize, rancor::Error};

/// State archived by MEBIN01 controllers and scenes through MSCENE98.
#[derive(Archive, Deserialize, Serialize)]
pub struct AnimatorStateNodeV98 {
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
}

impl From<AnimatorStateNodeV98> for AnimatorStateNode {
    fn from(state: AnimatorStateNodeV98) -> Self {
        Self { name: state.name, motion: state.motion, motion_2d: state.motion_2d, blend_tree_1d: state.blend_tree_1d,
            blend_tree_2d_directional: state.blend_tree_2d_directional, speed: state.speed, duration: state.duration,
            looping: state.looping, position: state.position, bob_amp: state.bob_amp, spin_deg: state.spin_deg,
            blend_tree_3d: None, events_3d: Vec::new() }
    }
}

impl TryFrom<&AnimatorStateNode> for AnimatorStateNodeV98 {
    type Error = String;

    fn try_from(state: &AnimatorStateNode) -> Result<Self, Self::Error> {
        if state.blend_tree_3d.is_some() || !state.events_3d.is_empty() {
            return Err(format!("state {:?} has 3D motion or events and cannot be saved to a MEBIN01 2D controller", state.name));
        }
        Ok(Self { name: state.name.clone(), motion: state.motion.clone(), motion_2d: state.motion_2d.clone(), blend_tree_1d: state.blend_tree_1d.clone(),
            blend_tree_2d_directional: state.blend_tree_2d_directional.clone(), speed: state.speed, duration: state.duration,
            looping: state.looping, position: state.position, bob_amp: state.bob_amp, spin_deg: state.spin_deg })
    }
}

/// Override layer archived by MEBIN01 controllers and scenes through MSCENE98.
#[derive(Archive, Deserialize, Serialize)]
pub struct OverrideLayer2DV98 {
    weight: f32,
    default_state: String,
    states: Vec<AnimatorStateNodeV98>,
    transitions: Vec<AnimatorTransition>,
}

impl From<OverrideLayer2DV98> for OverrideLayer2D {
    fn from(layer: OverrideLayer2DV98) -> Self {
        Self { weight: layer.weight, default_state: layer.default_state, states: layer.states.into_iter().map(Into::into).collect(), transitions: layer.transitions }
    }
}

impl TryFrom<&OverrideLayer2D> for OverrideLayer2DV98 {
    type Error = String;

    fn try_from(layer: &OverrideLayer2D) -> Result<Self, Self::Error> {
        Ok(Self { weight: layer.weight, default_state: layer.default_state.clone(), states: layer.states.iter().map(TryInto::try_into).collect::<Result<_, _>>()?,
            transitions: layer.transitions.clone() })
    }
}

#[derive(Archive, Deserialize, Serialize)]
struct AnimatorControllerV98 {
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
    current_state: String,
    state_time: f32,
    normalized_time: f32,
    active_transition: Option<(usize, f32)>,
}

/// Serialize a standalone 2D controller using the existing MEBIN01 layout.
pub fn encode_controller_bin(controller: &AnimatorController) -> Result<Vec<u8>, String> {
    if !controller.layers_3d.is_empty() {
        return Err("layers_3d cannot be saved to a MEBIN01 2D controller".into());
    }
    let frozen = AnimatorControllerV98 {
        controller_name: controller.controller_name.clone(), entry_pos: controller.entry_pos, any_state_pos: controller.any_state_pos,
        exit_pos: controller.exit_pos, default_state: controller.default_state.clone(), states: controller.states.iter().map(TryInto::try_into).collect::<Result<_, _>>()?,
        transitions: controller.transitions.clone(), parameters: controller.parameters.clone(), sub_state_machine_2d: controller.sub_state_machine_2d.clone(),
        override_layer_2d: controller.override_layer_2d.as_ref().map(OverrideLayer2DV98::try_from).transpose().map_err(|error| format!("override_layer_2d: {error}"))?,
        current_state: controller.current_state.clone(), state_time: controller.state_time, normalized_time: controller.normalized_time,
        active_transition: controller.active_transition,
    };
    let payload = rkyv::to_bytes::<Error>(&frozen).map_err(|error| error.to_string())?;
    Ok([MEBIN_MAGIC.as_slice(), payload.as_slice()].concat())
}

/// Validate and decode a standalone MEBIN01 controller.
pub fn decode_controller_bin(bytes: &[u8]) -> Result<AnimatorController, String> {
    let payload = bytes.strip_prefix(MEBIN_MAGIC).ok_or("missing MEBIN01 header for 2D controller")?;
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    let payload = if payload.as_ptr().align_offset(16) == 0 { payload } else {
        aligned.extend_from_slice(payload);
        aligned.as_slice()
    };
    let frozen = rkyv::from_bytes::<AnimatorControllerV98, Error>(payload).map_err(|error| error.to_string())?;
    Ok(AnimatorController {
        controller_name: frozen.controller_name, entry_pos: frozen.entry_pos, any_state_pos: frozen.any_state_pos, exit_pos: frozen.exit_pos,
        default_state: frozen.default_state, states: frozen.states.into_iter().map(Into::into).collect(), transitions: frozen.transitions,
        parameters: frozen.parameters, sub_state_machine_2d: frozen.sub_state_machine_2d, override_layer_2d: frozen.override_layer_2d.map(Into::into),
        layers_3d: Vec::new(),
        current_state: frozen.current_state, state_time: frozen.state_time, normalized_time: frozen.normalized_time, active_transition: frozen.active_transition,
        base_y: None, last_bob_y: 0.0, precise_state_time: 0.0,
    })
}
