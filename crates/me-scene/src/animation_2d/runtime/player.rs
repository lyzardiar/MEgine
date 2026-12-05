//! One player's clocks, event cursor and pose source for the current fixed step.

use super::{AnimatorFixedFrame2D, BlendTreeDiagnostic2D, AnimationFrame2D, AnimationValue2D, AnimationAssets2D, AnimationChannel2D, AnimationPlayer2D, AnimationPose2D, HashMap};
use crate::animation_2d::{AnimationDriver2D, AnimationWrite2D, events::PlayerSweep};
use bevy_ecs::prelude::*;
use me_anim::{anim2d::{AnimationClip2D, ClipEventCursor2D, FixedClock2D}, controller::{AnimatorController, BlendTreeWeights1D}};
use me_base::AssetGuid;

mod animator;
mod blend_pose;
use animator::AnimatorPlayback;
use blend_pose::BlendPose;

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
    clock: Clock,
    cursor: ClipEventCursor2D,
    blend: BlendPose,
    last_pose: AnimationPose2D,
}

impl PlayerState {
    pub fn new(player: &AnimationPlayer2D, assets: &AnimationAssets2D, fixed_dt: f64) -> Self {
        let clock = match &player.driver {
            AnimationDriver2D::Timeline(_) => Clock::Timeline(FixedClock2D::new(fixed_dt)),
            AnimationDriver2D::Animator(reference) => match assets.controller(reference) {
                Ok(controller) => Clock::Animator(Box::new(AnimatorPlayback::new(controller, reference.guid, assets, fixed_dt))),
                Err(_) => Clock::Unavailable,
            },
            AnimationDriver2D::Unassigned => Clock::Unavailable,
        };
        let mode = if player.play_on_awake { Playback::Playing } else { Playback::Stopped };
        Self { driver: player.driver.clone(), clock, mode, frame: None, cursor: ClipEventCursor2D::default(), blend: BlendPose::default(), last_pose: AnimationPose2D::default() }
    }

    pub fn animator_mut(&mut self) -> Option<&mut AnimatorController> {
        if let Clock::Animator(animator) = &mut self.clock { Some(&mut animator.controller) } else { None }
    }

    pub(super) fn animator(&self) -> Option<&AnimatorController> {
        if let Clock::Animator(animator) = &self.clock { Some(&animator.controller) } else { None }
    }

    pub(super) fn frozen_source(&self) -> &[AnimationWrite2D] { self.blend.frozen_source() }

    pub fn sample<'a>(&mut self, assets: &'a AnimationAssets2D, owner: Entity, speed: f32, advance: bool, sweep: Option<PlayerSweep<'_>>)
        -> Result<Sample<'a>, (AssetGuid, String)> {
        let playing = self.mode == Playback::Playing;
        let advance = advance && playing;
        let observe = advance || sweep.is_some() || self.frame.is_none();
        let sweep = sweep.filter(|_| playing && speed > 0.0);
        match (&self.driver, &mut self.clock) {
            (AnimationDriver2D::Timeline(reference), Clock::Timeline(clock)) => {
                let clip = assets.clip(reference).map_err(|error| (reference.guid, error.to_owned()))?;
                if advance { clock.advance(f64::from(speed)); }
                let timing = clip.timing();
                let tick = timing.playback_tick(clock.seconds());
                if let Some(mut sweep) = sweep {
                    sweep.head(&mut self.cursor, reference.guid, clip, None);
                    if advance { sweep.interval(&mut self.cursor, reference.guid, clip, None, timing, timing.raw_tick(clock.seconds()), true); }
                }
                self.frame = Some(AnimationFrame2D { state: None, clip: Some(reference.guid), tick: Some(tick) });
                Ok(Sample { target: Some(StateMotion { primary: (clip, reference.guid, tick), tree: None }), ..Default::default() })
            }
            (AnimationDriver2D::Animator(reference), Clock::Animator(animator)) => {
                let authored = assets.controller(reference).map_err(|error| (reference.guid, error.to_owned()))?;
                let (sample, frame) = animator.sample(assets, authored, owner, speed, advance, observe, sweep, &mut self.cursor)?;
                self.frame = Some(frame);
                Ok(sample)
            }
            (AnimationDriver2D::Animator(reference), _) => Err((reference.guid, assets.controller(reference).err().unwrap_or("missing Controller").to_owned())),
            _ => Ok(Sample::default()),
        }
    }

    pub fn publish_pose(&mut self, pose: &mut AnimationPose2D, world: &World, owner: Entity, player: &AnimationPlayer2D, sample: Sample<'_>,
        assets: &AnimationAssets2D, baselines: &HashMap<AnimationChannel2D, AnimationValue2D>) {
        if matches!(&self.clock, Clock::Animator(animator) if animator.has_trees()) {
            self.last_pose = AnimationPose2D::default();
            self.blend.publish(&mut self.last_pose, world, owner, player, sample, assets, baselines);
            self.publish_frozen(pose, world);
        } else {
            self.blend.publish(pose, world, owner, player, sample, assets, baselines);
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
        if let Clock::Animator(animator) = &mut self.clock { std::mem::take(&mut animator.faults) } else { Vec::new() }
    }
}
