//! Unity-equivalent `AnimatorController` state-machine graph component:
//! - Parameters (`Float`, `Int`, `Bool`, `Trigger`)
//! - Positioned Graph States (`Entry`, `Any State`, `Exit`, `Default` orange state, custom states)
//! - Conditional & Exit-Time Transitions with real-time crossfade progress & locomotion evaluation.

use crate::anim2d::{ClipRef, TransitionBlend2D};
use me_base::Quat;
use me_ecs::{bevy_ecs, Component, LocalTransform};
use serde::{Deserialize, Serialize};

mod blend_tree_1d;
mod blend_tree_3d;
pub mod binary;
mod layers_3d;
mod override_layer_2d;
mod sub_state_machine_2d;
mod sub_state_machine_3d;
mod sub_state_machine_3d_cache;
mod sub_state_machine_3d_ops;
pub use layers_3d::{AnimatorLayer3D, AnimatorMask3D, LayerBlendMode3D, validate_layers_3d};
pub use override_layer_2d::OverrideLayer2D;
pub use sub_state_machine_2d::*;
pub use sub_state_machine_3d::*;
mod blend_tree_2d_cartesian;
mod blend_tree_2d_directional;
pub use self::{blend_tree_2d_cartesian::BlendTree2DFreeformCartesian, blend_tree_2d_directional::{BlendTree2DDirectional, BlendTreeDirection2D}};
pub use blend_tree_1d::{BlendTree1D, BlendTreeChild1D, BlendTreeError1D, BlendTreeWeights1D};
pub use blend_tree_3d::BlendTree3D;

/// One normalized state cycle, independent of the lengths of the sampled glTF clips.
pub const ANIMATION_TICKS_3D: u32 = 1000;
pub use crate::anim2d::AnimationEventMarker2D as AnimationEvent3D;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum AnimatorParamValue {
    Float(f32),
    Int(i32),
    Bool(bool),
    Trigger(bool),
}

impl AnimatorParamValue {
    pub fn kind_badge(&self) -> &'static str {
        match self {
            Self::Float(_) => "Float",
            Self::Int(_) => "Int",
            Self::Bool(_) => "Bool",
            Self::Trigger(_) => "Trig",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct AnimatorParam {
    pub name: String,
    pub value: AnimatorParamValue,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum ConditionOp {
    Greater,
    Less,
    Equals,
    IfTrue,
    IfFalse,
}

impl ConditionOp {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Greater => ">",
            Self::Less => "<",
            Self::Equals => "==",
            Self::IfTrue => "== true",
            Self::IfFalse => "== false",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct ParamCondition {
    pub param: String,
    pub op: ConditionOp,
    pub threshold: f32,
}

impl ParamCondition {
    pub fn summary(&self) -> String {
        match self.op {
            ConditionOp::IfTrue | ConditionOp::IfFalse => format!("{} {}", self.param, self.op.symbol()),
            _ => format!("{} {} {}", self.param, self.op.symbol(), self.threshold),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct AnimatorStateNode {
    pub name: String,
    pub motion: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_2d: Option<ClipRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend_tree_1d: Option<BlendTree1D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend_tree_2d_directional: Option<BlendTree2DDirectional>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend_tree_2d_cartesian: Option<BlendTree2DFreeformCartesian>,
    pub speed: f32,
    pub duration: f32,
    pub looping: bool,
    pub position: [f32; 2],
    pub bob_amp: f32,
    pub spin_deg: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend_tree_3d: Option<Box<BlendTree3D>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events_3d: Vec<AnimationEvent3D>,
}

impl AnimatorStateNode {
    pub fn empty(name: String, position: [f32; 2]) -> Self {
        Self { name, motion: String::new(), motion_2d: None, blend_tree_1d: None, blend_tree_2d_directional: None, blend_tree_2d_cartesian: None,
            speed: 1.0, duration: 1.0, looping: true, position, bob_amp: 0.0, spin_deg: 0.0, blend_tree_3d: None, events_3d: Vec::new() }
    }

    pub fn has_motion_3d(&self) -> bool { self.blend_tree_3d.is_some() || !self.events_3d.is_empty() }

    pub fn validate_motion_3d(&self, parameters: &[AnimatorParam]) -> Result<(), String> {
        if !self.has_motion_3d() { return Ok(()); }
        if self.has_motion_2d() {
            return Err("3D motion cannot share a state with 2D clips".into());
        }
        if let Some(tree) = &self.blend_tree_3d {
            if !self.duration.is_finite() || self.duration <= 0.0 { return Err("3D blend duration must be finite and positive".into()); }
            tree.validate(parameters)?;
        }
        if self.events_3d.len() > crate::anim2d::MAX_CLIP_EVENTS_2D { return Err("Too many 3D animation events".into()); }
        for (i, marker) in self.events_3d.iter().enumerate() {
            if marker.slot != 0 { return Err(format!("events_3d[{i}] must target the animator (slot 0)")); }
            if i != 0 && marker.tick < self.events_3d[i - 1].tick { return Err(format!("events_3d[{i}] is out of order")); }
            marker.validate(ANIMATION_TICKS_3D).map_err(|error| format!("events_3d[{i}]: {error:?}"))?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct AnimatorTransition {
    pub from_state: String,
    pub to_state: String,
    pub duration: f32,
    #[serde(default, skip_serializing_if = "TransitionBlend2D::is_default_hard_cut")]
    pub blend_2d: TransitionBlend2D,
    pub has_exit_time: bool,
    pub exit_time: f32,
    pub condition: Option<ParamCondition>,
}

/// Complete Unity Animator Controller graph component.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct AnimatorController {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_state_machine_3d: Option<SubStateMachine3D>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers_3d: Vec<AnimatorLayer3D>,
    pub current_state: String,
    pub state_time: f32,
    pub normalized_time: f32,
    /// `(transition_index, weight_0_to_1)` for 2D blends, linear progress for 3D.
    pub active_transition: Option<(usize, f32)>,
    #[serde(skip)]
    #[rkyv(with = rkyv::with::Skip)]
    pub base_y: Option<f32>,
    /// Last height written by this graph, so external position edits release its previous baseline.
    #[serde(skip)]
    #[rkyv(with = rkyv::with::Skip)]
    pub last_bob_y: f32,
    /// Extra precision between 3D ticks. Authored and archived time remains the public f32 playhead.
    #[serde(skip)]
    #[rkyv(with = rkyv::with::Skip)]
    pub precise_state_time: f64,
}

impl Default for AnimatorController {
    fn default() -> Self {
        Self::default_locomotion()
    }
}

impl AnimatorController {
    /// An editable graph with no motion, parameters or automatic transitions.
    pub fn idle() -> Self {
        Self {
            controller_name: "Animator".into(), entry_pos: [12.0, 96.0], any_state_pos: [12.0, 224.0], exit_pos: [568.0, 224.0],
            default_state: "Idle".into(), states: vec![AnimatorStateNode::empty("Idle".into(), [158.0, 92.0])],
            transitions: Vec::new(), parameters: Vec::new(), sub_state_machine_2d: None, override_layer_2d: None,
            sub_state_machine_3d: None,
            layers_3d: Vec::new(),
            current_state: "Idle".into(), state_time: 0.0, normalized_time: 0.0, active_transition: None,
            base_y: None, last_bob_y: 0.0, precise_state_time: 0.0,
        }
    }

    pub fn reset_motion(&mut self) {
        self.base_y = None;
        self.last_bob_y = 0.0;
    }

    /// Four-state locomotion sample. Kept as the library default for existing callers.
    pub fn default_locomotion() -> Self {
        let state = |name: &str, motion: &str, speed, duration, looping, position, bob_amp, spin_deg| AnimatorStateNode {
            name: name.into(), motion: motion.into(), speed, duration, looping, position, bob_amp, spin_deg,
            ..AnimatorStateNode::empty(String::new(), [0.0; 2])
        };
        let edge = |from: &str, to: &str, duration, has_exit_time, exit_time, condition| AnimatorTransition {
            from_state: from.into(), to_state: to.into(), duration, blend_2d: TransitionBlend2D::default(),
            has_exit_time, exit_time, condition,
        };
        Self {
            controller_name: "HeroLocomotion".into(),
            entry_pos: [12.0, 96.0], any_state_pos: [12.0, 224.0], exit_pos: [568.0, 224.0],
            default_state: "Idle".into(),
            states: vec![
                state("Idle", "Clips/Idle_Breathe.anim", 1.0, 2.0, true, [158.0, 92.0], 0.04, 0.0),
                state("Walk", "Clips/Walk_Forward.anim", 1.15, 1.2, true, [364.0, 32.0], 0.12, 35.0),
                state("Run", "Clips/Run_Sprint.anim", 1.5, 0.75, true, [568.0, 92.0], 0.22, 95.0),
                state("Jump", "Clips/Jump_Arc.anim", 1.0, 0.90, false, [364.0, 222.0], 0.65, 180.0),
            ],
            transitions: vec![
                edge("Idle", "Walk", 0.20, false, 0.0, Some(ParamCondition { param: "Speed".into(), op: ConditionOp::Greater, threshold: 0.10 })),
                edge("Walk", "Idle", 0.20, false, 0.0, Some(ParamCondition { param: "Speed".into(), op: ConditionOp::Less, threshold: 0.08 })),
                edge("Walk", "Run", 0.15, false, 0.0, Some(ParamCondition { param: "IsRunning".into(), op: ConditionOp::IfTrue, threshold: 1.0 })),
                edge("Run", "Walk", 0.18, false, 0.0, Some(ParamCondition { param: "IsRunning".into(), op: ConditionOp::IfFalse, threshold: 0.0 })),
                edge("Any State", "Jump", 0.10, false, 0.0, Some(ParamCondition { param: "Jump".into(), op: ConditionOp::IfTrue, threshold: 1.0 })),
                edge("Jump", "Idle", 0.22, true, 0.92, None),
            ],
            parameters: vec![
                AnimatorParam { name: "Speed".into(), value: AnimatorParamValue::Float(0.0) },
                AnimatorParam { name: "IsRunning".into(), value: AnimatorParamValue::Bool(false) },
                AnimatorParam { name: "Jump".into(), value: AnimatorParamValue::Trigger(false) },
                AnimatorParam { name: "ComboStep".into(), value: AnimatorParamValue::Int(0) },
            ],
            sub_state_machine_2d: None, override_layer_2d: None, sub_state_machine_3d: None, layers_3d: Vec::new(),
            current_state: "Idle".into(), state_time: 0.0, normalized_time: 0.0, active_transition: None,
            base_y: None, last_bob_y: 0.0, precise_state_time: 0.0,
        }
    }

    pub fn set_float(&mut self, name: &str, v: f32) {
        self.set_parameter(name, AnimatorParamValue::Float(v));
    }

    pub fn set_int(&mut self, name: &str, v: i32) {
        self.set_parameter(name, AnimatorParamValue::Int(v));
    }

    pub fn set_bool(&mut self, name: &str, v: bool) {
        self.set_parameter(name, AnimatorParamValue::Bool(v));
    }

    pub fn fire_trigger(&mut self, name: &str) {
        self.set_parameter(name, AnimatorParamValue::Trigger(true));
    }

    pub fn reset_trigger(&mut self, name: &str) {
        self.set_parameter(name, AnimatorParamValue::Trigger(false));
    }

    /// Change the value of an existing parameter while preserving its declared type.
    /// Raw float samples reach blend-tree diagnostics. Script hosts validate numbers at the API boundary.
    pub fn set_parameter(&mut self, name: &str, value: AnimatorParamValue) {
        if let Some(param) = self.parameters.iter_mut().find(|param| param.name == name)
            && std::mem::discriminant(&param.value) == std::mem::discriminant(&value) {
            param.value = value;
        }
    }

    /// Validate a controller asset before replacing an entity graph.
    pub fn validate_asset(&self) -> Result<(), String> {
        let mut params = std::collections::HashSet::new();
        for p in &self.parameters {
            if p.name.trim().is_empty() || !params.insert(p.name.as_str()) || matches!(p.value, AnimatorParamValue::Float(v) if !v.is_finite()) {
                return Err(format!("Invalid or duplicate parameter '{}'", p.name));
            }
        }
        let mut states = std::collections::HashSet::new();
        for s in &self.states {
            if s.name.trim().is_empty() || !states.insert(s.name.as_str()) || s.duration < 0.0
                || !s.position.into_iter().chain([s.speed, s.duration, s.bob_amp, s.spin_deg]).all(f32::is_finite)
            {
                return Err(format!("Invalid or duplicate state '{}'", s.name));
            }
            if let Some(tree) = &s.blend_tree_1d { tree.validate(&self.parameters).map_err(|err| err.to_string())?; }
            if let Some(tree) = &s.blend_tree_2d_directional { tree.validate(&self.parameters)?; }
            s.validate_cartesian_motion(&self.parameters)?;
            if s.has_motion_3d() {
                if let Some(field) = self.incompatible_3d_extension() { return Err(format!("3D motion cannot use {field}")); }
                s.validate_motion_3d(&self.parameters).map_err(|error| format!("State '{}': {error}", s.name))?;
            }
        }
        if !states.contains(self.default_state.as_str()) && !(states.is_empty() && self.default_state.is_empty())
            || !self.current_state.is_empty() && !states.contains(self.current_state.as_str())
        {
            return Err("Missing default or current Animator state".into());
        }
        let max_transitions = self.sub_state_machine_3d.as_ref().map_or(self.transitions.len(), |g| g.edges.len());
        if !self.entry_pos.into_iter().chain(self.any_state_pos).chain(self.exit_pos).chain([self.state_time, self.normalized_time]).all(f32::is_finite)
            || self.active_transition.is_some_and(|(i, p)| i >= max_transitions || !(0.0..=1.0).contains(&p))
        {
            return Err("Invalid Animator position, time or active transition".into());
        }
        for (i, t) in self.transitions.iter().enumerate() {
            if t.from_state != "Any State" && !states.contains(t.from_state.as_str()) || !states.contains(t.to_state.as_str())
                || !t.duration.is_finite() || t.duration < 0.0 || !t.exit_time.is_finite() || t.exit_time < 0.0
                || t.condition.as_ref().is_some_and(|c| !c.threshold.is_finite() || !sub_state_machine_2d::valid_condition(&self.parameters, c))
            {
                return Err(format!("Invalid transition #{i} ({} -> {})", t.from_state, t.to_state));
            }
        }
        if let Some(graph) = &self.sub_state_machine_2d { graph.validate(self)?; }
        if let Some(graph) = &self.sub_state_machine_3d {
            if let Some(field) = self.incompatible_3d_extension() {
                return Err(format!("sub_state_machine_3d cannot be used with {field}"));
            }
            if self.states.iter().any(AnimatorStateNode::has_motion_2d) {
                return Err("sub_state_machine_3d cannot be used with 2D clips".into());
            }
            graph.validate(&self.states, &self.parameters)?;
        }
        if let Some(layer) = &self.override_layer_2d {
            OverrideLayer2D::validate_weight(layer.weight)?;
            layer.validate_graph(&self.parameters)?;
        }
        layers_3d::validate_layers_3d(self, &self.layers_3d)?;
        Ok(())
    }

    pub fn incompatible_3d_extension(&self) -> Option<&'static str> {
        if self.override_layer_2d.is_some() { return Some("override_layer_2d"); }
        self.sub_state_machine_2d.as_ref().map(|_| "sub_state_machine_2d")
    }

    pub fn evaluate_transitions(&mut self) -> Option<(String, f32)> {
        if self.incompatible_3d_extension().is_some() { return None; }
        let phase = f64::from(self.normalized_time);
        self.evaluate_at(phase, phase)
    }

    fn evaluate_at(&mut self, phase: f64, elapsed: f64) -> Option<(String, f32)> {
        let (idx, next, dur) = if let Some(ssm) = &self.sub_state_machine_3d {
            let matched = ssm.with_resolved_cached(&self.states, &self.parameters, |cache| {
                if !cache.resolved.issues.is_empty() { return None; }
                ssm.match_edge(&cache.resolved, &self.states, &self.current_state, &self.parameters, |threshold| {
                    let time = if threshold > 1.0 { elapsed } else { phase };
                    !threshold.is_finite() || time < f64::from(threshold)
                })
            });
            let (edge_idx, target_idx, dur, trigger_idx) = matched?;
            if let Some(ti) = trigger_idx { self.parameters[ti].value = AnimatorParamValue::Trigger(false); }
            (edge_idx, self.states[target_idx].name.clone(), dur)
        } else {
            let idx = self.take_matching_transition(phase, elapsed)?;
            (idx, self.transitions[idx].to_state.clone(), self.transitions[idx].duration)
        };
        self.current_state.clone_from(&next);
        self.state_time = 0.0;
        self.precise_state_time = 0.0;
        self.normalized_time = 0.0;
        self.active_transition = (dur.is_finite() && dur > 1e-4).then_some((idx, 0.0));
        Some((next, dur))
    }

    /// A one-cycle exit repeats. Longer exits use the accumulated playback time, including completed loops.
    pub(crate) fn take_matching_transition(&mut self, phase: f64, elapsed: f64) -> Option<usize> {
        self.take_matching_transition_with(|threshold| {
            let time = if threshold > 1.0 { elapsed } else { phase };
            !threshold.is_finite() || time < f64::from(threshold)
        })
    }

    pub(crate) fn take_matching_transition_with(&mut self, exit_pending: impl Fn(f32) -> bool) -> Option<usize> {
        self.take_matching_transition_where(exit_pending, |_, tr, cur| tr.from_state == cur || (tr.from_state == "Any State" && tr.to_state != cur))
    }

    pub(crate) fn state_index_cached(&self, cached: Option<usize>) -> Option<usize> {
        if let Some(idx) = cached && self.states.get(idx).is_some_and(|s| s.name == self.current_state) {
            return Some(idx);
        }
        self.states.iter().position(|s| s.name == self.current_state)
    }

    pub(crate) fn take_matching_transition_where(&mut self, exit_pending: impl Fn(f32) -> bool, source_matches: impl Fn(usize, &AnimatorTransition, &str) -> bool) -> Option<usize> {
        let (fired_idx, consume_trigger_idx) = match_transition_where(&self.current_state, &self.transitions, &self.parameters, exit_pending, source_matches)?;
        if let Some(idx) = consume_trigger_idx {
            self.parameters[idx].value = AnimatorParamValue::Trigger(false);
        }
        Some(fired_idx)
    }

    pub fn advance(&mut self, dt: f32, tr: Option<&mut LocalTransform>) -> Option<(String, f32)> {
        if self.incompatible_3d_extension().is_some() || !dt.is_finite() || dt < 0.0 { return None; }
        if self.current_state.is_empty() || !self.states.iter().any(|s| s.name == self.current_state) {
            let entry = self.sub_state_machine_3d.as_ref().and_then(|ssm| {
                ssm.with_resolved_cached(&self.states, &self.parameters, |cache| {
                    cache.resolved.issues.is_empty().then_some(cache.resolved.entry).flatten()
                })
            });
            if let Some(idx) = entry {
                self.current_state.clone_from(&self.states[idx].name);
            } else if self.current_state.is_empty() {
                self.current_state = self.default_state.clone();
            }
        }
        let (spd, dur, looping, bob, spin) = self
            .states
            .iter()
            .find(|s| s.name == self.current_state)
            .map(|s| {
                let spd = if s.speed.is_finite() { s.speed } else { 0.0 };
                let dur = if s.duration.is_finite() { s.duration.max(0.1) } else { 1.0 };
                let bob = if s.bob_amp.is_finite() { s.bob_amp } else { 0.0 };
                let spin = if s.spin_deg.is_finite() { s.spin_deg } else { 0.0 };
                (spd, dur, s.looping, bob, spin)
            })
            .unwrap_or((1.0, 1.0, true, 0.0, 0.0));

        let previous = self.state_time.abs() / dur;
        if self.precise_state_time as f32 != self.state_time { self.precise_state_time = f64::from(self.state_time); }
        self.precise_state_time += f64::from(dt) * f64::from(spd);
        self.state_time = self.precise_state_time as f32;
        let elapsed = self.state_time.abs() / dur;
        let progress = if looping { elapsed.fract() } else { elapsed.min(1.0) };
        self.normalized_time = if spd < 0.0 { 1.0 - progress } else { progress };
        let crossed_loop = looping && elapsed.floor() > previous.floor();
        let phase = if crossed_loop { 1.0 } else { progress };

        if let Some((idx, prog)) = self.active_transition {
            let dur = self.sub_state_machine_3d.as_ref()
                .and_then(|ssm| ssm.edges.get(idx).map(|e| e.duration))
                .or_else(|| self.transitions.get(idx).map(|tr| tr.duration));
            self.active_transition = dur.filter(|&d| d.is_finite() && d > 1e-4).and_then(|d| {
                let next = prog + dt / d;
                (next.is_finite() && next < 1.0).then_some((idx, next))
            });
        }

        let switched = self.evaluate_at(f64::from(phase), f64::from(elapsed));

        if let Some(t) = tr {
            // Only undo our own last sample. A script, physics or a timeline may have moved the object.
            if let Some(base) = self.base_y && t.translation[1] == self.last_bob_y { t.translation[1] = base; }
            self.reset_motion();
            if bob != 0.0 && switched.is_none() && self.normalized_time > 0.0 && self.normalized_time < 1.0 {
                let phase = self.normalized_time * if looping { std::f32::consts::TAU } else { std::f32::consts::PI };
                self.base_y = Some(t.translation[1]);
                t.translation[1] += phase.sin().abs() * bob;
                self.last_bob_y = t.translation[1];
            }
            if spin != 0.0 && dt > 0.0 {
                let cur_q = Quat::from_array(t.rotation);
                let dq = Quat::from_rotation_y((spin * dt).to_radians());
                t.rotation = (dq * cur_q).normalize().to_array();
            }
        }
        switched
    }

    fn eval_condition(value: &AnimatorParamValue, cond: &ParamCondition) -> bool {
        match (value, cond.op) {
            (AnimatorParamValue::Float(v), ConditionOp::Greater) => *v > cond.threshold,
            (AnimatorParamValue::Float(v), ConditionOp::Less) => *v < cond.threshold,
            (AnimatorParamValue::Float(v), ConditionOp::Equals) => (*v - cond.threshold).abs() < 1e-3,
            (AnimatorParamValue::Int(v), ConditionOp::Greater) => f64::from(*v) > f64::from(cond.threshold),
            (AnimatorParamValue::Int(v), ConditionOp::Less) => f64::from(*v) < f64::from(cond.threshold),
            (AnimatorParamValue::Int(v), ConditionOp::Equals) => f64::from(*v) == f64::from(cond.threshold.round()),
            (AnimatorParamValue::Bool(b) | AnimatorParamValue::Trigger(b), ConditionOp::IfTrue) => *b,
            (AnimatorParamValue::Bool(b) | AnimatorParamValue::Trigger(b), ConditionOp::IfFalse) => !*b,
            _ => false,
        }
    }
}

/// Find the first matching transition without consuming triggers.
/// Returns `(transition_index, optional_trigger_param_index)`.
pub(crate) fn match_transition(
    current_state: &str,
    transitions: &[AnimatorTransition],
    parameters: &[AnimatorParam],
    exit_pending: impl Fn(f32) -> bool,
) -> Option<(usize, Option<usize>)> {
    match_transition_where(current_state, transitions, parameters, exit_pending, |_, tr, cur| {
        tr.from_state == cur || (tr.from_state == "Any State" && tr.to_state != cur)
    })
}

fn match_transition_where(
    cur: &str,
    transitions: &[AnimatorTransition],
    parameters: &[AnimatorParam],
    exit_pending: impl Fn(f32) -> bool,
    source_matches: impl Fn(usize, &AnimatorTransition, &str) -> bool,
) -> Option<(usize, Option<usize>)> {
    for (i, tr) in transitions.iter().enumerate() {
        if !source_matches(i, tr, cur) {
            continue;
        }
        if tr.has_exit_time && exit_pending(tr.exit_time) {
            continue;
        }
        match &tr.condition {
            None => {
                if tr.has_exit_time {
                    return Some((i, None));
                }
            }
            Some(c) => {
                if let Some((param_idx, param)) = parameters.iter().enumerate().find(|(_, p)| p.name == c.param)
                    && AnimatorController::eval_condition(&param.value, c)
                {
                    let consume = matches!(param.value, AnimatorParamValue::Trigger(true)).then_some(param_idx);
                    return Some((i, consume));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod layers_3d_tests;

#[cfg(test)]
mod sub_state_machine_3d_tests;
