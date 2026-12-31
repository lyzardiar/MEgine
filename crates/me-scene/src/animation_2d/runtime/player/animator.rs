use super::{AnimationAssets2D, AnimationFrame2D, AnimatorFixedFrame2D, AssetGuid, BlendSample, ClipEventCursor2D, Entity, HashMap, PlayerSweep, Sample, StateMotion, TreeMotion, TreeWeights};
use crate::animation_2d::{AnimatorTransitionFrame2D, BlendTreeChildFrame2D, BlendTreeDiagnostic2D, BlendTreeFault2D, BlendTreeFrame2D, BlendTreeRole2D};
use crate::animation_2d::DirectionalParameters2D;
use me_anim::{
    anim2d::{AnimationClip2D, AnimatorBlendFrame2D, AnimatorClock2D, AnimatorError2D, AnimatorStepPolicy2D, ClipRef, ClipTiming2D, WrapMode2D},
    controller::{AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorStateNode},
};

pub(super) struct AnimatorPlayback {
    pub controller: AnimatorController,
    pub fixed_frame: Option<AnimatorFixedFrame2D>,
    pub faults: Vec<BlendTreeDiagnostic2D>,
    pub(super) guid: AssetGuid,
    clock: AnimatorClock2D,
    trees: HashMap<String, Result<[f32; 2], String>>,
    parameters: Vec<AnimatorParam>,
    graph_issues_pending: bool,
}

impl AnimatorPlayback {
    pub fn new(authored: &AnimatorController, guid: AssetGuid, assets: &AnimationAssets2D, fixed_dt: f64) -> Self {
        let trees = authored.states.iter().filter_map(|state| {
            let validated = if state.blend_tree_2d_cartesian.is_some() { assets.cartesian_defaults(guid, authored, state) }
                else if state.blend_tree_2d_directional.is_some() { assets.directional_defaults(guid, authored, state) }
                else { assets.blend_tree_default(guid, authored, state, state.blend_tree_1d.as_ref()?).map(|value| [value, 0.0]) };
            Some((state.name.clone(), validated))
        }).collect();
        let mut controller = authored.clone();
        let clock = AnimatorClock2D::new(&mut controller, fixed_dt);
        Self { controller, clock, guid, trees, parameters: Vec::new(), fixed_frame: None, faults: Vec::new(), graph_issues_pending: true }
    }

    pub fn set_fixed_dt(&mut self, fixed_dt: f64) { self.clock.set_fixed_dt(fixed_dt); }

    pub fn has_trees(&self) -> bool { !self.trees.is_empty() }

    pub fn sample<'a>(&mut self, assets: &'a AnimationAssets2D, authored: &AnimatorController, owner: Entity, speed: f32,
        advance: bool, observe: bool, mut sweep: Option<&mut PlayerSweep<'_>>, cursor: &mut ClipEventCursor2D)
        -> Result<(Sample<'a>, AnimationFrame2D), (AssetGuid, String)> {
        let controller = &mut self.controller;
        let clock = &mut self.clock;
        if observe && !self.trees.is_empty() { self.parameters.clone_from(&controller.parameters); }
        let motions = StateMotions { assets, authored, guid: self.guid, owner, trees: &self.trees, parameters: &self.parameters };
        let timing = |state: &AnimatorStateNode| motions.reference(state);
        let before = controller.states.iter().find(|state| state.name == controller.current_state).map(|state| state.name.clone());
        let previous = clock.seconds();
        let frame = if advance { clock.step_with_state_motion(controller, speed, AnimatorStepPolicy2D::Natural, timing) }
            else { clock.sample_with_state_motion(controller, timing) };
        let frame = frame.map_err(|error| match error {
            AnimatorError2D::MissingClip(clip) => (clip.guid, format!("Animator {} state {:?}: {}", self.guid, controller.current_state, assets.clip(&clip).err().unwrap_or("missing Clip"))),
            error => (self.guid, error.to_string()),
        })?;
        if std::mem::take(&mut self.graph_issues_pending) && let Some(graph) = clock.graph() {
            self.faults.extend(graph.issues.iter().map(|issue| BlendTreeDiagnostic2D { player: owner, controller: self.guid,
                state: String::new(), kind: BlendTreeFault2D::InvalidSubStateMachine, detail: issue.to_string() }));
        }
        let Some((target_index, target)) = controller.states.iter().enumerate().find(|(_, state)| state.name == controller.current_state) else {
            if observe {
                self.fixed_frame = Some(AnimatorFixedFrame2D { state: String::new(), leaf_id: None, group_id: None, raw_tick: None,
                    state_time: 0.0, normalized_time: 0.0, trees: Vec::new(), transition: AnimatorTransitionFrame2D::default() });
            }
            return Ok((Sample::default(), AnimationFrame2D { state: None, clip: None, tick: None }));
        };
        let seconds = clock.seconds();
        let (target_motion, target_tree) = motions.sample(target, seconds, BlendTreeRole2D::Target, &mut self.faults);
        let before = before.and_then(|name| controller.states.iter().find(|state| state.name == name));
        let outgoing = clock.exit_source_seconds().filter(|_| frame.switched);
        if frame.switched {
            if let Some(sweep) = &mut sweep
                && let Some(source) = before.filter(|state| has_speed(state))
                && let Some(exit) = frame.started_transition.map(|index| &controller.transitions[index]).filter(|edge| edge.has_exit_time)
                && let Some(outgoing) = outgoing
                && let Ok(Some(reference)) = motions.reference(source)
                && let (Some(motion), _) = motions.sample(source, outgoing, BlendTreeRole2D::Source, &mut self.faults)
            {
                let (clip, guid, _) = motion.primary;
                let timing = state_timing(clip, source);
                if motion.tree.is_some() { cursor.swept_raw_tick = timing.raw_tick(previous); }
                let end = reference.exit_seconds(previous, outgoing, f64::from(exit.exit_time));
                sweep.interval(cursor, guid, clip, Some(&source.name), timing, timing.raw_tick(end), false);
            }
            *cursor = ClipEventCursor2D::default();
        }
        if let Some(sweep) = &mut sweep && has_speed(target) && let Some(motion) = &target_motion {
            let (clip, guid, _) = motion.primary;
            let timing = state_timing(clip, target);
            sweep.head(cursor, guid, clip, Some(&target.name));
            if advance && !frame.switched {
                if motion.tree.is_some() { cursor.swept_raw_tick = timing.raw_tick(previous); }
                sweep.interval(cursor, guid, clip, Some(&target.name), timing, timing.raw_tick(seconds), true);
            }
        }

        let interrupted = frame.interrupted.and_then(|blend| {
            let (motion, _) = motions.sample(before?, outgoing?, BlendTreeRole2D::Target, &mut self.faults);
            Some((blend, motion))
        });
        let mut describe = |blend: AnimatorBlendFrame2D, target| {
            let (source, tree) = blend.source_seconds.and_then(|time| {
                controller.states.get(blend.source_state_index).map(|state| motions.sample(state, time, BlendTreeRole2D::Source, &mut self.faults))
            }).unwrap_or_default();
            (BlendSample { source, target, frozen: blend.source_is_frozen, weight: blend.weight as f32,
                threshold: controller.transitions[blend.transition_index].blend_2d.sanitized().discrete_switch_weight }, tree)
        };
        let interrupted = interrupted.map(|(blend, motion)| describe(blend, motion).0);
        let output = AnimationFrame2D { state: Some(target.name.clone()), clip: target_motion.as_ref().map(|motion| motion.primary.1),
            tick: target_motion.as_ref().map(|motion| motion.primary.2) };
        let (target_motion, blend, source_tree) = if let Some(blend) = frame.blend {
            let (sample, tree) = describe(blend, target_motion);
            (None, Some(sample), tree)
        } else {
            (target_motion, None, None)
        };
        if observe {
            let identity = clock.graph().and_then(|graph| graph.state_identity(target_index));
            let group_id = identity.and_then(|(_, scope)| match scope { me_anim::controller::GraphScope2D::Root => None, me_anim::controller::GraphScope2D::Group(id) => Some(id) });
            self.fixed_frame = Some(AnimatorFixedFrame2D { state: target.name.clone(), leaf_id: identity.map(|(id, _)| id), group_id,
                raw_tick: motions.reference(target).ok().flatten().map(|timing| timing.raw_tick(seconds)), state_time: seconds, normalized_time: controller.normalized_time,
                trees: source_tree.into_iter().chain(target_tree).collect(),
                transition: AnimatorTransitionFrame2D { active: frame.blend, interrupted: frame.interrupted,
                    started: frame.started_transition, completed: frame.completed_transition } });
        }
        Ok((Sample { target: target_motion, blend, interrupted }, output))
    }
}

fn has_speed(state: &AnimatorStateNode) -> bool { state.speed.is_finite() && state.speed > 0.0 }

fn state_timing(clip: &AnimationClip2D, state: &AnimatorStateNode) -> ClipTiming2D {
    ClipTiming2D { wrap_mode: if state.looping { WrapMode2D::Loop } else { WrapMode2D::Once }, ..clip.timing() }
}

struct StateMotions<'a, 'b> {
    assets: &'a AnimationAssets2D,
    authored: &'b AnimatorController,
    guid: AssetGuid,
    owner: Entity,
    trees: &'b HashMap<String, Result<[f32; 2], String>>,
    parameters: &'b [AnimatorParam],
}

impl<'a> StateMotions<'a, '_> {
    fn authored_state<'b>(&'b self, state: &'b AnimatorStateNode) -> &'b AnimatorStateNode {
        self.authored.states.iter().find(|authored| authored.name == state.name).unwrap_or(state)
    }

    fn motion_ref<'b>(&'b self, state: &'b AnimatorStateNode) -> Option<&'b ClipRef> {
        if self.trees.get(&state.name).is_some_and(Result::is_ok) {
            let authored = self.authored_state(state);
            if let Some(tree) = &authored.blend_tree_2d_cartesian { return Some(&tree.points[0].clip); }
            if let Some(tree) = &authored.blend_tree_2d_directional { return Some(&tree.directions[0].clip); }
            if let Some(tree) = &authored.blend_tree_1d { return Some(&tree.children[0].clip); }
        }
        state.motion_2d.as_ref()
    }

    fn reference(&self, state: &AnimatorStateNode) -> Result<Option<ClipTiming2D>, AnimatorError2D> {
        let Some(reference) = self.motion_ref(state) else { return Ok(None); };
        match self.assets.clip(reference) {
            Ok(clip) => Ok(Some(state_timing(clip, state))),
            Err(_) if self.trees.get(&state.name).is_some_and(Result::is_err) => Ok(None),
            Err(_) => Err(AnimatorError2D::MissingClip(reference.clone())),
        }
    }

    fn sample(&self, state: &AnimatorStateNode, seconds: f64, role: BlendTreeRole2D, faults: &mut Vec<BlendTreeDiagnostic2D>)
        -> (Option<StateMotion<'a>>, Option<BlendTreeFrame2D>) {
        let mut fault = |kind, detail| faults.push(BlendTreeDiagnostic2D { player: self.owner, controller: self.guid, state: state.name.clone(), kind, detail });
        if let Some(validated) = self.trees.get(&state.name) {
            let authored = self.authored_state(state);
            match validated {
                Ok(defaults) if let Some(tree) = &authored.blend_tree_2d_cartesian => {
                    let parameters = self.planar_parameters(state, [&tree.parameter_x, &tree.parameter_y], *defaults, &mut fault);
                    let [x, y] = parameters.effective;
                    let weights = tree.weights(x, y);
                    let dominant = (1..weights.len()).fold(0, |best, index| if weights[index] > weights[best] { index } else { best });
                    let references = tree.points.iter().map(|point| (Some([point.x + 0.0, point.y + 0.0]), &point.clip));
                    return self.sample_planar(state, seconds, role, parameters, weights, dominant, references);
                }
                Ok(defaults) if let Some(tree) = &authored.blend_tree_2d_directional => {
                    let parameters = self.planar_parameters(state, [&tree.parameter_x, &tree.parameter_y], *defaults, &mut fault);
                    let (weights, dominant) = tree.weights(parameters.effective);
                    let references = tree.center.iter().map(|clip| (None, clip)).chain(tree.directions.iter().map(|child| (Some([child.x + 0.0, child.y + 0.0]), &child.clip)));
                    return self.sample_planar(state, seconds, role, parameters, weights, dominant, references);
                }
                Ok(defaults) => {
                    let tree = authored.blend_tree_1d.as_ref().expect("linear state");
                    let default = defaults[0];
                    let input = self.parameters.iter().find(|param| param.name == tree.parameter).map(|param| param.value.clone());
                    let effective = match &input {
                        Some(AnimatorParamValue::Float(value)) if value.is_finite() => *value,
                        _ => {
                            fault(BlendTreeFault2D::InvalidRuntimeParameter, format!("Animator {} ({:?}) state {:?} parameter {:?} is invalid at runtime; using author default {default}",
                                self.guid, self.authored.controller_name, state.name, tree.parameter));
                            default
                        }
                    };
                    let weights = tree.weights(effective);
                    let (children, readout): (Vec<_>, Vec<_>) = tree.children.iter().enumerate().map(|(index, child)| {
                        let clip = self.assets.clip(&child.clip).expect("tree clip resolved at session start");
                        let timing = state_timing(clip, state);
                        let tick = timing.playback_tick(seconds);
                        ((clip, child.clip.guid, tick), BlendTreeChildFrame2D { index, threshold: child.threshold + 0.0, direction: None,
                            clip: child.clip.guid, raw_tick: timing.raw_tick(seconds), local_tick: tick,
                            weight: weights.weight(index), dominant: weights.dominant == index })
                    }).unzip();
                    return (Some(StateMotion { primary: children[weights.dominant], tree: Some(TreeMotion { children, weights: TreeWeights::Linear(weights) }) }),
                        Some(BlendTreeFrame2D { role, state: state.name.clone(), state_time: seconds, parameter: tree.parameter.clone(),
                            parameter_input: input, parameter_effective: effective, children: readout, directional: None }));
                }
                Err(detail) => fault(BlendTreeFault2D::InvalidTree, detail.clone()),
            }
        }
        let motion = state.motion_2d.as_ref().and_then(|reference| {
            let clip = self.assets.clip(reference).ok()?;
            Some(StateMotion { primary: (clip, reference.guid, state_timing(clip, state).playback_tick(seconds)), tree: None })
        });
        (motion, None)
    }

    fn planar_parameters(&self, state: &AnimatorStateNode, names: [&str; 2], defaults: [f32; 2], fault: &mut impl FnMut(BlendTreeFault2D, String)) -> DirectionalParameters2D {
        let input = names.map(|name| self.parameters.iter().find(|param| param.name == name).map(|param| param.value.clone()));
        let valid = input.each_ref().map(|value| match value {
            Some(AnimatorParamValue::Float(value)) if value.is_finite() => Some(*value),
            _ => None,
        });
        let fallback = valid.map(|value| value.is_none());
        let effective = std::array::from_fn(|axis| valid[axis].unwrap_or(defaults[axis]));
        if fallback.contains(&true) {
            let axes: Vec<_> = ["X", "Y"].into_iter().zip(fallback).filter_map(|(axis, invalid)| invalid.then_some(axis)).collect();
            fault(BlendTreeFault2D::InvalidRuntimeParameter, format!("Animator {} ({:?}) state {:?} invalid runtime axis {}; effective XY {effective:?}",
                self.guid, self.authored.controller_name, state.name, axes.join("/")));
        }
        DirectionalParameters2D { names: names.map(str::to_owned), input, effective, fallback }
    }

    fn sample_planar<'r>(&self, state: &AnimatorStateNode, seconds: f64, role: BlendTreeRole2D, parameters: DirectionalParameters2D,
        weights: Vec<f64>, dominant: usize, references: impl Iterator<Item = (Option<[f32; 2]>, &'r ClipRef)>)
        -> (Option<StateMotion<'a>>, Option<BlendTreeFrame2D>) {
        let (children, readout): (Vec<_>, Vec<_>) = references.enumerate().map(|(index, (direction, reference))| {
            let clip = self.assets.clip(reference).expect("2D blend tree clip resolved at session start");
            let timing = state_timing(clip, state);
            let tick = timing.playback_tick(seconds);
            ((clip, reference.guid, tick), BlendTreeChildFrame2D { index, threshold: 0.0, direction, clip: reference.guid,
                raw_tick: timing.raw_tick(seconds), local_tick: tick, weight: weights[index], dominant: dominant == index })
        }).unzip();
        (Some(StateMotion { primary: children[dominant], tree: Some(TreeMotion { children, weights: TreeWeights::Directional { weights, dominant } }) }),
            Some(BlendTreeFrame2D { role, state: state.name.clone(), state_time: seconds, parameter: String::new(),
                parameter_input: None, parameter_effective: 0.0, children: readout, directional: Some(parameters) }))
    }
}
