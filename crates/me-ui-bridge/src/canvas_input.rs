//! View-local Canvas input. ECS receiver handles carry their generation.

use crate::canvas::{CanvasDiagnostic, CanvasFrame, CanvasHitDetail, CanvasIssue, CanvasLocalPoint, CanvasView};
use crate::{CanvasScreenPlan, CanvasViewport};
use crate::canvas_actions::{ButtonHistory, CanvasClick, sync_demo_counters};
use crate::canvas_layout::LayoutDiagnostic;
use crate::canvas_focus::CanvasFocus;
use crate::canvas_nav_input::CanvasNavState;
use crate::canvas_input_field::{CanvasImeEvent, CanvasInputFields, CanvasInputHistory, CanvasKeySample, CanvasTextResult, input_valid};
use crate::canvas_scroll::{self, CanvasScrollStatus, CanvasWheelResult, CanvasWheelSample, ScrollGesture, ScrollLayout, ScrollTarget};
use crate::CanvasControlDiagnostic;
use crate::canvas_slider::SliderPointer;
use crate::canvas_scrollbar_input::{self, CanvasScrollbarChange, CanvasScrollbarChangeSource, ScrollbarPointer};
use crate::canvas_standard_controls::{self, StandardControls};
use crate::canvas_text_links::{CanvasLinkCancel, CanvasLinkCancelReason, CanvasLinkClick, LinkPointer};
use me_scene::UiSlider;

#[path = "canvas_pointer.rs"]
mod pointer;
#[path = "canvas_touch_route.rs"]
mod touch_route;
#[path = "canvas_event_trigger.rs"]
mod event_trigger;
pub(crate) use event_trigger::ordinary_trigger_focus_eligible;
pub use event_trigger::{CanvasEventTriggerDiagnostic, CanvasEventTriggerRoute, CanvasEventTriggerTraceRow};
#[path = "canvas_drag_input.rs"]
mod drag_input;
#[path = "canvas_tooltip.rs"]
mod tooltip;
pub use tooltip::CanvasTooltipState;
use drag_input::TooltipInput;
pub use drag_input::TooltipInputBoundary;
pub(crate) use pointer::invalidation_reason as drag_receiver_invalidation;
use pointer::{enabled_button, enabled_input, invalidation_reason, standard_receiver, validate_pointer};
use bevy_ecs::prelude::*;
use me_platform::MouseButton::Left;
use me_scene::UiButton;
use me_ui::UiRect;
use me_ui::pointer::{ButtonPointer, ButtonState, PointerAction, SelectableVisualState};
use std::collections::{HashMap, HashSet};

pub const MOUSE_POINTER_ID: u64 = 0;
static NEXT_PLAY_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CanvasReceiver {
    pub entity: Entity,
    pub canvas: Entity,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasPointerSample {
    pub pointer_id: u64,
    pub action: PointerAction,
    /// Physical window coordinates, when the host has a current pointer position.
    pub position: Option<[f32; 2]>,
    /// Host clock or replay timestamp.
    pub time: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasCancelReason {
    Host,
    ViewChanged,
    ViewUnavailable,
    CameraOwnerChanged,
    ReceiverInvalid,
    RowIdentityStale,
    CanvasInvalid(CanvasIssue),
    ScrollCapture,
    DragCapture,
    Wheel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasPointerEvent {
    pub view_id: u64,
    pub sample: CanvasPointerSample,
    pub hit: Option<CanvasHitDetail>,
    pub capture: Option<CanvasReceiver>,
    pub receiver: Option<CanvasReceiver>,
    pub previous_position: Option<[f32; 2]>,
    pub point: Option<CanvasLocalPoint>,
    pub previous_point: Option<CanvasLocalPoint>,
    pub click: Option<CanvasClick>,
    pub link_click: Option<CanvasLinkClick>,
    pub link_cancel: Option<CanvasLinkCancel>,
    pub scroll: Option<CanvasScrollStatus>,
    pub consumed: bool,
    /// A click or scroll changed layout. Refresh extraction before presentation.
    pub layout_changed: bool,
    pub cancel_reason: Option<CanvasCancelReason>,
}

#[path = "canvas_virtual_list_input.rs"]
mod canvas_virtual_list_input;
pub use canvas_virtual_list_input::PressedRowIdentity;

#[derive(Default)]
struct RoutedPointer {
    pressed_row: Option<crate::PressedRowIdentity>,
    button: ButtonPointer<CanvasReceiver>,
    position: Option<[f32; 2]>,
    local: Option<CanvasLocalPoint>,
    time: u64,
    /// The Button compatibility path only commits clicks for button-initiated capture.
    button_capture: bool,
    input_press: Option<CanvasReceiver>,
    input_selection: Option<([f32; 2], bool)>,
    press_hit: Option<Entity>,
    control_press: bool,
    scroll: ScrollGesture,
    scroll_velocity: Option<[f32; 2]>,
    left_down: bool,
    slider: SliderPointer,
    scrollbar: ScrollbarPointer,
    standard_press: Option<(CanvasReceiver, [f32; 2])>,
    link: LinkPointer,
    capture_scope: Option<PointerCaptureScope>,
    touch_slider_start: Option<(CanvasReceiver, f32)>,
}

#[derive(Clone, Copy)]
struct PointerCaptureScope {
    receiver: CanvasReceiver,
    visible: bool,
    modal: Option<Entity>,
}

impl RoutedPointer {
    fn capture(&self) -> Option<CanvasReceiver> { self.scroll.receiver().or(self.scrollbar.captured_receiver()).or(self.link.capture().map(|target| target.receiver)).or(self.slider.captured_receiver()).or(self.standard_press.map(|press| press.0)).or(self.input_press).or_else(|| self.button.captured()) }

    fn active_receiver(&self) -> Option<CanvasReceiver> { self.capture().or_else(|| self.scrollbar.pressed_receiver()) }

    fn cancel_child(&mut self, view_id: u64, sample: CanvasPointerSample, reason: CanvasCancelReason) -> Option<CanvasPointerEvent> {
        self.pressed_row = None;
        let capture = self.input_press.take().or_else(|| self.standard_press.take().map(|press| press.0)).or_else(|| self.slider.cancel()).or_else(|| self.button.captured())?;
        self.input_selection = None;
        self.button.release_capture();
        self.button_capture = false;
        Some(self.cancel_event(view_id, sample, Some(capture), reason))
    }

    fn cancel(&mut self, view_id: u64, sample: CanvasPointerSample, reason: CanvasCancelReason) -> CanvasPointerEvent {
        let mut event = self.cancel_event(view_id, sample, self.active_receiver(), reason);
        event.link_cancel = self.link.cancel(CanvasLinkCancelReason::Host);
        *self = Self::default();
        event
    }

    fn link_cancel_event(&self, view_id: u64, sample: CanvasPointerSample, cancel: CanvasLinkCancel) -> CanvasPointerEvent {
        let receiver = CanvasReceiver { entity: cancel.entity, canvas: cancel.canvas };
        let reason = if cancel.reason == CanvasLinkCancelReason::ScrollCapture { CanvasCancelReason::ScrollCapture } else { CanvasCancelReason::ReceiverInvalid };
        CanvasPointerEvent { link_cancel: Some(cancel), ..self.cancel_event(view_id, sample, Some(receiver), reason) }
    }

    fn suppressed_event(view_id: u64, sample: CanvasPointerSample) -> CanvasPointerEvent {
        CanvasPointerEvent { sample, consumed: true, ..Self::default().cancel_event(view_id, sample, None, CanvasCancelReason::Host) }
    }

    fn suppress(&mut self) {
        *self = Self { left_down: true, scroll: ScrollGesture::Suppressed, ..Default::default() };
    }

    fn cancel_event(&self, view_id: u64, sample: CanvasPointerSample, capture: Option<CanvasReceiver>, reason: CanvasCancelReason) -> CanvasPointerEvent {
        CanvasPointerEvent {
            view_id, sample: CanvasPointerSample { action: PointerAction::Cancel, ..sample }, hit: None, capture, receiver: capture,
            previous_position: self.position, point: None, previous_point: self.local, click: None, link_click: None, link_cancel: None, scroll: None, consumed: capture.is_some(),
            layout_changed: false, cancel_reason: capture.map(|_| reason),
        }
    }
}

/// One runtime per Game view. Feed each viewport/extraction before its queued samples or draw.
#[derive(Resource, Default)]
pub struct CanvasRuntime {
    pub(crate) frame: CanvasFrame,
    sibling_order_revision: u64,
    pub(crate) virtual_lists: crate::canvas_virtual_list::VirtualLists,
    pub(crate) virtual_focus_pending: Option<Entity>,
    pub(crate) virtual_submit: Option<crate::PressedRowIdentity>,
    pub(crate) focus: CanvasFocus,
    pub(crate) triggers: event_trigger::EventTriggers,
    pub(crate) nav: CanvasNavState,
    pub(crate) pointer_clicked: bool,
    pub(crate) pointer_ended_edit: bool,
    pointers: HashMap<u64, RoutedPointer>,
    touches: HashMap<u64, touch_route::TouchRoute>,
    touch_focus: Option<u64>,
    pointer_down_order: Vec<u64>,
    slider_rollbacks: Vec<(CanvasReceiver, f32)>,
    pub(crate) drag_drop: crate::canvas_drag_drop::CanvasDragDropSession,
    tooltip_input: TooltipInput,
    tooltip: tooltip::TooltipRuntime,
    history: HashMap<Entity, ButtonHistory>,
    cancels: Vec<CanvasPointerEvent>,
    new_diagnostics: Vec<CanvasDiagnostic>,
    previous_diagnostics: Vec<CanvasDiagnostic>,
    deferred_mask_warning_view: Option<u64>,
    previous_layout_diagnostics: HashSet<LayoutDiagnostic>,
    new_control_diagnostics: Vec<CanvasControlDiagnostic>,
    previous_control_diagnostics: HashMap<u64, Vec<CanvasControlDiagnostic>>,
    pub(crate) inputs: CanvasInputFields,
    initialize_scrolls: bool,
    initialized_scrolls: HashMap<Entity, ScrollLayout>,
    pub(crate) scroll_inertia: crate::ScrollInertiaState,
    pub(crate) button_tint_fades: HashMap<Entity, ([f32; 4], [f32; 4])>,
    previous_content_fit_issues: HashMap<u64, HashSet<(Entity, Entity, crate::ContentFitIssueKind, usize)>>,
    new_content_fit_issues: Vec<(u64, crate::ContentFitIssue)>,
    previous_aspect_fit_issues: HashMap<u64, HashSet<AspectFitIssueKey>>,
    new_aspect_fit_issues: Vec<CanvasAspectFitDiagnostic>,
    pub(crate) visual_subpass: bool,
    script_viewport: Option<CanvasViewport>,
    prepared_script_view: Option<(CanvasView, Option<std::sync::Arc<CanvasScreenPlan>>)>,
    pub(crate) standard: StandardControls,
    pub(crate) scrollbar_changes: Vec<CanvasScrollbarChange>,
    pub(crate) a11y_session: u64,
    pub(crate) a11y_input_epoch: u64,
    pub(crate) confirmed_this_tick: HashSet<Entity>,
    pub(crate) semantic_confirmed_this_tick: HashSet<Entity>,
    pub(crate) semantic_clicks: Vec<CanvasClick>,
    link_counts: HashMap<(Entity, u32, String), u32>,
    link_diagnostics: HashSet<(Entity, u64)>,
}

type AspectFitIssueKey = (u64, u64, u8, crate::CanvasAspectFitIssue);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasAspectFitDiagnostic {
    pub view_id: u64,
    pub canvas: Entity,
    pub entity: Entity,
    pub canvas_id: u64,
    pub entity_id: u64,
    pub mode: me_scene::AspectRatioFitMode,
    pub issue: crate::CanvasAspectFitIssue,
}

impl CanvasRuntime {
    pub fn begin_play(&mut self, world: &mut World) {
        let prepared = self.prepared_script_view.take().filter(|_| world.contains_resource::<me_script::ScriptCanvasLayoutSource>());
        me_script::ScriptCanvasLayoutSource::invalidate(world);
        world.remove_resource::<crate::canvas_script_scroll::PendingScriptScrolls>();
        self.script_viewport = None;
        self.reset_virtual_lists(world);
        self.reset_interaction();
        me_scene::SceneScriptHost::reset_canvas_drop_counts(world);
        crate::canvas_virtual_list::hide_virtual_templates(world);
        self.initialize_scrolls = true;
        self.focus.pending_start = true;
        CanvasInputFields::normalize_scene(world);
        if let Some((view, screen)) = prepared { self.prepare_script_view(world, view, screen); }
        sync_demo_counters(world);
        self.start_standard_controls(world);
        self.triggers.start();
    }

    pub fn frame(&self) -> &CanvasFrame { &self.frame }

    pub fn perf_metrics(&self) -> crate::CanvasPerfMetrics { self.frame.perf_metrics() }

    pub fn frame_generation(&self) -> u64 { self.frame.frame_generation() }

    /// Advance smooth UI animations (progress bars, scroll elastic/inertia, and button fades).
    /// Returns `true` if any state changed and the frame should be refreshed.
    pub fn advance_ui_animations(&mut self, world: &mut World, dt_secs: f32) -> bool {
        let mut changed = false;
        if crate::canvas_dirty::has_component_entities::<me_scene::UiProgressBar>(world) {
            changed |= crate::canvas_progress_bar::sync_progress_bars(world, dt_secs);
        }
        changed |= self.advance_scroll_inertia(world, dt_secs);
        changed |= self.advance_button_fades(world, dt_secs);
        changed
    }

    fn advance_button_fades(&mut self, world: &World, dt_secs: f32) -> bool {
        if !dt_secs.is_finite() || dt_secs <= 0.0 { return false; }
        if !crate::canvas_dirty::has_component_entities::<UiButton>(world) {
            self.button_tint_fades.clear();
            return false;
        }
        let mut active = HashSet::new();
        let mut changed = false;
        for node in &self.frame.nodes {
            let Some(button) = world.get::<UiButton>(node.entity) else { continue; };
            if button.transition != me_scene::SelectableTransition::ColorTint
                || !button.fade_duration.is_finite() || button.fade_duration <= 0.0
            {
                continue;
            }
            active.insert(node.entity);
            let target = match self.selectable_visual_state(world, node.entity) {
                SelectableVisualState::Normal => button.normal_color,
                SelectableVisualState::Hovered => button.hovered_color,
                SelectableVisualState::Focused => button.focused_color,
                SelectableVisualState::Pressed if button.pressed_color == [0.76, 0.80, 0.88, 1.0] => [0.78, 0.82, 0.90, 1.0],
                SelectableVisualState::Pressed => button.pressed_color,
                SelectableVisualState::Disabled => button.disabled_color,
            };
            let entry = self.button_tint_fades.entry(node.entity).or_insert((target, target));
            entry.1 = target;
            if entry.0 != target {
                let t = (dt_secs / button.fade_duration).clamp(0.0, 1.0);
                let mut done = true;
                for i in 0..4 {
                    let next = entry.0[i] + (target[i] - entry.0[i]) * t;
                    if (target[i] - next).abs() <= 1e-4 {
                        entry.0[i] = target[i];
                    } else {
                        entry.0[i] = next;
                        done = false;
                    }
                }
                if done { entry.0 = target; }
                changed = true;
            }
        }
        self.button_tint_fades.retain(|entity, _| active.contains(entity));
        changed
    }

    /// A host may build one reference view before its Sprite/Alpha publication.
    /// The frame continues to report and fail closed on missing masks, but the
    /// host must confirm these warnings after synchronizing assets.
    pub fn defer_mask_warnings_for_view(&mut self, view_id: Option<u64>) {
        self.deferred_mask_warning_view = view_id;
    }

    pub fn mask_warnings_deferred_for_view(&self, view_id: u64) -> bool {
        self.deferred_mask_warning_view == Some(view_id)
    }

    pub fn mask_warning_deferred(&self, issue: &CanvasDiagnostic) -> bool {
        self.mask_warnings_deferred_for_view(issue.view_id) && issue.reason == CanvasIssue::MissingMaskSprite
    }

    /// Drain only the warnings that need publication. Other newly observed
    /// diagnostics and pointer events keep their normal delivery boundaries.
    pub fn take_deferred_mask_diagnostics(&mut self) -> Vec<CanvasDiagnostic> {
        let view = self.deferred_mask_warning_view;
        let mut deferred = Vec::new();
        self.new_diagnostics.retain(|issue| {
            if view == Some(issue.view_id) && issue.reason == CanvasIssue::MissingMaskSprite {
                deferred.push(issue.clone());
                false
            } else { true }
        });
        deferred
    }

    /// A provisional failure that cleared during publication must not suppress
    /// a later real failure, even if the view was not laid out again this frame.
    pub fn clear_deferred_mask_warning(&mut self, issue: &CanvasDiagnostic) {
        if self.mask_warning_deferred(issue) {
            self.previous_diagnostics.retain(|previous| !previous.same_occurrence(issue));
        }
    }

    /// Withdraw the old script view before routing input or ticking a resized surface.
    pub fn prepare_script_viewport(&mut self, world: &mut World, viewport: CanvasViewport) {
        self.script_viewport = Some(viewport);
        if self.frame.view().is_none_or(|view| view.viewport != viewport) {
            me_script::ScriptCanvasLayoutSource::invalidate(world);
        }
    }

    /// Install the main Game view before callbacks, including before its first layout.
    pub fn prepare_script_view(&mut self, world: &mut World, view: CanvasView, screen: Option<std::sync::Arc<CanvasScreenPlan>>) {
        if !view.is_main_game() { return; }
        let view = screen.as_ref().map_or(view, |plan| CanvasView { layout_in_target_pixels: view.layout_in_target_pixels, safe_insets: view.safe_insets, orientation: view.orientation, ..plan.view(view.id, view.viewport) });
        let previous = self.prepared_script_view.as_ref().map(|(view, _)| *view).or_else(|| self.frame.view().filter(|view| view.is_main_game()));
        let previous_viewport = self.script_viewport.or_else(|| self.frame.view().filter(|view| view.is_main_game()).map(|view| view.viewport));
        if previous.is_none_or(|old| old.id != view.id || old.layout_in_target_pixels != view.layout_in_target_pixels) || previous_viewport != Some(view.viewport) || !view.viewport.is_valid() {
            me_script::ScriptCanvasLayoutSource::invalidate(world);
        }
        self.script_viewport = Some(view.viewport);
        if view.viewport.is_valid() {
            world.insert_resource(crate::canvas_script_layout::layout_source(&self.frame, view, screen.clone(), &self.inputs));
        }
        self.prepared_script_view = Some((view, screen));
    }

    /// Supply the same extracted camera and target size used to render this frame.
    pub fn layout_frame(&mut self, world: &mut World, view: impl Into<CanvasView>) -> &CanvasFrame {
        self.layout_frame_with_text(world, view, None)
    }

    /// Derive an unclipped image-mask layout for Scene's rejected-domain color pass.
    pub fn layout_scene_image_mask_ghost(&mut self, world: &mut World, view: CanvasView) {
        self.frame.scene_ghost_layout = view.id == 0;
        self.layout_frame(world, view);
        self.frame.scene_ghost_layout = false;
    }

    /// Compatibility entry point. Canvas shaping is owned by the frame's font publication.
    pub fn layout_frame_with_text<'a>(&mut self, world: &mut World, view: impl Into<CanvasView>, _text: impl Into<Option<&'a mut me_ui::TextEngine>>) -> &CanvasFrame {
        let was_screen = self.frame.screen.take().is_some();
        self.relayout_tracking_owners(world, view.into(), was_screen, true);
        self.publish_script_scrolls_before_input(world);
        &self.frame
    }

    /// Rebuild the single interactive screen from the plan shared with rendering.
    pub fn layout_screen(&mut self, world: &mut World, id: u64, viewport: CanvasViewport, plan: std::sync::Arc<CanvasScreenPlan>) -> &CanvasFrame {
        self.layout_screen_view(world, CanvasView::new(id, viewport, None), plan)
    }

    pub fn layout_screen_view(&mut self, world: &mut World, view: CanvasView, plan: std::sync::Arc<CanvasScreenPlan>) -> &CanvasFrame {
        let view = CanvasView { layout_in_target_pixels: view.layout_in_target_pixels, safe_insets: view.safe_insets, orientation: view.orientation, ..plan.view(view.id, view.viewport) };
        self.frame.screen = Some(plan);
        self.relayout(world, view);
        self.publish_script_scrolls_before_input(world);
        &self.frame
    }

    pub(crate) fn relayout(&mut self, world: &mut World, view: CanvasView) -> &CanvasFrame {
        self.relayout_tracking_owners(world, view, self.frame.screen.is_some(), true)
    }

    pub(crate) fn refresh_sibling_order(&mut self, world: &mut World) -> bool {
        if self.sibling_order_revision == me_script::canvas_sibling_order_revision(world) { return false; }
        let Some(view) = self.frame.view() else { return false; };
        // Publish geometry before the next sample. EventTrigger transitions run at its normal boundary.
        self.relayout_tracking_owners(world, view, self.frame.screen.is_some(), false);
        true
    }

    fn relayout_tracking_owners(&mut self, world: &mut World, view: CanvasView, track_owners: bool, route_triggers: bool) -> &CanvasFrame {
        let publishes_coordinates = !self.visual_subpass && !self.frame.scene_ghost_layout
            && view.is_main_game() && self.prepared_script_view.as_ref().is_none_or(|(prepared, _)| prepared.id == view.id && prepared.layout_in_target_pixels == view.layout_in_target_pixels)
            && self.script_viewport.is_none_or(|viewport| viewport == view.viewport);
        if publishes_coordinates && self.frame.view().is_none_or(|old| old.id != view.id || old.viewport != view.viewport || old.layout_in_target_pixels != view.layout_in_target_pixels) {
            me_script::ScriptCanvasCoordinates::invalidate(world);
        }
        if !self.visual_subpass && self.frame.view().is_some_and(|old| old.viewport != view.viewport || old.safe_insets != view.safe_insets || old.orientation != view.orientation) {
            self.tooltip_require_move();
        }
        let trigger_boundary = route_triggers && self.begin_trigger_layout(view);
        let old_id = self.frame.view().map_or(view.id, |old| old.id);
        if old_id != view.id || self.frame.view().is_some_and(|old| old.viewport.is_valid() && !view.viewport.is_valid()) {
            self.a11y_input_epoch += 1;
            self.tooltip_input.reset();
            self.cancel_all(if view.viewport.is_valid() { CanvasCancelReason::ViewChanged } else { CanvasCancelReason::ViewUnavailable }, crate::CanvasDragCancel::ViewChanged);
            self.reset_dropdown(world);
            if !self.nav.paused { self.clear_focus(world); }
            self.nav.clear_holds();
            self.pointer_clicked = false;
            self.pointer_ended_edit = false;
        }
        self.restore_cancelled_sliders(world);
        let old_owners: Vec<_> = if track_owners && old_id == view.id {
            self.frame.roots.iter().map(|root| (root.entity, root.owner)).collect()
        } else { Vec::new() };
        let old_focus = self.focused_entity().and_then(|entity| self.frame.node(entity).map(|node| (entity, node.canvas)));
        self.dispatch_pending_script_values(world);
        if publishes_coordinates { self.apply_script_scrolls(world, view.id); }
        let fonts_changed = self.frame.fonts.begin(world);
        self.sibling_order_revision = me_script::canvas_sibling_order_revision(world);
        if !self.visual_subpass && !self.frame.scene_ghost_layout
            && crate::canvas_dirty::has_component_entities::<me_scene::UiProgressBar>(world)
        {
            crate::canvas_progress_bar::sync_progress_bars(world, 0.0);
        }
        self.rebuild_virtual_frame(world, view);
        self.refresh_virtual_input(world);
        if !self.visual_subpass && view.viewport.is_valid() && view.world_preview.is_none() && view.overlay_preview.is_none() {
            for root in &self.frame.roots {
                if let Some(mut script) = world.get_mut::<me_script::ScriptCanvasState>(root.entity) && script.logical_size != Some(root.layout.logical_size) {
                    script.logical_size = Some(root.layout.logical_size);
                }
            }
        }
        if (self.initialize_scrolls || fonts_changed && !self.visual_subpass) && view.viewport.is_valid() {
            if canvas_scroll::reconcile_scrolls(&self.frame, world, &mut self.initialized_scrolls) {
                self.frame.rebuild(world, view, Some(&self.inputs));
            }
            for &entity in self.initialized_scrolls.keys() {
                if let Some(status) = self.scroll_status(world, entity) { canvas_scroll::store_position(world, &mut self.frame.fitted_scrolls, status); }
            }
        }
        let changed_owners: HashSet<_> = old_owners.iter().filter_map(|&(canvas, old)| {
            self.frame.owner(canvas).filter(|&current| current != old).map(|_| canvas)
        }).collect();
        self.reconcile_drag_layout(world, &changed_owners);
        self.refresh_pointers_after_layout(world, view.id, &changed_owners);
        if self.restore_cancelled_sliders(world) { self.rebuild_virtual_frame(world, view); }
        if self.open_dropdown().is_some_and(|popup| changed_owners.contains(&popup.host.canvas)) {
            let result = self.standard.dropdown.close(false, Default::default());
            self.apply_dropdown(world, result);
        }
        if !self.nav.paused && track_owners && old_focus.is_some_and(|(entity, canvas)| changed_owners.contains(&canvas)
            || self.frame.node(entity).is_none_or(|node| node.canvas != canvas) || self.frame.clipped_screen_rect(entity).is_none())
        {
            self.pointer_ended_edit |= self.focused_input().is_some();
            self.clear_focus(world);
        }
        self.record_link_diagnostics(world);
        if self.nav.submit.is_some_and(|latch| !crate::canvas_focus::focusable(&self.frame, world, latch.entity)) {
            self.nav.submit = None;
        }
        if self.focused_input().is_some_and(|entity| {
            self.frame.owners.get(&entity).is_none_or(|&canvas| !input_valid(&self.frame, world, CanvasReceiver { entity, canvas }))
        }) {
            self.pointer_ended_edit = true;
            self.inputs.blur(world);
        }
        self.refresh_standard_controls(world);
        self.advance_tooltip(world, 0.0);
        if !self.nav.paused && let Some(entity) = self.focused_entity() && world.get::<me_scene::UiScrollbar>(entity).is_some()
            && !self.frame.focusable(world, entity)
        { self.clear_focus(world); }
        if !self.visual_subpass && !self.frame.scene_ghost_layout && view.world_preview.is_none() && view.overlay_preview.is_none() {
            self.sync_focus(world, view);
            if !self.nav.paused && let Some(target) = self.virtual_focus_pending.take() { self.select_focus(world, target, false); }
        }
        self.inputs.refresh(&self.frame, world);
        if view.viewport.is_valid() {
            self.record_diagnostics(world, view.id);
        }
        if publishes_coordinates {
            if view.viewport.is_valid() {
                world.insert_resource(crate::canvas_script_layout::layout_source(&self.frame, view, self.frame.screen.clone(), &self.inputs));
            }
            self.frame.publish_script_coordinates(world, view.viewport);
        }
        self.finish_trigger_boundary(world, trigger_boundary);
        if trigger_boundary { self.refresh_sibling_order(world); }
        &self.frame
    }

    pub(crate) fn refresh_pointers(&mut self, world: &World, view_id: u64) {
        self.refresh_pointers_after_layout(world, view_id, &HashSet::new());
    }

    fn refresh_pointers_after_layout(&mut self, world: &World, view_id: u64, changed_owners: &HashSet<Entity>) {
        let frame = &self.frame;
        for (id, receiver) in self.standard.dropdown.take_invalid_presses(frame, changed_owners) {
            let pointer = self.pointers.entry(id).or_default();
            let sample = CanvasPointerSample { pointer_id: id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
            let reason = if changed_owners.contains(&receiver.canvas) { CanvasCancelReason::CameraOwnerChanged } else { invalidation_reason(frame, receiver) };
            self.cancels.push(pointer.cancel_event(view_id, sample, Some(receiver), reason));
            pointer.suppress();
        }
        let mut ids = self.pointer_down_order.clone();
        if !ids.contains(&MOUSE_POINTER_ID) { ids.push(MOUSE_POINTER_ID); }
        for id in ids {
            let Some(pointer) = self.pointers.get_mut(&id) else { continue; };
            let sample = CanvasPointerSample { pointer_id: id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
            let rollback = pointer.touch_slider_start;
            let popup_blocks = id != MOUSE_POINTER_ID && self.standard.dropdown.opened().is_some() && self.standard.dropdown.capture_press(id).is_none();
            let moved = pointer.active_receiver().or_else(|| pointer.slider.pressed_receiver()).filter(|receiver| changed_owners.contains(&receiver.canvas));
            let blocked = popup_blocks.then(|| pointer.active_receiver().or_else(|| pointer.slider.pressed_receiver())).flatten();
            if let Some(receiver) = moved.or(blocked) {
                let reason = if moved.is_some() { CanvasCancelReason::CameraOwnerChanged } else { CanvasCancelReason::ReceiverInvalid };
                let mut event = pointer.cancel_event(view_id, sample, Some(receiver), reason);
                let link_reason = if moved.is_some() { CanvasLinkCancelReason::ClippedOrMovedOut } else { CanvasLinkCancelReason::ModalOccluded };
                event.link_cancel = pointer.link.cancel(link_reason);
                self.cancels.push(event);
                self.slider_rollbacks.extend(rollback);
                if pointer.left_down { pointer.suppress(); } else { *pointer = RoutedPointer::default(); }
            } else {
                if let Some(cancel) = pointer.link.refresh(frame, world, pointer.position, self.standard.dropdown.opened().is_some()) {
                    self.cancels.push(pointer.link_cancel_event(view_id, sample, cancel));
                }
                if id != MOUSE_POINTER_ID { pointer.link.hover = None; }
                if let Some(cancel) = validate_pointer(frame, world, pointer, view_id, sample) {
                    self.cancels.push(cancel);
                    self.slider_rollbacks.extend(rollback);
                }
            }
            let hit = pointer.position.and_then(|point| if id == MOUSE_POINTER_ID { frame.hit_test_detail(point) } else { frame.hit_test_detail_touch(world, point) });
            let over_link = hit.is_some_and(|hit| frame.raycast_text_link(hit.entity, hit.point).is_some());
            let over_bar = pointer.position.zip(hit).is_some_and(|(position, hit)| canvas_scrollbar_input::hit_owner(frame, world, hit.entity, position).is_some());
            let over_standard = self.standard.playing && hit.is_some_and(|hit| standard_receiver(frame, world, hit).is_some());
            pointer.button.update((!over_link && !over_bar && !over_standard && pointer.scrollbar.pressed_receiver().is_none()
                && pointer.link.capture().is_none() && !pointer.scroll.consumes_pointer()).then(|| enabled_button(frame, world, hit)).flatten(), PointerAction::Move);
        }
    }

    fn record_link_diagnostics(&mut self, world: &World) {
        use std::hash::{DefaultHasher, Hash, Hasher};
        self.link_diagnostics.retain(|(entity, _)| world.get_entity(*entity).is_ok());
        self.link_counts.retain(|(entity, _, _), _| world.get_entity(*entity).is_ok());
        for node in &self.frame.nodes {
            let Some(layout) = self.frame.text_links.get(&node.entity) else { continue; };
            let diagnostics = layout.parsed.diagnostics();
            if diagnostics.is_empty() { continue; }
            let mut hasher = DefaultHasher::new();
            layout.source.hash(&mut hasher);
            if self.link_diagnostics.insert((node.entity, hasher.finish())) {
                let name = world.get::<me_scene::SceneName>(node.entity).map_or("", |name| name.0.as_str());
                tracing::warn!(entity = ?node.entity, name, count = diagnostics.len(), first = ?diagnostics[0], "Canvas rich text literal fallback");
            }
        }
    }

    pub(crate) fn text_link_visual(&self, entity: Entity) -> (Option<u32>, Option<u32>) {
        let span = |target: crate::canvas_text_links::LinkTarget| (target.receiver.entity == entity).then_some(target.span_index);
        let hover = self.pointers.get(&MOUSE_POINTER_ID).and_then(|pointer| pointer.link.hover.and_then(&span));
        let press = self.pointers.values().filter_map(|pointer| pointer.link.capture().and_then(&span)).min();
        (hover, press)
    }

    fn record_diagnostics(&mut self, world: &World, view_id: u64) {
        if !self.visual_subpass {
            let previous = self.previous_content_fit_issues.entry(view_id).or_default();
            let mut current = HashSet::new();
            for &issue in self.frame.content_fit_issues() {
                let key = (issue.canvas, issue.entity, issue.kind, issue.axis);
                if current.insert(key) && !previous.contains(&key) {
                    tracing::warn!(view_id, canvas_id = issue.canvas.to_bits(), node_id = issue.entity.to_bits(),
                        parent = ?issue.parent, axis = issue.axis, kind = ?issue.kind, "Canvas content fit diagnostic");
                    self.new_content_fit_issues.push((view_id, issue));
                }
            }
            *previous = current;
            self.record_aspect_fit_diagnostics(world, view_id);
        }
        for now in &self.frame.diagnostics {
            if self.previous_diagnostics.iter().any(|old| old.same_occurrence(now)) {
                continue;
            }
            if !self.mask_warning_deferred(now) { now.trace_warning(); }
            self.new_diagnostics.push(now.clone());
        }
        self.previous_diagnostics.clone_from(&self.frame.diagnostics);

        let mut current = HashSet::new();
        for &warning in self.frame.layout_diagnostics() {
            if current.insert(warning) && !self.previous_layout_diagnostics.contains(&warning) {
                tracing::warn!(view_id = warning.view_id, canvas_id = warning.canvas.to_bits(), node_id = warning.entity.to_bits(),
                    field = warning.field, clamped_to = warning.clamped_to, "Canvas auto layout clamped an invalid value");
            }
        }
        self.previous_layout_diagnostics = current;
        let previous = self.previous_control_diagnostics.entry(view_id).or_default();
        for now in &self.frame.control_diagnostics {
            if previous.contains(now) { continue; }
            tracing::warn!(view_id = now.view_id, canvas_id = now.canvas.to_bits(), node_id = now.entity.to_bits(), issue = ?now.issue, "Canvas control diagnostic");
            self.new_control_diagnostics.push(*now);
        }
        previous.clone_from(&self.frame.control_diagnostics);
    }

    fn record_aspect_fit_diagnostics(&mut self, world: &World, view_id: u64) {
        let previous = self.previous_aspect_fit_issues.entry(view_id).or_default();
        let mut current = HashSet::new();
        let stable_id = |entity: Entity| me_scene::scene_record_id(world, entity).unwrap_or_else(|| entity.to_bits());
        for status in self.frame.aspect_fit_statuses() {
            let Some(issue) = status.issue else { continue; };
            let (canvas_id, entity_id) = (stable_id(status.canvas), stable_id(status.entity));
            let key = (canvas_id, entity_id, status.mode as u8, issue);
            if current.insert(key) && !previous.contains(&key) {
                tracing::warn!(view_id, canvas_id, node_id = entity_id, mode = ?status.mode, ?issue, "Canvas aspect fit diagnostic");
                self.new_aspect_fit_issues.push(CanvasAspectFitDiagnostic { view_id, canvas: status.canvas, entity: status.entity,
                    canvas_id, entity_id, mode: status.mode, issue });
            }
        }
        *previous = current;
    }

    pub fn take_content_fit_diagnostics(&mut self) -> Vec<(u64, crate::ContentFitIssue)> { std::mem::take(&mut self.new_content_fit_issues) }
    /// Read newly observed problems. A problem can be emitted again after it clears in that view.
    pub fn take_aspect_fit_diagnostics(&mut self) -> Vec<CanvasAspectFitDiagnostic> { std::mem::take(&mut self.new_aspect_fit_issues) }

    pub fn take_diagnostics(&mut self) -> Vec<CanvasDiagnostic> { std::mem::take(&mut self.new_diagnostics) }
    pub fn take_control_diagnostics(&mut self) -> Vec<CanvasControlDiagnostic> { std::mem::take(&mut self.new_control_diagnostics) }
    pub fn take_pointer_cancels(&mut self) -> Vec<CanvasPointerEvent> { std::mem::take(&mut self.cancels) }

    /// Rebuild from the event's own synchronized view, then route the sample.
    pub fn route_pointer_in_view(&mut self, world: &mut World, view: CanvasView, sample: CanvasPointerSample) -> CanvasPointerEvent {
        self.layout_frame(world, view);
        self.route_pointer(world, sample)
    }

    pub fn scroll_status(&self, world: &World, entity: Entity) -> Option<CanvasScrollStatus> {
        Some(canvas_scroll::scroll_geometry(&self.frame, world, entity)?.status())
    }

    pub fn pointer_capture(&self, pointer_id: u64) -> Option<CanvasReceiver> {
        self.drag_drop.active(pointer_id).or_else(|| self.standard.dropdown.capture_press(pointer_id)).or_else(|| self.pointers.get(&pointer_id)?.capture())
    }

    pub fn active_scroll_drag(&self, pointer_id: u64) -> Option<CanvasReceiver> {
        self.pointers.get(&pointer_id)?.scroll.receiver()
    }

    pub fn active_scrollbar_drag(&self, pointer_id: u64) -> Option<CanvasReceiver> {
        self.pointers.get(&pointer_id)?.scrollbar.captured_receiver()
    }

    pub(crate) fn store_scroll_position(&mut self, world: &mut World, entity: Entity) -> Option<CanvasScrollStatus> {
        let status = self.scroll_status(world, entity)?;
        canvas_scroll::store_position(world, &mut self.frame.fitted_scrolls, status);
        Some(status)
    }

    pub fn route_key(&mut self, world: &mut World, sample: CanvasKeySample, clipboard: Option<&str>) -> CanvasTextResult {
        me_base::canvas_layout_probe::input_dispatch();
        self.tooltip_require_move();
        if sample.key == me_platform::KeyCode::Escape && self.consume_canvas_drag_cancel(world, crate::CanvasDragCancel::Escape) {
            return CanvasTextResult { consumed: true, ..Default::default() };
        }
        let result = self.inputs.route_key(&self.frame, world, sample, clipboard);
        self.record_virtual_text_result(world, &result);
        result
    }

    pub fn route_text(&mut self, world: &mut World, text: &str, time: u64) -> CanvasTextResult {
        me_base::canvas_layout_probe::input_dispatch();
        self.tooltip_require_move();
        let result = self.inputs.route_text(&self.frame, world, text, time);
        self.record_virtual_text_result(world, &result);
        result
    }

    pub fn route_ime(&mut self, world: &mut World, event: CanvasImeEvent<'_>, time: u64) -> CanvasTextResult {
        me_base::canvas_layout_probe::input_dispatch();
        self.tooltip_require_move();
        let result = self.inputs.route_ime(&self.frame, world, event, time);
        self.record_virtual_text_result(world, &result);
        result
    }

    /// Cancel pointer capture and preedit without reverting committed values.
    pub fn focus_lost(&mut self, world: &mut World) {
        let trigger_boundary = self.begin_trigger_focus_loss();
        self.a11y_input_epoch += 1;
        self.tooltip_input.reset();
        self.cancel_all(CanvasCancelReason::Host, crate::CanvasDragCancel::FocusLost);
        self.reset_dropdown(world);
        self.focus.pending_start = false;
        if self.restore_cancelled_sliders(world) && let Some(view) = self.frame.view() { self.relayout(world, view); }
        self.clear_focus(world);
        self.nav.clear_holds();
        self.pointer_clicked = false;
        self.pointer_ended_edit = false;
        self.inputs.refresh(&self.frame, world);
        if trigger_boundary { self.drag_drop.flush(&self.frame, world); }
        self.finish_trigger_boundary(world, trigger_boundary);
    }

    /// Set focus for keyboard or controller navigation using the current Canvas frame.
    /// Returns false for an invalid destination and retains the previous focus.
    /// Switching or clearing a session dispatches its End Edit callback synchronously.
    pub fn set_input_focus(&mut self, world: &mut World, entity: Option<Entity>) -> bool {
        let leaving_ime = self.input_is_composing() && self.focused_input() != entity;
        if let Some(entity) = entity {
            let Some(node) = self.frame.node(entity) else { return false; };
            if !self.inputs.focus(&self.frame, world, CanvasReceiver { canvas: node.canvas, entity }) { return false; }
            self.pointer_focus(world, entity, true);
        } else {
            self.clear_focus(world);
        }
        self.pointer_ended_edit |= leaving_ime;
        self.commit_pointer_focus(MOUSE_POINTER_ID);
        self.inputs.refresh(&self.frame, world);
        true
    }

    pub fn focused_input(&self) -> Option<Entity> { self.inputs.focused() }
    pub fn input_is_composing(&self) -> bool { self.inputs.composing() }
    pub fn input_history(&self, world: &World, entity: Entity) -> CanvasInputHistory { self.inputs.history(world, entity) }
    pub fn ime_cursor_area(&self, world: &World) -> Option<UiRect> { self.inputs.ime_cursor_area(&self.frame, world) }
    pub fn click_count(&self, button: Entity) -> u32 { self.history.get(&button).map_or(0, ButtonHistory::count) }

    pub(crate) fn total_clicks(&self) -> u64 { self.history.values().map(|history| u64::from(history.count())).sum() }

    pub fn hovered_input(&self, world: &World) -> Option<Entity> {
        let pointer = self.pointers.get(&MOUSE_POINTER_ID)?;
        if pointer.scroll.consumes_pointer() { return None; }
        let position = pointer.position?;
        enabled_input(&self.frame, world, self.frame.hit_test_detail(position), position).map(|receiver| receiver.entity)
    }

    /// Capture a live receiver explicitly, for controls that consume drag samples.
    pub fn capture_pointer(&mut self, pointer_id: u64, receiver: CanvasReceiver) -> bool {
        if self.frame.owners.get(&receiver.entity) != Some(&receiver.canvas)
            || self.frame.clipped_screen_rect(receiver.entity).is_none() || !self.frame.group_accepts_pointer(receiver.entity) { return false; }
        if pointer_id != MOUSE_POINTER_ID && (self.touches.get(&pointer_id).is_none_or(|touch| !touch.consumed || self.frame.view().is_none_or(|view| view.id != touch.view_id))
            || self.pointer_suppressed(pointer_id)) { return false; }
        if let Some(current) = self.drag_drop.active(pointer_id) { return current == receiver; }
        let pointer = self.pointers.entry(pointer_id).or_default();
        if let Some(current) = pointer.active_receiver().or_else(|| pointer.slider.pressed_receiver()) { return current == receiver; }
        if pointer.button.captured().is_none() {
            pointer.button.capture(receiver);
            pointer.button_capture = false;
        }
        true
    }

    pub fn release_pointer_capture(&mut self, pointer_id: u64) -> Option<CanvasReceiver> {
        let capture = self.drag_drop.active(pointer_id).or_else(|| self.standard.dropdown.capture_press(pointer_id))
            .or_else(|| self.pointers.get(&pointer_id).and_then(|pointer| pointer.active_receiver().or_else(|| pointer.slider.pressed_receiver())))?;
        if pointer_id != MOUSE_POINTER_ID {
            self.drag_drop.cancel(pointer_id, crate::CanvasDragCancel::Host, true);
            self.standard.dropdown.cancel_pointer(pointer_id);
            let pointer = self.pointers.entry(pointer_id).or_default();
            self.slider_rollbacks.extend(pointer.touch_slider_start.take());
            pointer.suppress();
            return Some(capture);
        }
        let pointer = self.pointers.get_mut(&pointer_id)?;
        if pointer_id == MOUSE_POINTER_ID { self.triggers.cancel(CanvasCancelReason::Host); }
        if pointer.scrollbar.pressed_receiver().is_some() { pointer.suppress(); return Some(capture); }
        if !matches!(pointer.scroll, ScrollGesture::Idle) { pointer.scroll = ScrollGesture::Suppressed; }
        pointer.slider.cancel();
        pointer.standard_press = None;
        pointer.input_press = None;
        pointer.input_selection = None;
        pointer.button_capture = false;
        pointer.button.release_capture();
        Some(capture)
    }

    pub fn cancel_pointer_id(&mut self, pointer_id: u64) -> Option<CanvasPointerEvent> {
        if pointer_id == MOUSE_POINTER_ID { self.triggers.cancel(CanvasCancelReason::Host); }
        let drag = self.drag_drop.active(pointer_id).or_else(|| self.standard.dropdown.capture_press(pointer_id));
        self.drag_drop.cancel(pointer_id, crate::CanvasDragCancel::Host, pointer_id == MOUSE_POINTER_ID);
        self.standard.dropdown.cancel_pointer(pointer_id);
        let touch = self.touches.remove(&pointer_id);
        if self.touch_focus == Some(pointer_id) { self.touch_focus = None; }
        self.pointer_down_order.retain(|&id| id != pointer_id);
        let mut pointer = self.pointers.remove(&pointer_id)?;
        let capture = drag.or_else(|| pointer.active_receiver()).or_else(|| pointer.slider.pressed_receiver());
        self.slider_rollbacks.extend(pointer.touch_slider_start.take());
        if capture.is_none() && touch.is_none() { return None; }
        let sample = CanvasPointerSample { pointer_id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
        let event = pointer.cancel(self.frame.view().map_or(0, |view| view.id), sample, CanvasCancelReason::Host);
        Some(CanvasPointerEvent { capture, receiver: capture, consumed: touch.map_or(capture.is_some(), |touch| touch.consumed),
            cancel_reason: Some(CanvasCancelReason::Host), ..event })
    }

    pub fn cancel_pointer(&mut self) {
        self.cancel_all(CanvasCancelReason::Host, crate::CanvasDragCancel::Host);
    }

    pub fn cancel_pointer_with_world(&mut self, world: &mut World) {
        self.cancel_pointer();
        if self.restore_cancelled_sliders(world) && let Some(view) = self.frame.view() { self.relayout(world, view); }
        self.drag_drop.flush(&self.frame, world);
    }

    fn cancel_all(&mut self, reason: CanvasCancelReason, drag_reason: crate::CanvasDragCancel) {
        self.triggers.cancel(reason);
        let view_id = self.frame.view().map_or(0, |view| view.id);
        let popup: HashMap<_, _> = self.standard.dropdown.take_capture_presses().into_iter().collect();
        let mut ids = std::mem::take(&mut self.pointer_down_order);
        if !ids.contains(&MOUSE_POINTER_ID) { ids.push(MOUSE_POINTER_ID); }
        for id in ids {
            let drag = self.drag_drop.active(id);
            self.drag_drop.cancel(id, drag_reason, false);
            let touch = self.touches.remove(&id);
            let mut pointer = self.pointers.remove(&id).unwrap_or_default();
            let capture = drag.or(popup.get(&id).copied()).or_else(|| pointer.active_receiver()).or_else(|| pointer.slider.pressed_receiver());
            self.slider_rollbacks.extend(pointer.touch_slider_start.take());
            if capture.is_none() && touch.is_none() { continue; }
            let sample = CanvasPointerSample { pointer_id: id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
            let event = pointer.cancel(view_id, sample, reason);
            self.cancels.push(CanvasPointerEvent { capture, receiver: capture, consumed: touch.map_or(capture.is_some(), |touch| touch.consumed),
                cancel_reason: Some(reason), ..event });
        }
        self.drag_drop.cancel_all(drag_reason, false);
        self.pointers.clear();
        self.touches.clear();
        self.touch_focus = None;
    }

    pub fn reset_interaction(&mut self) {
        self.triggers.stop();
        self.a11y_session = NEXT_PLAY_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.a11y_input_epoch += 1;
        self.confirmed_this_tick.clear();
        self.semantic_confirmed_this_tick.clear();
        self.semantic_clicks.clear();
        self.standard = StandardControls::default();
        self.scrollbar_changes.clear();
        self.cancel_pointer();
        self.slider_rollbacks.clear();
        self.cancels.clear();
        self.drag_drop.reset();
        self.tooltip_input.reset();
        self.history.clear();
        self.link_counts.clear();
        self.link_diagnostics.clear();
        self.pointer_clicked = false;
        self.pointer_ended_edit = false;
        self.focus = CanvasFocus::default();
        self.nav = CanvasNavState::default();
        self.inputs = CanvasInputFields::default();
        self.initialized_scrolls.clear();
        self.initialize_scrolls = false;
        self.scroll_inertia.clear_all();
        self.button_tint_fades.clear();
        self.frame = CanvasFrame::default();
        self.previous_diagnostics.clear();
        self.previous_layout_diagnostics.clear();
        self.previous_content_fit_issues.clear();
        self.new_content_fit_issues.clear();
        self.previous_aspect_fit_issues.clear();
        self.new_aspect_fit_issues.clear();
        self.new_diagnostics.clear();
        self.previous_control_diagnostics.clear();
        self.new_control_diagnostics.clear();
    }

    /// Compatibility adapter for the single mouse pointer.
    pub fn handle_pointer(&mut self, world: &mut World, position: Option<[f32; 2]>, action: PointerAction) -> Option<CanvasClick> {
        let event = self.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time: 0 });
        let click = event.click;
        if action.cancels_capture() && event.capture.is_some() { self.cancels.push(event); }
        click
    }

    pub(crate) fn dispatch_button_click(&mut self, world: &mut World, entity: Entity) -> (CanvasClick, bool) {
        self.record_confirmation(entity);
        let canvas = self.frame.node(entity).map(|node| node.canvas);
        let (click, changed) = self.history.entry(entity).or_default().dispatch(world, entity, canvas);
        let scripted = self.record_virtual_click(world, entity, click.count);
        self.triggers.built_in(world, entity);
        (click, changed || scripted)
    }

    pub(crate) fn record_confirmation(&mut self, entity: Entity) {
        self.confirmed_this_tick.insert(entity);
        if self.nav.submit.is_some_and(|latch| latch.entity == entity) { self.nav.submit = None; }
    }

    pub(crate) fn pointer_press_active(&self) -> bool { self.pointers.get(&MOUSE_POINTER_ID).is_some_and(|pointer| pointer.left_down) }

    pub fn selectable_visual_state(&self, world: &World, entity: Entity) -> SelectableVisualState {
        let hovered_input = world.get::<me_scene::UiInputField>(entity).and_then(|_| self.hovered_input(world));
        self.control_visual_state(world, entity, hovered_input)
    }

    pub(crate) fn control_visual_state(&self, world: &World, entity: Entity, hovered_input: Option<Entity>) -> SelectableVisualState {
        let focused = self.focused_entity() == Some(entity) || self.focused_input() == Some(entity);
        let latched = self.nav.submit.is_some_and(|latch| latch.entity == entity);
        if !self.frame.group_interactable(entity) { return SelectableVisualState::Disabled; }
        if let Some(status) = self.frame.scrollbar_status(entity).filter(|status| status.issue != Some(crate::canvas_scrollbar::CanvasScrollbarIssue::ConflictingControl)) {
            let pressed = self.pointers.values().any(|pointer| pointer.scrollbar.pressed_receiver().is_some_and(|receiver| receiver.entity == entity));
            let hovered = self.pointers.get(&MOUSE_POINTER_ID).is_some_and(|pointer| !pointer.scroll.consumes_pointer()
                && pointer.position.is_some_and(|position| self.frame.hit_test_detail(position).is_some_and(|hit| canvas_scrollbar_input::hit_owner(&self.frame, world, hit.entity, position) == Some(entity))));
            return SelectableVisualState::resolve(status.adjustable, pressed, focused, hovered);
        }
        if let Some(field) = world.get::<me_scene::UiInputField>(entity) {
            let hovered = hovered_input == Some(entity);
            let pressed = self.pointers.iter().any(|(&id, pointer)| {
                if pointer.input_press.is_none_or(|receiver| receiver.entity != entity) { return false; }
                if id == MOUSE_POINTER_ID { return hovered; }
                pointer.position.is_some_and(|position| {
                    enabled_input(&self.frame, world, self.frame.hit_test_detail_touch(world, position), position) == pointer.input_press
                })
            });
            return SelectableVisualState::resolve(field.interactable, pressed, focused, hovered);
        }
        if let Some(enabled) = canvas_standard_controls::interactable(world, entity) {
            let (pressed, hovered) = self.pointers.get(&MOUSE_POINTER_ID).map_or((false, false), |pointer| {
                let hovered = !pointer.scroll.consumes_pointer() && pointer.position.and_then(|position| self.frame.hit_test_detail(position))
                    .filter(|hit| hit.interactable).and_then(|hit| standard_receiver(&self.frame, world, hit)).is_some_and(|receiver| receiver.entity == entity);
                let pressed = pointer.slider.pressed_receiver().is_some_and(|receiver| receiver.entity == entity)
                    || hovered && pointer.standard_press.is_some_and(|(receiver, _)| receiver.entity == entity);
                (pressed, hovered)
            });
            let pressed = pressed || self.slider_writer(entity).is_some() || self.pointers.iter().any(|(&id, pointer)| {
                id != MOUSE_POINTER_ID && pointer.standard_press.is_some_and(|(receiver, _)| {
                    receiver.entity == entity && pointer.position.and_then(|position| self.frame.hit_test_detail_touch(world, position))
                        .filter(|hit| hit.interactable).and_then(|hit| standard_receiver(&self.frame, world, hit)) == Some(receiver)
                })
            });
            let confirmed = focused && self.nav.toggle_confirmed == Some(entity) && world.get::<me_scene::UiToggle>(entity)
                .is_some_and(|toggle| toggle.transition == me_scene::SelectableTransition::SpriteSwap);
            return SelectableVisualState::resolve(enabled, pressed || confirmed, focused, hovered);
        }
        let enabled = world.get::<UiButton>(entity).is_none_or(|button| button.interactable);
        if let Some(&canvas) = self.frame.owners.get(&entity) {
            let receiver = CanvasReceiver { entity, canvas };
            let pressed = self.pointers.iter().any(|(&id, pointer)| id != MOUSE_POINTER_ID && pointer.button.state(receiver, true) == ButtonState::Pressed);
            if let Some(pointer) = self.pointers.get(&MOUSE_POINTER_ID) {
                return pointer.button.selectable_state(receiver, enabled, focused, latched || pressed);
            }
            return SelectableVisualState::resolve(enabled, latched || pressed, focused, false);
        }
        SelectableVisualState::resolve(enabled, latched, focused, false)
    }

    pub fn button_state(&self, entity: Entity, interactable: bool) -> ButtonState {
        if !interactable || !self.frame.group_interactable(entity) { return ButtonState::Disabled; }
        let Some(&canvas) = self.frame.owners.get(&entity) else { return ButtonState::Normal; };
        let receiver = CanvasReceiver { entity, canvas };
        if self.pointers.iter().any(|(&id, pointer)| id != MOUSE_POINTER_ID && pointer.button.state(receiver, true) == ButtonState::Pressed) {
            return ButtonState::Pressed;
        }
        self.pointers.get(&MOUSE_POINTER_ID).map_or(ButtonState::Normal, |pointer| pointer.button.state(receiver, true))
    }
}
