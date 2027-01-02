//! Editor and Player share one fixed-step playback session.

use super::{AnimationAssets2D, AnimationChannel2D, AnimationDiagnostic2D, AnimationDriver2D, AnimationEventDelivery2D, AnimationEventSummary2D, AnimationPlayer2D, AnimationPose2D, AnimationValue2D,
    events::{self, EventTrace, PendingAnimationEvents2D}, pose::ancestry, valid_speed};
use crate::{EntityRecord, sprite_parts_2d::{PreparedSpriteParts2D, SpritePartRuntime2D}};
use bevy_ecs::prelude::*;
use me_anim::{AnimatorParamValue, anim2d::{ControllerRef, FixedClock2D, GenericProperty, TrackProperty2D}, controller::AnimatorController};
use me_app::{App, Plugin, Stage, Time};
use me_base::AssetGuid;
use me_render::QuadVisualOverrides2D;
use std::{collections::{HashMap, HashSet}, mem::{Discriminant, discriminant}};

mod player;
mod readout;
use player::{Playback, PlayerState};
pub use readout::*;

pub struct AnimationPlugin2D;

impl Plugin for AnimationPlugin2D {
    fn name(&self) -> &'static str { "me.scene.animation2d" }

    fn build(&self, app: &mut App) {
        app.add_systems(Stage::FixedUpdate, (take_part_requests.before(me_script::ScriptFixedUpdate).before(me_script::ScriptPhysicsEvents)
            .before(me_app::PhysicsFixedUpdate).before(me_app::ParticleFixedUpdate2D),
            fixed_step.after(me_script::ScriptFixedUpdate).after(me_script::ScriptPhysicsEvents)).chain())
            .add_systems(Stage::Animation, AnimationRuntime2D::refresh)
            .add_systems(Stage::PostUpdate, me_render::sprite_ik::solve_sprite_ik_2d_system.after(me_ecs::propagate_transforms_system));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnimationFrame2D {
    pub state: Option<String>,
    pub clip: Option<AssetGuid>,
    pub tick: Option<f64>,
}

#[derive(Resource, Default)]
struct PendingAnimatorWrites(HashMap<Entity, AnimatorWrites>);

impl PendingAnimatorWrites {
    fn discard(world: &mut World, entity: Entity) {
        if let Some(mut pending) = world.get_resource_mut::<Self>() { pending.0.remove(&entity); }
    }
}

struct AnimatorWrites {
    reference: ControllerRef,
    values: HashMap<(String, Discriminant<AnimatorParamValue>), AnimatorParamValue>,
}

impl AnimatorWrites {
    fn apply(self, animator: &mut AnimatorController) {
        for ((name, _), value) in self.values { animator.set_parameter(&name, value); }
    }
}

#[derive(Resource)]
pub struct AnimationRuntime2D {
    fixed_dt: f64,
    steps: u64,
    assets: AnimationAssets2D,
    players: HashMap<Entity, PlayerState>,
    pending_restarts: HashMap<Entity, PlayerState>,
    baselines: HashMap<AnimationChannel2D, AnimationValue2D>,
    light2d_inner_baselines: HashMap<Entity, f32>,
    rotation_baselines: HashMap<Entity, [f32; 4]>,
    diagnostics: Vec<AnimationDiagnostic2D>,
    tree_diagnostics: Vec<BlendTreeDiagnostic2D>,
    pose: AnimationPose2D,
    pub(super) events: EventTrace,
    has_event_clips: bool,
    prepared_parts: PreparedSpriteParts2D,
    ignored_shared_tracks: std::collections::HashSet<(Entity, bool)>,
    initial_events_dispatched: bool,
    cached_preorder: Vec<Entity>,
    cached_preorder_rev: Option<u64>,
    cached_preorder_hash: Option<u64>,
}

impl AnimationRuntime2D {
    pub(crate) fn add_scene(world: &mut World, assets: AnimationAssets2D) {
        if let Some(mut runtime) = world.get_resource_mut::<Self>() {
            runtime.assets.extend(assets);
            runtime.has_event_clips = runtime.assets.has_events();
            Self::refresh(world);
        } else {
            Self::begin(world, assets);
        }
    }

    pub(crate) fn remove_scene(world: &mut World, entities: &HashSet<Entity>) {
        if !world.contains_resource::<Self>() { return; }
        world.resource_scope(|world, mut runtime: Mut<Self>| {
            runtime.assets.retain_scene_motions(world);
            runtime.has_event_clips = runtime.assets.has_events();
            runtime.events.remove_scene(entities);
            runtime.tree_diagnostics.retain(|fault| !entities.contains(&fault.player));
            runtime.ignored_shared_tracks.retain(|(entity, _)| !entities.contains(entity));
            runtime.publish(world, false, None);
        });
    }

    pub(crate) fn dispatch_scene_initial_events(world: &mut World, entities: &HashSet<Entity>) {
        if world.get_resource::<Self>().is_none_or(|runtime| !runtime.has_event_clips)
            || world.get_non_send::<me_script::ScriptHost>().is_none_or(|host| !host.enabled || host.debugger_stopped()) { return; }
        let (step, pending) = world.resource_scope(|world, mut runtime: Mut<Self>| {
            let mut pending = PendingAnimationEvents2D::for_scene(entities.clone());
            runtime.publish(world, false, Some(&mut pending));
            (runtime.steps, pending)
        });
        events::dispatch(world, step, pending);
    }

    /// Start a session and publish F0 immediately, before any input, layout or extraction.
    /// As part of loading, the host validates Sprite sources or performs strict GPU preflight.
    pub fn begin(world: &mut World, assets: AnimationAssets2D) {
        if world.contains_resource::<Self>() { Self::stop(world); } else { Self::release_pose(world); }
        SpritePartRuntime2D::begin(world);
        let fixed_dt = world.get_resource::<Time>().map_or(FixedClock2D::DEFAULT_DT, |time| FixedClock2D::host_fixed_dt(time.fixed_dt));
        let has_event_clips = assets.has_events();
        world.insert_resource(Self { fixed_dt, steps: 0, assets, players: HashMap::new(), pending_restarts: HashMap::new(), baselines: HashMap::new(),
            light2d_inner_baselines: HashMap::new(), rotation_baselines: HashMap::new(), diagnostics: Vec::new(),
            pose: AnimationPose2D::default(), events: EventTrace::default(), tree_diagnostics: Vec::new(), has_event_clips, prepared_parts: Default::default(),
            initial_events_dispatched: false, ignored_shared_tracks: Default::default(), cached_preorder: Vec::new(), cached_preorder_rev: None, cached_preorder_hash: None });
        Self::refresh(world);
    }

    /// Release the effective channels and discard session clocks and asset data.
    pub fn stop(world: &mut World) {
        world.remove_resource::<PendingAnimatorWrites>();
        Self::release_pose(world);
    }

    fn release_pose(world: &mut World) {
        world.remove_resource::<QuadVisualOverrides2D>();
        if let Some(session) = world.remove_resource::<Self>() {
            for (channel, value) in session.baselines { channel.write(world, &value); }
            for (target, inner) in session.light2d_inner_baselines {
                if let Some(mut light) = world.get_mut::<me_render::Light2D>(target) { light.inner_radius = inner; }
            }
            for (target, rotation) in session.rotation_baselines {
                if let Some(mut tr) = world.get_mut::<me_ecs::LocalTransform>(target) { tr.rotation = rotation; }
            }
            AnimationPose2D::default().publish_bone_poses(world, Some);
        }
        SpritePartRuntime2D::stop(world);
    }

    /// Re-evaluate against the current hierarchy and bindings without advancing a clock.
    pub fn refresh(world: &mut World) {
        if world.contains_resource::<Self>() {
            world.resource_scope(|world, mut runtime: Mut<Self>| runtime.publish(world, false, None));
        }
    }

    /// Run after Play scripts are ready and the host has loaded the motion assets.
    pub fn dispatch_initial_events(world: &mut World) {
        if world.get_resource::<Self>().is_none_or(|runtime| runtime.initial_events_dispatched || runtime.steps != 0)
            || world.get_non_send::<me_script::ScriptHost>().is_none_or(|host| !host.enabled || host.debugger_stopped()) { return; }
        let pending = world.resource_scope(|world, mut runtime: Mut<Self>| {
            runtime.initial_events_dispatched = true;
            let mut pending = PendingAnimationEvents2D::default();
            if runtime.has_event_clips { runtime.publish(world, false, Some(&mut pending)); }
            pending
        });
        events::dispatch(world, 0, pending);
    }

    pub fn play(world: &mut World, entity: Entity) {
        if !world.contains_resource::<Self>() { return; }
        world.resource_scope(|world, mut runtime: Mut<Self>| {
            if let Some(player) = world.get::<AnimationPlayer2D>(entity) {
                runtime.pending_restarts.remove(&entity);
                if let Some(state) = runtime.players.get_mut(&entity) && state.mode == Playback::Paused && state.driver == player.driver {
                    state.mode = Playback::Playing;
                } else {
                    let mut state = PlayerState::new(player, &runtime.assets, runtime.fixed_dt, entity);
                    state.mode = Playback::Playing;
                    runtime.players.insert(entity, state);
                }
            }
            runtime.publish(world, false, None);
        });
    }

    /// Re-arm the playhead without publishing a pose or dispatching inside a script callback.
    pub fn restart_player(world: &mut World, entity: Entity) {
        // Replay recreates the graph with its authored defaults. Drop writes made before
        // this command even if the first pose of a newly bound driver has yet to publish.
        PendingAnimatorWrites::discard(world, entity);
        Self::restart(world, entity, None);
    }

    pub(crate) fn restart_tracked_once(world: &mut World, entity: Entity, run: u64) {
        Self::restart(world, entity, Some(run));
    }

    fn restart(world: &mut World, entity: Entity, run: Option<u64>) {
        if !world.contains_resource::<Self>() { return; }
        world.resource_scope(|world, mut runtime: Mut<Self>| {
            if let Some(player) = world.get::<AnimationPlayer2D>(entity) {
                let mut state = PlayerState::new(player, &runtime.assets, runtime.fixed_dt, entity);
                if let Some(run) = run {
                    let super::AnimationDriver2D::Timeline(reference) = &player.driver else { return; };
                    if !runtime.assets.clip(reference).is_ok_and(|clip| clip.wrap_mode == me_anim::anim2d::WrapMode2D::Once) { return; }
                    state.tracked_run = Some(me_script::ScriptAnimationRun { run, finished: false });
                }
                state.mode = Playback::Playing;
                if state.is_layered() {
                    runtime.pending_restarts.insert(entity, state);
                } else {
                    runtime.pending_restarts.remove(&entity);
                    runtime.players.insert(entity, state);
                }
            }
        });
    }

    pub fn pause_player(&mut self, entity: Entity) {
        if let Some(state) = self.player_input(entity) && state.mode == Playback::Playing {
            state.mode = Playback::Paused;
        }
    }

    pub fn resume_player(&mut self, entity: Entity) {
        if let Some(state) = self.player_input(entity) && state.mode == Playback::Paused {
            state.mode = Playback::Playing;
        }
    }

    /// Advance one fixed step on the next animation stage, then remain paused.
    pub fn step_player(&mut self, entity: Entity) {
        if let Some(state) = self.player_input(entity) { state.request_step(); }
    }

    pub fn stop_player(world: &mut World, entity: Entity) {
        if !world.contains_resource::<Self>() { return; }
        world.resource_scope(|world, mut runtime: Mut<Self>| {
            runtime.pending_restarts.remove(&entity);
            if let Some(state) = runtime.players.get_mut(&entity) { state.stop(); }
            runtime.publish(world, false, None);
        });
    }

    pub fn steps(&self) -> u64 { self.steps }

    pub fn event_summary(&self) -> AnimationEventSummary2D {
        AnimationEventSummary2D { steps: self.steps, ..self.events.summary }
    }

    pub fn report_event_summary(world: &World) {
        if let Some(runtime) = world.get_resource::<Self>().filter(|runtime| runtime.has_event_clips) {
            println!("{}", runtime.event_summary());
        }
    }

    pub(super) fn event_player_active(&self, entity: Entity) -> bool {
        self.players.get(&entity).is_some_and(|state| state.mode != Playback::Stopped)
    }

    pub fn frame(&self, entity: Entity) -> Option<&AnimationFrame2D> { self.players.get(&entity)?.frame.as_ref() }

    pub(crate) fn tracked_run(&self, entity: Entity, player: &AnimationPlayer2D) -> Option<me_script::ScriptAnimationRun> {
        let state = self.players.get(&entity)?;
        (player.enabled && state.driver == player.driver).then_some(state.tracked_run).flatten()
    }

    /// The last fixed-step animator readout, retained across rendering and Pause.
    pub fn animator_fixed_frame(&self, entity: Entity) -> Option<&AnimatorFixedFrame2D> {
        let player = self.players.get(&entity)?;
        player.frame.as_ref()?;
        player.fixed_frame()
    }

    /// Applied weight and overlay state from the last published player step.
    pub fn override_fixed_frame(&self, entity: Entity) -> Option<&AnimatorOverrideFrame2D> {
        self.players.get(&entity)?.override_fixed_frame()
    }

    /// Queue a layer weight for the next active fixed step. Invalid inputs retain the last request.
    pub fn set_override_weight(&mut self, entity: Entity, weight: f32) -> bool {
        self.player_input(entity).is_some_and(|state| state.set_override_weight(weight))
    }

    /// Successful script deliveries for the current fixed step, in dispatch order across players.
    pub fn delivered_events(&self) -> &[AnimationEventDelivery2D] { &self.events.delivered }

    /// Session diagnostics deduplicated by player, controller, state and fault kind.
    pub fn blend_tree_diagnostics(&self) -> &[BlendTreeDiagnostic2D] { &self.tree_diagnostics }

    pub fn pose(&self) -> &AnimationPose2D { &self.pose }

    pub fn assets(&self) -> &AnimationAssets2D { &self.assets }

    pub fn assets_mut(&mut self) -> &mut AnimationAssets2D { &mut self.assets }

    /// New diagnostics only. The pose also exposes active faults for an Inspector to poll.
    pub fn take_diagnostics(&mut self) -> Vec<AnimationDiagnostic2D> { std::mem::take(&mut self.diagnostics) }

    pub fn animator_mut(&mut self, entity: Entity) -> Option<&mut AnimatorController> {
        self.player_input(entity)?.animator_mut()
    }

    pub(crate) fn apply_animator_parameter(world: &mut World, entity: Entity, name: String, value: AnimatorParamValue) {
        if let Some(player) = world.get::<AnimationPlayer2D>(entity)
            && let AnimationDriver2D::Animator(reference) = &player.driver
            && (reference.guid != AssetGuid::ZERO || !reference.path.is_empty()) {
            let state = world.get_resource::<Self>().and_then(|runtime| runtime.pending_restarts.get(&entity).or_else(|| runtime.players.get(&entity)));
            if let Some(state) = state.filter(|state| state.driver == player.driver) {
                if state.animator().is_some() {
                    PendingAnimatorWrites::discard(world, entity);
                    world.resource_mut::<Self>().animator_mut(entity).unwrap().set_parameter(&name, value);
                    return;
                }
            } else {
                // Scripts can run before the first pose of the session, a new player or a replacement driver.
                let reference = reference.clone();
                let mut pending = world.get_resource_or_insert_with(PendingAnimatorWrites::default);
                let writes = pending.0.entry(entity).or_insert_with(|| AnimatorWrites { reference: reference.clone(), values: HashMap::new() });
                if writes.reference != reference { *writes = AnimatorWrites { reference, values: HashMap::new() }; }
                // A wrong-type write must not hide a valid value before the controller declares its type.
                writes.values.insert((name, discriminant(&value)), value);
                return;
            }
        }
        PendingAnimatorWrites::discard(world, entity);
        if let Some(mut animator) = world.get_mut::<AnimatorController>(entity) {
            animator.set_parameter(&name, value);
        }
    }

    fn player_input(&mut self, entity: Entity) -> Option<&mut PlayerState> {
        self.pending_restarts.get_mut(&entity).or_else(|| self.players.get_mut(&entity))
    }

    #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "devtools-probes")))]
    pub(super) fn animator_evidence(&self, entity: Entity) -> Option<(&AnimatorController, &[super::AnimationWrite2D])> {
        let player = self.players.get(&entity)?;
        Some((player.animator()?, player.frozen_source()))
    }

    pub(crate) fn capture_authored_channels(&self, target: Entity, record: &mut EntityRecord) {
        let generic = GenericProperty::ALL.into_iter().map(TrackProperty2D::Generic);
        for property in TrackProperty2D::ALL.into_iter().chain(generic) {
            let channel = AnimationChannel2D { target, property };
            if let Some(baseline) = self.baselines.get(&channel) { channel.write_record(record, baseline); }
        }
        if let Some(&inner) = self.light2d_inner_baselines.get(&target)
            && let Some(light) = &mut record.light_2d
        {
            light.inner_radius = inner;
        }
        if let Some(&rotation) = self.rotation_baselines.get(&target) {
            record.rotation = rotation;
        }
    }

    fn publish(&mut self, world: &mut World, advance: bool, mut pending: Option<&mut PendingAnimationEvents2D>) {
        if pending.is_some() { crate::record_keys::assign_document_ids(world); }
        let mut pose = AnimationPose2D::default();
        let mut inputs = world.remove_resource::<PendingAnimatorWrites>();
        let mut fallback = Vec::new();
        self.players.retain(|entity, _| world.get::<AnimationPlayer2D>(*entity).is_some());
        self.pending_restarts.retain(|entity, state| world.get::<AnimationPlayer2D>(*entity).is_some_and(|player| state.driver == player.driver));
        if crate::hierarchy::has_live_component::<AnimationPlayer2D>(world) {
            let rev = world
                .get_resource::<crate::hierarchy::HierarchyOrderRevision>()
                .map(|r| r.0);
            let live_count = world.query::<&AnimationPlayer2D>().iter(world).count();
            let same_players = !self.cached_preorder.is_empty()
                && self.cached_preorder.len() == live_count
                && self.cached_preorder.iter().all(|e| world.get::<AnimationPlayer2D>(*e).is_some());
            let ancestor_hash = if same_players {
                crate::hierarchy::preorder_ancestor_hash(world, &self.cached_preorder)
            } else {
                None
            };
            let can_reuse = same_players
                && self.cached_preorder_rev == rev
                && self.cached_preorder_hash.is_some()
                && self.cached_preorder_hash == ancestor_hash;
            if !can_reuse {
                self.cached_preorder.clear();
                self.cached_preorder.extend(
                    crate::hierarchy::scene_preorder(world)
                        .into_iter()
                        .filter(|&e| world.get::<AnimationPlayer2D>(e).is_some()),
                );
                self.cached_preorder_rev = rev;
                self.cached_preorder_hash =
                    crate::hierarchy::preorder_ancestor_hash(world, &self.cached_preorder);
            }
            for i in 0..self.cached_preorder.len() {
                let owner = self.cached_preorder[i];
                let Some(player) = world.get::<AnimationPlayer2D>(owner) else { continue };
                let mut fresh = self.players.get(&owner).is_none_or(|state| state.driver != player.driver);
                if advance && let Some(state) = self.pending_restarts.remove(&owner) {
                    self.players.insert(owner, state);
                    fresh = true;
                } else if fresh { self.players.insert(owner, PlayerState::new(player, &self.assets, self.fixed_dt, owner)); }
                let state = self.players.get_mut(&owner).unwrap();
                if let Some(input) = inputs.as_mut().and_then(|pending| pending.0.remove(&owner))
                    && matches!(&player.driver, AnimationDriver2D::Animator(reference) if reference == &input.reference) {
                    if let Some(animator) = state.animator_mut() { input.apply(animator); }
                    else { fallback.push((owner, input)); }
                }
                if !player.enabled || state.mode == Playback::Stopped || !ancestry(world, owner).0 {
                    state.frame = None;
                    continue;
                }
                let playing = state.playing_this_step(advance);
                let sweep = pending.as_deref_mut().filter(|pending| pending.includes(owner)).map(|pending| pending.player(owner, world));
                if state.frame.is_some() && state.is_layered() && (!playing || !advance && sweep.is_none()) {
                    state.publish_frozen(&mut pose, world);
                    continue;
                }
                if !playing && state.holds_pose() && state.frame.is_some() {
                    if advance { state.clear_transition_boundaries(); }
                    state.publish_frozen(&mut pose, world);
                    continue;
                }
                let advance_player = advance && playing && !fresh;
                let publish_step = state.frame.is_none() || advance_player;
                match state.sample(&self.assets, owner, valid_speed(player.speed), advance_player, playing, sweep) {
                    Ok(sample) => {
                        state.publish_pose(&mut pose, world, owner, player, sample, &self.assets, &self.baselines);
                        if publish_step { state.set_override_step(self.steps); }
                    }
                    Err((guid, detail)) => {
                        state.frame = None;
                        state.tracked_run = None;
                        pose.motion_missing(owner, guid, detail);
                    }
                }
                for fault in state.take_tree_faults() {
                    let layer = matches!(fault.kind, BlendTreeFault2D::InvalidOverrideLayer | BlendTreeFault2D::InvalidOverrideWeight);
                    if !self.tree_diagnostics.iter().any(|prior| (layer || prior.player == fault.player) && prior.controller == fault.controller
                        && prior.state == fault.state && prior.kind == fault.kind
                        && (!(layer || fault.kind == BlendTreeFault2D::InvalidSubStateMachine) || prior.detail == fault.detail)) {
                        tracing::warn!(player = ?fault.player, detail = %fault.detail, "2D Animator diagnostic");
                        self.tree_diagnostics.push(fault);
                    }
                }
            }
        }

        for (owner, input) in fallback {
            if let Some(mut animator) = world.get_mut::<AnimatorController>(owner) { input.apply(&mut animator); }
        }
        self.baselines.retain(|channel, baseline| {
            if pose.drives(channel) { return true; }
            channel.write(world, baseline);
            match channel.property {
                TrackProperty2D::Generic(GenericProperty::Light2DRadius) => {
                    if let Some(inner) = self.light2d_inner_baselines.remove(&channel.target)
                        && let Some(mut light) = world.get_mut::<me_render::Light2D>(channel.target)
                    {
                        light.inner_radius = inner;
                    }
                }
                TrackProperty2D::Generic(GenericProperty::LocalRotationZ) => {
                    if let Some(rotation) = self.rotation_baselines.remove(&channel.target)
                        && let Some(mut tr) = world.get_mut::<me_ecs::LocalTransform>(channel.target)
                    {
                        tr.rotation = rotation;
                    }
                }
                _ => {}
            }
            false
        });
        for write in pose.writes() {
            if let Some(baseline) = write.channel.read(world) {
                if !self.baselines.contains_key(&write.channel) {
                    match write.channel.property {
                        TrackProperty2D::Generic(GenericProperty::Light2DRadius) => {
                            if let Some(light) = world.get::<me_render::Light2D>(write.channel.target) {
                                self.light2d_inner_baselines.entry(write.channel.target).or_insert(light.inner_radius);
                            }
                        }
                        TrackProperty2D::Generic(GenericProperty::LocalRotationZ) => {
                            if let Some(tr) = world.get::<me_ecs::LocalTransform>(write.channel.target) {
                                self.rotation_baselines.entry(write.channel.target).or_insert(tr.rotation);
                            }
                        }
                        _ => {}
                    }
                    self.baselines.insert(write.channel, baseline);
                }
                write.channel.write(world, &write.value);
            }
        }

        self.diagnostics.retain(|diag| pose.has_fault(diag));
        for diag in pose.diagnostics() {
            let fresh = if diag.key.kind == super::AnimationFaultKind2D::SharedSpriteTrackIgnored {
                diag.target.is_some_and(|target| self.ignored_shared_tracks.insert((target, diag.key.property == Some(TrackProperty2D::SpriteFrame))))
            } else { !self.pose.has_fault(diag) };
            if fresh {
                tracing::warn!(fault = ?diag.key, winner = ?diag.winner, sprite = ?diag.sprite, detail = %diag.detail, "2D animation track skipped");
                self.diagnostics.push(diag.clone());
            }
        }
        pose.publish_visuals(world, Some);
        pose.publish_bone_poses(world, Some);
        if !advance { SpritePartRuntime2D::refresh_pose(world); }
        self.pose = pose;
    }
}

fn take_part_requests(world: &mut World) {
    if world.contains_resource::<AnimationRuntime2D>() {
        let prepared = SpritePartRuntime2D::take_step(world);
        world.resource_mut::<AnimationRuntime2D>().prepared_parts = prepared;
    }
}

fn fixed_step(world: &mut World) {
    if world.contains_resource::<AnimationRuntime2D>() {
        let (step, pending, prepared) = world.resource_scope(|world, mut runtime: Mut<AnimationRuntime2D>| {
            let fixed_dt = world.get_resource::<Time>().map_or(FixedClock2D::DEFAULT_DT, |time| FixedClock2D::host_fixed_dt(time.fixed_dt));
            if runtime.fixed_dt != fixed_dt {
                runtime.fixed_dt = fixed_dt;
                for player in runtime.players.values_mut() { player.set_fixed_dt(fixed_dt); }
                for player in runtime.pending_restarts.values_mut() { player.set_fixed_dt(fixed_dt); }
            }
            runtime.steps += 1;
            runtime.events.delivered.clear();
            let mut pending = PendingAnimationEvents2D::default();
            let dispatch = runtime.initial_events_dispatched && runtime.has_event_clips;
            runtime.publish(world, true, dispatch.then_some(&mut pending));
            (runtime.steps, pending, std::mem::take(&mut runtime.prepared_parts))
        });
        SpritePartRuntime2D::commit_step(world, prepared);
        events::dispatch(world, step, pending);
    }
}
