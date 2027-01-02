//! One player's clocks, event cursor and pose source for the current fixed step.

use super::{AnimatorFixedFrame2D, AnimatorOverrideFrame2D, BlendTreeDiagnostic2D, AnimationFrame2D, AnimationValue2D, AnimationAssets2D, AnimationChannel2D, AnimationPlayer2D, AnimationPose2D, HashMap};
use crate::animation_2d::{AnimationDriver2D, AnimationEventLayer2D, events::PlayerSweep};
#[cfg(all(not(target_arch = "wasm32"), any(test, feature = "devtools-probes")))]
use crate::animation_2d::AnimationWrite2D;
use bevy_ecs::prelude::*;
use me_anim::{anim2d::{AnimationClip2D, ClipEventCursor2D, FixedClock2D}, controller::{AnimatorController, BlendTreeWeights1D}};
use me_base::AssetGuid;

mod animator;
mod blend_pose;
mod override_layer;
use animator::AnimatorPlayback;
use blend_pose::BlendPose;
use override_layer::OverridePlayback;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Playback { Playing, Paused, Stopped }

enum Clock {
    Timeline(FixedClock2D),
    Animator(Box<AnimatorPlayback>),
    Unavailable,
}

type Motion<'a> = (&'a AnimationClip2D, AssetGuid, f64);

struct StateMotion<'a> {
    primary: Motion<'a>,
    tree: Option<TreeMotion<'a>>,
}

struct TreeMotion<'a> {
    children: Vec<Motion<'a>>,
    weights: TreeWeights,
}

enum TreeWeights {
    Linear(BlendTreeWeights1D),
    Directional { weights: Vec<f64>, dominant: usize },
}

#[derive(Default)]
pub(super) struct Sample<'a> {
    target: Option<StateMotion<'a>>,
    blend: Option<BlendSample<'a>>,
    interrupted: Option<BlendSample<'a>>,
}

#[derive(Default)]
pub(super) struct PlayerSample<'a> {
    base: Sample<'a>,
    overlay: Option<Sample<'a>>,
    base_fault: Option<(AssetGuid, String)>,
}

struct BlendSample<'a> {
    source: Option<StateMotion<'a>>,
    target: Option<StateMotion<'a>>,
    frozen: bool,
    weight: f32,
    threshold: f32,
}

pub(super) struct PlayerState {
    pub driver: AnimationDriver2D,
    pub mode: Playback,
    pub frame: Option<AnimationFrame2D>,
    pub tracked_run: Option<me_script::ScriptAnimationRun>,
    clock: Clock,
    cursor: ClipEventCursor2D,
    blend: BlendPose,
    last_pose: AnimationPose2D,
    overlay: Option<OverridePlayback>,
    layer_faults: Vec<BlendTreeDiagnostic2D>,
    step_requested: bool,
}

impl PlayerState {
    pub fn new(player: &AnimationPlayer2D, assets: &AnimationAssets2D, fixed_dt: f64, owner: Entity) -> Self {
        let mut layer_faults = Vec::new();
        let mut overlay = None;
        let clock = match &player.driver {
            AnimationDriver2D::Timeline(_) => Clock::Timeline(FixedClock2D::new(fixed_dt)),
            AnimationDriver2D::Animator(reference) => match assets.controller(reference) {
                Ok(controller) => {
                    overlay = OverridePlayback::load(assets, controller, reference.guid, fixed_dt, owner, &mut layer_faults);
                    Clock::Animator(Box::new(AnimatorPlayback::new(controller, reference.guid, assets, fixed_dt)))
                }
                Err(_) => Clock::Unavailable,
            },
            AnimationDriver2D::Unassigned => Clock::Unavailable,
        };
        let mode = if player.play_on_awake { Playback::Playing } else { Playback::Stopped };
        Self { driver: player.driver.clone(), clock, mode, frame: None, tracked_run: None, cursor: ClipEventCursor2D::default(), blend: BlendPose::default(), last_pose: AnimationPose2D::default(),
            overlay, layer_faults, step_requested: false }
    }

    pub fn set_fixed_dt(&mut self, fixed_dt: f64) {
        match &mut self.clock {
            Clock::Timeline(clock) => clock.set_fixed_dt(fixed_dt),
            Clock::Animator(animator) => animator.set_fixed_dt(fixed_dt),
            Clock::Unavailable => {}
        }
        if let Some(overlay) = &mut self.overlay { overlay.set_fixed_dt(fixed_dt); }
    }

    pub fn animator_mut(&mut self) -> Option<&mut AnimatorController> {
        if let Clock::Animator(animator) = &mut self.clock { Some(&mut animator.controller) } else { None }
    }

    pub(super) fn animator(&self) -> Option<&AnimatorController> {
        if let Clock::Animator(animator) = &self.clock { Some(&animator.controller) } else { None }
    }

    #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "devtools-probes")))]
    pub(super) fn frozen_source(&self) -> &[AnimationWrite2D] { self.blend.frozen_source() }

    pub fn sample<'a>(&mut self, assets: &'a AnimationAssets2D, owner: Entity, speed: f32, advance: bool, playing: bool, sweep: Option<PlayerSweep<'_>>)
        -> Result<PlayerSample<'a>, (AssetGuid, String)> {
        let observe = advance || sweep.is_some() || self.frame.is_none();
        let mut sweep = sweep.filter(|_| playing && speed > 0.0);
        match (&self.driver, &mut self.clock) {
            (AnimationDriver2D::Timeline(reference), Clock::Timeline(clock)) => {
                let clip = assets.clip(reference).map_err(|error| (reference.guid, error.to_owned()))?;
                if advance { clock.advance(f64::from(speed)); }
                let timing = clip.timing();
                let tick = timing.playback_tick(clock.seconds());
                if let Some(run) = &mut self.tracked_run {
                    run.finished |= tick == f64::from(timing.duration_ticks);
                }
                if let Some(mut sweep) = sweep {
                    sweep.set_layer(AnimationEventLayer2D::Timeline, false);
                    sweep.head(&mut self.cursor, reference.guid, clip, None);
                    if advance { sweep.interval(&mut self.cursor, reference.guid, clip, None, timing, timing.raw_tick(clock.seconds()), true); }
                }
                self.frame = Some(AnimationFrame2D { state: None, clip: Some(reference.guid), tick: Some(tick) });
                Ok(PlayerSample { base: Sample { target: Some(StateMotion { primary: (clip, reference.guid, tick), tree: None }), ..Default::default() }, ..Default::default() })
            }
            (AnimationDriver2D::Animator(reference), Clock::Animator(animator)) => {
                let authored = assets.controller(reference).map_err(|error| (reference.guid, error.to_owned()))?;
                // Each graph receives the same parameters before either can consume a Trigger.
                if let Some(overlay) = &mut self.overlay { overlay.latch(animator, advance); }
                let (base, base_fault) = match animator.sample(assets, authored, owner, speed, advance, observe, sweep.as_mut(), &mut self.cursor) {
                    Ok((base, frame)) => { self.frame = Some(frame); (base, None) }
                    Err(error) => {
                        let Some(layer) = &self.overlay else { return Err(error) };
                        if advance { layer.restore_latched_parameters(animator); }
                        animator.fixed_frame = None;
                        self.frame = Some(AnimationFrame2D { state: None, clip: None, tick: None });
                        (Sample::default(), Some(error))
                    }
                };
                let overlay = self.overlay.as_mut().map(|layer| layer.sample(assets, animator, owner, speed, advance, observe, sweep.as_mut(), &mut self.layer_faults));
                Ok(PlayerSample { base, overlay, base_fault })
            }
            (AnimationDriver2D::Animator(reference), _) => Err((reference.guid, assets.controller(reference).err().unwrap_or("missing Controller").to_owned())),
            _ => Ok(PlayerSample::default()),
        }
    }

    pub fn publish_pose(&mut self, pose: &mut AnimationPose2D, world: &World, owner: Entity, player: &AnimationPlayer2D, sample: PlayerSample<'_>,
        assets: &AnimationAssets2D, baselines: &HashMap<AnimationChannel2D, AnimationValue2D>) {
        if let (Some(layer), Some(overlay)) = (&mut self.overlay, sample.overlay) {
            let mut base = AnimationPose2D::default();
            if let Some((guid, detail)) = sample.base_fault { base.motion_missing(owner, guid, detail); }
            self.blend.publish(&mut base, world, owner, player, sample.base, assets, baselines);
            self.last_pose = layer.compose(base, world, owner, player, overlay, assets, baselines);
            self.publish_frozen(pose, world);
        } else if matches!(&self.clock, Clock::Animator(animator) if animator.has_trees()) {
            self.last_pose = AnimationPose2D::default();
            self.blend.publish(&mut self.last_pose, world, owner, player, sample.base, assets, baselines);
            self.publish_frozen(pose, world);
        } else {
            self.blend.publish(pose, world, owner, player, sample.base, assets, baselines);
        }
    }

    pub fn is_layered(&self) -> bool { self.overlay.is_some() }

    pub fn set_override_weight(&mut self, weight: f32) -> bool {
        self.mode != Playback::Stopped && self.overlay.as_mut().is_some_and(|layer| layer.set_weight(weight))
    }

    pub fn override_fixed_frame(&self) -> Option<&AnimatorOverrideFrame2D> {
        self.frame.as_ref()?;
        self.overlay.as_ref().map(|overlay| &overlay.readout)
    }

    pub fn set_override_step(&mut self, step: u64) {
        if let Some(layer) = &mut self.overlay { layer.readout.step = step; }
    }

    pub fn request_step(&mut self) {
        if self.mode == Playback::Paused { self.step_requested = true; }
    }

    pub fn playing_this_step(&mut self, advance: bool) -> bool {
        let step = advance && std::mem::take(&mut self.step_requested);
        self.mode == Playback::Playing || (self.mode == Playback::Paused && step)
    }

    pub fn stop(&mut self) {
        self.mode = Playback::Stopped;
        self.tracked_run = None;
        if self.is_layered() {
            self.overlay = None;
            self.clock = Clock::Unavailable;
            self.cursor = ClipEventCursor2D::default();
            self.blend = BlendPose::default();
            self.last_pose = AnimationPose2D::default();
        }
    }

    pub fn holds_pose(&self) -> bool {
        self.mode == Playback::Paused && matches!(&self.clock, Clock::Animator(animator) if animator.has_trees())
    }

    pub fn publish_frozen(&self, pose: &mut AnimationPose2D, world: &World) {
        pose.blend_faults(&self.last_pose);
        for write in self.last_pose.writes() {
            if world.get_entity(write.channel.target).is_ok() {
                let asset = self.frame.as_ref().and_then(|frame| frame.clip).unwrap_or(AssetGuid::ZERO);
                pose.publish_write(write.clone(), asset, Some(crate::record_keys::record_id(world, write.channel.target)));
            }
        }
    }

    pub fn fixed_frame(&self) -> Option<&AnimatorFixedFrame2D> {
        if let Clock::Animator(animator) = &self.clock { animator.fixed_frame.as_ref() } else { None }
    }

    pub fn clear_transition_boundaries(&mut self) {
        if let Clock::Animator(animator) = &mut self.clock && let Some(frame) = &mut animator.fixed_frame {
            frame.transition.started = None;
            frame.transition.completed = None;
            frame.transition.interrupted = None;
        }
    }

    pub fn take_tree_faults(&mut self) -> Vec<BlendTreeDiagnostic2D> {
        let mut faults = std::mem::take(&mut self.layer_faults);
        if let Clock::Animator(animator) = &mut self.clock { faults.append(&mut animator.faults); }
        faults
    }
}
