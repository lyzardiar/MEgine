//! Deterministic RON replay and payload-free dispatch observations for both hosts.

pub mod scrollbar;

use super::{CanvasA11y, CanvasA11yDispatch, CanvasA11yHostState, CanvasA11yPrepareError, CanvasA11yRequest, CanvasA11ySnapshot};
use crate::{CanvasRuntime, canvas_replay::CanvasEvent};
use accesskit::{Action, ActionData, ActionRequest, Node, NodeId, TreeId};
use bevy_ecs::prelude::{Entity, Resource, World};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

#[derive(Default)]
pub struct CanvasA11yReplayFrame {
    pub input: Vec<CanvasEvent>,
    pub accessibility: Vec<CanvasA11yReplayEvent>,
}

#[derive(Deserialize)]
pub enum CanvasA11yReplayEvent {
    Queue(u64, CanvasA11ySelector, CanvasA11yReplayAction),
    Resubmit(u64),
    Dispatch,
}

#[derive(Deserialize)]
pub enum CanvasA11ySelector {
    /// Exact, unique published label.
    Label(String),
    /// Zero-based index in the current reading order.
    Index(usize),
    /// Replay-local ID as recorded in a previous normalized snapshot.
    Id(u64),
}

#[derive(Deserialize)]
pub enum CanvasA11yReplayAction { Focus, Click, Increment, Decrement, SetNumber(f64), SetText(String) }

impl CanvasA11yReplayAction {
    fn request(self, target_node: NodeId) -> ActionRequest {
        let (action, data) = match self {
            Self::Focus => (Action::Focus, None),
            Self::Click => (Action::Click, None),
            Self::Increment => (Action::Increment, None),
            Self::Decrement => (Action::Decrement, None),
            Self::SetNumber(value) => (Action::SetValue, Some(ActionData::NumericValue(value))),
            Self::SetText(value) => (Action::SetValue, Some(ActionData::Value(value.into_boxed_str()))),
        };
        ActionRequest { action, target_tree: TreeId::ROOT, target_node, data }
    }
}

#[derive(Default)]
pub struct CanvasA11yReplay {
    prepared: HashMap<u64, CanvasA11yRequest>,
    pending: VecDeque<CanvasA11yRequest>,
    ids: HashMap<NodeId, u64>,
    receipts: Vec<CanvasA11yReplayReceipt>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct CanvasA11yReplayReport {
    pub focus: Option<u64>,
    pub nodes: Vec<CanvasA11yReplayNode>,
    pub events: CanvasA11yEventCounts,
    pub receipts: Vec<CanvasA11yReplayReceipt>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct CanvasA11yReplayNode {
    pub id: u64,
    pub role: String,
    pub label: String,
    pub bounds: [f64; 4],
    pub disabled: bool,
    pub read_only: bool,
    pub actions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toggled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<CanvasA11yReplayRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct CanvasA11yReplayRange {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub value: f64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct CanvasA11yEventCounts {
    pub clicks: u64,
    pub slider_value_changes: u64,
    pub toggle_value_changes: u64,
    pub text_value_changes: u64,
    pub text_submits: u64,
}

/// Optional ordered evidence at the Canvas binding dispatch boundary. Password payloads
/// are omitted by the caller before an entry can reach this resource.
#[derive(Default, Resource)]
pub struct CanvasA11yCallbackTrace(Vec<CanvasA11yCallback>);

impl CanvasA11yCallbackTrace {
    pub fn take(&mut self) -> Vec<CanvasA11yCallback> { std::mem::take(&mut self.0) }

    pub(crate) fn record(world: &mut World, entity: Entity, payload: impl FnOnce() -> CanvasA11yCallbackPayload) {
        if let Some(mut trace) = world.get_resource_mut::<Self>() {
            trace.0.push(CanvasA11yCallback { entity: entity.to_bits(), payload: payload() });
        }
    }
}

#[derive(Serialize)]
pub struct CanvasA11yCallback {
    entity: u64,
    #[serde(flatten)]
    payload: CanvasA11yCallbackPayload,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CanvasA11yCallbackPayload {
    Click { count: u32 },
    SliderValueChanged { value: f32 },
    ToggleValueChanged { value: bool },
    TextValueChanged { count: u32, #[serde(skip_serializing_if = "Option::is_none")] value: Option<String> },
    TextSubmitted { count: u32, #[serde(skip_serializing_if = "Option::is_none")] value: Option<String> },
    TextEndEdit { count: u32, #[serde(skip_serializing_if = "Option::is_none")] value: Option<String> },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct CanvasA11yReplayReceipt {
    pub request_id: u64,
    pub outcome: CanvasA11yReplayOutcome,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", content = "status", rename_all = "snake_case")]
pub enum CanvasA11yReplayOutcome {
    Queued,
    Requeued,
    UnknownTarget,
    UnknownRequest,
    Rejected(CanvasA11yPrepareError),
    Dispatched(CanvasA11yDispatch),
}

impl CanvasA11yReplay {
    /// Process in the host's semantic dispatch phase, after physical input and before the value flush.
    pub fn apply(&mut self, a11y: &mut CanvasA11y, runtime: &mut CanvasRuntime, world: &mut World, state: CanvasA11yHostState,
        events: impl IntoIterator<Item = CanvasA11yReplayEvent>,
    ) {
        use CanvasA11yReplayOutcome::*;
        for event in events {
            let (request_id, outcome) = match event {
                CanvasA11yReplayEvent::Queue(request_id, selector, action) => {
                    let snapshot = a11y.sync(runtime, world, state);
                    self.assign_ids(snapshot);
                    let outcome = self.resolve(snapshot, selector).map_or(UnknownTarget, |node| {
                        match a11y.gate().prepare(request_id, action.request(node)) {
                            Ok(request) => {
                                self.prepared.insert(request_id, request.clone());
                                self.pending.push_back(request);
                                Queued
                            }
                            Err(error) => Rejected(error),
                        }
                    });
                    (request_id, outcome)
                }
                CanvasA11yReplayEvent::Resubmit(request_id) => {
                    let outcome = self.prepared.get(&request_id).map_or(UnknownRequest, |request| {
                        self.pending.push_back(request.clone());
                        Requeued
                    });
                    (request_id, outcome)
                }
                CanvasA11yReplayEvent::Dispatch => {
                    a11y.sync(runtime, world, state);
                    while let Some(request) = self.pending.pop_front() {
                        let request_id = request.request_id();
                        let result = a11y.dispatch(runtime, world, request);
                        self.receipts.push(CanvasA11yReplayReceipt { request_id, outcome: Dispatched(result) });
                    }
                    continue;
                }
            };
            self.receipts.push(CanvasA11yReplayReceipt { request_id, outcome });
        }
    }

    /// Read after the frame's callbacks and final layout. Counters are cumulative for this runtime's Play session.
    pub fn finish_frame(&mut self, snapshot: &CanvasA11ySnapshot, runtime: &CanvasRuntime) -> CanvasA11yReplayReport {
        self.assign_ids(snapshot);
        let (slider_value_changes, toggle_value_changes) = runtime.standard.slider_and_toggle_counts();
        let (text_value_changes, text_submits) = runtime.inputs.callback_counts();
        CanvasA11yReplayReport {
            focus: snapshot.focus.map(|id| self.ids[&id]),
            nodes: snapshot.nodes.iter().map(|(id, node)| normalized(self.ids[id], node)).collect(),
            events: CanvasA11yEventCounts { clicks: runtime.total_clicks(), slider_value_changes, toggle_value_changes, text_value_changes, text_submits },
            receipts: std::mem::take(&mut self.receipts),
        }
    }

    fn assign_ids(&mut self, snapshot: &CanvasA11ySnapshot) {
        for (id, _) in &snapshot.nodes {
            let next = self.ids.len() as u64 + 1;
            self.ids.entry(*id).or_insert(next);
        }
    }

    fn resolve(&self, snapshot: &CanvasA11ySnapshot, selector: CanvasA11ySelector) -> Option<NodeId> {
        match selector {
            CanvasA11ySelector::Index(index) => snapshot.nodes.get(index).map(|(id, _)| *id),
            CanvasA11ySelector::Id(local) => snapshot.nodes.iter().find_map(|(id, _)| (self.ids[id] == local).then_some(*id)),
            CanvasA11ySelector::Label(label) => {
                let mut matches = snapshot.nodes.iter().filter(|(_, node)| node.label() == Some(label.as_str()));
                let (id, _) = matches.next()?;
                matches.next().is_none().then_some(*id)
            }
        }
    }
}

fn normalized(id: u64, node: &Node) -> CanvasA11yReplayNode {
    use accesskit::{Role, Toggled};
    let bounds = node.bounds().unwrap_or_default();
    let range = node.numeric_value().map(|value| CanvasA11yReplayRange {
        min: node.min_numeric_value().unwrap_or_default(), max: node.max_numeric_value().unwrap_or_default(),
        step: node.numeric_value_step().unwrap_or_default(), value,
    });
    let snap = |value: f64| (value * 10_000.0).round() / 10_000.0 + 0.0;
    let extent = |value| match snap(value) { 0.0 => value, rounded => rounded };
    CanvasA11yReplayNode {
        id, role: format!("{:?}", node.role()), label: node.label().unwrap_or_default().into(),
        bounds: [snap(bounds.x0), snap(bounds.y0), extent(bounds.width()), extent(bounds.height())], disabled: node.is_disabled(), read_only: node.is_read_only(),
        actions: super::semantics::ACTIONS.into_iter().filter(|&action| node.supports_action(action)).map(|action| format!("{action:?}")).collect(),
        toggled: node.toggled().map(|value| value == Toggled::True), range,
        value: if node.role() == Role::PasswordInput { None } else { node.value().map(str::to_owned) },
    }
}
