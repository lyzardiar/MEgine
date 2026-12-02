//! One player's clocks, event cursor and pose source for the current fixed step.

use super::{AnimationFrame2D, AnimationValue2D, AnimationAssets2D, AnimationChannel2D, AnimationPlayer2D, AnimationPose2D, HashMap};
use crate::animation_2d::{AnimationDriver2D, events::PlayerSweep};
use bevy_ecs::prelude::*;
use me_anim::{anim2d::{AnimationClip2D, AnimatorBlendFrame2D, AnimatorClock2D, AnimatorError2D, ClipEventCursor2D, ClipRef, ClipTiming2D, FixedClock2D, WrapMode2D},
    controller::{AnimatorController, AnimatorStateNode}};
use me_base::AssetGuid;

mod blend_pose;
use blend_pose::BlendPose;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Playback { Playing, Paused, Stopped }

enum Clock {
    Timeline(FixedClock2D),
    Animator(AnimatorClock2D, Box<AnimatorController>),
    Unavailable,
}

type Motion<'a> = (&'a AnimationClip2D, AssetGuid, f64);

#[derive(Default)]
pub(super) struct Sample<'a> {
    target: Option<Motion<'a>>,
    blend: Option<BlendSample<'a>>,
    interrupted: Option<BlendSample<'a>>,
}

struct BlendSample<'a> {
    source: Option<Motion<'a>>,
    target: Option<Motion<'a>>,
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
}

impl PlayerState {
    pub fn new(player: &AnimationPlayer2D, assets: &AnimationAssets2D, fixed_dt: f64) -> Self {
        let clock = match &player.driver {
            AnimationDriver2D::Timeline(_) => Clock::Timeline(FixedClock2D::new(fixed_dt)),
            AnimationDriver2D::Animator(reference) => match assets.controller(reference) {
                Ok(controller) => {
                    let mut controller = Box::new(controller.clone());
                    Clock::Animator(AnimatorClock2D::new(&mut controller, fixed_dt), controller)
                }
                Err(_) => Clock::Unavailable,
            },
            AnimationDriver2D::Unassigned => Clock::Unavailable,
        };
        let mode = if player.play_on_awake { Playback::Playing } else { Playback::Stopped };
        Self { driver: player.driver.clone(), clock, mode, frame: None, cursor: ClipEventCursor2D::default(), blend: BlendPose::default() }
    }

    pub fn animator_mut(&mut self) -> Option<&mut AnimatorController> {
        if let Clock::Animator(_, controller) = &mut self.clock { Some(controller) } else { None }
    }

    pub fn sample<'a>(&mut self, assets: &'a AnimationAssets2D, speed: f32, advance: bool, sweep: Option<PlayerSweep<'_>>)
        -> Result<Sample<'a>, (AssetGuid, String)> {
        let playing = self.mode == Playback::Playing;
        let advance = advance && playing;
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
                Ok(Sample { target: Some((clip, reference.guid, tick)), ..Default::default() })
            }
            (AnimationDriver2D::Animator(reference), Clock::Animator(clock, controller)) => {
                let before = controller.states.iter().position(|state| state.name == controller.current_state);
                let timing = |clip: &ClipRef| assets.clip(clip).ok().map(AnimationClip2D::timing);
                let frame = if advance { clock.step(controller, speed, timing) } else { clock.sample(controller, timing) };
                let frame = frame.map_err(|error| match error {
                    AnimatorError2D::MissingClip(clip) => {
                        let detail = assets.clip(&clip).err().unwrap_or("missing Clip");
                        (clip.guid, format!("Animator {} state {:?}: {detail}", reference.guid, controller.current_state))
                    }
                    error => (reference.guid, error.to_string()),
                })?;
                let target = controller.states.iter().find(|state| state.name == controller.current_state);
                let reference = target.and_then(|state| state.motion_2d.as_ref());
                self.frame = Some(AnimationFrame2D { state: Some(controller.current_state.clone()), clip: reference.map(|clip| clip.guid), tick: frame.tick });

                let mut sweep = sweep;
                if frame.switched {
                    if let Some(sweep) = &mut sweep
                        && let Some(source) = before.and_then(|index| controller.states.get(index))
                        && let Some(edge) = frame.started_transition.map(|index| &controller.transitions[index]).filter(|edge| edge.has_exit_time)
                        && let Some(seconds) = clock.exit_source_seconds()
                        && let Some((reference, clip)) = state_clip(assets, source)
                    {
                        let timing = state_timing(clip, source);
                        let end = source_exit_tick(timing, self.cursor.swept_raw_tick, seconds, f64::from(edge.exit_time));
                        sweep.interval(&mut self.cursor, reference.guid, clip, Some(&source.name), timing, end, false);
                    }
                    self.cursor = ClipEventCursor2D::default();
                }
                if let Some(mut sweep) = sweep
                    && let Some(state) = target.filter(|state| state.speed.is_finite() && state.speed > 0.0)
                    && let Some((reference, clip)) = state_clip(assets, state)
                {
                    let timing = state_timing(clip, state);
                    sweep.head(&mut self.cursor, reference.guid, clip, Some(&state.name));
                    if advance && !frame.switched {
                        sweep.interval(&mut self.cursor, reference.guid, clip, Some(&state.name), timing, timing.raw_tick(clock.seconds()), true);
                    }
                }

                let motion = |state: &AnimatorStateNode, tick| {
                    state_clip(assets, state).zip(tick).map(|((reference, clip), tick)| (clip, reference.guid, tick))
                };
                let describe = |blend: AnimatorBlendFrame2D, state: Option<&AnimatorStateNode>| BlendSample {
                    source: controller.states.get(blend.source_state_index).and_then(|state| motion(state, blend.source_tick)),
                    target: state.and_then(|state| motion(state, blend.target_tick)),
                    frozen: blend.source_is_frozen, weight: blend.weight as f32,
                    threshold: controller.transitions[blend.transition_index].blend_2d.sanitized().discrete_switch_weight,
                };
                let blend = frame.blend.map(|blend| describe(blend, target));
                let interrupted = frame.interrupted.map(|blend| describe(blend, before.and_then(|index| controller.states.get(index))));
                Ok(Sample { target: target.and_then(|state| motion(state, frame.tick)), blend, interrupted })
            }
            (AnimationDriver2D::Animator(reference), _) => Err((reference.guid, assets.controller(reference).err().unwrap_or("missing Controller").to_owned())),
            _ => Ok(Sample::default()),
        }
    }

    pub fn publish_pose(&mut self, pose: &mut AnimationPose2D, world: &World, owner: Entity, player: &AnimationPlayer2D, sample: Sample<'_>,
        assets: &AnimationAssets2D, baselines: &HashMap<AnimationChannel2D, AnimationValue2D>) {
        self.blend.publish(pose, world, owner, player, sample, assets, baselines);
    }
}

fn state_clip<'a, 'b>(assets: &'a AnimationAssets2D, state: &'b AnimatorStateNode) -> Option<(&'b ClipRef, &'a AnimationClip2D)> {
    let reference = state.motion_2d.as_ref()?;
    Some((reference, assets.clip(reference).ok()?))
}

fn state_timing(clip: &AnimationClip2D, state: &AnimatorStateNode) -> ClipTiming2D {
    ClipTiming2D { wrap_mode: if state.looping { WrapMode2D::Loop } else { WrapMode2D::Once }, ..clip.timing() }
}

fn source_exit_tick(timing: ClipTiming2D, previous: f64, seconds: f64, exit: f64) -> f64 {
    let duration = f64::from(timing.duration_ticks);
    let cycle = if timing.wrap_mode == WrapMode2D::Loop && exit <= 1.0 { (previous / duration).floor() } else { 0.0 };
    previous.max(timing.raw_tick(seconds).min((cycle + exit) * duration))
}
