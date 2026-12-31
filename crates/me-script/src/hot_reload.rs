//! The Editor supplies observations and gates. Only the script fixed boundary can publish them.

use crate::{QuickJsVm, ScriptError, ScriptFault, ScriptFaultKind, ScriptHost, ScriptSlot, host_api::ScriptTime,
    lifecycle::{PlaySession, SlotKey, world_slots}, session::{ScriptDiagnostics, is_unassigned, origin, to_fault},
    source_revision::{ScriptDependencyGraph, ScriptReloadEntry, ScriptReloadGroup, ScriptSourceSnapshot}};
use me_ecs::{Entity, World};
use std::{collections::{BTreeMap, BTreeSet, HashSet, VecDeque}, path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, atomic::{AtomicU64, Ordering}}};

const MAX_RECEIPTS: usize = 128;
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScriptReloadSessionId(u64);

impl ScriptReloadSessionId {
    pub fn get(self) -> u64 { self.0 }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScriptReloadGate { #[default] Running, EditorPaused, FrameDebuggerFrozen, DebuggerPaused, ManualStep, DebuggerStep }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptReloadPendingReason { FixedStep, Gate(ScriptReloadGate), SourceChanged, SlotsChanged, WorldChanged, DebuggerBusy }

impl ScriptReloadPendingReason {
    fn needs_observation(self) -> bool { matches!(self, Self::SourceChanged | Self::SlotsChanged) }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptReloadStage { Source, SharedGlobal, PrepareSlot, Awake, Enable, Start, RetireDisable, RetireDestroy }

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ScriptReloadSlotId { pub entity: Entity, pub slot_id: u32 }

impl From<SlotKey> for ScriptReloadSlotId {
    fn from((entity, slot_id): SlotKey) -> Self { Self { entity, slot_id } }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptReloadSlotReceipt {
    pub slot: ScriptReloadSlotId,
    pub script_path: String,
    pub generation: u64,
    pub active: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptReloadFailure {
    pub stage: ScriptReloadStage,
    pub slot: Option<ScriptReloadSlotId>,
    pub fault: ScriptFault,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScriptReloadState {
    Pending(ScriptReloadPendingReason),
    Applied { generation: u64, recovered: bool, retirement_faults: Vec<ScriptReloadFailure> },
    Rejected(ScriptReloadFailure),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptReloadReceipt {
    pub session: ScriptReloadSessionId,
    pub fingerprint: [u8; 32],
    pub frame: u64,
    pub fixed_step: u64,
    pub slots: Vec<ScriptReloadSlotReceipt>,
    pub state: ScriptReloadState,
}

pub type ScriptReloadObservation = Result<Arc<ScriptSourceSnapshot>, ScriptError>;

struct QueuedObservation {
    revision: ScriptReloadObservation,
    entries: Vec<ScriptReloadEntry>,
    retry: bool,
}

#[derive(Default)]
struct Inbox {
    closed: bool,
    issued: u64,
    received: u64,
    version: u64,
    gate: ScriptReloadGate,
    latest: Option<QueuedObservation>,
}

/// A Send ticket for one observation. Obtain a fresh ticket before starting a capture.
/// Workers can return revisions while the owning thread is inside a debugger keep-alive.
pub struct ScriptReloadWatch {
    pub session: ScriptReloadSessionId,
    pub project_root: PathBuf,
    pub entries: Vec<ScriptReloadEntry>,
    pub global_entry: Option<String>,
    pub active_graph: ScriptDependencyGraph,
    ticket: u64,
    inbox: Arc<Mutex<Inbox>>,
}

impl ScriptReloadWatch {
    /// Reuse the watched topology while a paused JS stack owns the World.
    pub fn next_observation(&self) -> Option<Self> {
        let ticket = issue(&self.inbox)?;
        Some(Self { session: self.session, project_root: self.project_root.clone(), entries: self.entries.clone(),
            global_entry: self.global_entry.clone(), active_graph: self.active_graph.clone(), ticket, inbox: self.inbox.clone() })
    }

    pub fn capture(&self) -> ScriptReloadObservation {
        ScriptSourceSnapshot::capture(&self.project_root, &self.entries, self.global_entry.as_deref(), &self.active_graph).map(Arc::new)
    }

    pub fn observe(&self, revision: ScriptReloadObservation) -> bool { self.submit(revision, false) }
    pub fn retry(&self, revision: ScriptReloadObservation) -> bool { self.submit(revision, true) }

    pub fn has_queued_observation(&self) -> bool { self.inbox.lock().unwrap().latest.is_some() }

    fn submit(&self, revision: ScriptReloadObservation, retry: bool) -> bool {
        let mut inbox = self.inbox.lock().unwrap();
        if inbox.closed || self.ticket <= inbox.received { return false; }
        inbox.received = self.ticket;
        inbox.version += 1;
        let retry = retry || inbox.latest.as_ref().is_some_and(|queued| queued.retry);
        inbox.latest = Some(QueuedObservation { revision, entries: self.entries.clone(), retry });
        true
    }

    /// The Play owner sets the gate before pause, freeze or any single-step call.
    pub fn set_gate(&self, gate: ScriptReloadGate) -> bool {
        let mut inbox = self.inbox.lock().unwrap();
        if inbox.closed { return false; }
        inbox.gate = gate;
        true
    }
}

fn issue(inbox: &Mutex<Inbox>) -> Option<u64> {
    let mut inbox = inbox.lock().unwrap();
    if inbox.closed { return None; }
    inbox.issued += 1;
    Some(inbox.issued)
}

pub fn script_reload_watch(world: &World) -> Option<ScriptReloadWatch> {
    let host = world.get_non_send::<ScriptHost>()?;
    let session = host.session.as_ref()?;
    let reload = host.hot_reload.as_ref()?;
    let entries = session.reload_entries();
    let active_graph = session.reload_graph(&host.vm);
    let ticket = issue(&reload.inbox)?;
    Some(ScriptReloadWatch { session: reload.id, project_root: reload.project_root.clone(), entries,
        global_entry: reload.global_entry.clone(), active_graph, ticket, inbox: reload.inbox.clone() })
}

/// Consume observations and refresh UI receipts even when simulation is paused.
pub fn poll_script_reload(world: &mut World) {
    let Some(mut host) = world.remove_non_send::<ScriptHost>() else { return; };
    let debugger_gate = host.debugger_reload_gate();
    if !host.debugger_stopped() && let (Some(reload), Some(session)) = (&mut host.hot_reload, &host.session) {
        host.diagnostics.begin_frame(ScriptTime::read(world).frame);
        reload.poll(world, session, &mut host.diagnostics, debugger_gate);
    }
    world.insert_non_send(host);
}

pub fn script_reload_status(world: &World) -> Vec<ScriptReloadReceipt> {
    world.get_non_send::<ScriptHost>().and_then(|host| host.hot_reload.as_ref())
        .map_or_else(Vec::new, |reload| reload.status.clone())
}

/// Session-local count of reloads that published or failed with a fresh diagnostic after attempting a swap.
pub fn script_reload_completion(world: &World) -> Option<(ScriptReloadSessionId, u64)> {
    let host = world.get_non_send::<ScriptHost>()?;
    let reload = host.hot_reload.as_ref()?;
    (reload.completions > 0).then_some((reload.id, reload.completions))
}

pub fn drain_script_reload_receipts(world: &mut World) -> Vec<ScriptReloadReceipt> {
    world.get_non_send_mut::<ScriptHost>().and_then(|mut host| Some(host.hot_reload.as_mut()?.receipts.drain(..).collect())).unwrap_or_default()
}

struct Pending {
    revision: Arc<ScriptSourceSnapshot>,
    entries: Vec<ScriptReloadEntry>,
    version: u64,
    groups: Vec<(ScriptReloadGroup, [u8; 32])>,
    reason: ScriptReloadPendingReason,
    retry: bool,
}

pub(crate) enum SwapResult {
    Applied(Vec<ScriptReloadFailure>),
    Rejected(ScriptReloadFailure),
    Pending(ScriptReloadPendingReason),
}

pub(crate) struct ReloadPermit<'a> { _guard: MutexGuard<'a, Inbox> }

pub(crate) struct PlayHotReload {
    id: ScriptReloadSessionId,
    project_root: PathBuf,
    global_entry: Option<String>,
    inbox: Arc<Mutex<Inbox>>,
    author: BTreeMap<SlotKey, ScriptSlot>,
    initial: Option<Arc<ScriptSourceSnapshot>>,
    active: BTreeMap<ScriptReloadEntry, Arc<ScriptSourceSnapshot>>,
    pending: Option<Pending>,
    reported: HashSet<[u8; 32]>,
    rejected_entries: BTreeMap<ScriptReloadEntry, [u8; 32]>,
    status: Vec<ScriptReloadReceipt>,
    receipts: VecDeque<ScriptReloadReceipt>,
    fixed_step: u64,
    generation: u64,
    last_commit_frame: Option<u64>,
    completions: u64,
}

impl Drop for PlayHotReload {
    fn drop(&mut self) {
        let mut inbox = self.inbox.lock().unwrap();
        inbox.closed = true;
        inbox.latest = None;
    }
}

impl PlayHotReload {
    pub(crate) fn new(project_root: PathBuf, global_entry: Option<String>, world: &mut World, loader: &crate::CachedTsTranspileLoader) -> Self {
        let global_entry = global_entry.filter(|path| !path.is_empty());
        let mut author = BTreeMap::new();
        for (key, slot) in world_slots(world) {
            if !is_unassigned(&slot) { author.entry(key).or_insert(slot); }
        }
        let entries: Vec<_> = author.values().map(|slot| ScriptReloadEntry::new(slot.script_guid, &slot.script_path)).collect();
        let initial = (!entries.is_empty()).then(|| ScriptSourceSnapshot::capture(&project_root, &entries, global_entry.as_deref(), &ScriptDependencyGraph::default()).map(Arc::new));
        let mut inbox = Inbox::default();
        let initial = initial.and_then(|result| match result {
            Ok(snapshot) => { loader.begin_install(&snapshot); Some(snapshot) }
            Err(error) => { inbox.latest = Some(QueuedObservation { revision: Err(error), entries, retry: false }); None }
        });
        Self { id: ScriptReloadSessionId(NEXT_SESSION.fetch_add(1, Ordering::Relaxed)), project_root, global_entry,
            inbox: Arc::new(Mutex::new(inbox)), author, initial, active: BTreeMap::new(), pending: None,
            reported: HashSet::new(), rejected_entries: BTreeMap::new(), status: Vec::new(), receipts: VecDeque::new(),
            fixed_step: 0, generation: 0, last_commit_frame: None, completions: 0 }
    }

    pub(crate) fn generation(&self) -> u64 { self.generation }

    fn affected(&self, revision: &ScriptSourceSnapshot, entries: &[ScriptReloadEntry]) -> Vec<ScriptReloadGroup> {
        let mut baselines: Vec<(&Arc<ScriptSourceSnapshot>, BTreeSet<ScriptReloadEntry>)> = Vec::new();
        for entry in entries {
            let Some(base) = self.active.get(entry).or(self.initial.as_ref()) else { continue; };
            if let Some((_, owned)) = baselines.iter_mut().find(|(other, _)| Arc::ptr_eq(other, base)) {
                owned.insert(entry.clone());
            } else {
                baselines.push((base, BTreeSet::from([entry.clone()])));
            }
        }
        let mut groups: Vec<ScriptReloadGroup> = Vec::new();
        for (baseline, owners) in baselines {
            for mut group in revision.affected_groups(baseline).into_iter().filter(|group| !group.entries.is_disjoint(&owners)) {
                groups.retain_mut(|other| {
                    if other.entries.is_disjoint(&group.entries) { return true; }
                    group.entries.append(&mut other.entries);
                    group.modules.append(&mut other.modules);
                    group.stop_then_play |= other.stop_then_play;
                    false
                });
                groups.push(group);
            }
        }
        groups.sort_unstable_by(|a, b| a.entries.cmp(&b.entries));
        groups
    }

    fn poll(&mut self, world: &World, session: &PlaySession, diagnostics: &mut ScriptDiagnostics, debugger_gate: Option<ScriptReloadGate>) {
        let (observation, version, deferred_fault) = {
            let mut inbox = self.inbox.lock().unwrap();
            let gate = debugger_gate.unwrap_or(inbox.gate);
            let deferred = inbox.latest.as_ref().and_then(|queued| queued.revision.as_ref().err())
                .filter(|_| gate != ScriptReloadGate::Running)
                .map(|error| (source_failure_fingerprint(error), gate));
            let observation = if deferred.is_some() { None } else { inbox.latest.take() };
            (observation, inbox.version, deferred)
        };
        if let Some((fingerprint, gate)) = deferred_fault {
            self.pending = None;
            let state = ScriptReloadState::Pending(ScriptReloadPendingReason::Gate(gate));
            if !self.status.iter().any(|receipt| receipt.fingerprint == fingerprint && receipt.state == state) {
                self.status.retain(|receipt| !matches!(receipt.state, ScriptReloadState::Pending(_)));
                self.record(self.receipt(world, fingerprint, Vec::new(), state));
            }
            return;
        }
        if let Some(QueuedObservation { revision: observation, entries, retry }) = observation {
            let retry = retry || self.pending.as_ref().is_some_and(|pending| pending.retry);
            self.pending = None;
            self.status.retain(|receipt| !matches!(receipt.state, ScriptReloadState::Pending(_)));
            match observation {
                Ok(revision) => {
                    let affected = self.affected(&revision, &session.reload_entries());
                    let reverted: BTreeSet<_> = self.rejected_entries.keys().filter(|entry| !affected.iter().any(|group| group.entries.contains(*entry))).cloned().collect();
                    if !reverted.is_empty() {
                        let slots: BTreeSet<_> = session.reload_slots(&reverted).into_iter().map(|slot| slot.slot).collect();
                        self.status.retain(|receipt| !matches!(receipt.state, ScriptReloadState::Rejected(_)) || !receipt.slots.iter().any(|slot| slots.contains(&slot.slot)));
                        for entry in reverted { self.rejected_entries.remove(&entry); }
                    }
                    let groups: Vec<_> = affected.into_iter().filter_map(|group| {
                        let fingerprint = revision.group_fingerprint(&group);
                        (retry || group.entries.iter().any(|entry| self.rejected_entries.get(entry) != Some(&fingerprint))).then_some((group, fingerprint))
                    }).collect();
                    if self.initial.is_none() { self.initial = Some(revision.clone()); }
                    if !groups.is_empty() { self.pending = Some(Pending { revision, entries, version, groups, reason: ScriptReloadPendingReason::FixedStep, retry }); }
                    self.status.retain(|receipt| !(receipt.slots.is_empty() && matches!(receipt.state, ScriptReloadState::Rejected(_))));
                }
                Err(error) => {
                    let fingerprint = source_failure_fingerprint(&error);
                    let fault = to_fault(error, &self.project_root.to_string_lossy());
                    if self.reported.insert(fingerprint) || retry {
                        let failure = ScriptReloadFailure { stage: ScriptReloadStage::Source, slot: None, fault };
                        report_failure(world, session, diagnostics, &failure);
                        let receipt = self.receipt(world, fingerprint, Vec::new(), ScriptReloadState::Rejected(failure));
                        self.record(receipt);
                    }
                }
            }
        }
        self.refresh_pending(world, session, debugger_gate);
    }

    fn refresh_pending(&mut self, world: &World, session: &PlaySession, debugger_gate: Option<ScriptReloadGate>) {
        let Some(pending) = &self.pending else { return; };
        let gate = debugger_gate.unwrap_or_else(|| self.inbox.lock().unwrap().gate);
        let reason = if gate == ScriptReloadGate::Running { pending.reason } else { ScriptReloadPendingReason::Gate(gate) };
        let ready: Vec<_> = pending.groups.iter().map(|(group, fingerprint)| {
            self.receipt(world, *fingerprint, session.reload_slots(&group.entries), ScriptReloadState::Pending(reason))
        }).collect();
        for receipt in ready {
            if !self.status.iter().any(|old| old.fingerprint == receipt.fingerprint && old.state == receipt.state && old.slots == receipt.slots) {
                self.record(receipt);
            }
        }
    }

    pub(crate) fn fixed_boundary(&mut self, world: &mut World, session: &mut PlaySession, vm: &mut QuickJsVm, diagnostics: &mut ScriptDiagnostics) {
        self.fixed_step += 1;
        // A DAP request can arrive between callbacks, before the next JS interrupt poll.
        let debugger_gate = vm.script.debug.as_ref().and_then(|debug| { debug.poll(); debug.reload_gate() });
        if vm.debugger_stopped() { return; }
        self.poll(world, session, diagnostics, debugger_gate);
        let frame = ScriptTime::read(world).frame;
        let gate = debugger_gate.unwrap_or_else(|| self.inbox.lock().unwrap().gate);
        if gate != ScriptReloadGate::Running || self.last_commit_frame == Some(frame) { return; }
        if self.pending.as_ref().is_some_and(|pending| pending.reason.needs_observation()) { return; }
        let Some(mut pending) = self.pending.take() else { return; };
        let entries = session.reload_entries();
        let graph = session.reload_graph(vm);
        if pending.entries != entries {
            pending.reason = ScriptReloadPendingReason::SlotsChanged;
            self.pending = Some(pending);
            self.refresh_pending(world, session, None);
            return;
        }
        let mut remaining = Vec::new();
        let inbox = self.inbox.clone();
        for (group, fingerprint) in std::mem::take(&mut pending.groups) {
            let current = || {
                if !pending.revision.is_current(&graph) { return Err(ScriptReloadPendingReason::SourceChanged); }
                let guard = inbox.lock().unwrap();
                if guard.version != pending.version { return Err(ScriptReloadPendingReason::SourceChanged); }
                if guard.gate != ScriptReloadGate::Running { return Err(ScriptReloadPendingReason::FixedStep); }
                Ok(ReloadPermit { _guard: guard })
            };
            let generation = self.generation + 1;
            let result = if let Some(reason) = current().err() {
                SwapResult::Pending(reason)
            } else if group.stop_then_play {
                let path = group.modules.first().map_or("mengine:reload", String::as_str);
                SwapResult::Rejected(ScriptReloadFailure { stage: ScriptReloadStage::SharedGlobal, slot: None,
                    fault: ScriptFault::new(ScriptFaultKind::ModuleEval, path, "停止后重新 Play 生效") })
            } else {
                session.swap_reload_group(world, vm, diagnostics, &group.entries, &pending.revision, &self.author, generation,
                    current)
            };
            let state = match result {
                SwapResult::Applied(retirement_faults) => {
                    let recovered = group.entries.iter().any(|entry| self.rejected_entries.contains_key(entry));
                    for entry in &group.entries {
                        self.active.insert(entry.clone(), pending.revision.clone());
                        self.rejected_entries.remove(entry);
                    }
                    self.generation = generation;
                    self.completions += 1;
                    self.last_commit_frame = Some(frame);
                    ScriptReloadState::Applied { generation, recovered, retirement_faults }
                }
                SwapResult::Rejected(failure) => {
                    if let Some(reason) = current().err() {
                        if !pending.reason.needs_observation() { pending.reason = reason; }
                        remaining.push((group, fingerprint));
                        continue;
                    }
                    self.rejected_entries.extend(group.entries.iter().cloned().map(|entry| (entry, fingerprint)));
                    if self.reported.insert(fingerprint) || pending.retry {
                        if failure.stage != ScriptReloadStage::SharedGlobal {
                            self.completions += 1;
                        }
                        report_failure(world, session, diagnostics, &failure);
                    }
                    ScriptReloadState::Rejected(failure)
                }
                SwapResult::Pending(reason) => {
                    if !pending.reason.needs_observation() { pending.reason = reason; }
                    remaining.push((group, fingerprint));
                    continue;
                }
            };
            let slots = session.reload_slots(&group.entries);
            self.record(self.receipt(world, fingerprint, slots, state));
        }
        if !remaining.is_empty() {
            pending.groups = remaining;
            self.pending = Some(pending);
            self.refresh_pending(world, session, None);
        }
    }

    fn receipt(&self, world: &World, fingerprint: [u8; 32], slots: Vec<ScriptReloadSlotReceipt>, state: ScriptReloadState) -> ScriptReloadReceipt {
        ScriptReloadReceipt { session: self.id, fingerprint, frame: ScriptTime::read(world).frame, fixed_step: self.fixed_step, slots, state }
    }

    fn record(&mut self, receipt: ScriptReloadReceipt) {
        self.status.retain(|old| old.fingerprint != receipt.fingerprint && !old.slots.iter().any(|slot| receipt.slots.iter().any(|new| slot.slot == new.slot)));
        if self.receipts.len() == MAX_RECEIPTS { self.receipts.pop_front(); }
        self.receipts.push_back(receipt.clone());
        self.status.push(receipt);
    }
}

fn source_failure_fingerprint(error: &ScriptError) -> [u8; 32] { *blake3::hash(error.to_string().as_bytes()).as_bytes() }

pub(crate) fn report_failure(world: &World, session: &PlaySession, diagnostics: &mut ScriptDiagnostics, failure: &ScriptReloadFailure) {
    let ScriptReloadFailure { stage, slot, fault } = failure;
    let hook = match stage {
        ScriptReloadStage::Awake => "onAwake", ScriptReloadStage::Enable => "onEnable", ScriptReloadStage::Start => "onStart",
        ScriptReloadStage::RetireDisable => "onDisable", ScriptReloadStage::RetireDestroy => "onDestroy", _ => "hotReload",
    };
    let path = fault.location.as_ref().map_or(fault.script_path.as_str(), |location| &location.script_path);
    let origin = origin(world, session.adapter.as_ref(), path, slot.map(|slot| slot.entity), slot.map(|slot| slot.slot_id), hook);
    diagnostics.mapped_fault(origin, fault);
}
