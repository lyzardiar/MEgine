//! Editor and Player share one fixed-step playback session.

use super::{AnimationAssets2D, AnimationChannel2D, AnimationDiagnostic2D, AnimationDriver2D, AnimationFaultKey2D, AnimationPlayer2D, AnimationPose2D, AnimationValue2D, pose::ancestry, valid_speed};
use crate::EntityRecord;
use bevy_ecs::prelude::*;
use me_anim::{anim2d::{AnimationClip2D, AnimatorClock2D, AnimatorError2D, ClipRef, FixedClock2D, TrackProperty2D}, controller::AnimatorController};
use me_app::{App, Plugin, Stage, Time};
use me_base::AssetGuid;
use me_render::QuadVisualOverrides2D;
use std::collections::{HashMap, HashSet};

pub struct AnimationPlugin2D;

impl Plugin for AnimationPlugin2D {
    fn name(&self) -> &'static str { "me.scene.animation2d" }

    fn build(&self, app: &mut App) {
        app.add_systems(Stage::FixedUpdate, fixed_step.after(me_script::ScriptPhysicsEvents)).add_systems(Stage::Animation, AnimationRuntime2D::refresh);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnimationFrame2D {
    pub state: Option<String>,
    pub clip: Option<AssetGuid>,
    pub tick: Option<f64>,
}

#[derive(Clone, Copy, PartialEq)]
enum Playback {
    Playing,
    Paused,
    Stopped,
}

enum Clock {
    Timeline(FixedClock2D),
    Animator(AnimatorClock2D, Box<AnimatorController>),
    Unavailable,
}

struct PlayerState {
    driver: AnimationDriver2D,
    clock: Clock,
    mode: Playback,
    frame: Option<AnimationFrame2D>,
}

impl PlayerState {
    fn new(player: &AnimationPlayer2D, assets: &AnimationAssets2D, fixed_dt: f64) -> Self {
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
        Self { driver: player.driver.clone(), clock, mode, frame: None }
    }

    fn sample<'a>(&mut self, assets: &'a AnimationAssets2D, speed: f32, advance: bool) -> Result<Option<(&'a AnimationClip2D, AssetGuid, f64)>, (AssetGuid, String)> {
        let advance = advance && self.mode == Playback::Playing;
        match (&self.driver, &mut self.clock) {
            (AnimationDriver2D::Timeline(reference), Clock::Timeline(clock)) => {
                let clip = assets.clip(reference).map_err(|error| (reference.guid, error.to_owned()))?;
                if advance { clock.advance(f64::from(speed)); }
                let tick = clip.timing().playback_tick(clock.seconds());
                self.frame = Some(AnimationFrame2D { state: None, clip: Some(reference.guid), tick: Some(tick) });
                Ok(Some((clip, reference.guid, tick)))
            }
            (AnimationDriver2D::Animator(reference), Clock::Animator(clock, controller)) => {
                let timing = |clip: &ClipRef| assets.clip(clip).ok().map(AnimationClip2D::timing);
                let frame = if advance { clock.step(controller, speed, timing) } else { clock.sample(controller, timing) };
                let frame = frame.map_err(|error| match error {
                    AnimatorError2D::MissingClip(clip) => {
                        let detail = assets.clip(&clip).err().unwrap_or("missing Clip");
                        (clip.guid, format!("Animator {} state {:?}: {detail}", reference.guid, controller.current_state))
                    }
                    error => (reference.guid, error.to_string()),
                })?;
                let motion = controller.states.iter().find(|state| state.name == controller.current_state).and_then(|state| state.motion_2d.as_ref());
                self.frame = Some(AnimationFrame2D { state: Some(controller.current_state.clone()), clip: motion.map(|clip| clip.guid), tick: frame.tick });
                Ok(motion.zip(frame.tick).and_then(|(clip, tick)| assets.clip(clip).ok().map(|data| (data, clip.guid, tick))))
            }
            (AnimationDriver2D::Animator(reference), _) => Err((reference.guid, assets.controller(reference).err().unwrap_or("missing Controller").to_owned())),
            _ => Ok(None),
        }
    }
}

#[derive(Resource)]
pub struct AnimationRuntime2D {
    fixed_dt: f64,
    steps: u64,
    assets: AnimationAssets2D,
    players: HashMap<Entity, PlayerState>,
    baselines: HashMap<AnimationChannel2D, AnimationValue2D>,
    diagnostics: Vec<AnimationDiagnostic2D>,
    pose: AnimationPose2D,
}

impl AnimationRuntime2D {
    /// Start a session and publish F0 immediately, before any input, layout or extraction.
    /// As part of loading, the host validates Sprite sources or performs strict GPU preflight.
    pub fn begin(world: &mut World, assets: AnimationAssets2D) {
        Self::stop(world);
        let fixed_dt = world.get_resource::<Time>().map_or(FixedClock2D::DEFAULT_DT, |time| FixedClock2D::host_fixed_dt(time.fixed_dt));
        world.insert_resource(Self { fixed_dt, steps: 0, assets, players: HashMap::new(), baselines: HashMap::new(), diagnostics: Vec::new(), pose: AnimationPose2D::default() });
        Self::refresh(world);
    }

    /// Release the effective channels and discard session clocks and asset data.
    pub fn stop(world: &mut World) {
        world.remove_resource::<QuadVisualOverrides2D>();
        if let Some(session) = world.remove_resource::<Self>() {
            for (channel, value) in session.baselines { channel.write(world, &value); }
        }
    }

    /// Re-evaluate against the current hierarchy and bindings without advancing a clock.
    pub fn refresh(world: &mut World) {
        if world.contains_resource::<Self>() {
            world.resource_scope(|world, mut runtime: Mut<Self>| runtime.publish(world, false));
        }
    }

    pub fn play(world: &mut World, entity: Entity) {
        if !world.contains_resource::<Self>() { return; }
        world.resource_scope(|world, mut runtime: Mut<Self>| {
            if let Some(player) = world.get::<AnimationPlayer2D>(entity) {
                if let Some(state) = runtime.players.get_mut(&entity) && state.mode == Playback::Paused && state.driver == player.driver {
                    state.mode = Playback::Playing;
                } else {
                    let mut state = PlayerState::new(player, &runtime.assets, runtime.fixed_dt);
                    state.mode = Playback::Playing;
                    runtime.players.insert(entity, state);
                }
            }
            runtime.publish(world, false);
        });
    }

    pub fn pause_player(&mut self, entity: Entity) {
        if let Some(state) = self.players.get_mut(&entity) && state.mode == Playback::Playing {
            state.mode = Playback::Paused;
        }
    }

    pub fn resume_player(&mut self, entity: Entity) {
        if let Some(state) = self.players.get_mut(&entity) && state.mode == Playback::Paused {
            state.mode = Playback::Playing;
        }
    }

    pub fn stop_player(world: &mut World, entity: Entity) {
        if !world.contains_resource::<Self>() { return; }
        world.resource_scope(|world, mut runtime: Mut<Self>| {
            if let Some(state) = runtime.players.get_mut(&entity) { state.mode = Playback::Stopped; }
            runtime.publish(world, false);
        });
    }

    pub fn steps(&self) -> u64 { self.steps }

    pub fn frame(&self, entity: Entity) -> Option<&AnimationFrame2D> { self.players.get(&entity)?.frame.as_ref() }

    pub fn pose(&self) -> &AnimationPose2D { &self.pose }

    pub fn assets(&self) -> &AnimationAssets2D { &self.assets }

    pub fn assets_mut(&mut self) -> &mut AnimationAssets2D { &mut self.assets }

    /// New diagnostics only. The pose also exposes active faults for an Inspector to poll.
    pub fn take_diagnostics(&mut self) -> Vec<AnimationDiagnostic2D> { std::mem::take(&mut self.diagnostics) }

    pub fn animator_mut(&mut self, entity: Entity) -> Option<&mut AnimatorController> {
        let Clock::Animator(_, controller) = &mut self.players.get_mut(&entity)?.clock else { return None };
        Some(controller)
    }

    pub(crate) fn capture_authored_channels(&self, target: Entity, record: &mut EntityRecord) {
        for property in TrackProperty2D::ALL {
            let channel = AnimationChannel2D { target, property };
            if let Some(baseline) = self.baselines.get(&channel) { channel.write_record(record, baseline); }
        }
    }

    fn publish(&mut self, world: &mut World, advance: bool) {
        let mut pose = AnimationPose2D::default();
        self.players.retain(|entity, _| world.get::<AnimationPlayer2D>(*entity).is_some());
        if world.query::<&AnimationPlayer2D>().iter(world).next().is_some() {
            for owner in crate::hierarchy::scene_preorder(world) {
                let Some(player) = world.get::<AnimationPlayer2D>(owner) else { continue };
                let fresh = self.players.get(&owner).is_none_or(|state| state.driver != player.driver);
                if fresh { self.players.insert(owner, PlayerState::new(player, &self.assets, self.fixed_dt)); }
                let state = self.players.get_mut(&owner).unwrap();
                if !player.enabled || state.mode == Playback::Stopped || !ancestry(world, owner).0 {
                    state.frame = None;
                    continue;
                }
                match state.sample(&self.assets, valid_speed(player.speed), advance && !fresh) {
                    Ok(Some((clip, guid, tick))) => pose.sample(world, owner, player, guid, clip.sample_at_tick(tick), self.assets.sprite_faults()),
                    Ok(None) => {}
                    Err((guid, detail)) => {
                        state.frame = None;
                        pose.motion_missing(owner, guid, detail);
                    }
                }
            }
        }

        self.baselines.retain(|channel, baseline| {
            if pose.drives(channel) { return true; }
            channel.write(world, baseline);
            false
        });
        for write in pose.writes() {
            if let Some(baseline) = write.channel.read(world) {
                self.baselines.entry(write.channel).or_insert(baseline);
                write.channel.write(world, &write.value);
            }
        }

        let mut previous: HashSet<AnimationFaultKey2D> = self.pose.diagnostics().iter().map(|diag| diag.key.clone()).collect();
        let active: HashSet<_> = pose.diagnostics().iter().map(|diag| &diag.key).collect();
        self.diagnostics.retain(|diag| active.contains(&diag.key));
        for diag in pose.diagnostics() {
            if previous.insert(diag.key.clone()) {
                tracing::warn!(fault = ?diag.key, winner = ?diag.winner, sprite = ?diag.sprite, detail = %diag.detail, "2D animation track skipped");
                self.diagnostics.push(diag.clone());
            }
        }
        pose.publish_visuals(world, Some);
        self.pose = pose;
    }
}

fn fixed_step(world: &mut World) {
    if world.contains_resource::<AnimationRuntime2D>() {
        world.resource_scope(|world, mut runtime: Mut<AnimationRuntime2D>| {
            runtime.steps += 1;
            runtime.publish(world, true);
        });
    }
}
