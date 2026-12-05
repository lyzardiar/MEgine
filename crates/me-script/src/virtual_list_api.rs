//! Typed boundary between Canvas virtual lists and scripts.

use crate::canvas_controls::CanvasDispatch;
use me_base::AssetGuid;
use me_ecs::{Entity, Resource};
use std::collections::{BTreeMap, HashMap};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod quickjs;

pub const MAX_SCRIPT_VIRTUAL_LIST_ITEMS: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub enum ScriptVirtualRowValue {
    Bool(bool),
    I32(i32),
    F32(f32),
    Text(String),
    Color([f32; 4]),
    Sprite { guid: Option<AssetGuid>, path: String, slice_id: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptVirtualRowRecord {
    pub key: String,
    pub interactable: bool,
    pub fields: BTreeMap<String, ScriptVirtualRowValue>,
}

#[derive(Debug, PartialEq)]
pub enum VirtualListCommand {
    Set(Vec<ScriptVirtualRowRecord>),
    Insert(usize, ScriptVirtualRowRecord),
    Update(ScriptVirtualRowRecord),
    Remove(String),
    Move(String, usize),
    Clear,
    Scroll(VirtualListScrollTarget),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VirtualListScrollAlign { #[default] Nearest, Start, Center, End }

#[derive(Clone, Debug, PartialEq)]
pub enum VirtualListScrollTarget {
    Offset(f32),
    Index(usize, VirtualListScrollAlign),
    Key(String, VirtualListScrollAlign),
}

/// Pass the cause back when reconciliation produces another row callback.
#[derive(Clone, Debug)]
pub struct VirtualListCallbackCause(pub(crate) CanvasDispatch);

#[derive(Clone, Debug)]
pub struct VirtualListScrollRequest {
    pub list: Entity,
    pub target: VirtualListScrollTarget,
    pub cause: VirtualListCallbackCause,
}

#[derive(Resource, Default)]
pub struct VirtualListScriptQueue {
    scrolls: Vec<VirtualListScrollRequest>,
    data_causes: HashMap<Entity, VirtualListCallbackCause>,
}

impl VirtualListScriptQueue {
    /// Drain in submission order before the current frame's list reconciliation.
    pub fn drain_scrolls(&mut self) -> Vec<VirtualListScrollRequest> { std::mem::take(&mut self.scrolls) }

    /// Take once per reconciliation and share the cause across its row callbacks.
    pub fn take_data_cause(&mut self, list: Entity) -> Option<VirtualListCallbackCause> { self.data_causes.remove(&list) }

    pub fn record_scroll(&mut self, request: VirtualListScrollRequest) { self.scrolls.push(request); }

    pub fn record_data_change(&mut self, list: Entity, cause: VirtualListCallbackCause) {
        self.data_causes.entry(list).and_modify(|previous| {
            if previous.0.depth <= cause.0.depth { *previous = cause.clone(); }
        }).or_insert(cause);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptVirtualRowIdentity {
    pub list_entity: Entity,
    pub row_entity: Entity,
    pub key: String,
    pub index: usize,
    pub generation: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum VirtualListControlValue<'a> {
    Toggle(bool),
    Slider(f32),
    Dropdown { index: i32, option_text: &'a str },
    InputText(&'a str),
}

/// Identity and values are captured by runtime input before dispatching any scripts.
#[derive(Clone, Copy, Debug)]
pub enum VirtualListRowEvent<'a> {
    Bind { interactable: bool, fields: &'a BTreeMap<String, ScriptVirtualRowValue> },
    Recycle,
    Click { control: Entity, control_name: &'a str, click_count: u32 },
    ValueChanged { control: Entity, control_name: &'a str, value: VirtualListControlValue<'a> },
}

/// Invoke list-owner behavior slots with a frozen row snapshot. Pass the cause from
/// script-driven reconciliation, or `None` for fresh input or engine-driven changes.
#[cfg(not(target_arch = "wasm32"))]
pub use crate::session::dispatch_virtual_list_row;
