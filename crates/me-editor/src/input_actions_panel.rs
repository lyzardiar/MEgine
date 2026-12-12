//! Shared Input Actions view and host input contract.
// The settings, dock and Inspector hosts attach to these entry points independently.
#![allow(dead_code)]

mod draft;
mod interaction;
mod layout;
mod picker;
#[cfg(test)]
mod tests;

use std::{collections::{HashMap, HashSet}, path::Path};
use me_app::App;
use me_platform::{action_eval::{ActionEvaluator, ActionState}, action_model::{ActionBindings, ConflictPolicy, InputActionAsset, InputBinding, InputTrigger, ModifierMask}, input::InputEdge};
use me_ui::{UiNodeId, UiTree};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Slot { map: usize, action: usize, index: usize }

impl Slot {
    fn suffix(self) -> String { format!("{}_{}_{}", self.map, self.action, self.index) }
    fn bind_id(self) -> String { format!("Btn_BindSlot_{}", self.suffix()) }
    fn action_id(self, asset: &InputActionAsset) -> Option<String> {
        let map = asset.maps.get(self.map)?;
        Some(format!("{}/{}", map.name, map.actions.get(self.action)?.name))
    }
}

#[derive(Clone, Debug)]
enum Control {
    MapMenu, Map(usize), AddMap, DeleteMap(usize), MapName(usize), ToggleMap(usize),
    AddAction(usize), DeleteAction(usize, usize), ActionName(usize, usize), Copy(usize, usize),
    Bind(Slot), Picker(Slot), Pick(InputTrigger), Modifier(usize), Search, CancelListen,
    Conflict(Option<ConflictPolicy>), Create, Undo, Redo, Save, Revert, Reload, ConfirmReload, CancelReload,
    ResetSlot(Slot), ResetAction(usize, usize), ResetMap(usize), ResetAll, ConfirmReset, CancelReset,
    CloseSave, CloseDiscard, CloseCancel,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Layer { Main, Maps, Picker, Conflict, Listening, Confirm }

struct FocusEntry { name: String, control: Control, layer: Layer, row: Option<usize> }
struct Listen { slot: Slot, started: f64, solo: Option<InputTrigger> }
struct Picker { slot: Slot, query: String, modifiers: ModifierMask, scroll: usize }
struct Conflict { slot: Slot, binding: InputBinding, action: String, index: usize }

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PanelCommand {
    Close,
    Copy(String),
    /// Interrupt in-flight gameplay on the activation frame.
    CaptureStarted,
    Runtime(RuntimeCommand),
}

/// Apply through the live evaluator so binding changes preserve awaiting-neutral semantics.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RuntimeCommand {
    Bind { action: String, slot: usize, binding: InputBinding, policy: ConflictPolicy },
    ResetSlot { action: String, slot: usize },
    ResetAction(String),
    ResetMap(String),
    ResetAll,
    Save,
}

impl RuntimeCommand {
    pub(crate) fn apply(&self, evaluator: &mut ActionEvaluator, override_path: Option<&Path>) -> Result<(), String> {
        let result = match self {
            Self::Bind { action, slot, binding, policy } => evaluator.bind_action(action, *slot, *binding, *policy),
            Self::ResetSlot { action, slot } => evaluator.reset_binding_slot(action, *slot),
            Self::ResetAction(action) => evaluator.reset_action_bindings(action),
            Self::ResetMap(map) => evaluator.reset_all_bindings(Some(map)),
            Self::ResetAll => evaluator.reset_all_bindings(None),
            Self::Save => return match override_path {
                Some(path) => evaluator.bindings().save_overrides(path).map_err(|err| err.to_string()),
                None => Ok(()), // Editor Play sandbox.
            },
        };
        result.map_err(|err| err.to_string())
    }
}

struct Feedback { message: String, color: [f32; 4], until: f64, slot: Option<Slot> }

pub(crate) struct InputActionsPanelState {
    draft: draft::Draft,
    runtime: Option<ActionBindings>,
    phases: HashMap<String, ActionState>,
    sandbox: bool,
    corrupt_overrides: bool,
    map: usize,
    map_menu: bool,
    list_scroll: usize,
    reveal_row: Option<usize>,
    focus: Option<String>,
    controls: Vec<FocusEntry>,
    row_controls: Option<usize>,
    picker: Option<Picker>,
    listen: Option<Listen>,
    conflict: Option<Conflict>,
    close_confirm: bool,
    close_return_focus: Option<String>,
    reload_confirm: bool,
    reset_confirm: bool,
    edit_text: Option<(String, String)>,
    select_text: bool,
    held: HashSet<InputTrigger>,
    activation: Option<InputTrigger>,
    swallowed: HashSet<InputTrigger>,
    feedback: Option<Feedback>,
    disk_error: Option<String>,
    now: f64,
    commands: Vec<PanelCommand>,
}

impl Default for InputActionsPanelState {
    fn default() -> Self {
        Self {
            draft: draft::Draft::default(), runtime: None, phases: HashMap::new(), sandbox: false, corrupt_overrides: false,
            map: 0, map_menu: false, list_scroll: 0, reveal_row: None, focus: None, controls: Vec::new(), row_controls: None,
            picker: None, listen: None, conflict: None, close_confirm: false, close_return_focus: None, reload_confirm: false, reset_confirm: false, edit_text: None, select_text: false,
            held: HashSet::new(), activation: None, swallowed: HashSet::new(), feedback: None, disk_error: None, now: 0.0, commands: Vec::new(),
        }
    }
}

impl InputActionsPanelState {
    /// Call when selecting a project. Reads the asset without creating directories or touching the scene.
    pub(crate) fn open_project(&mut self, root: &Path) { *self = Self { draft: draft::Draft::open(root), ..Self::default() }; }

    /// Feed snapshots from the runtime owner. Passing None returns to the preserved authoring draft.
    pub(crate) fn set_runtime(&mut self, snapshot: Option<&ActionBindings>, sandbox: bool) {
        if snapshot.is_some() != self.runtime.is_some() || sandbox != self.sandbox {
            self.listen = None;
            self.conflict = None;
            self.picker = None;
            self.map_menu = false;
            self.close_confirm = false;
            self.close_return_focus = None;
            self.reload_confirm = false;
            self.reset_confirm = false;
            self.set_focus(None);
            self.feedback = None;
            self.list_scroll = 0;
            self.reveal_row = None;
            self.phases.clear();
            self.corrupt_overrides = false;
        }
        self.runtime = snapshot.cloned();
        self.sandbox = sandbox;
        self.clamp_map();
    }

    pub(crate) fn set_runtime_phases(&mut self, phases: impl IntoIterator<Item = (String, ActionState)>) { self.phases = phases.into_iter().collect(); }
    pub(crate) fn set_corrupt_overrides(&mut self, corrupt: bool) { self.corrupt_overrides = corrupt; }
    pub(crate) fn report_runtime_error(&mut self, error: String) { self.notify(error, crate::theme_ext::pk::ERR, 2.5, None); }
    pub(crate) fn focus_id(&self) -> Option<&str> { self.focus.as_deref() }
    pub(crate) fn is_listening(&self) -> bool { self.listen.is_some() }
    pub(crate) fn is_dirty(&self) -> bool { self.draft.dirty() }
    pub(crate) fn drain_commands(&mut self) -> impl Iterator<Item = PanelCommand> + '_ { self.commands.drain(..) }

    fn asset(&self) -> &InputActionAsset { self.runtime.as_ref().map_or(&self.draft.asset, ActionBindings::effective) }
    fn authoring(&self) -> bool { self.runtime.is_none() && !self.sandbox && self.draft.editable() }
    fn can_bind(&self) -> bool { self.authoring() || self.runtime.is_some() }
    fn clamp_map(&mut self) { self.map = self.map.min(self.asset().maps.len().saturating_sub(1)); }
    fn layer(&self) -> Layer {
        if self.listen.is_some() { Layer::Listening }
        else if self.conflict.is_some() { Layer::Conflict }
        else if self.picker.is_some() { Layer::Picker }
        else if self.close_confirm || self.reload_confirm || self.reset_confirm { Layer::Confirm }
        else if self.map_menu { Layer::Maps }
        else { Layer::Main }
    }
}

pub(crate) fn build(tree: &mut UiTree, _app: &App, state: &mut InputActionsPanelState, w: f32, h: f32) -> UiNodeId {
    layout::build(tree, state, w, h)
}

/// Route an already resolved control. Pass the button for press activation, or None
/// when the source edge has already completed (for example, a click-on-release host).
pub(crate) fn control(state: &mut InputActionsPanelState, id: &str, button: Option<me_platform::MouseButton>) -> bool {
    state.activate_id(id, button.map(InputTrigger::Mouse))
}

/// Click-on-release hosts use this before forwarding the event to gameplay.
/// While listening, route only the Cancel button here and send other pointer edges to physical.
pub(crate) fn pointer_control(state: &mut InputActionsPanelState, id: &str, button: me_platform::MouseButton, pressed: bool) -> bool {
    if button != me_platform::MouseButton::Left { return false; }
    let trigger = InputTrigger::Mouse(button);
    if state.is_listening() && id != "Btn_CancelRebind" { return false; }
    if pressed {
        if id != "Btn_CancelRebind" { return false; }
        if state.activate_id(id, None) {
            state.swallowed.insert(trigger);
            return true;
        }
        return false;
    }
    if state.activation == Some(trigger) || state.swallowed.contains(&trigger) { return false; }
    state.held.remove(&trigger);
    state.activate_id(id, None)
}

/// Route focused panel input, capture input, and paired releases here. A live
/// evaluator should still observe consumed edges to track physical neutrality.
pub(crate) fn physical(state: &mut InputActionsPanelState, edge: InputEdge, repeat: bool, modifiers: ModifierMask) -> bool {
    state.physical(edge, repeat, modifiers)
}

/// Append after computing layout so the tooltip can use the shared view's actual bounds.
pub(crate) fn tooltip(tree: &mut UiTree, root: UiNodeId, hovered: &str) -> bool {
    layout::tooltip(tree, root, hovered)
}
