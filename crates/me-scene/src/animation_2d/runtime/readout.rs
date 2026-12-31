use me_anim::{anim2d::AnimatorBlendFrame2D, controller::AnimatorParamValue};
use me_base::AssetGuid;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimatorFixedFrame2D {
    pub state: String,
    pub leaf_id: Option<u64>,
    pub group_id: Option<u64>,
    pub raw_tick: Option<f64>,
    pub state_time: f64,
    pub normalized_time: f32,
    pub trees: Vec<BlendTreeFrame2D>,
    pub transition: AnimatorTransitionFrame2D,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnimatorOverrideFrame2D {
    pub step: u64,
    pub weight: f32,
    pub frame: AnimatorFixedFrame2D,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnimatorTransitionFrame2D {
    pub active: Option<AnimatorBlendFrame2D>,
    pub interrupted: Option<AnimatorBlendFrame2D>,
    pub started: Option<usize>,
    pub completed: Option<usize>,
}

impl AnimatorTransitionFrame2D {
    /// An edge completing this step has full target weight, including hard cuts.
    pub fn weight(&self) -> Option<f64> {
        self.completed.map(|_| 1.0).or_else(|| self.active.map(|blend| blend.weight))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlendTreeRole2D { Source, Target }

#[derive(Clone, Debug, PartialEq)]
pub struct BlendTreeFrame2D {
    pub role: BlendTreeRole2D,
    pub state: String,
    pub state_time: f64,
    pub parameter: String,
    /// An invalid Float input is preserved here for trace tools to encode explicitly.
    pub parameter_input: Option<AnimatorParamValue>,
    pub parameter_effective: f32,
    pub children: Vec<BlendTreeChildFrame2D>,
    /// XY inputs for directional and freeform Cartesian trees.
    pub directional: Option<DirectionalParameters2D>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DirectionalParameters2D {
    pub names: [String; 2],
    pub input: [Option<AnimatorParamValue>; 2],
    pub effective: [f32; 2],
    pub fallback: [bool; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct BlendTreeChildFrame2D {
    pub index: usize,
    pub threshold: f32,
    pub direction: Option<[f32; 2]>,
    pub clip: AssetGuid,
    pub raw_tick: f64,
    pub local_tick: f64,
    pub weight: f64,
    pub dominant: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlendTreeFault2D { InvalidTree, InvalidRuntimeParameter, InvalidSubStateMachine, InvalidOverrideLayer, InvalidOverrideWeight }

#[derive(Clone, Debug, PartialEq)]
pub struct BlendTreeDiagnostic2D {
    pub player: bevy_ecs::entity::Entity,
    pub controller: AssetGuid,
    pub state: String,
    pub kind: BlendTreeFault2D,
    pub detail: String,
}
