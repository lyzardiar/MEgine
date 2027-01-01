//! Editor-only state for authored script slots, drafts and diagnostics.

use crate::state::{EditorState, FocusedInput};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::{Entity, bevy_ecs};
use me_script::{CachedTsTranspileLoader, ScriptComponents, ScriptError, ScriptFaultKind, ScriptFieldValue, ScriptHost, ScriptLog, ScriptLogLevel, ScriptLogOrigin, ScriptReloadFailure, ScriptReloadGate, ScriptReloadPendingReason, ScriptReloadReceipt, ScriptReloadStage, ScriptReloadState, ScriptSchema, ScriptSchemaCache, ScriptSourceLoader};
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, path::Path, sync::Arc, time::Instant};

pub(crate) type SlotKey = (Entity, u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldTarget {
    pub entity: Entity,
    pub slot: u32,
    pub name: String,
    pub axis: Option<usize>,
    pub element: Option<ListElement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ListElement {
    pub revision: u64,
    pub index: usize,
}

pub(super) struct ListView {
    pub revision: u64,
    pub script_guid: Option<AssetGuid>,
    pub script_path: String,
    pub value: ScriptFieldValue,
}

pub(crate) struct Draft {
    pub target: DraftTarget,
    pub text: String,
    pub replace: bool,
}

#[derive(PartialEq, Eq)]
pub(crate) enum DraftTarget {
    Field(FieldTarget),
    SharedField(super::script_actions::shared::Target),
    ExecutionPriority(Entity, u32),
}

pub(crate) struct Preview {
    pub target: FieldTarget,
    pub before: ScriptComponents,
    pub initial: ScriptFieldValue,
    pub start_x: Option<f32>,
    pub slider_rect: Option<[f32; 2]>,
    pub pending: Option<ScriptFieldValue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picker { Add, Script, Entity, Asset, TypeScript }

pub(crate) struct Popup {
    pub picker: Picker,
    pub(super) data: Option<super::script_data::Choices>,
    pub modules: Option<super::script::creator_source::dependencies::Index>,
    pub anchor: String,
    pub entity: Entity,
    pub slot: u32,
    pub field: Option<FieldTarget>,
    pub(super) shared_field: Option<super::script_actions::shared::Target>,
    pub query: String,
    pub scroll: usize,
    pub selected: usize,
    pub(super) keyboard_entity: Cell<Option<Entity>>,
}

#[derive(Default)]
pub(crate) struct ScriptUiState {
    pub(crate) data_asset: crate::inspector_panel::data_asset::Authoring,
    pub(super) data_catalog: super::script_data::Cache,
    pub(super) creator_sources: RefCell<super::script::creator_source::Cache>,
    schema: RefCell<SchemaState>,
    event_methods: RefCell<Option<(std::path::PathBuf, me_script::RawJsSourceLoader)>>,
    pub event_binding_slot: Option<u32>,
    pub folded_slots: HashSet<SlotKey>,
    pub folded_groups: HashSet<(Entity, u32, String)>,
    pub open_dropdown: Option<(Entity, u32, String)>,
    pub orphans: HashMap<SlotKey, bool>,
    pub draft: Option<Draft>,
    pub priority_error: Option<SlotKey>,
    pub preview: Option<Preview>,
    pub popup: Option<Popup>,
    pub context: Option<SlotKey>,
    pub keyboard: Option<String>,
    pub focus_order: RefCell<Vec<String>>,
    pub(super) list_views: RefCell<HashMap<(Entity, u32, String), ListView>>,
    pub(super) list_revision: Cell<u64>,
    pub copied: Option<me_script::ScriptSlot>,
    pub flash: Option<(String, Instant)>,
    pub reveal: Cell<Option<SlotKey>>,
    pub focus_reveal: Cell<bool>,
    pub reveal_scroll: Cell<Option<f32>>,
    pub reveal_hierarchy: Cell<Option<Entity>>,
    pub hierarchy_scroll: Cell<Option<f32>>,
    pub project_reveal: Cell<bool>,
    pub project_scroll: Cell<Option<f32>>,
    pub hierarchy_flash: Option<(Entity, Instant)>,
    pub fault_logs: HashMap<SlotKey, ScriptLog>,
    pub console_detail_scroll: usize,
    pub reload: Vec<ScriptReloadReceipt>,
}

#[derive(Default)]
struct SchemaState {
    cache: Option<ScriptSchemaCache>,
    loader: Option<Arc<CachedTsTranspileLoader>>,
    reported: HashSet<(String, [u8; 32], Option<SlotKey>)>,
    pending: Vec<ScriptLog>,
}

pub(crate) struct SchemaRead {
    pub result: Result<ScriptSchema, ScriptError>,
}

impl ScriptUiState {
    pub fn invalidate_assets(&mut self) { self.data_catalog.invalidate(); self.schema.get_mut().cache = None; self.schema.get_mut().loader = None; *self.event_methods.get_mut() = None; *self.creator_sources.get_mut() = Default::default(); }

    pub fn event_methods(&self, root: &Path, guid: Option<AssetGuid>, path: &str) -> Result<Arc<[String]>, ScriptError> {
        self.with_event_source(root, |loader| loader.event_methods(guid, path))
    }

    pub fn event_source_path(&self, root: &Path, guid: Option<AssetGuid>, path: &str) -> Result<String, ScriptError> {
        self.with_event_source(root, |loader| loader.event_source_path(guid, path))
    }

    fn with_event_source<T>(&self, root: &Path, read: impl FnOnce(&me_script::RawJsSourceLoader) -> Result<T, ScriptError>) -> Result<T, ScriptError> {
        let mut loader = self.event_methods.borrow_mut();
        if loader.as_ref().is_none_or(|(cached_root, _)| cached_root != root) {
            *loader = Some((root.to_owned(), me_script::RawJsSourceLoader::new(root)?));
        }
        read(&loader.as_ref().unwrap().1)
    }

    pub fn schema(&self, root: &Path, guid: Option<AssetGuid>, path: &str, slot: Option<(SlotKey, String)>) -> SchemaRead {
        self.read_schema(root, guid, path, slot, true)
    }

    pub fn read_schema(&self, root: &Path, guid: Option<AssetGuid>, path: &str, slot: Option<(SlotKey, String)>, report: bool) -> SchemaRead {
        let mut state = self.schema.borrow_mut();
        if state.loader.is_none() && let Ok(loader) = CachedTsTranspileLoader::new(root) {
            let loader = Arc::new(loader);
            state.cache = Some(ScriptSchemaCache::with_loader(loader.clone()));
            state.loader = Some(loader);
        }
        let result = state.cache.as_mut().map_or_else(|| me_script::query_script_schema(root, guid, path), |cache| cache.query(guid, path));
        if report && let Err(ScriptError::Fault(fault)) = &result {
            let ts_compile_error = matches!(fault.kind, ScriptFaultKind::TsUnsupportedSyntax { .. });
            let missing = matches!(fault.kind, ScriptFaultKind::ScriptAssetMissing | ScriptFaultKind::InvalidScriptPath);
            let unsupported = fault.kind == ScriptFaultKind::TypeScriptTranspilerUnavailable;
            let hash = state.loader.as_ref().and_then(|loader| loader.load(guid, path).ok()).map_or([0; 32], |source| source.content_blake3);
            let key = (fault.script_path.clone(), hash, if missing { slot.as_ref().map(|(key, _)| *key) } else { None });
            if state.reported.insert(key) {
                state.pending.push(ScriptLog {
                    level: if missing || unsupported { ScriptLogLevel::Warn } else { ScriptLogLevel::Error },
                    message: if ts_compile_error { fault.message.clone() } else { format!("{:?} · {}", fault.kind, fault.message) },
                    origin: ScriptLogOrigin {
                        entity_bits: slot.as_ref().map(|((entity, _), _)| entity.to_bits()),
                        entity_name: slot.as_ref().map(|(_, name)| name.clone()),
                        slot_id: slot.map(|((_, id), _)| id),
                        script_path: fault.script_path.clone(),
                        line: fault.location.as_ref().map(|loc| loc.line),
                        col: fault.location.as_ref().map(|loc| loc.col),
                        source_location: fault.location.clone(),
                        stack_trace: fault.stack_trace.clone(),
                        ..Default::default()
                    },
                    fault_kind: ts_compile_error.then_some(fault.kind),
                });
            }
        }
        SchemaRead { result }
    }

    pub fn flashing(&self, id: &str) -> bool {
        self.flash.as_ref().is_some_and(|(target, since)| target == id && since.elapsed().as_secs_f32() < 1.2)
    }
}

pub(crate) const RELOAD_RETRY: &str = "ScriptReloadRetryBtn";
pub(crate) const DAP_RELOAD_PENDING: &str = "Pending · Debugger breakpoint";

pub(crate) fn dap_reload_pending(state: &EditorState) -> bool {
    state.is_playing && state.code.debugger.paused.is_some() && (state.code.debugger.reload_pending() || state.code.hot_reload.has_queued_observation()
        || state.script_ui.reload.iter().any(|receipt| matches!(receipt.state, ScriptReloadState::Pending(_))))
}

pub(crate) fn reload_for_slot(state: &EditorState, key: SlotKey) -> Option<&ScriptReloadReceipt> {
    state.script_ui.reload.iter().rev().find(|receipt| receipt.slots.iter().any(|slot| (slot.slot.entity, slot.slot.slot_id) == key))
}

pub(crate) fn retryable_reload(receipt: &ScriptReloadReceipt) -> bool {
    matches!(&receipt.state, ScriptReloadState::Rejected(failure) if failure.stage != ScriptReloadStage::SharedGlobal)
}

pub(crate) fn reload_retry_available(state: &EditorState) -> bool {
    state.is_playing && state.code.debugger.paused.is_none()
        && !state.script_ui.reload.iter().any(|receipt| matches!(receipt.state, ScriptReloadState::Pending(_)))
        && state.script_ui.reload.iter().any(retryable_reload)
}

pub(crate) fn reload_retry(state: &mut EditorState, app: &mut App) {
    if reload_retry_available(state) { crate::script_hot_reload::retry(state, app); }
}

pub(crate) fn stage_label(stage: ScriptReloadStage) -> &'static str {
    match stage {
        ScriptReloadStage::Source => "Source",
        ScriptReloadStage::SharedGlobal => "Shared global dependency",
        ScriptReloadStage::PrepareSlot => "Prepare slot",
        ScriptReloadStage::Awake => "onAwake",
        ScriptReloadStage::Enable => "onEnable",
        ScriptReloadStage::Start => "onStart",
        ScriptReloadStage::RetireDisable => "Retire onDisable",
        ScriptReloadStage::RetireDestroy => "Retire onDestroy",
    }
}

pub(crate) fn reload_label(receipt: &ScriptReloadReceipt) -> String {
    match &receipt.state {
        ScriptReloadState::Pending(reason) => format!("Pending · {}", match reason {
            ScriptReloadPendingReason::FixedStep | ScriptReloadPendingReason::Gate(ScriptReloadGate::Running) => "Waiting for a normal fixed step",
            ScriptReloadPendingReason::Gate(ScriptReloadGate::EditorPaused) => "Editor paused",
            ScriptReloadPendingReason::Gate(ScriptReloadGate::FrameDebuggerFrozen) => "Frame Debugger frozen",
            ScriptReloadPendingReason::Gate(ScriptReloadGate::DebuggerPaused) => "Debugger paused at breakpoint",
            ScriptReloadPendingReason::Gate(ScriptReloadGate::ManualStep) => "Manual step uses current generation",
            ScriptReloadPendingReason::Gate(ScriptReloadGate::DebuggerStep) => "Debugger step uses current generation",
            ScriptReloadPendingReason::SourceChanged => "Source changed · waiting for newest revision",
            ScriptReloadPendingReason::SlotsChanged => "Slots changed · waiting for a new snapshot",
            ScriptReloadPendingReason::WorldChanged => "World changed · waiting for a new baseline",
            ScriptReloadPendingReason::DebuggerBusy => "Debugger busy · waiting for the stack to unwind",
        }),
        ScriptReloadState::Applied { generation, recovered, .. } => format!("Applied · Generation {generation}{}", if *recovered { " · Recovered" } else { "" }),
        ScriptReloadState::Rejected(failure) if failure.stage == ScriptReloadStage::SharedGlobal => "Rejected · 停止后重新 Play 生效".into(),
        ScriptReloadState::Rejected(failure) => format!("Rejected · {}", stage_label(failure.stage)),
    }
}

pub(crate) fn reload_slots(app: &App, receipt: &ScriptReloadReceipt) -> String {
    receipt.slots.iter().map(|slot| {
        let file = slot.script_path.rsplit(['/', '\\']).next().unwrap_or(&slot.script_path);
        let entity = slot.slot.entity;
        let name = super::script_actions::entity_name(app, entity);
        format!("{name} ({entity}) · {file} #{} · Gen {} · {}", slot.slot.slot_id, slot.generation, if slot.active { "Active" } else { "Inactive" })
    }).collect::<Vec<_>>().join("\n")
}

fn reload_failure<'a>(receipt: &'a ScriptReloadReceipt, log: &ScriptLog) -> Option<&'a ScriptReloadFailure> {
    let matches = |failure: &&ScriptReloadFailure| {
        let fault = &failure.fault;
        let path = fault.location.as_ref().map_or(fault.script_path.as_str(), |loc| loc.script_path.as_str());
        let hook = match failure.stage {
            ScriptReloadStage::RetireDisable => "onDisable", ScriptReloadStage::RetireDestroy => "onDestroy",
            ScriptReloadStage::Awake | ScriptReloadStage::Enable | ScriptReloadStage::Start => stage_label(failure.stage),
            _ => "hotReload",
        };
        log.origin.hook == hook && log.origin.script_path == path && log.origin.source_location == fault.location
            && log.fault_kind == Some(fault.kind) && log.message == fault.message
            && log.origin.entity() == failure.slot.map(|slot| slot.entity) && log.origin.slot_id == failure.slot.map(|slot| slot.slot_id)
    };
    match &receipt.state {
        ScriptReloadState::Rejected(failure) => Some(failure).filter(matches),
        ScriptReloadState::Applied { retirement_faults, .. } => retirement_faults.iter().find(matches),
        ScriptReloadState::Pending(_) => None,
    }
}

/// The additive verifier consumes lifecycle diagnostics directly from ScriptHost.
#[derive(me_ecs::Resource)]
pub(crate) struct AdditiveProbeReadsScriptLogs;

/// Call after session start and each tick, after staged callback writes have settled.
pub(crate) fn consume_diagnostics(state: &mut EditorState, app: &mut App) {
    drain_diagnostics(state, app, true);
    // The VM borrow is over. Cancel queued input and update the runtime even if
    // no script host produced logs (ordinary editor errors use the same path).
    if std::mem::take(&mut state.console_pause_pending) && state.is_playing && state.is_paused {
        state.flush_game_pointer(app);
    }
}

fn drain_diagnostics(state: &mut EditorState, app: &mut App, allow_pause: bool) {
    if app.world.contains_resource::<AdditiveProbeReadsScriptLogs>() { return; }
    if state.is_playing && allow_pause {
        crate::script_hot_reload::before_console_diagnostics(state, app);
    }
    state.script_ui.reload = if state.is_playing { me_script::script_reload_status(&app.world) } else { Vec::new() };
    let pending = std::mem::take(&mut state.script_ui.schema.get_mut().pending);
    for mut log in pending {
        // Inspector schema reads know the slot handle but have no World. Bind
        // the authored ID when transferring their diagnostic into the Console.
        log.origin.entity_stable_id = log.origin.entity().filter(|entity| app.world.get_entity(*entity).is_ok())
            .map(|entity| me_scene::scene_record_id(&app.world, entity).unwrap_or_else(|| entity.to_bits()));
        push_log(state, log, false);
    }
    let Some(mut host) = app.world.get_non_send_mut::<ScriptHost>() else { return };
    let logs = host.drain_logs();
    let pause = host.take_error_pause_request();
    for mut log in logs {
        if let Some((receipt, failure)) = state.script_ui.reload.iter().find_map(|receipt| Some((receipt, reload_failure(receipt, &log)?))) {
            let label = if matches!(receipt.state, ScriptReloadState::Applied { .. }) {
                format!("{} · {}", reload_label(receipt), stage_label(failure.stage))
            } else { reload_label(receipt) };
            if failure.stage == ScriptReloadStage::SharedGlobal { log.level = ScriptLogLevel::Warn; }
            log.origin.hook = format!("hotReload/{}", stage_label(failure.stage));
            log.message = format!("{label} · {}", log.message);
            push_log(state, log, false);
            continue;
        }
        if log.fault_kind.is_some() && let (Some(entity), Some(slot)) = (log.origin.entity(), log.origin.slot_id) {
            let key = (entity, slot);
            if state.script_ui.fault_logs.contains_key(&key) { continue; }
            state.script_ui.fault_logs.insert(key, log.clone());
        }
        // Explicit script error logs carry no fault. Exceptions follow the host
        // request so rejected reloads and non-pausing lifecycle faults stay passive.
        let explicit_log = log.fault_kind.is_none();
        push_log(state, log, allow_pause && explicit_log);
    }
    if allow_pause && pause { state.pause_for_console_error(); }
}

pub(crate) fn push_log(state: &mut EditorState, log: ScriptLog, auto_pause: bool) {
    let level = match log.level { ScriptLogLevel::Info => "INFO", ScriptLogLevel::Warn => "WARN", ScriptLogLevel::Error => "ERR" };
    state.push_console(level, log.formatted_message(), Some(log.origin), auto_pause);
}

/// Drain teardown logs and clear transient Inspector state before restoring the edit snapshot.
pub(crate) fn end_session(state: &mut EditorState, app: &mut App) {
    drain_diagnostics(state, app, false);
    state.script_ui.fault_logs.clear();
    state.script_ui.reload.clear();
    state.script_ui.preview = None;
    state.script_ui.draft = None;
    state.script_ui.open_dropdown = None;
    state.script_ui.keyboard = None;
    state.script_ui.reveal.set(None);
    state.script_ui.focus_reveal.set(false);
    state.script_ui.reveal_scroll.set(None);
    state.close_menus();
    if matches!(state.color_target, Some(crate::state::ColorTarget::ScriptField { .. })) { state.color_target = None; }
    if matches!(state.focused_input, FocusedInput::InspectorScript | FocusedInput::ScriptMenuSearch) { state.focused_input = FocusedInput::None; }
}
