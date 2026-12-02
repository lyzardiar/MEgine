//! Editor-only state for authored script slots, drafts and diagnostics.

use crate::state::{EditorState, FocusedInput};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_script::{CachedTsTranspileLoader, ScriptComponents, ScriptError, ScriptFaultKind, ScriptFieldValue, ScriptHost, ScriptLog, ScriptLogLevel, ScriptLogOrigin, ScriptSchema, ScriptSchemaCache, ScriptSourceLoader};
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, path::Path, sync::Arc, time::Instant};

pub(crate) type SlotKey = (Entity, u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldTarget {
    pub entity: Entity,
    pub slot: u32,
    pub name: String,
    pub axis: Option<usize>,
}

pub(crate) struct Draft {
    pub target: FieldTarget,
    pub text: String,
    pub replace: bool,
}

pub(crate) struct Preview {
    pub target: FieldTarget,
    pub before: ScriptComponents,
    pub initial: ScriptFieldValue,
    pub start_x: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picker { Add, Script, Entity, Asset }

pub(crate) struct Popup {
    pub picker: Picker,
    pub anchor: String,
    pub entity: Entity,
    pub slot: u32,
    pub field: Option<FieldTarget>,
    pub query: String,
    pub scroll: usize,
    pub selected: usize,
}

#[derive(Default)]
pub(crate) struct ScriptUiState {
    schema: RefCell<SchemaState>,
    event_methods: RefCell<Option<(std::path::PathBuf, me_script::RawJsSourceLoader)>>,
    pub event_binding_slot: Option<u32>,
    pub folded_slots: HashSet<SlotKey>,
    pub orphans: HashMap<SlotKey, bool>,
    pub draft: Option<Draft>,
    pub preview: Option<Preview>,
    pub popup: Option<Popup>,
    pub context: Option<SlotKey>,
    pub keyboard: Option<String>,
    pub focus_order: RefCell<Vec<String>>,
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
    pub fn invalidate_assets(&mut self) { self.schema.get_mut().cache = None; self.schema.get_mut().loader = None; *self.event_methods.get_mut() = None; }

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
        let mut state = self.schema.borrow_mut();
        if state.loader.is_none() && let Ok(loader) = CachedTsTranspileLoader::new(root) {
            let loader = Arc::new(loader);
            state.cache = Some(ScriptSchemaCache::with_loader(loader.clone()));
            state.loader = Some(loader);
        }
        let result = state.cache.as_mut().map_or_else(|| me_script::query_script_schema(root, guid, path), |cache| cache.query(guid, path));
        if let Err(ScriptError::Fault(fault)) = &result {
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
                        entity_stable_id: slot.as_ref().map(|((entity, _), _)| entity.to_bits()),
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

/// Call after session start and each tick, after staged callback writes have settled.
pub(crate) fn consume_diagnostics(state: &mut EditorState, app: &mut App) {
    let pending = std::mem::take(&mut state.script_ui.schema.get_mut().pending);
    for log in pending { push_log(state, log, false); }
    let Some(mut host) = app.world.get_non_send_mut::<ScriptHost>() else { return };
    let logs = host.drain_logs();
    let pause = host.take_error_pause_request();
    for log in logs {
        if log.fault_kind.is_some() && let (Some(entity), Some(slot)) = (log.origin.entity(), log.origin.slot_id) {
            let key = (entity, slot);
            if state.script_ui.fault_logs.contains_key(&key) { continue; }
            state.script_ui.fault_logs.insert(key, log.clone());
        }
        push_log(state, log, false);
    }
    if state.is_playing && state.console_error_pause && pause {
        state.is_paused = true;
        state.release_game_input();
    }
}

pub(crate) fn push_log(state: &mut EditorState, log: ScriptLog, auto_pause: bool) {
    let level = match log.level { ScriptLogLevel::Info => "INFO", ScriptLogLevel::Warn => "WARN", ScriptLogLevel::Error => "ERR" };
    state.push_console(level, log.formatted_message(), Some(log.origin), auto_pause);
}

/// Drain teardown logs and clear transient Inspector state before restoring the edit snapshot.
pub(crate) fn end_session(state: &mut EditorState, app: &mut App) {
    consume_diagnostics(state, app);
    state.script_ui.fault_logs.clear();
    state.script_ui.preview = None;
    state.script_ui.draft = None;
    state.script_ui.keyboard = None;
    state.script_ui.reveal.set(None);
    state.script_ui.focus_reveal.set(false);
    state.script_ui.reveal_scroll.set(None);
    state.close_menus();
    if matches!(state.color_target, Some(crate::state::ColorTarget::ScriptField { .. })) { state.color_target = None; }
    if matches!(state.focused_input, FocusedInput::InspectorScript | FocusedInput::ScriptMenuSearch) { state.focused_input = FocusedInput::None; }
}
