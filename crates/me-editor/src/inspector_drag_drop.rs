//! Drag/drop Inspector and Hierarchy presentation.

use crate::insp_widgets::{self as widgets, component_header_checkable, field_box, picker_field, section_body};
use crate::inspector_canvas_controls::{AMBER, Form, middle_ellipsis};
use crate::inspector_drag_drop_actions::{self as actions, AlphaDrag, Kind, Slot, ZoneColor};
use crate::kit;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{CanvasEntityBinding, DragPreviewMode, DragScrollConflictPolicy, DragSourceBindingData as SourceEvent, DropZoneBindingData as ZoneEvent, RuntimeCanvasEntityBinding as Binding, ScrollRect, UiDragSource, UiDropZone, UiImage, UiSlider};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

const RED: [f32; 4] = [1.0, 0.42, 0.45, 1.0];
const GREEN: [f32; 4] = [0.34, 0.89, 0.54, 1.0];

pub(crate) fn badges(world: &World, e: Entity) -> impl Iterator<Item = (&'static str, [u32; 3])> + '_ {
    [(Kind::Source, "DRAG", [0x163344FF, 0x38BDF8FF, 0x38BDF8FF]), (Kind::Zone, "DROP", [0x193726FF, 0x57E389FF, 0x57E389FF])]
        .into_iter().filter_map(move |(kind, name, colors)| kind.enabled(world, e).map(|enabled| (name, if enabled { colors } else { [0x2B2B2BFF, 0x8B8B8BFF, 0x8B8B8BFF] })))
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, e: Entity) {
    let width = widgets::inspector_available_width(tree, parent);
    let width = if width.is_finite() { width } else { 300.0 };
    let editable = actions::editable(state, e);
    let mut show_diagnostics = true;
    for kind in Kind::ALL {
        let Some(enabled) = kind.enabled(&app.world, e) else { continue };
        let open = !state.canvas_fields_folded.contains(kind.fold());
        let check = component_header_checkable(tree, state, parent, kind.fold(), kind.check(), enabled, Some((kind.icon(), pk::IC_CANVAS)), kind.title(), open, if editable { kind.menu() } else { "" });
        tree.set_style(check, UiStyle { width: Some(20.0), height: Some(20.0), ..tree.get(check).unwrap().style });
        if !editable { tree.get_mut(check).unwrap().kind = WidgetKind::Panel; }
        if !open { continue; }
        let body = section_body(tree, &format!("{}::Body", kind.fold()));
        tree.add_child(parent, body);
        widgets::compact_inspector_section(tree, body, width);
        let mut f = Form { tree, app, state, e, body, width };
        f.drag_drop_diagnostics(editable, kind, show_diagnostics);
        show_diagnostics = false;
        match kind {
            Kind::Source => f.drag_source(app.world.get::<UiDragSource>(e).unwrap()),
            Kind::Zone => f.drop_zone(app.world.get::<UiDropZone>(e).unwrap()),
        }
        if state.is_playing {
            f.caption(&format!("{}::ReadOnly", kind.fold()), "Read-only while playing", pk::MUTED);
            telemetry(&mut f, kind);
        }
        if !editable { readonly(f.tree, body); }
    }
}

fn readonly(tree: &mut UiTree, id: UiNodeId) {
    let Some(node) = tree.get_mut(id) else { return };
    if matches!(node.kind, WidgetKind::Button { .. }) { node.kind = WidgetKind::Panel; }
    for child in node.children.clone() { readonly(tree, child); }
}

impl Form<'_> {
    fn drag_check(&mut self, id: &str, title: &str, checked: bool) {
        let row = self.row(id, title, 24.0, self.narrow());
        let check = widgets::checkbox_box(self.tree, id, checked);
        self.tree.set_style(check, UiStyle { width: Some(20.0), height: Some(20.0), ..self.tree.get(check).unwrap().style });
        self.tree.add_child(row, check);
        crate::inspector_canvas_controls::highlight_check(self.tree, self.state, id);
    }

    fn drag_pick(&mut self, id: &str, title: &str, index: usize) {
        let row = self.row(id, title, 24.0, self.narrow());
        let text = actions::labels(id).unwrap()[index];
        let open = self.state.open_menu == OpenMenu::CanvasPicker && self.state.canvas_picker.as_deref() == Some(id);
        let field = picker_field(self.tree, self.state, id, None, text, open);
        self.tree.add_child(row, field);
    }

    fn drag_slot(&mut self, slot: Slot, title: &str, fallback: &str) {
        let world = &self.app.world;
        let id = slot.id();
        let Some(binding) = slot.binding(world, self.e) else { return };
        let target = binding.resolve(world);
        let missing = match binding.status(world) { CanvasEntityBinding::Missing(id) => Some(id), _ => None };
        let invalid = missing.is_some() || target.is_some_and(|target| !slot.valid(world, self.e, target));
        let text = if let Some(id) = missing { format!("Missing(#{id})") }
            else if let Some(target) = target { crate::inspector_canvas_control_actions::path(world, target) }
            else { fallback.into() };
        let row = self.row(id, title, 24.0, self.narrow());
        let width = if self.narrow() { self.inner_width() } else { (self.inner_width() - 4.0) * 0.62 };
        let text = middle_ellipsis(&text, (width - 64.0).max(20.0));
        let open = self.state.open_menu == OpenMenu::CanvasPicker && self.state.canvas_picker.as_deref() == Some(id);
        let field = picker_field(self.tree, self.state, id, None, &text, open);
        let node = self.tree.get_mut(field).unwrap();
        if self.state.hovered == id && let Some(drag) = self.state.hier_drag_entity {
            node.style.border_color = if slot.valid(world, self.e, drag) { GREEN } else { RED };
        } else if invalid { node.style.border_color = RED; }
        self.tree.add_child(row, field);
        self.drag_icon(row, &format!("DragDropLocate_{id}"), ic::LOCATE_FIXED, target.is_some());
        self.drag_icon(row, &format!("DragDropClear_{id}"), ic::X, binding != Binding::Unassigned);
    }

    fn drag_icon(&mut self, row: UiNodeId, id: &str, icon: char, enabled: bool) {
        let button = kit::icon_btn(self.tree, self.state, id, icon, 20.0, 12.0, false, pk::TEXT);
        self.tree.set_style(button, UiStyle { height: Some(22.0), flex_shrink: 0.0, ..self.tree.get(button).unwrap().style });
        if !enabled { self.tree.get_mut(button).unwrap().kind = WidgetKind::Panel; }
        self.tree.add_child(row, button);
    }

    fn drag_source(&mut self, source: &UiDragSource) {
        self.drag_check("Chk_DragSourceInteractable", "Interactable", source.interactable);
        self.field("CanvasEdit_DragChannel", "Channel");
        if source.channel == "default" { self.caption("DragChannelDefault", "Empty values use the default channel.", pk::MUTED); }
        self.field("CanvasEdit_DragPayloadTag", "Payload Tag");
        self.field("CanvasEdit_DragPayloadQty", "Quantity");
        self.drag_check("Chk_DragCustomThreshold", "Custom Threshold", source.drag_threshold_px.is_some());
        if source.drag_threshold_px.is_some() { self.field("CanvasEdit_DragThresholdPx", "Threshold (px)"); }
        else { self.caption("DragThresholdDefault", "6.0 px (Default window physical px)", pk::MUTED); }
        self.drag_pick(actions::SCROLL, "Scroll Conflict", usize::from(source.scroll_conflict_policy == DragScrollConflictPolicy::AxisSplit));
        self.drag_pick(actions::PREVIEW, "Preview Mode", match source.preview_mode { DragPreviewMode::None => 0, DragPreviewMode::CloneSourceGraphic => 1, DragPreviewMode::CustomEntity => 2 });
        if source.preview_mode == DragPreviewMode::CustomEntity { self.drag_slot(Slot::Preview, "Template", "None"); }
        self.drag_alpha(source);
        if self.width < 220.0 {
            self.field("CanvasEdit_DragOffsetX", "Preview Offset X");
            self.field("CanvasEdit_DragOffsetY", "Preview Offset Y");
        } else {
            let row = self.row("DragPreviewOffset", "Preview Offset", 24.0, self.narrow());
            self.field_box(row, "CanvasEdit_DragOffsetX", "X", None, None, 24.0);
            self.field_box(row, "CanvasEdit_DragOffsetY", "Y", None, None, 24.0);
        }
        self.drag_pick(actions::SOURCE_EVENT, "On Drag Event ()", actions::source_kind(&source.on_drag_event));
        match &source.on_drag_event {
            SourceEvent::SetText { .. } => { self.drag_slot(Slot::DragEvent, "Target Text", "None"); self.field("CanvasEdit_DragTemplate", "Template"); }
            SourceEvent::SetEntityActive { active_while_dragging, .. } => {
                self.drag_slot(Slot::DragEvent, "Target Entity", "None");
                self.drag_check("Chk_DragActive", "Active While Dragging", *active_while_dragging);
            }
            SourceEvent::SetCanvasGroupAlpha { .. } => {
                self.drag_slot(Slot::DragEvent, "Target CanvasGroup", "None");
                self.field("CanvasEdit_DraggingAlpha", "Dragging Alpha");
                self.field("CanvasEdit_DragIdleAlpha", "Idle Alpha");
            }
            SourceEvent::ScriptCallback { .. } => { self.drag_slot(Slot::DragEvent, "Script Target", "Self"); self.field("CanvasEdit_DragFunction", "Function"); }
            SourceEvent::None => {}
        }
    }

    fn drag_alpha(&mut self, source: &UiDragSource) {
        let alpha = AlphaDrag::preview(self.state, self.e).unwrap_or(source.preview_alpha);
        let row = self.row(actions::ALPHA, "Preview Alpha", 24.0, false);
        if self.narrow() {
            let spacer = self.tree.spawn("DragPreviewAlpha::Spacer", WidgetKind::Panel, UiStyle { width: Some(0.0), flex_grow: 1.0, ..Default::default() });
            self.tree.add_child(row, spacer);
        }
        let rail_width = if self.narrow() { self.inner_width() } else { ((self.inner_width() - 4.0) * 0.62 - 50.0).max(20.0) };
        let rail_row = if self.narrow() { self.row("DragPreviewAlphaRail", "", 24.0, false) } else { row };
        let id = actions::ALPHA;
        let rail = self.tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle { width: Some(rail_width), height: Some(24.0), flex_shrink: 0.0, ..Default::default() });
        for (name, rect, color, radius) in [
            ("Track", [0.0, 10.0, rail_width, 4.0], pk::INPUT_BORDER, 0.0),
            ("Fill", [0.0, 10.0, rail_width * alpha, 4.0], pk::PINK, 0.0),
            ("Handle", [(rail_width - 12.0) * alpha, 6.0, 12.0, 12.0], pk::HI, 6.0),
        ] {
            let [x, y, width, height] = rect;
            let child = self.tree.spawn(format!("{id}::{name}"), WidgetKind::Panel, UiStyle {
                absolute_pos: Some([x, y]), width: Some(width), height: Some(height), fill_color: color, corner_radius: radius, hit_test_transparent: true, ..Default::default()
            });
            self.tree.add_child(rail, child);
        }
        self.tree.add_child(rail_row, rail);
        let display = AlphaDrag::preview(self.state, self.e).filter(|_| self.state.numeric_field.as_deref() != Some("CanvasEdit_DragPreviewAlpha")).map(|v| format!("{v:.2}"));
        self.field_box(row, "CanvasEdit_DragPreviewAlpha", "", display.as_deref(), None, 24.0);
        let field = *self.tree.get(row).unwrap().children.last().unwrap();
        let style = self.tree.get(field).unwrap().style;
        self.tree.set_style(field, UiStyle { width: Some(44.0), flex_grow: 0.0, flex_shrink: 0.0, ..style });
    }

    fn drop_zone(&mut self, zone: &UiDropZone) {
        self.drag_check("Chk_DropZoneInteractable", "Interactable", zone.interactable);
        self.drag_check("Chk_DropAllowSelf", "Allow Self Drop", zone.allow_self_drop);
        self.caption("DropChannelCount", &format!("Accepted Channels ({}/32)", zone.accepted_channels.len()), pk::TEXT);
        if zone.accepted_channels.is_empty() { self.caption("DropChannelWildcard", "Wildcard: accepts any channel", GREEN); }
        for index in 0..zone.accepted_channels.len() {
            let id = format!("{}{index}", actions::CHANNEL);
            let row = self.row(&id, "", 24.0, false);
            self.field_box(row, &id, "", None, None, 24.0);
            self.drag_icon(row, &format!("{}{index}", actions::REMOVE_CHANNEL), ic::X, true);
        }
        if zone.accepted_channels.len() < 32 { self.buttons(&[(actions::ADD_CHANNEL, "+ Add Channel"), (actions::CLEAR_CHANNELS, "Accept All")]); }
        else { self.buttons(&[(actions::CLEAR_CHANNELS, "Accept All")]); }
        let self_image = self.app.world.get::<UiImage>(self.e).is_some();
        self.drag_slot(Slot::Graphic, "Target Graphic", if self_image { "Self (UiImage)" } else { "None" });
        if !self_image && zone.target_graphic.resolve(&self.app.world).is_none_or(|e| !Slot::Graphic.valid(&self.app.world, self.e, e)) {
            self.caption("DropTargetGraphicWarn", "Add a UI Image or assign Target Graphic to show hover tints", AMBER);
        }
        for color in ZoneColor::ALL {
            let id = color.trigger();
            let rgba = color.get(zone);
            let row = self.row(id, color.label(), 24.0, self.narrow());
            let swatch = field_box(self.tree, id, self.state.hovered == id);
            let chip = self.tree.spawn(format!("{id}::Swatch"), WidgetKind::Panel, UiStyle { width: Some(14.0), height: Some(14.0), fill_color: rgba, ..Default::default() });
            self.tree.add_child(swatch, chip);
            let [r, g, b, a] = rgba.map(|v| (255.0 * v).round() as u8);
            let label = kit::text_grow(self.tree, format!("{id}::RGBA"), &format!("rgba({r}, {g}, {b}, {a})"), 11.0, pk::TEXT, FontKind::Sans);
            self.tree.add_child(swatch, label);
            self.tree.add_child(row, swatch);
        }
        self.drag_pick(actions::ZONE_EVENT, "On Drop ()", actions::zone_kind(&zone.on_drop_event));
        match &zone.on_drop_event {
            ZoneEvent::SyncPayloadText { .. } => { self.drag_slot(Slot::DropEvent, "Target Text", "None"); self.field("CanvasEdit_DropTemplate", "Template"); }
            ZoneEvent::SwapOrCopySprite { swap_with_source } => self.drag_check("Chk_DropSwap", "Swap With Source", *swap_with_source),
            ZoneEvent::ReparentSourceToZone { reset_anchored_position, .. } => {
                self.drag_slot(Slot::DropEvent, "Target Parent", "Self");
                self.drag_check("Chk_DropResetPosition", "Reset Anchored Position", *reset_anchored_position);
            }
            ZoneEvent::SetEntityActive { active_on_drop, .. } => {
                self.drag_slot(Slot::DropEvent, "Target Entity", "None");
                self.drag_check("Chk_DropActive", "Active On Drop", *active_on_drop);
            }
            ZoneEvent::ScriptCallback { .. } => { self.drag_slot(Slot::DropEvent, "Script Target", "Self"); self.field("CanvasEdit_DropFunction", "Function"); }
            ZoneEvent::None => {}
        }
    }

    fn drag_drop_diagnostics(&mut self, editable: bool, kind: Kind, shared: bool) {
        let world = &self.app.world;
        if shared && !EditorState::is_entity_active(self.app, self.e) {
            self.caption("DragDropRaycastInactive", actions::FIX_INACTIVE, AMBER);
        } else if shared {
            let (hit, graphic) = actions::raycast(world, self.e);
            if !hit {
                self.caption("DragDropRaycastWarn", "No raycast target in this UI subtree", AMBER);
                if editable {
                    if graphic.is_some_and(|target| !actions::editable(self.state, target)) {
                        self.caption("DragDropRaycastLocked", actions::FIX_LOCKED, AMBER);
                    } else {
                        self.buttons(&[(actions::FIX, if graphic.is_some() { "Enable Raycast Target" } else { "Add UI Image" })]);
                    }
                }
            }
            if let Some(group) = actions::blocked_group(world, self.e) {
                let path = crate::inspector_canvas_control_actions::path(world, group);
                self.caption("DragDropCanvasGroupWarn", &format!("Input blocked by CanvasGroup: {path}"), AMBER);
                if editable { self.buttons(&[(actions::LOCATE_GROUP, "Select CanvasGroup")]); }
            }
        }
        if kind != Kind::Source { return; }
        if world.get::<UiSlider>(self.e).is_some_and(|v| v.interactable) {
            self.caption("DragSliderConflict", "Interactable UiSlider preempts Drag Source on press", AMBER);
        }
        if world.get::<UiDragSource>(self.e).is_some_and(|v| v.scroll_conflict_policy == DragScrollConflictPolicy::AxisSplit)
            && let Some(scroll) = actions::ancestors(world, self.e).skip(1).find_map(|e| world.get::<ScrollRect>(e).filter(|scroll| scroll.enabled && (scroll.horizontal || scroll.vertical))) {
            if scroll.horizontal && scroll.vertical {
                self.caption("DragScrollConflict", "Dual-axis ScrollRect active · AxisSplit falls back to Source Wins", AMBER);
            } else { self.caption("DragScrollConflict", "Orthogonal to ScrollRect axis starts drag", pk::MUTED); }
        }
    }
}

fn telemetry(f: &mut Form<'_>, kind: Kind) {
    use me_ui_bridge::{CanvasDragCapture, CanvasRuntime, MOUSE_POINTER_ID};
    let Some(runtime) = f.app.world.get_resource::<CanvasRuntime>() else { return };
    let status = runtime.canvas_drag_status(MOUSE_POINTER_ID);
    let counts = runtime.canvas_drag_counters(f.e);
    let capture = match status.capture {
        CanvasDragCapture::ButtonPending => "PendingDrag",
        CanvasDragCapture::DragCapture => "ActiveDrag",
        CanvasDragCapture::SuppressedUntilRelease => "SuppressedUntilRelease",
        CanvasDragCapture::Idle | CanvasDragCapture::ScrollCapture => "Idle",
    };
    let (id, detail) = match kind {
        Kind::Source => ("DragSourceTelemetry", format!("Beg {} · Drg {} · End {} · Cnl {}", counts.begins, counts.drags, counts.ends, counts.cancels)),
        Kind::Zone => ("DropZoneTelemetry", format!("Ent {} · Ovr {} · Ext {} · Drp {} · drop_count {}", counts.enters, counts.overs, counts.exits, counts.drops, counts.commits)),
    };
    let recent = terminal_telemetry(&f.app.world, runtime, f.e, kind);
    f.caption(id, &format!("Runtime Session Telemetry\n{capture}\n{detail}{recent}"), pk::TEXT);
}

// Replay traces are bounded and read without consuming the verifier's cursor.
fn terminal_telemetry(world: &World, runtime: &me_ui_bridge::CanvasRuntime, e: Entity, kind: Kind) -> String {
    let Some(name) = world.get::<me_scene::SceneName>(e) else { return String::new() };
    let unique = world.archetypes().iter().flat_map(|a| a.entities()).map(|entry| entry.id()).filter(|&entity| {
        kind.enabled(world, entity).is_some() && world.get::<me_scene::SceneName>(entity).is_some_and(|other| other.0 == name.0)
    }).take(2).count() == 1;
    if !unique { return String::new(); }
    let source = format!("source={:?} ", name.0);
    let target = format!(" target={:?}", name.0);
    let mut latest = String::new();
    for line in runtime.canvas_drag_trace_after(&mut 0) {
        if let Some((body, count)) = line.rsplit_once(" count=") {
            if let Some(event) = body.strip_prefix("Canvas drag-end: ") {
                let outcome = match kind {
                    Kind::Source => event.strip_prefix(&source).and_then(|rest| rest.strip_prefix("outcome=")).and_then(|rest| rest.split_once(" target=").map(|(outcome, _)| outcome)),
                    Kind::Zone => event.strip_suffix(&target).and_then(|rest| rest.rsplit_once(" outcome=").map(|(_, outcome)| outcome)),
                };
                if let Some(outcome) = outcome {
                    latest = format!("\noutcome {outcome}");
                    if kind == Kind::Source { latest.push_str(&format!(" · drop_count {count}")); }
                }
            } else if kind == Kind::Source
                && let Some(reason) = body.strip_prefix("Canvas drag-cancel: ").and_then(|event| event.strip_prefix(&source)).and_then(|rest| rest.strip_prefix("reason=")) {
                latest = format!("\ncancelReason {reason} · drop_count {count}");
            }
        }
    }
    latest
}

#[cfg(test)]
mod tests;
