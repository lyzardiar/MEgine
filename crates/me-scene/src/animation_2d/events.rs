//! The fixed-step queue owns its payloads so scripts can freely access the animation runtime.

use super::{AnimationPlayer2D, AnimationRuntime2D, pose::ancestry};
use crate::{SceneName, record_keys::record_id};
use bevy_ecs::prelude::*;
use me_anim::anim2d::{AnimationClip2D, AnimationEventMarker2D, AnimationEventParam2D, ClipEventCursor2D, ClipEventSweep2D,
    ClipTiming2D, MAX_EVENTS_PER_STEP_PER_PLAYER, sweep_initial_head_2d, sweep_interval_2d};
use me_base::AssetGuid;
use me_script::{ScriptAnimationEventContext, ScriptAnimationEventOutcome, ScriptAnimationEventParam, ScriptAnimationEventSlotOutcome, call_animation_event};
use std::{collections::HashSet, fmt};

#[derive(Default)]
pub(super) struct PendingAnimationEvents2D {
    markers: Vec<PendingEvent>,
    capped: Vec<(Entity, AssetGuid)>,
    scene: Option<HashSet<Entity>>,
}

struct PendingEvent {
    player: Entity,
    player_id: u64,
    player_name: String,
    clip: AssetGuid,
    clip_name: String,
    state: Option<String>,
    layer: AnimationEventLayer2D,
    idx: usize,
    marker: AnimationEventMarker2D,
}

impl PendingAnimationEvents2D {
    pub fn for_scene(scene: HashSet<Entity>) -> Self { Self { scene: Some(scene), ..Self::default() } }

    pub fn includes(&self, entity: Entity) -> bool { self.scene.as_ref().is_none_or(|scene| scene.contains(&entity)) }

    pub fn player<'a>(&'a mut self, player: Entity, world: &'a World) -> PlayerSweep<'a> {
        PlayerSweep { player, world, remaining: MAX_EVENTS_PER_STEP_PER_PLAYER, layer: AnimationEventLayer2D::Base, muted: false, queue: self }
    }
}

pub(super) struct PlayerSweep<'a> {
    player: Entity,
    world: &'a World,
    remaining: usize,
    layer: AnimationEventLayer2D,
    muted: bool,
    queue: &'a mut PendingAnimationEvents2D,
}

impl PlayerSweep<'_> {
    pub fn set_layer(&mut self, layer: AnimationEventLayer2D, muted: bool) {
        self.layer = layer;
        self.muted = muted;
    }

    pub fn head(&mut self, cursor: &mut ClipEventCursor2D, guid: AssetGuid, clip: &AnimationClip2D, state: Option<&str>) {
        self.append(guid, clip, state, sweep_initial_head_2d(&clip.events, cursor, if self.muted { 0 } else { self.remaining }));
    }

    pub fn interval(&mut self, cursor: &mut ClipEventCursor2D, guid: AssetGuid, clip: &AnimationClip2D, state: Option<&str>,
        timing: ClipTiming2D, end: f64, reentry: bool) {
        self.append(guid, clip, state, sweep_interval_2d(&clip.events, timing, cursor, end, reentry, if self.muted { 0 } else { self.remaining }));
    }

    fn append(&mut self, guid: AssetGuid, clip: &AnimationClip2D, state: Option<&str>, swept: ClipEventSweep2D) {
        if self.muted { return; }
        self.remaining -= swept.event_indices.len();
        if swept.truncated { self.queue.capped.push((self.player, guid)); }
        if swept.event_indices.is_empty() { return; }
        let player_id = record_id(self.world, self.player);
        let player_name = name(self.world, self.player);
        self.queue.markers.extend(swept.event_indices.into_iter().map(|idx| PendingEvent {
            player: self.player, player_id, player_name: player_name.clone(), clip: guid,
            clip_name: clip.name.clone(), state: state.map(str::to_owned), layer: self.layer, idx, marker: clip.events[idx].clone(),
        }));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnimationEventSummary2D {
    pub steps: u64,
    pub dispatched: u64,
    pub slot_commits: u64,
    pub slot_rollbacks: u64,
    pub skipped: u64,
    pub warnings: u64,
}

impl fmt::Display for AnimationEventSummary2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AnimEventSummary2D steps={} dispatched={} slot_commits={} slot_rollbacks={} skipped={} warnings={}",
            self.steps, self.dispatched, self.slot_commits, self.slot_rollbacks, self.skipped, self.warnings)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FaultKind { PlayerInactive, BindingMissing, TargetMissing, TargetInactive, NoEnabledScript, MissingEventHandler }

#[derive(PartialEq, Eq, Hash)]
struct FaultKey {
    player: Entity,
    clip: AssetGuid,
    slot: u32,
    target_id: Option<u64>,
    function: String,
    kind: FaultKind,
}

#[derive(Default)]
pub(super) struct EventTrace {
    pub summary: AnimationEventSummary2D,
    pub delivered: Vec<AnimationEventDelivery2D>,
    faults: HashSet<FaultKey>,
    capped: HashSet<(Entity, AssetGuid)>,
}

impl EventTrace {
    pub fn remove_scene(&mut self, entities: &HashSet<Entity>) {
        self.delivered.retain(|event| !entities.contains(&event.player));
        self.faults.retain(|fault| !entities.contains(&fault.player));
        self.capped.retain(|(entity, _)| !entities.contains(entity));
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnimationEventLayer2D { Base, Override, Timeline }

#[derive(Clone, Debug, PartialEq)]
pub struct AnimationEventDelivery2D {
    pub sequence: u64,
    pub step: u64,
    pub player: Entity,
    pub player_id: u64,
    pub target_id: u64,
    pub state: Option<String>,
    pub layer: AnimationEventLayer2D,
    pub clip: AssetGuid,
    pub marker_index: usize,
    pub committed_script_slots: Vec<u32>,
    pub marker: AnimationEventMarker2D,
}

pub(super) fn dispatch(world: &mut World, step: u64, queue: PendingAnimationEvents2D) {
    if queue.markers.is_empty() && queue.capped.is_empty() { return; }
    for (player, clip) in queue.capped {
        let id = record_id(world, player);
        let mut runtime = world.resource_mut::<AnimationRuntime2D>();
        if runtime.events.capped.insert((player, clip)) {
            tracing::warn!(player_id = id, %clip, step, limit = MAX_EVENTS_PER_STEP_PER_PLAYER, "2D animation event budget exhausted");
        }
    }
    for event in queue.markers {
        if world.get_non_send::<me_script::ScriptHost>().is_some_and(me_script::ScriptHost::debugger_stopped) { break; }
        dispatch_event(world, step, event);
    }
}

fn resolve(world: &World, event: &PendingEvent) -> Result<(Entity, u64), (FaultKind, Option<u64>)> {
    let Some(player) = world.get::<AnimationPlayer2D>(event.player).filter(|player| player.enabled) else {
        return Err((FaultKind::PlayerInactive, None));
    };
    if !ancestry(world, event.player).0 || world.get_resource::<AnimationRuntime2D>().is_none_or(|r| !r.event_player_active(event.player)) {
        return Err((FaultKind::PlayerInactive, None));
    }
    let entity = if event.marker.slot == 0 { event.player } else {
        let binding = player.bindings().get(&event.marker.slot).ok_or((FaultKind::BindingMissing, None))?;
        binding.target(world).ok_or((FaultKind::TargetMissing, Some(binding.stable_id())))?
    };
    let id = record_id(world, entity);
    ancestry(world, entity).0.then_some((entity, id)).ok_or((FaultKind::TargetInactive, Some(id)))
}

fn dispatch_event(world: &mut World, step: u64, event: PendingEvent) {
    let player = &event.player_name;
    let player_id = event.player_id;
    let (target, target_id) = match resolve(world, &event) {
        Ok(target) => target,
        Err((kind, id)) => { skip(world, step, &event, Some(kind), id); return; }
    };
    let target_name = name(world, target);
    let marker = &event.marker;
    let param = match &marker.param {
        AnimationEventParam2D::None => ScriptAnimationEventParam::None,
        AnimationEventParam2D::Int(value) => ScriptAnimationEventParam::Int(*value),
        AnimationEventParam2D::Float(value) => ScriptAnimationEventParam::Float(*value),
        AnimationEventParam2D::Bool(value) => ScriptAnimationEventParam::Bool(*value),
        AnimationEventParam2D::String(value) => ScriptAnimationEventParam::String(value.clone()),
    };
    let context = ScriptAnimationEventContext { player: event.player, clip_name: &event.clip_name,
        state_name: event.state.as_deref(), tick: marker.tick, slot: marker.slot };
    let receipt = call_animation_event(world, target, &marker.function, &param, context);
    use ScriptAnimationEventOutcome::*;
    let reason = match receipt.outcome {
        Dispatched => None,
        NoEnabledScript => Some(FaultKind::NoEnabledScript),
        MissingEventHandler => Some(FaultKind::MissingEventHandler),
        SkippedFaultedSlots => None,
    };
    if receipt.outcome != Dispatched {
        skip(world, step, &event, reason, Some(target_id));
        return;
    }
    let mut runtime = world.resource_mut::<AnimationRuntime2D>();
    let trace = &mut runtime.events;
    trace.summary.dispatched += 1;
    let seq = trace.summary.dispatched;
    trace.delivered.push(AnimationEventDelivery2D { sequence: seq, step, player: event.player, player_id, target_id,
        state: event.state.clone(), layer: event.layer, clip: event.clip, marker_index: event.idx, marker: marker.clone(),
        committed_script_slots: receipt.slots.iter().filter_map(|slot| matches!(slot.outcome, ScriptAnimationEventSlotOutcome::Committed { .. }).then_some(slot.slot_id)).collect() });
    let mut commits = 0;
    let mut rollbacks = 0;
    for slot in receipt.slots {
        let sub = commits + rollbacks;
        let (status, ops, error) = match &slot.outcome {
            ScriptAnimationEventSlotOutcome::Committed { ops } => { commits += 1; ("COMMIT", *ops, "-") }
            ScriptAnimationEventSlotOutcome::RolledBack { ops, fault } => { rollbacks += 1; ("ROLLBACK", *ops, fault.message.as_str()) }
            _ => continue,
        };
        println!("AnimEventSlot2D seq={seq} sub={sub} step={step} target={target_name:?} target_id={target_id} script_slot_idx={} script_slot_id={} fn={:?} status={status} ops={ops} error={error:?}",
            slot.slot_index, slot.slot_id, marker.function);
    }
    if commits != 0 {
        trace.faults.retain(|fault| fault.player != event.player || fault.clip != event.clip || fault.slot != marker.slot || fault.function != marker.function);
    }
    trace.summary.slot_commits += commits;
    trace.summary.slot_rollbacks += rollbacks;
    println!("AnimEvent2D seq={seq} step={step} player={player:?} player_id={player_id} state={} clip={:?} tick={} idx={} slot={} target={target_name:?} target_id={target_id} fn={:?} param={} slots_ok={commits} slots_err={rollbacks}",
        OptionalText(event.state.as_deref()), event.clip_name, marker.tick, event.idx, marker.slot, marker.function, Param(&marker.param));
}

fn name(world: &World, entity: Entity) -> String {
    world.get::<SceneName>(entity).map_or_else(|| "<unnamed>".into(), |name| name.0.clone())
}

fn skip(world: &mut World, step: u64, event: &PendingEvent, kind: Option<FaultKind>, target_id: Option<u64>) {
    let mut runtime = world.resource_mut::<AnimationRuntime2D>();
    let trace = &mut runtime.events;
    trace.summary.skipped += 1;
    let Some(kind) = kind else { return; };
    let key = FaultKey { player: event.player, clip: event.clip, slot: event.marker.slot, target_id, function: event.marker.function.clone(), kind };
    if !trace.faults.insert(key) { return; }
    trace.summary.warnings += 1;
    println!("AnimEventWarn2D warn_seq={} step={step} kind={kind:?} player={:?} player_id={} state={} clip={:?} tick={} idx={} slot={} target_id={} fn={:?}",
        trace.summary.warnings, event.player_name, event.player_id, OptionalText(event.state.as_deref()), event.clip_name, event.marker.tick, event.idx, event.marker.slot,
        target_id.map_or_else(|| "-".to_owned(), |id| id.to_string()), event.marker.function);
}

struct OptionalText<'a>(Option<&'a str>);
impl fmt::Display for OptionalText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 { Some(value) => write!(f, "{value:?}"), None => f.write_str("-") }
    }
}

struct Param<'a>(&'a AnimationEventParam2D);
impl fmt::Display for Param<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            AnimationEventParam2D::None => f.write_str("none"),
            AnimationEventParam2D::Int(value) => write!(f, "int({value})"),
            AnimationEventParam2D::Float(value) => write!(f, "float({value:.6})"),
            AnimationEventParam2D::Bool(value) => write!(f, "bool({value})"),
            AnimationEventParam2D::String(value) => write!(f, "str({value:?})"),
        }
    }
}
