use crate::{insp_widgets, kit, theme_ext::pk, state::{EditorState, FocusPanel}};
use me_app::App;
use me_ecs::{Entity, World};
use winit::keyboard::KeyCode;
use me_render::{Camera3D, RuntimeEntityBinding as Binding, VirtualCamera2D, VirtualCameraOutput2D, VirtualCameraRig2D, VirtualCameraView2D, interpolate_virtual_camera_2d};
use me_scene::{SceneName, TransactionBatch, virtual_camera_2d::{self as camera, VirtualCameraDiagnostics2D}};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::cell::RefCell;

pub(crate) const VIEW_ID: u32 = 317;
const PREFIX: &str = "Virtual2D_";
const EXTENT: [u32; 2] = [320, 180];

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct State {
    owner: Option<Entity>,
    pub(super) folded_for: Option<Entity>,
    pub preview: Option<Preview>,
    picker: Option<usize>,
    endpoint_picker: Option<usize>,
    reveal: bool,
    reveal_preview: bool,
    search: String,
    picker_error: bool,
    focus: Option<String>,
    draft: Option<Draft>,
    order: RefCell<Vec<String>>,
}

#[derive(Clone, Copy)]
pub(crate) struct Preview {
    endpoints: [Binding; 2],
    pub ticks: u16,
}

struct Draft {
    field: String,
    text: String,
    origin: f32,
    value: f64,
    dragged: bool,
    replace: bool,
}

pub(crate) fn reset(state: &mut EditorState) { state.virtual_camera = State::default(); }

pub(crate) fn set_folded(state: &mut EditorState, owner: Entity, folded: bool) {
    let ui = &mut state.virtual_camera;
    if ui.owner != Some(owner) { *ui = State { owner: Some(owner), ..Default::default() }; }
    ui.folded_for = folded.then_some(owner);
}

pub(crate) fn enter_play(state: &mut EditorState) {
    let ui = &mut state.virtual_camera;
    let owner = ui.owner;
    let folded_for = ui.folded_for;
    let focused = state.focus_panel == FocusPanel::Inspector && ui.focus.is_some();
    *ui = State { owner, folded_for, focus: focused.then(|| format!("{PREFIX}Fold")), reveal: focused, ..State::default() };
}

pub(crate) fn sync_preview_focus(app: &App, state: &mut EditorState) {
    let Some(owner) = state.inspected_entity() else { return; };
    let ui = &mut state.virtual_camera;
    if ui.owner != Some(owner) { return; }
    let (Some(preview), Some(rig)) = (&mut ui.preview, app.world.get::<VirtualCameraRig2D>(owner)) else { return; };
    preview.ticks = preview.ticks.min(rig.blend_ticks);
    if !matches!(ui.focus.as_deref(), Some("Virtual2D_Previous" | "Virtual2D_Tick" | "Virtual2D_Next")) { return; }
    let invalid = preview.endpoints.iter().position(|&binding| sample(&app.world, owner, rig, binding).is_none());
    if let Some(endpoint) = invalid.or_else(|| (rig.blend_ticks == 0).then_some(1)) {
        ui.focus = Some(format!("{PREFIX}{}", ["From", "To"][endpoint]));
        ui.reveal = true;
    }
}

pub(crate) fn reveal_focus(tree: &UiTree, state: &mut EditorState) -> bool {
    if !std::mem::take(&mut state.virtual_camera.reveal) { return false; }
    let reveal_preview = std::mem::take(&mut state.virtual_camera.reveal_preview);
    let Some(id) = state.virtual_camera.focus.as_deref() else { return false; };
    let Some(body) = crate::workspace::find_rect(tree, "InspectorBody") else { return false; };
    let Some(row) = crate::workspace::find_rect(tree, id) else { return false; };
    let find = |id| crate::workspace::find_rect(tree, id);
    let top = if reveal_preview { find("Virtual2D_PreviewDescription").map_or(row.y, |rect| rect.y) } else { row.y };
    let bottom = if reveal_preview { find("Virtual2D_PreviewView").or_else(|| find("Virtual2D_PreviewInvalid")) }
        else { None }.map_or(row.y + row.height, |rect| rect.y + rect.height);
    if top >= body.y && bottom <= body.y + body.height { return false; }
    // Keep the entire opening preview in view when it fits, including the controls above the viewport.
    let delta = if reveal_preview && bottom - top + 16.0 <= body.height {
        (bottom - body.y - body.height + 8.0).min(top - body.y - 8.0)
    } else { row.y - body.y - 8.0 };
    let scroll = (state.insp_scroll + delta).max(0.0);
    if scroll == state.insp_scroll { return false; }
    state.insp_scroll = scroll;
    true
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn focus_id(state: &EditorState) -> Option<&str> {
    (state.focus_panel == FocusPanel::Inspector).then_some(state.virtual_camera.focus.as_deref()).flatten()
}

fn name(world: &World, binding: Binding) -> String {
    match binding {
        Binding::Unassigned => "None".into(),
        Binding::Entity { entity, stable_id } if camera::bound_candidate(world, binding).is_some() => {
            format!("{} (#{stable_id})", world.get::<SceneName>(entity).map_or("Virtual Camera", |name| name.0.as_str()))
        }
        Binding::Entity { stable_id, .. } | Binding::Missing(stable_id) => format!("Missing (#{stable_id})"),
    }
}

fn reason(key: &str) -> &str {
    match key {
        "unassigned" => "Unassigned", "missing_reference" => "Missing reference", "duplicate_reference" => "Duplicate · Counted once",
        "self_reference" => "Base reference", "missing_virtual_camera" => "Virtual Camera component missing", "candidate_disabled" => "Candidate disabled",
        "candidate_inactive" => "Candidate or ancestor inactive", "invalid_half_height" => "Invalid half height", "invalid_transform" => "Invalid transform",
        "missing_follow" => "Camera Follow component missing", "follow_disabled" => "Camera Follow disabled", "target_unassigned" => "Target unassigned",
        "target_missing" => "Target missing", "target_dependency" => "Illegal target dependency", "target_inactive" => "Target or ancestor inactive",
        "target_invalid_transform" => "Invalid target transform", "base_pixel_perfect" => "Suspended · Pixel Perfect", "rig_disabled" => "Rig disabled",
        "base_not_presented" => "Base not presented",
        _ => "Follow sample unavailable",
    }
}

fn can_edit(state: &EditorState, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none() && !state.locked_entities.contains(&entity.to_bits())
}

fn binding_id(binding: Binding) -> Option<u64> {
    match binding { Binding::Entity { stable_id, .. } | Binding::Missing(stable_id) => Some(stable_id), Binding::Unassigned => None }
}

fn endpoint_slot(rig: &VirtualCameraRig2D, binding: Binding) -> Option<usize> {
    let id = binding_id(binding)?;
    rig.cameras.iter().position(|&binding| binding_id(binding) == Some(id))
}

fn sample(world: &World, base: Entity, rig: &VirtualCameraRig2D, binding: Binding) -> Option<VirtualCameraView2D> {
    if binding == Binding::Unassigned { return camera::base_view(world, base, false); }
    let slot = endpoint_slot(rig, binding)?;
    camera::sample_candidate(world, base, rig, slot, EXTENT, false).ok().map(|sample| sample.view)
}

pub(crate) fn preview_view(app: &App, state: &EditorState) -> Option<(Entity, VirtualCameraView2D)> {
    let base = state.inspected_entity()?;
    if state.is_playing || state.virtual_camera.owner != Some(base) { return None; }
    let preview = state.virtual_camera.preview?;
    let rig = app.world.get::<VirtualCameraRig2D>(base)?;
    let [from, to] = preview.endpoints.map(|binding| sample(&app.world, base, rig, binding));
    Some((base, interpolate_virtual_camera_2d(from?, to?, preview.ticks.min(rig.blend_ticks), rig.blend_ticks)))
}

fn choices(world: &World, base: Entity, rig: &VirtualCameraRig2D) -> Vec<Binding> {
    let mut choices = vec![Binding::Unassigned];
    choices.extend((0..2).filter(|&slot| camera::sample_candidate(world, base, rig, slot, EXTENT, false).is_ok()).map(|slot| rig.cameras[slot]));
    choices
}

fn picker_choices(world: &World, base: Entity, search: &str) -> Vec<(u64, Binding)> {
    #[allow(deprecated)]
    let mut output: Vec<_> = world.iter_entities().filter_map(|entity| {
        if entity.id() == base || !entity.contains::<VirtualCamera2D>() { return None; }
        let stable_id = me_scene::scene_record_id(world, entity.id())?;
        let binding = Binding::Entity { entity: entity.id(), stable_id };
        name(world, binding).to_lowercase().contains(&search.to_lowercase()).then_some((stable_id, binding))
    }).collect();
    output.sort_unstable_by_key(|(id, _)| *id);
    output
}

struct Panel<'a> { tree: &'a mut UiTree, root: UiNodeId, state: &'a EditorState, width: f32, focused: bool }

impl Panel<'_> {
    fn button(&mut self, suffix: &str, title: &str, enabled: bool) {
        let id = format!("{PREFIX}{suffix}");
        let focused = self.focused && self.state.virtual_camera.focus.as_deref() == Some(&id);
        let node = kit::text_btn(self.tree, self.state, &id, None, title, false, 24.0, true, focused, if enabled { pk::TEXT } else { pk::MUTED });
        let style = self.tree.get(node).unwrap().style;
        self.tree.set_style(node, UiStyle { width: Some(self.width), ..style });
        if enabled { self.state.virtual_camera.order.borrow_mut().push(id); }
        else { self.tree.get_mut(node).unwrap().kind = WidgetKind::Panel; }
        self.tree.add_child(self.root, node);
    }

    fn row(&mut self, name: &str, controls: impl FnOnce(&mut Self)) {
        let root = self.root;
        let row = self.tree.spawn(name, WidgetKind::Panel, UiStyle { direction: FlexDir::Row, width: Some(self.width), gap: 4.0, ..Default::default() });
        self.tree.add_child(root, row);
        self.root = row;
        controls(self);
        self.root = root;
    }

    fn label(&mut self, suffix: &str, title: &str) {
        kit::text_in(self.tree, self.root, &format!("{PREFIX}{suffix}"), title, 11.0, pk::TEXT, FontKind::Sans, None);
    }

    fn number(&mut self, name: &str, label: &str, value: impl std::fmt::Display, enabled: bool) {
        let id = format!("{PREFIX}{name}");
        let draft = self.focused.then(|| self.state.virtual_camera.draft.as_ref()).flatten().filter(|draft| draft.field == id);
        let value = draft.map_or_else(|| value.to_string(), |draft| draft.text.clone());
        let row = insp_widgets::prop_row(self.tree, self.root, &format!("{id}::Row"), label);
        let caption = self.tree.get(row).unwrap().children[0];
        let style = self.tree.get(caption).unwrap().style;
        let label_width = style.width.unwrap_or_default().max(kit::measure("Orthographic Size", 12.0, FontKind::Sans).ceil() + 2.0).min(self.width - 48.0);
        self.tree.set_style(caption, UiStyle { width: Some(label_width.max(0.0)), flex_shrink: 0.0, ..style });
        let field = insp_widgets::field_box(self.tree, &id, self.state.hovered == id);
        let node = self.tree.get_mut(field).unwrap();
        node.accessible_label = Some(format!("{label}: {value}"));
        if self.focused && self.state.virtual_camera.focus.as_deref() == Some(&id) { node.style.border_color = pk::PINK; }
        if enabled { self.state.virtual_camera.order.borrow_mut().push(id.clone()); }
        else { node.kind = WidgetKind::Panel; }
        let value_text = kit::text_grow(self.tree, format!("{id}::lbl"), &value, 12.0, if enabled { pk::TEXT } else { pk::MUTED }, FontKind::Sans);
        self.tree.get_mut(value_text).unwrap().style.hit_test_transparent = true;
        self.tree.add_child(field, value_text);
        self.tree.add_child(row, field);
        if draft.is_some() && parsed(name, &value).is_none() { self.label("Invalid", "Enter a value within range"); }
    }
}

pub(crate) const ADD: &str = "AddComp_VirtualCamera2D";

fn can_add(state: &EditorState, world: &World, entity: Entity) -> bool {
    can_edit(state, entity) && world.get::<VirtualCamera2D>(entity).is_none() && world.get::<VirtualCameraRig2D>(entity).is_none()
        && (camera::can_add_rig(world, entity) || camera::can_add_camera(world, entity))
}

pub(crate) fn entry(state: &EditorState, app: &App, target: Option<Entity>) -> crate::menu_engine::MenuEntry {
    let label = if target.is_some_and(|e| camera::can_add_rig(&app.world, e)) { "Virtual Camera Rig 2D" } else { "Virtual Camera 2D" };
    crate::menu_engine::item_ex(ADD, Some(me_ui::icons::lucide::VIDEO), label, "", target.is_some_and(|e| can_add(state, &app.world, e)), false)
}

pub(crate) fn add(state: &mut EditorState, app: &mut App) {
    let target = if state.open_menu == crate::state::OpenMenu::Component { state.selected } else { state.inspected_entity() };
    state.close_menus();
    let Some(owner) = target.filter(|&e| can_add(state, &app.world, e)) else { return; };
    let rig = camera::can_add_rig(&app.world, owner);
    state.commit_tx(app, TransactionBatch::set_virtual_camera_2d(owner, (!rig).then(VirtualCamera2D::default), rig.then(VirtualCameraRig2D::default)));
    if state.inspected_entity() == Some(owner) {
        state.focus_panel = FocusPanel::Inspector;
        state.virtual_camera = State { owner: Some(owner), focus: Some(format!("{PREFIX}Fold")), reveal: true, ..Default::default() };
    }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, outer: f32) {
    state.virtual_camera.order.borrow_mut().clear();
    let world = &app.world;
    let camera = world.get::<VirtualCamera2D>(entity);
    let rig = world.get::<VirtualCameraRig2D>(entity);
    let editable = can_edit(state, entity);
    let focused = state.virtual_camera.owner == Some(entity) && state.focus_panel == FocusPanel::Inspector;
    let section = |tree: &mut UiTree| {
        let root = tree.spawn("VirtualCamera2D_Section", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(outer), padding: 8.0, gap: 4.0, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(parent, root);
        root
    };
    if camera.is_none() && rig.is_none() {
        if editable && camera::can_add_rig(world, entity) {
            let root = section(tree);
            Panel { tree, root, state, focused, width: (outer - 16.0).max(24.0) }.button("AddRig", "Add Virtual Camera Rig 2D", true);
        }
        return;
    }
    let open = state.virtual_camera.owner != Some(entity) || state.virtual_camera.folded_for != Some(entity);
    let (title, check_id, enabled) = if let Some(rig) = rig { ("Virtual Camera Rig 2D", "Virtual2D_RigEnabled", rig.enabled) }
        else { ("Virtual Camera 2D", "Virtual2D_CameraEnabled", camera.is_some_and(|camera| camera.enabled)) };
    let fold = "Virtual2D_Fold";
    let menu_id = if camera.is_some() { "CompMenu_VirtualCamera2D" } else { "" };
    let check = insp_widgets::component_header_checkable(tree, state, parent, fold, check_id, enabled, Some((me_ui::icons::lucide::VIDEO, pk::IC_CAMERA)), title, open, menu_id);
    if !editable { insp_widgets::disable_checkbox(tree, check); }
    else if focused && state.virtual_camera.focus.as_deref() == Some(check_id) {
        let style = &mut tree.get_mut(check).unwrap().style;
        style.border_color = pk::PINK;
        style.border_width = 1.0;
    }
    state.virtual_camera.order.borrow_mut().push(fold.into());
    if editable { state.virtual_camera.order.borrow_mut().push(check_id.into()); }
    if focused && state.virtual_camera.focus.as_deref() == Some(fold) {
        let header = *tree.get(parent).unwrap().children.last().unwrap();
        let style = &mut tree.get_mut(header).unwrap().style;
        style.border_color = pk::PINK;
        style.border_width = 1.0;
    }
    if !open { return; }
    let root = section(tree);
    let mut panel = Panel { tree, root, state, focused, width: (outer - 16.0).max(24.0) };
    if state.is_playing { panel.label("ReadOnly", if state.is_paused { "Read only · Paused" } else { "Read only · Play" }); }
    if let Some(camera) = camera {
        if rig.is_some() { panel.button("CameraEnabled", if camera.enabled { "Camera Enabled  ✓" } else { "Camera Enabled  □" }, editable); }
        panel.number("Priority", "Priority", camera.priority, editable);
        panel.number("Size", "Orthographic Size", camera.orthographic_size, editable);
        if world.get::<Camera3D>(entity).is_some() {
            let status = if camera.enabled { "Excluded from Screen, Overlay and RT" } else { "Camera output restored" };
            crate::canvas_binding_ui::wrapped_label(panel.tree, panel.root, "Virtual2D_CameraIssue", status, pk::MUTED, panel.width - 2.0);
        }
        panel.button("RemoveCamera", "Remove Virtual Camera", editable);
    }
    let Some(rig) = rig else { return; };
    let diagnostics = world.get_resource::<VirtualCameraDiagnostics2D>().filter(|diag| diag.base == Some(entity));
    let sampled = [0, 1].map(|slot| camera::sample_candidate(world, entity, rig, slot, EXTENT, false));
    let output = world.get_resource::<VirtualCameraOutput2D>().filter(|output| output.base == entity);
    let suspension = if !rig.enabled { Some("rig_disabled") } else if world.get::<Camera3D>(entity).is_some_and(|camera| camera.pixel_perfect_2d.is_some()) {
        Some("base_pixel_perfect")
    } else if camera::main_base(world) != Some(entity) { Some("base_not_presented") } else { diagnostics.and_then(|d| d.paused) };
    let status = if let Some(suspension) = suspension { reason(suspension).into() }
        else if state.is_playing {
            output.map_or_else(|| "Base not presented".into(), |output| {
                let destination = output.winner.map_or_else(|| if output.overrides_base { "Blending to Base fallback".into() } else { "Base fallback".into() },
                    |(entity, stable_id)| name(world, Binding::Entity { entity, stable_id }));
                if output.hard_cut { format!("{destination} · 0/0 · Hard cut") } else if output.duration_ticks > 0 { format!("{destination} · {}/{} ticks", output.elapsed_ticks, output.duration_ticks) } else { format!("{destination} · —") }
            })
        } else {
            camera::winner(sampled.into_iter().filter_map(Result::ok), None).map_or_else(|| "Base fallback · No eligible virtual camera".into(),
                |sample| format!("Edit destination · {}", name(world, Binding::Entity { entity: sample.identity.0, stable_id: sample.identity.1 })))
        };
    let status_width = panel.width - 2.0; // kit::text adds 2 px to the measured text width.
    if kit::measure(&status, 11.0, FontKind::Sans) <= status_width {
        panel.label("Status", &status);
    } else {
        crate::canvas_binding_ui::wrapped_label(panel.tree, panel.root, "Virtual2D_Status", &status, pk::TEXT, status_width);
    }
    for (slot, binding) in rig.cameras.into_iter().enumerate() {
        let value = name(world, binding);
        let narrow_id = (outer <= 220.0).then(|| binding_id(binding)).flatten();
        let title = if narrow_id.is_some() { value.rsplit_once(" (#").map_or(value.as_str(), |(title, _)| title) } else { &value };
        let slot_button = |panel: &mut Panel<'_>| panel.button(&format!("Slot{slot}"), &format!("Slot {}  {title}", slot + 1), editable);
        let clear = |panel: &mut Panel<'_>| panel.button(&format!("Clear{slot}"), "Clear", editable && binding != Binding::Unassigned);
        if outer > 220.0 {
            let width = panel.width;
            panel.row("Virtual2D_SlotRow", |panel| {
                panel.width = width - 60.0;
                slot_button(panel);
                panel.width = 56.0;
                clear(panel);
            });
            panel.width = width;
        } else {
            slot_button(&mut panel);
            if let Some(id) = narrow_id { panel.label(&format!("StableId{slot}"), &format!("#{id}")); }
            clear(&mut panel);
        }
        if let Some(issue) = diagnostics.map_or(sampled[slot].err(), |diag| diag.slots[slot]) { panel.label(&format!("Issue{slot}"), reason(issue)); }
        if editable && state.virtual_camera.owner == Some(entity) && state.virtual_camera.picker == Some(slot) {
            panel.button("Search", &format!("Search  {}", state.virtual_camera.search), true);
            if state.virtual_camera.picker_error { panel.label("PickerIssue", "Virtual camera no longer available"); }
            for (id, item) in picker_choices(world, entity, &state.virtual_camera.search) {
                panel.button(&format!("Pick{id}"), &name(world, item), true);
            }
        }
    }
    panel.number("Duration", "Blend Ticks", rig.blend_ticks, editable);
    if rig.blend_ticks == 0 { panel.label("HardCut", "Hard cut"); }
    panel.button("RemoveRig", "Remove Rig", editable);
    if !editable { return; }
    panel.button("Preview", "Preview", true);
    let Some(preview) = state.virtual_camera.preview.filter(|_| state.virtual_camera.owner == Some(entity)) else { return; };
    panel.label("PreviewDescription", &suspension.map_or_else(|| "Edit preview".into(), |key| format!("Edit preview · {}", reason(key))));
    for (index, label) in ["From", "To"].into_iter().enumerate() {
        let endpoint = preview.endpoints[index];
        let binding = endpoint_slot(rig, endpoint).map_or(endpoint, |slot| rig.cameras[slot]);
        let valid = sample(world, entity, rig, binding).is_some();
        let value = if binding == Binding::Unassigned { "Base fallback".into() } else { name(world, binding) };
        panel.button(label, &format!("{label}  {value}"), true);
        if !valid {
            let issue = endpoint_slot(rig, binding)
                .and_then(|slot| camera::sample_candidate(world, entity, rig, slot, EXTENT, false).err());
            panel.label(&format!("EndpointIssue{index}"), issue.map_or("Endpoint unavailable", reason));
        }
        if state.virtual_camera.endpoint_picker == Some(index) {
            for (choice, binding) in choices(world, entity, rig).into_iter().enumerate() {
                let title = if binding == Binding::Unassigned { "Base fallback".into() } else { name(world, binding) };
                panel.button(&format!("Endpoint{index}{choice}"), &title, true);
            }
        }
    }
    let tick = preview.ticks.min(rig.blend_ticks);
    if let Some((_, [x, y, half])) = preview_view(app, state) {
        panel.button("Previous", "Previous tick", tick > 0);
        let progress = if rig.blend_ticks == 0 { "0/0 · Hard cut".into() } else { format!("Tick {tick} / {}", rig.blend_ticks) };
        panel.button("Tick", &progress, rig.blend_ticks > 0);
        panel.button("Next", "Next tick", tick < rig.blend_ticks);
        if outer <= 220.0 {
            panel.label("Readout", &format!("World X {x:.4}"));
            panel.label("ReadoutY", &format!("World Y {y:.4}"));
            panel.label("ReadoutHalf", &format!("Half Height {half:.4}"));
        } else {
            panel.label("Readout", &format!("World X {x:.4} / World Y {y:.4} / Half Height {half:.4}"));
        }
        let viewport = panel.tree.spawn("Virtual2D_PreviewView", WidgetKind::ViewportSlot { view_id: VIEW_ID, title: "Edit preview".into() },
            UiStyle { width: Some(panel.width), height: Some(panel.width * 9.0 / 16.0), flex_shrink: 0.0, ..Default::default() });
        panel.tree.add_child(root, viewport);
    } else { panel.label("PreviewInvalid", "Select a valid endpoint"); }
}

fn parsed(field: &str, text: &str) -> Option<f64> {
    match field {
        "Priority" => text.parse::<i32>().ok().map(f64::from),
        "Size" => text.parse::<f32>().ok().filter(|value| (0.01..=10000.0).contains(value)).map(f64::from),
        "Duration" => text.parse::<u16>().ok().map(f64::from),
        _ => None,
    }
}

fn commit(state: &mut EditorState, app: &mut App, owner: Entity, camera: Option<VirtualCamera2D>, rig: Option<VirtualCameraRig2D>) -> bool {
    if !can_edit(state, owner) || state.inspected_entity() != Some(owner) { return false; }
    let mut batch = TransactionBatch::set_virtual_camera_2d(owner, camera, rig);
    if camera.is_none() && app.world.get::<VirtualCamera2D>(owner).is_some() { batch.label = "Remove Virtual Camera 2D".into(); }
    if rig.is_none() && app.world.get::<VirtualCameraRig2D>(owner).is_some() { batch.label = "Remove Virtual Camera Rig 2D".into(); }
    state.commit_tx(app, batch).is_some()
}

fn commit_number(state: &mut EditorState, app: &mut App) -> bool {
    let Some(draft) = &state.virtual_camera.draft else { return true; };
    let field = &draft.field[PREFIX.len()..];
    let Some(value) = parsed(field, &draft.text) else { return false; };
    let Some(owner) = state.virtual_camera.owner else { return true; };
    let mut camera = app.world.get::<VirtualCamera2D>(owner).copied();
    let mut rig = app.world.get::<VirtualCameraRig2D>(owner).copied();
    match field {
        "Priority" => { if let Some(camera) = &mut camera { camera.priority = value as i32; } }
        "Size" => { if let Some(camera) = &mut camera { camera.orthographic_size = value as f32; } }
        "Duration" => { if let Some(rig) = &mut rig { rig.blend_ticks = value as u16; } }
        _ => return false,
    }
    state.virtual_camera.draft = None;
    commit(state, app, owner, camera, rig);
    true
}

fn activate(state: &mut EditorState, app: &mut App, owner: Entity, field: &str, x: f32) {
    if field != "Fold" && (!can_edit(state, owner) || state.inspected_entity() != Some(owner)) { return; }
    let mut virtual_camera = app.world.get::<VirtualCamera2D>(owner).copied();
    let mut rig = app.world.get::<VirtualCameraRig2D>(owner).copied();
    let ui = &mut state.virtual_camera;
    ui.focus = Some(format!("{PREFIX}{field}"));
    ui.reveal = true;
    match field {
        "Fold" => { ui.folded_for = (ui.folded_for != Some(owner)).then_some(owner); return; }
        "AddCamera" if virtual_camera.is_none() && rig.is_none() && camera::can_add_camera(&app.world, owner) => {
            virtual_camera = Some(VirtualCamera2D::default());
            ui.focus = Some(format!("{PREFIX}Fold"));
        }
        "AddRig" if virtual_camera.is_none() && rig.is_none() && camera::can_add_rig(&app.world, owner) => {
            rig = Some(VirtualCameraRig2D::default());
            ui.focus = Some(format!("{PREFIX}Fold"));
        }
        "RemoveCamera" if virtual_camera.is_some() => virtual_camera = None,
        "RemoveRig" if rig.is_some() => rig = None,
        "CameraEnabled" => { if let Some(camera) = &mut virtual_camera { camera.enabled = !camera.enabled; } }
        "RigEnabled" => { if let Some(rig) = &mut rig { rig.enabled = !rig.enabled; } }
        "Priority" | "Size" | "Duration" => {
            let value = match field {
                "Priority" => virtual_camera.map(|camera| f64::from(camera.priority)),
                "Size" => virtual_camera.map(|camera| f64::from(camera.orthographic_size)),
                _ => rig.map(|rig| f64::from(rig.blend_ticks)),
            };
            ui.draft = value.map(|value| Draft { field: format!("{PREFIX}{field}"), text: value.to_string(), value, origin: x, dragged: false, replace: true });
            return;
        }
        "Slot0" | "Slot1" => {
            ui.picker = Some(usize::from(field == "Slot1")); ui.search.clear(); ui.picker_error = false; ui.focus = Some(format!("{PREFIX}Search")); return;
        }
        "Clear0" | "Clear1" => {
            let slot = usize::from(field == "Clear1");
            if let Some(rig) = &mut rig { rig.cameras[slot] = Binding::Unassigned; }
            ui.focus = Some(format!("{PREFIX}Slot{slot}"));
        }
        "Preview" => {
            ui.endpoint_picker = None;
            ui.preview = if ui.preview.is_none() { rig.map(|rig| {
                let choices = choices(&app.world, owner, &rig);
                ui.focus = Some(format!("{PREFIX}From"));
                ui.reveal_preview = true;
                Preview { endpoints: [1, 2].map(|i| choices.get(i).copied().unwrap_or(Binding::Unassigned)), ticks: 0 }
            }) } else { None };
            return;
        }
        "From" | "To" => {
            let index = usize::from(field == "To");
            ui.endpoint_picker = (ui.endpoint_picker != Some(index)).then_some(index);
            return;
        }
        _ if field.starts_with("Endpoint") => {
            if let (Some(preview), Some(rig), Some(index)) = (&mut ui.preview, rig, ui.endpoint_picker) {
                let Some(choice) = field.strip_prefix(&format!("Endpoint{index}")).and_then(|choice| choice.parse::<usize>().ok()) else { return; };
                let Some(binding) = choices(&app.world, owner, &rig).get(choice).copied() else { return; };
                preview.endpoints[index] = binding;
                preview.ticks = 0;
                ui.endpoint_picker = None;
                ui.focus = Some(format!("{PREFIX}{}", ["From", "To"][index]));
            }
            return;
        }
        "Previous" | "Next" => {
            if let (Some(preview), Some(rig)) = (&mut ui.preview, rig) {
                let tick = preview.ticks.min(rig.blend_ticks);
                preview.ticks = if field == "Next" { tick.saturating_add(1).min(rig.blend_ticks) } else { tick.saturating_sub(1) };
                if preview.ticks == 0 || preview.ticks == rig.blend_ticks { ui.focus = Some(format!("{PREFIX}Tick")); }
            } return;
        }
        _ if field.starts_with("Pick") => {
            let Some(slot) = ui.picker else { return; };
            let Some((_, binding)) = picker_choices(&app.world, owner, &ui.search).into_iter().find(|(id, _)| field[4..].parse::<u64>().ok() == Some(*id)) else {
                ui.picker_error = true; ui.focus = Some(format!("{PREFIX}Search")); return;
            };
            if let Some(rig) = &mut rig { rig.cameras[slot] = binding; }
            ui.picker = None; ui.focus = Some(format!("{PREFIX}Slot{slot}"));
        }
        _ => return,
    }
    if commit(state, app, owner, virtual_camera, rig) && matches!(field, "RemoveCamera" | "RemoveRig") {
        let focus = if virtual_camera.is_some() || rig.is_some() { Some("Fold") }
            else if camera::can_add_rig(&app.world, owner) { Some("AddRig") } else { None };
        let folded_for = state.virtual_camera.folded_for.filter(|&entity| entity == owner);
        state.virtual_camera = State { owner: Some(owner), folded_for, focus: focus.map(|id| format!("{PREFIX}{id}")), reveal: true, ..State::default() };
    }
}

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], button: winit::event::MouseButton, event: winit::event::ElementState, state: &mut EditorState, app: &mut App) -> bool {
    use winit::event::{ElementState, MouseButton};
    if button != MouseButton::Left { return false; }
    if event == ElementState::Released {
        if state.virtual_camera.draft.as_ref().is_some_and(|draft| draft.dragged) { commit_number(state, app); return true; }
        if let Some(draft) = &mut state.virtual_camera.draft { draft.origin = f32::NAN; }
        return false;
    }
    let hit = tree.hit_test(point[0], point[1]).and_then(|id| crate::controls_ctx::resolve_hit(tree, id)).map(|(name, _)| name);
    // Play startup owns cancellation of the current Inspector draft.
    if !state.is_playing && matches!(hit.as_deref(), Some("PlayButton" | "StepButton")) { return false; }
    let Some(id) = hit.as_deref().filter(|id| state.virtual_camera.order.borrow().iter().any(|control| control == *id)) else {
        commit_number(state, app); return false;
    };
    let Some(owner) = state.inspected_entity() else { return false; };
    if state.virtual_camera.owner != Some(owner) { reset(state); }
    if !commit_number(state, app) { return true; }
    state.virtual_camera.owner = Some(owner);
    state.focus_panel = FocusPanel::Inspector;
    activate(state, app, owner, &id[PREFIX.len()..], point[0]);
    true
}

pub(crate) fn motion(state: &mut EditorState, x: f32) -> bool {
    let Some(draft) = &mut state.virtual_camera.draft else { return false; };
    let delta = ((x - draft.origin) / 4.0).trunc();
    if !delta.is_finite() || (delta == 0.0 && !draft.dragged) { return false; }
    draft.dragged = true;
    let value = draft.value + f64::from(delta);
    draft.text = match &draft.field[PREFIX.len()..] {
        "Duration" => value.clamp(0.0, f64::from(u16::MAX)).to_string(),
        "Priority" => value.clamp(f64::from(i32::MIN), f64::from(i32::MAX)).to_string(),
        _ => value.clamp(0.01, 10000.0).to_string(),
    };
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, text: Option<&str>, ctrl: bool, shift: bool, alt: bool) -> bool {
    let Some(owner) = state.inspected_entity().filter(|owner| Some(*owner) == state.virtual_camera.owner) else { reset(state); return false; };
    if state.focus_panel != FocusPanel::Inspector || alt { return false; }
    let Some(focus) = state.virtual_camera.focus.clone() else { return false; };
    if ctrl {
        if code == Some(KeyCode::KeyA) && let Some(draft) = &mut state.virtual_camera.draft { draft.replace = true; return true; }
        return false;
    }
    if code == Some(KeyCode::Escape) {
        let ui = &mut state.virtual_camera;
        if let Some(slot) = ui.picker.take() { ui.focus = Some(format!("{PREFIX}Slot{slot}")); }
        else if ui.draft.take().is_some() {}
        else if let Some(index) = ui.endpoint_picker.take() { ui.focus = Some(format!("{PREFIX}{}", ["From", "To"][index])); }
        else if ui.preview.take().is_some() { ui.focus = Some(format!("{PREFIX}Preview")); }
        else { return false; }
        ui.reveal = true;
        return true;
    }
    if let Some(draft) = &mut state.virtual_camera.draft {
        match code {
            Some(KeyCode::Enter | KeyCode::Tab) => { if !commit_number(state, app) || code == Some(KeyCode::Enter) { return true; } }
            Some(KeyCode::Backspace) => { if draft.replace { draft.text.clear(); draft.replace = false; } else { draft.text.pop(); } return true; }
            _ => {
                if let Some(text) = text.filter(|text| !text.chars().any(char::is_control)) {
                    if draft.replace { draft.text.clear(); draft.replace = false; }
                    draft.text.push_str(text);
                }
                return true;
            }
        }
    }
    if focus == format!("{PREFIX}Search") {
        if code == Some(KeyCode::Backspace) { state.virtual_camera.search.pop(); state.virtual_camera.picker_error = false; return true; }
        if let Some(text) = text.filter(|text| !text.chars().any(char::is_control)) { state.virtual_camera.search.push_str(text); state.virtual_camera.picker_error = false; return true; }
    }
    if code == Some(KeyCode::Tab) {
        let next = {
            let order = state.virtual_camera.order.borrow();
            order.iter().position(|id| id == &focus).and_then(|index| {
                if shift { index.checked_sub(1).and_then(|index| order.get(index)) } else { order.get(index + 1) }
            }).cloned()
        };
        state.virtual_camera.focus = next;
        state.virtual_camera.reveal = true;
        return state.virtual_camera.focus.is_some();
    }
    if focus == format!("{PREFIX}Tick") && let Some(preview) = &mut state.virtual_camera.preview
        && let Some(rig) = app.world.get::<VirtualCameraRig2D>(owner)
    {
        let ticks = preview.ticks.min(rig.blend_ticks);
        preview.ticks = match code {
            Some(KeyCode::Home) => 0,
            Some(KeyCode::End) => rig.blend_ticks,
            Some(KeyCode::ArrowLeft | KeyCode::ArrowDown) => ticks.saturating_sub(1),
            Some(KeyCode::ArrowRight | KeyCode::ArrowUp) => ticks.saturating_add(1).min(rig.blend_ticks),
            _ => return false,
        };
        return true;
    }
    if matches!(code, Some(KeyCode::Enter | KeyCode::Space)) && state.virtual_camera.order.borrow().contains(&focus) {
        activate(state, app, owner, &focus[PREFIX.len()..], f32::NAN);
        return true;
    }
    false
}
