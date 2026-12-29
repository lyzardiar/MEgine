//! EventTrigger observes the committed Canvas route and invokes only authored script slots.

use super::*;
use me_scene::{CanvasTriggerKind, SceneName, UiEventTrigger, UiEventTriggerBinding};
use me_script::{CanvasTriggerDispatch, CanvasTriggerEvent, CanvasTriggerSkipReason, dispatch_canvas_trigger};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasEventTriggerTraceRow {
    pub case: String,
    pub step: usize,
    pub order: usize,
    pub kind: &'static str,
    pub source: String,
    pub slot_id: Option<u32>,
    pub method: Option<String>,
    pub result: &'static str,
    pub reason: Option<String>,
}

/// Supplementary routing evidence. These records are independent of the shared JSONL stream.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasEventTriggerRoute {
    pub case: String,
    pub step: usize,
    pub sample: u64,
    pub pointer_id: u64,
    pub action: String,
    pub position: Option<[f32; 2]>,
    pub hit: Option<String>,
    pub capture: Option<String>,
    pub cancel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasEventTriggerDiagnostic {
    pub source: Entity,
    pub kind: CanvasTriggerKind,
    pub row: usize,
    pub reason: String,
}

#[derive(Default)]
struct Trace {
    case: String,
    step: usize,
    order: usize,
    sample: u64,
    names: HashMap<Entity, String>,
    events: Vec<CanvasEventTriggerTraceRow>,
    routes: Vec<CanvasEventTriggerRoute>,
}

impl Trace {
    fn name(&self, world: &World, entity: Entity) -> String {
        self.names.get(&entity).cloned()
            .or_else(|| world.get::<SceneName>(entity).map(|name| name.0.clone()))
            .unwrap_or_default()
    }

    fn record(&mut self, kind: &'static str, source: String, binding: (Option<u32>, Option<&str>), result: &'static str, reason: Option<String>) {
        self.events.push(CanvasEventTriggerTraceRow {
            case: self.case.clone(), step: self.step, order: self.order, kind, source,
            slot_id: binding.0, method: binding.1.map(str::to_owned), result, reason,
        });
        self.order += 1;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Source {
    receiver: CanvasReceiver,
    view: u64,
    owner: crate::CanvasOwner,
}

struct Press {
    source: Source,
    control_owned: bool,
    name: Option<String>,
}

#[derive(Default)]
pub(crate) struct EventTriggers {
    playing: bool,
    boundary: bool,
    cancel_start: usize,
    last_cancel: Option<CanvasCancelReason>,
    input_active: bool,
    position: Option<[f32; 2]>,
    ignore_release: bool,
    hover: Option<Source>,
    focus: Option<CanvasReceiver>,
    press: Option<Press>,
    click: Option<Source>,
    trace: Option<Trace>,
    reported: HashSet<(Entity, CanvasTriggerKind, usize, String)>,
    diagnostics: Vec<CanvasEventTriggerDiagnostic>,
}

impl EventTriggers {
    pub(super) fn start(&mut self) {
        self.playing = true;
        self.input_active = true;
    }

    pub(super) fn stop(&mut self) {
        let trace = self.trace.take();
        *self = Self { trace, ..Self::default() };
    }

    pub(super) fn cancel(&mut self, reason: CanvasCancelReason) {
        let Some(press) = self.press.take() else { return; };
        self.ignore_release = true;
        self.last_cancel = Some(reason);
        if let Some(trace) = &mut self.trace {
            trace.record("Cancel", press.name.unwrap_or_default(), (None, None), "success", Some(format!("{reason:?}")));
        }
    }

    pub(super) fn finish_release(&mut self) {
        self.press = None;
    }

    pub(super) fn built_in(&mut self, world: &World, entity: Entity) {
        if self.boundary && let Some(trace) = &mut self.trace {
            trace.record("BuiltInAction", trace.name(world, entity), (None, None), "success", None);
        }
    }

    fn report(&mut self, source: Entity, kind: CanvasTriggerKind, row: usize, reason: String) {
        if self.reported.insert((source, kind, row, reason.clone())) {
            tracing::warn!(?source, ?kind, row, %reason, "Canvas EventTrigger listener did not complete");
            self.diagnostics.push(CanvasEventTriggerDiagnostic { source, kind, row, reason });
        }
    }
}

impl CanvasRuntime {
    /// Label the following replay boundary. Collection begins on the first labelled step.
    pub fn canvas_event_trigger_trace_step(&mut self, case: &str, step: usize) {
        let trace = self.triggers.trace.get_or_insert_with(Trace::default);
        if trace.case != case || trace.step != step {
            if trace.case != case { trace.sample = 0; }
            trace.case = case.to_owned();
            trace.step = step;
            trace.order = 0;
        }
    }

    /// Scene names are the default. A fixture can specify an alias for an ambiguous name.
    pub fn set_canvas_event_trigger_fixture_name(&mut self, entity: Entity, name: impl Into<String>) {
        self.triggers.trace.get_or_insert_with(Trace::default).names.insert(entity, name.into());
    }

    pub fn take_canvas_event_trigger_trace(&mut self) -> Vec<CanvasEventTriggerTraceRow> {
        self.triggers.trace.as_mut().map_or_else(Vec::new, |trace| std::mem::take(&mut trace.events))
    }

    pub fn take_canvas_event_trigger_routes(&mut self) -> Vec<CanvasEventTriggerRoute> {
        self.triggers.trace.as_mut().map_or_else(Vec::new, |trace| std::mem::take(&mut trace.routes))
    }

    pub fn take_canvas_event_trigger_diagnostics(&mut self) -> Vec<CanvasEventTriggerDiagnostic> {
        std::mem::take(&mut self.triggers.diagnostics)
    }

    /// Host boundary for an active Game view losing or reacquiring input. Reacquisition waits for
    /// a fresh pointer sample. Use set_nav_paused for Pause/Freeze and reset_interaction for Stop.
    pub fn set_canvas_event_trigger_input_active(&mut self, world: &mut World, active: bool) {
        if active {
            self.triggers.input_active = self.triggers.playing;
        } else {
            self.focus_lost(world);
            self.triggers.input_active = false;
        }
    }

    pub(super) fn begin_trigger_focus_loss(&mut self) -> bool {
        self.triggers.position = None;
        self.triggers.ignore_release = true;
        self.open_trigger_boundary(self.triggers.playing)
    }

    fn open_trigger_boundary(&mut self, admitted: bool) -> bool {
        let opened = admitted && !self.triggers.boundary;
        if opened {
            self.triggers.boundary = true;
            self.triggers.cancel_start = self.cancels.len();
            self.triggers.last_cancel = None;
        }
        opened
    }

    pub(crate) fn begin_trigger_input(&mut self) -> bool {
        let active = self.frame.view().is_some_and(|view| view.viewport.is_valid() && self.trigger_game_view(view));
        self.open_trigger_boundary(active && !self.nav.paused)
    }

    pub(super) fn begin_trigger_layout(&mut self, view: CanvasView) -> bool {
        let opened = self.open_trigger_boundary(self.trigger_game_view(view) && !self.nav.paused);
        if opened && self.frame.view().is_some_and(|old| old.id != view.id) { self.triggers.position = None; }
        opened
    }

    fn trigger_game_view(&self, view: CanvasView) -> bool {
        self.triggers.playing && self.triggers.input_active && !self.visual_subpass
            && view.world_preview.is_none() && view.overlay_preview.is_none() && !self.frame.scene_ghost_layout
    }

    pub(super) fn note_trigger_pointer(&mut self, sample: CanvasPointerSample) {
        if sample.pointer_id != MOUSE_POINTER_ID { return; }
        if sample.action == PointerAction::Cancel {
            self.triggers.position = None;
            self.triggers.cancel(CanvasCancelReason::Host);
            self.triggers.ignore_release = true;
        } else if matches!(sample.action, PointerAction::Move | PointerAction::Press(Left))
            || sample.action == PointerAction::Release(Left) && !self.triggers.ignore_release
        {
            if sample.action == PointerAction::Press(Left) { self.triggers.ignore_release = false; }
            self.triggers.position = sample.position.filter(|position| position.iter().all(|value| value.is_finite()));
        }
    }

    pub(super) fn record_trigger_route(&mut self, world: &World, sample: CanvasPointerSample, hit: Option<CanvasHitDetail>, event: &CanvasPointerEvent, cancel: Option<CanvasCancelReason>) {
        let Some(trace) = &mut self.triggers.trace else { return; };
        trace.routes.push(CanvasEventTriggerRoute {
            case: trace.case.clone(), step: trace.step, sample: trace.sample, pointer_id: sample.pointer_id,
            action: format!("{:?}", sample.action), position: sample.position,
            hit: hit.map(|hit| trace.name(world, hit.entity)),
            capture: event.capture.map(|capture| trace.name(world, capture.entity)),
            cancel: self.triggers.last_cancel.or(cancel).map(|reason| format!("{reason:?}")),
        });
        trace.sample += 1;
    }

    pub(super) fn capture_trigger_press(&mut self, world: &World, hit: Option<CanvasHitDetail>, control_owned: bool) {
        if !self.triggers.boundary { return; }
        let Some(hit) = hit else { return; };
        let Some(source) = self.trigger_hit(world, hit) else { return; };
        self.triggers.press = Some(Press {
            source, control_owned,
            name: self.triggers.trace.as_ref().map(|trace| trace.name(world, source.receiver.entity)),
        });
    }

    pub(super) fn trigger_preserves_focus(&self, world: &World) -> bool {
        self.triggers.press.as_ref().is_some_and(|press| !press.control_owned &&
            ordinary_trigger_focus_eligible(&self.frame, world, press.source.receiver.entity))
    }

    pub(super) fn complete_trigger_click(&mut self, world: &mut World, hit: Option<CanvasHitDetail>, control_owned: bool, activated: bool) {
        let Some(press) = self.triggers.press.as_ref() else { return; };
        let control_owned = press.control_owned || control_owned;
        if !self.triggers.boundary || control_owned && !activated { return; }
        let Some(source) = hit.and_then(|hit| self.trigger_hit(world, hit)) else { return; };
        if source != press.source { return; }
        if !control_owned { self.ordinary_pointer_focus(world, source.receiver.entity); }
        self.triggers.click = Some(source);
    }

    fn trigger_hit(&self, world: &World, hit: CanvasHitDetail) -> Option<Source> {
        let view = self.frame.view()?.id;
        let receiver = CanvasReceiver { entity: hit.entity, canvas: hit.canvas };
        let owner = self.frame.owner(hit.canvas)?;
        (world.get::<UiEventTrigger>(hit.entity).is_some() && self.trigger_source_live(world, receiver, true))
            .then_some(Source { receiver, view, owner })
    }

    fn trigger_source_live(&self, world: &World, source: CanvasReceiver, pointer: bool) -> bool {
        self.frame.node(source.entity).is_some_and(|node| node.canvas == source.canvas)
            && self.frame.active_in_world(world, source.entity, source.canvas)
            && self.frame.group_interactable(source.entity)
            && crate::canvas_group::own_interactable(world, source.entity).unwrap_or(true)
            && if pointer { self.frame.raycast_eligible(source.entity) && !self.frame.hit_shields(source.entity) }
                else { self.frame.clipped_screen_rect(source.entity).is_some() }
    }

    pub(super) fn revalidate_trigger_press(&mut self, world: &World) {
        let Some(press) = &self.triggers.press else { return; };
        let reason = self.cancels.get(self.triggers.cancel_start..).and_then(|cancels|
            cancels.iter().find(|cancel| cancel.sample.pointer_id == MOUSE_POINTER_ID).and_then(|cancel| cancel.cancel_reason));
        let reason = reason.or_else(|| {
            if self.frame.view().is_none_or(|view| view.id != press.source.view) { Some(CanvasCancelReason::ViewChanged) }
            else if let Some(owner) = self.frame.owner(press.source.receiver.canvas) && owner != press.source.owner {
                Some(CanvasCancelReason::CameraOwnerChanged)
            } else if !self.trigger_source_live(world, press.source.receiver, true) || world.get::<UiEventTrigger>(press.source.receiver.entity).is_none() {
                Some(CanvasCancelReason::ReceiverInvalid)
            } else { None }
        });
        if let Some(reason) = reason { self.triggers.cancel(reason); }
    }

    pub(crate) fn finish_trigger_boundary(&mut self, world: &mut World, opened: bool) {
        if !opened { return; }
        let view = self.frame.view();
        let valid_view = view.filter(|view| view.viewport.is_valid());
        if valid_view.is_none() {
            self.triggers.position = None;
            self.triggers.cancel(CanvasCancelReason::ViewUnavailable);
        }
        self.revalidate_trigger_press(world);
        let old_hover = self.triggers.hover;
        let hover = self.triggers.position.filter(|_| self.open_dropdown().is_none()).and_then(|position| self.frame.hit_test_detail(position))
            .and_then(|hit| self.trigger_hit(world, hit));
        let old_focus = self.triggers.focus;
        let focus = self.focus_receiver();
        let click = self.triggers.click.take();
        self.triggers.hover = hover;
        self.triggers.focus = focus;
        let pixel = valid_view.zip(self.triggers.position).and_then(|(view, position)| view.viewport.window_to_target_unbounded(position));
        use CanvasTriggerKind::*;
        let events = [
            (PointerExit, old_hover.filter(|_| old_hover != hover).map(|source| source.receiver), true, false),
            (PointerEnter, hover.filter(|_| old_hover != hover).map(|source| source.receiver), true, true),
            (FocusLost, old_focus.filter(|old| focus.map(|new| new.entity) != Some(old.entity)), false, false),
            (FocusGained, focus.filter(|new| old_focus.map(|old| old.entity) != Some(new.entity)), false, true),
            (PointerClick, click.map(|source| source.receiver), true, true),
        ];
        for (kind, source, pointer, revalidate) in events {
            if let Some(source) = source {
                self.dispatch_trigger(world, source, kind, pointer.then_some(MOUSE_POINTER_ID), if pointer { pixel } else { None }, revalidate);
            }
        }
        self.triggers.boundary = false;
    }

    fn dispatch_trigger(&mut self, world: &mut World, source: CanvasReceiver, kind: CanvasTriggerKind, pointer_id: Option<u64>, target_px: Option<[f32; 2]>, revalidate: bool) {
        let Some(trigger) = world.get::<UiEventTrigger>(source.entity) else { return; };
        let event = CanvasTriggerEvent { kind: script_kind(kind), source: source.entity, canvas: source.canvas, pointer_id, target_px };
        let listeners = trigger.bindings(kind).to_vec();
        for (row, listener) in listeners.iter().enumerate() {
            if world.get::<UiEventTrigger>(source.entity).is_none() ||
                revalidate && !self.trigger_source_live(world, source, pointer_id.is_some())
            { break; }
            self.invoke_trigger_listener(world, kind, &event, row, listener);
        }
    }

    fn invoke_trigger_listener(&mut self, world: &mut World, kind: CanvasTriggerKind, event: &CanvasTriggerEvent, row: usize, listener: &UiEventTriggerBinding) {
        use CanvasTriggerDispatch::*;
        use CanvasTriggerSkipReason::*;
        let source_name = self.triggers.trace.as_ref().map(|trace| trace.name(world, event.source));
        let outcome = match (listener.target.resolve(world), listener.slot_id, listener.method.as_str()) {
            (None, _, _) => Skipped(TargetMissing),
            (_, None, _) => Skipped(SlotUnassigned),
            (_, _, "") => Skipped(MethodMissing),
            _ if !crate::SCRIPT_CALLBACKS => Skipped(SessionInactive),
            (Some(target), Some(slot), method) => dispatch_canvas_trigger(world, target, slot, method, event),
        };
        let reason = match &outcome {
            Skipped(PreparationFailed(_)) => Some("PreparationFailed".to_owned()),
            Skipped(reason) => Some(format!("{reason:?}")),
            Failed(_) => Some("CallbackFailed".to_owned()),
            Interrupted => Some("Interrupted".to_owned()),
            Succeeded => None,
        };
        if let Some((trace, name)) = self.triggers.trace.as_mut().zip(source_name) {
            let binding = (listener.slot_id, (!listener.method.is_empty()).then_some(listener.method.as_str()));
            let kind = event.kind.as_str();
            if outcome.attempted() {
                trace.record(kind, name.clone(), binding, "attempt", reason.clone());
            }
            match outcome {
                Succeeded => trace.record(kind, name, binding, "success", None),
                Skipped(_) => trace.record(kind, name, binding, "skip", reason.clone()),
                _ => {}
            }
        }
        if let Some(reason) = reason { self.triggers.report(event.source, kind, row, reason); }
    }
}

pub(crate) fn ordinary_trigger_focus_eligible(frame: &CanvasFrame, world: &World, entity: Entity) -> bool {
    world.get::<UiEventTrigger>(entity).is_some_and(|trigger| trigger.click_to_focus)
        && crate::canvas_group::own_interactable(world, entity).is_none()
        && world.get::<me_scene::UiScrollbar>(entity).is_none()
        && !frame.is_scrollbar_part(world, entity)
        && frame.effective_group(entity).effective_alpha > 0.0
        && frame.raycast_eligible(entity) && !frame.hit_shields(entity)
}

fn script_kind(kind: CanvasTriggerKind) -> me_script::CanvasTriggerKind {
    use me_script::CanvasTriggerKind as ScriptKind;
    match kind {
        CanvasTriggerKind::PointerEnter => ScriptKind::PointerEnter,
        CanvasTriggerKind::PointerExit => ScriptKind::PointerExit,
        CanvasTriggerKind::PointerClick => ScriptKind::PointerClick,
        CanvasTriggerKind::FocusGained => ScriptKind::FocusGained,
        CanvasTriggerKind::FocusLost => ScriptKind::FocusLost,
    }
}
