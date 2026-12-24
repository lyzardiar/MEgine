//! Inspector and Hierarchy controls for Canvas projection and camera references.

use crate::canvas_ops::{edit_components, order_key};
use crate::insp_widgets::{checkbox_value, compact_inspector_section, field_box, inspector_available_width, picker_field, prop_row};
use crate::inspector_2d::{action, field, label, number, pair};
use crate::kit;
use crate::menu_engine::{item, item_ex, MenuEntry};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use me_render::{Camera3D, ExtractedScene};
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{CanvasRenderMode as Mode, RectTransform, RuntimeCanvasCameraBinding as Binding, SceneName, UiCanvas};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasIssue, CanvasRuntime};
use me_scene::{CanvasScaleMode, CanvasScaler};
use crate::inspector_actions::header::common;

const MODES: [(Mode, &str); 3] = [
    (Mode::ScreenSpaceOverlay, "Screen Space - Overlay"),
    (Mode::ScreenSpaceCamera, "Screen Space - Camera"),
    (Mode::WorldSpace, "World Space"),
];

pub(crate) const SCALES: [(CanvasScaleMode, &str); 2] = [
    (CanvasScaleMode::ScaleWithScreenSize, "Scale With Screen Size"),
    (CanvasScaleMode::ConstantPixelSize, "Constant Pixel Size"),
];

mod input;
pub(crate) mod selection;
#[cfg(test)]
mod tests;
pub(crate) use input::{command, key, owns_picker, reconcile_focus, tab_control};
pub(crate) const MODE_PICKER: &str = "CanvasRenderModePickBtn";
pub(crate) const CAMERA_PICKER: &str = "CanvasCameraPickBtn";

pub(crate) fn camera_picker_press(state: &EditorState, id: &str) -> bool {
    id.starts_with("CanvasPick_CanvasCameraPickBtn_")
        || (matches!(id, "CanvasPickerNext" | "CanvasPickerPrevious")
            && state.open_menu == OpenMenu::CanvasPicker
            && state.canvas_picker.as_deref() == Some(CAMERA_PICKER))
}
pub(crate) const PIXEL_TOGGLE: &str = "CanvasPixelPerfectToggle";
pub(crate) const PIXEL_ROW: &str = "CanvasPixelPerfectToggle_Row";
pub(crate) const SEND: &str = "CanvasSendNavToggle";

pub(crate) fn root_toggle(tree: &mut UiTree, body: UiNodeId, id: &str, checked: Option<bool>, enabled: bool) {
    let (name, label) = if id == PIXEL_TOGGLE { (PIXEL_ROW, "Pixel Perfect") } else { ("CanvasSendNavToggleRow", "Send Navigation Events") };
    let row = prop_row(tree, body, name, label);
    let caption = tree.get(row).unwrap().children[0];
    let style = tree.get(caption).unwrap().style;
    let width = style.width.unwrap_or_default().max(kit::measure(label, 12.0, FontKind::SansSemibold) + 2.0);
    tree.set_style(caption, UiStyle { width: Some(width), flex_shrink: 0.0, ..style });
    let checkbox = checkbox_value(tree, id, checked, enabled);
    tree.add_child(row, checkbox);
}

pub(crate) fn pixel_perfect(tree: &mut UiTree, body: UiNodeId, canvas: UiCanvas) {
    if canvas.render_mode == Mode::WorldSpace {
        let width = inspector_available_width(tree, body) - 32.0;
        wrapped_label(tree, body, "CanvasPixelPerfectWorldHint", "Pixel Perfect is not applied in World Space.", pk::MUTED, width);
    } else {
        root_toggle(tree, body, PIXEL_TOGGLE, Some(canvas.pixel_perfect), true);
    }
}

fn projection_picker(tree: &mut UiTree, state: &EditorState, body: UiNodeId, row: UiNodeId, id: &str, lead: Option<(char, [f32; 4])>, value: &str) {
    let open = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id);
    let narrow = inspector_available_width(tree, body) < 260.0;
    let text_width = inspector_available_width(tree, body) - 58.0 - if lead.is_some() { 19.0 } else { 0.0 };
    let control = if narrow && kit::measure(value, 12.0, FontKind::Sans) > text_width {
        let control = field_box(tree, id, open || state.hovered == id);
        let text = tree.spawn(format!("{id}::caption"), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, flex_grow: 1.0, width: Some(0.0), ..Default::default() });
        wrapped_label_size(tree, text, &format!("{id}::lbl"), value, pk::HI, text_width.max(12.0), 12.0);
        let height = 6.0 + 18.0 * tree.get(text).unwrap().children.len() as f32;
        if let Some((glyph, color)) = lead { let icon = kit::icon(tree, format!("{id}::ic"), glyph, 13.0, color); tree.add_child(control, icon); }
        tree.add_child(control, text);
        let chevron = kit::icon(tree, format!("{id}::chev"), me_ui::icons::lucide::CHEVRON_DOWN, 11.5, pk::MUTED);
        tree.add_child(control, chevron);
        for node in [row, control] { tree.set_style(node, UiStyle { height: Some(height), ..tree.get(node).unwrap().style }); }
        control
    } else { picker_field(tree, state, id, lead, value, open) };
    tree.add_child(row, control);
}

pub(crate) fn presented(world: &World) -> Option<Entity> {
    world.resource::<ExtractedScene>().active_camera
}

pub(crate) fn issue(world: &World, entity: Entity) -> Option<CanvasIssue> {
    world.get_resource::<CanvasRuntime>()?.frame().diagnostics().iter().find(|d| d.canvas == entity && d.entity == entity && !d.reason.is_image_mask()).map(|d| d.reason)
}

pub(crate) fn property_row(tree: &mut UiTree, parent: UiNodeId, name: &str, title: &str) -> UiNodeId {
    let width = inspector_available_width(tree, parent);
    if width >= 260.0 { return prop_row(tree, parent, name, title); }
    compact_inspector_section(tree, parent, width);
    let group = tree.spawn(format!("{name}Group"), WidgetKind::Panel, UiStyle { gap: 2.0, flex_shrink: 0.0, ..Default::default() });
    label(tree, group, &format!("{name}::lbl"), title, pk::TEXT);
    let row = kit::row(tree, name, 24.0, 4.0, [0.0; 2]);
    tree.add_child(group, row);
    tree.add_child(parent, group);
    row
}

fn entity_name(world: &World, entity: Entity) -> &str {
    world.get::<SceneName>(entity).map_or("Camera", |name| name.0.as_str())
}

fn camera_label(world: &World, entity: Entity, id: u64) -> String {
    format!("{} (#{id})", entity_name(world, entity))
}

pub(crate) fn build_rect(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, canvas: UiCanvas, rect: RectTransform) {
    if canvas.render_mode == Mode::WorldSpace {
        if crate::canvas_layout_ui::build_driven_rect(tree, app, state, body, entity, rect) { return; }
        pair(tree, state, body, ["RectWidth", "RectHeight"], "World Size", rect.size_delta);
        pair(tree, state, body, ["PivotX", "PivotY"], "World Pivot", rect.pivot);
        if canvas.world_pixels_per_unit > 0.0 {
            let [w, h] = rect.size_delta.map(|size| size / canvas.world_pixels_per_unit);
            label(tree, body, "RectReference", &format!("{w:.2} × {h:.2} world units"), pk::MUTED);
        }
    } else {
        let camera = canvas.render_mode == Mode::ScreenSpaceCamera;
        label(tree, body, "RectDriven", if camera { "🖥 Driven by Camera Projection" } else { "🖥 Driven by Canvas & Scaler" }, pk::MUTED);
        if let Some(layout) = app.world.resource::<CanvasRuntime>().frame().layout(entity) {
            let [w, h] = layout.logical_size;
            label(tree, body, "RectReference", &format!("{w:.0} × {h:.0}  ({:.2}×)", layout.scale_factor), pk::HI);
        }
    }
}

pub(crate) fn build_canvas(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, canvas: UiCanvas) {
    let world = &app.world;
    let mode = canvas.render_mode;
    let width = inspector_available_width(tree, body);
    let label_mode = MODES.iter().find(|&&(value, _)| value == mode).unwrap().1;
    let row = property_row(tree, body, "CanvasRenderModePickBtnRow", "Render Mode");
    projection_picker(tree, state, body, row, MODE_PICKER, None, label_mode);
    if mode == Mode::ScreenSpaceOverlay { return; }

    let reason = issue(world, entity);
    let camera = mode == Mode::ScreenSpaceCamera;
    let binding = canvas.camera_binding;
    let active = presented(world);
    let caption = match binding {
        Binding::Unassigned if camera => "None (Required)".into(),
        Binding::Unassigned => active.map_or_else(|| "Auto (No Active Camera)".into(), |e| format!("Auto ({})", entity_name(world, e))),
        Binding::Entity { entity, stable_id } if world.get_entity(entity).is_ok() => camera_label(world, entity, stable_id),
        Binding::Entity { stable_id, .. } | Binding::Missing(stable_id) => format!("Missing Camera (ID #{stable_id})"),
    };
    let title = if camera { "Render Camera" } else { "Event Camera" };
    let id = CAMERA_PICKER;
    let row = property_row(tree, body, "CanvasCameraPickBtnRow", title);
    let lead = match reason {
        Some(CanvasIssue::CameraMissing) => Some((me_ui::icons::lucide::CIRCLE_X, pk::ERR)),
        Some(_) => Some((me_ui::icons::lucide::VIDEO, pk::WARN)),
        None => None,
    };
    projection_picker(tree, state, body, row, id, lead, &caption);
    if binding != Binding::Unassigned {
        let buttons = if width < 440.0 {
            let row = kit::row(tree, "CanvasCameraActions", 24.0, 5.0, [0.0; 2]);
            tree.add_child(body, row);
            row
        } else { row };
        if binding.target().is_some_and(|e| world.get_entity(e).is_ok()) { action(tree, state, buttons, "CanvasPingCameraBtn", "Select"); }
        action(tree, state, buttons, "CanvasClearCameraBtn", "Unbind");
    }
    if camera {
        number(tree, state, body, "PlaneDistance", "Plane Distance", canvas.plane_distance);
        if let Some(camera) = binding.target().and_then(|entity| world.get::<Camera3D>(entity)) {
            label(tree, body, "CanvasPlaneRange", &format!("Range  ({:.3}, {:.3})", camera.near, camera.far), pk::MUTED);
        }
    } else {
        number(tree, state, body, "WorldPpu", "World PPU", canvas.world_pixels_per_unit);
    }

    let Some(reason) = reason else {
        if let Some(camera) = active {
            wrapped_label(tree, body, "CanvasStatusBanner::label", &format!("Rendering via {}", entity_name(world, camera)), pk::OK, inspector_available_width(tree, body) - 32.0);
        }
        return;
    };
    let banner = tree.spawn("CanvasStatusBanner", WidgetKind::Panel, UiStyle { gap: 3.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(body, banner);
    label(tree, banner, "CanvasStatusBanner::reason", &format!("{reason:?}"), issue_color(reason));
    let (message, fix) = match reason {
        CanvasIssue::CameraRequired | CanvasIssue::CameraMissing | CanvasIssue::CameraNotPresented =>
            ("Assign the presenting camera.", active.map(|_| ("CanvasBindActiveCamBtn", "Bind Active Camera"))),
        CanvasIssue::NoPresentedSceneCamera => ("Game needs a scene camera.", Some(("CanvasCreateCam2DBtn", "Create 2D Camera"))),
        CanvasIssue::CameraInactive => ("Enable the camera and its parents.", None),
        CanvasIssue::CameraComponentMissing => ("Add a Camera component.", None),
        CanvasIssue::InvalidPlaneDistance => ("Use a distance inside the clip range.", Some(("CanvasClampPlaneBtn", "Fit Plane Distance"))),
        CanvasIssue::InvalidCanvasTransform => ("Check world size, scale and PPU.", Some(("CanvasFixWorldSizeBtn", "Set 200 × 120"))),
        CanvasIssue::InvalidProjection => ("Check the camera projection.", None),
        _ => return,
    };
    wrapped_label(tree, banner, "CanvasStatusBanner::help", message, pk::TEXT, inspector_available_width(tree, body) - 20.0);
    if let Some((id, caption)) = fix {
        if id == "CanvasBindActiveCamBtn" {
            let btn = kit::text_btn(tree, state, id, None, caption, false, 24.0, true, false, pk::HI);
            let style = tree.get(btn).unwrap().style;
            tree.set_style(btn, UiStyle {
                fill_color: if state.hovered == id { crate::theme_ext::hex(0x5A5A5A) } else { crate::theme_ext::hex(0x505050) },
                border_width: 1.0,
                border_color: crate::inspector_style::EDGE,
                corner_radius: 2.0,
                pad: Some([8.0, 0.0, 8.0, 0.0]),
                ..style
            });
            tree.add_child(banner, btn);
        } else {
            action(tree, state, banner, id, caption);
        }
    }
}

pub(crate) fn wrapped_label(tree: &mut UiTree, parent: UiNodeId, id: &str, message: &str, color: [f32; 4], wrap_width: f32) {
    wrapped_label_size(tree, parent, id, message, color, wrap_width, 11.0);
}

pub(crate) fn wrapped_label_size(tree: &mut UiTree, parent: UiNodeId, id: &str, message: &str, color: [f32; 4], wrap_width: f32, size: f32) {
    let mut line = String::new();
    let mut index = 0;
    let mut push = |line: &str| {
        let name = if index == 0 { id.to_owned() } else { format!("{id}::line_{index}") };
        let label = kit::text(tree, name, line, size, color, FontKind::Sans, None);
        tree.add_child(parent, label);
        index += 1;
    };
    let fits = |line: &str| kit::measure(line, size, FontKind::Sans) <= wrap_width;
    for word in message.split_whitespace() {
        if !line.is_empty() {
            let next = format!("{line} {word}");
            if fits(&next) { line = next; continue; }
            push(&line);
            line.clear();
        }
        if fits(word) {
            line.push_str(word);
        } else {
            for ch in word.chars() {
                line.push(ch);
                if !fits(&line) && line.chars().count() > 1 {
                    line.pop();
                    push(&line);
                    line.clear();
                    line.push(ch);
                }
            }
        }
    }
    if !line.is_empty() { push(&line); }
}

pub(crate) fn rotation(tree: &mut UiTree, state: &EditorState, body: UiNodeId, rect: RectTransform, continuous: bool) {
    let row = field(tree, state, body, "RectRotZ", "Rotation Z", &rect.rotation_degrees.to_string(), 24.0);
    action(tree, state, row, "RectRotResetBtn", "0°");
    action(tree, state, row, "RectRotStep90Btn", "+90°");
    if !rect.rotation_degrees.is_finite() {
        label(tree, body, "RectRotZ::invalid", "Non-finite Rotation Z", pk::ERR);
    } else if continuous {
        label(tree, body, "RectRotZ::continuous", "Rotated edges use continuous pixels", pk::MUTED);
    }
}

fn camera_id(world: &World, camera: Entity) -> u64 {
    world.archetypes().iter().flat_map(|a| a.entities()).filter_map(|e| world.get::<UiCanvas>(e.id())).find_map(|canvas| match canvas.camera_binding {
        Binding::Entity { entity, stable_id } if entity == camera => Some(stable_id),
        _ => None,
    }).unwrap_or(camera.to_bits())
}

fn hierarchy_key(world: &World, entity: Entity) -> Vec<(u32, usize, u32)> {
    let mut key = Vec::new();
    let mut node = Some(entity);
    while let Some(e) = node.filter(|_| key.len() < world.entities().len() as usize) {
        key.push(order_key(world, e));
        node = world.get::<ParentEntity>(e).map(|parent| parent.0);
    }
    key.reverse();
    key
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    match picker {
        MODE_PICKER => {
            let mode = selection::mode(state, app);
            Some(MODES.iter().enumerate().map(|(i, (value, name))| item_ex(format!("CanvasPick_{picker}_{i}"), None, *name, "", true, Some(*value) == mode)).collect())
        }
        "CanvasScaleModePickBtn" if state.inspected_entities().len() > 1 => {
            let mode = selection::scale(state, app);
            Some(SCALES.iter().enumerate().map(|(i, (value, name))| item_ex(format!("CanvasPick_{picker}_{i}"), None, *name, "", true, Some(*value) == mode)).collect())
        }
        CAMERA_PICKER => {
            let world = &app.world;
            let camera_mode = selection::mode(state, app) == Some(Mode::ScreenSpaceCamera);
            let binding = selection::camera(state, app);
            let mut entries = vec![item_ex(format!("CanvasPick_{picker}_none"), None, if camera_mode { "None (Camera Required)" } else { "None (Auto)" }, "", true, binding == Some(Binding::Unassigned))];
            let mut cameras: Vec<_> = world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id()).filter(|e| world.get::<Camera3D>(*e).is_some()).collect();
            cameras.sort_by_cached_key(|&e| hierarchy_key(world, e));
            let page = state.canvas_picker_page.min(cameras.len().saturating_sub(1) / 16);
            let active = presented(world);
            let total = cameras.len();
            for entity in cameras.into_iter().skip(page * 16).take(16) {
                let camera = world.get::<Camera3D>(entity).unwrap();
                let status = if active == Some(entity) { "Presenting" } else if camera.active && EditorState::is_entity_active(app, entity) { "Active" } else { "Inactive" };
                let caption = format!("{} · {:?} · {status}", camera_label(world, entity, camera_id(world, entity)), camera.projection);
                entries.push(item_ex(format!("CanvasPick_{picker}_{}", entity.to_bits()), None, &caption, "", true, binding.and_then(|b| b.target()) == Some(entity)));
            }
            if (page + 1) * 16 < total { entries.push(item("CanvasPickerNext", None, "Next", "")); }
            if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            Some(entries)
        }
        _ => None,
    }
}

pub(crate) fn bind_camera(state: &mut EditorState, app: &mut App, canvas: Entity, target: Option<Entity>) {
    if crate::inspector_2d_actions::object_locked(state, &app.world, canvas) { return; }
    let Some(mut authored) = app.world.get::<UiCanvas>(canvas).copied() else { return };
    let binding = match target {
        Some(entity) if app.world.get::<Camera3D>(entity).is_some() => Binding::Entity { entity, stable_id: camera_id(&app.world, entity) },
        Some(_) => return,
        None => Binding::Unassigned,
    };
    if state.inspected_entities().len() > 1 {
        if state.inspected_entity() == Some(canvas) && matches!(selection::mode(state, app), Some(Mode::ScreenSpaceCamera | Mode::WorldSpace)) {
            selection::edit(state, app, "CanvasCameraPickBtn", |v| v.camera_binding = binding);
        }
        return;
    }
    if authored.camera_binding == binding { return; }
    authored.camera_binding = binding;
    edit_components(state, app, canvas, "Bind Canvas Camera", [Edit::Canvas(Some(authored))]);
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if matches!(name, "RectRotResetBtn" | "RectRotStep90Btn") && crate::inspector_2d_actions::object_locked(state, &app.world, entity) { return true; }
    match name {
        "CanvasCreateCam2DBtn" => state.create_canvas_object(app, "MainCamera2D", None, None, None),
        "CanvasClearCameraBtn" => bind_camera(state, app, entity, None),
        "CanvasBindActiveCamBtn" => { if let Some(camera) = presented(&app.world) { bind_camera(state, app, entity, Some(camera)); } }
        "CanvasPingCameraBtn" => {
            if let Some(camera) = app.world.get::<UiCanvas>(entity).and_then(|c| c.camera_binding.target()).filter(|e| app.world.get_entity(*e).is_ok()) {
                select_in_hierarchy(state, app, camera);
            }
        }
        "CanvasClampPlaneBtn" => {
            if let Some(mut canvas) = app.world.get::<UiCanvas>(entity).copied()
                && let Some(camera) = canvas.camera_binding.target().and_then(|e| app.world.get::<Camera3D>(e))
            {
                let (near, far) = (camera.near, camera.far);
                canvas.plane_distance = if near < 1.0 && 1.0 < far { 1.0 } else { near + (far - near) * 0.5 };
                edit_components(state, app, entity, "Fit Canvas Plane Distance", [Edit::Canvas(Some(canvas))]);
            }
        }
        "CanvasFixWorldSizeBtn" => {
            if let Some(mut rect) = app.world.get::<RectTransform>(entity).copied() {
                rect.size_delta = [200.0, 120.0];
                edit_components(state, app, entity, "Set World Canvas Size", [Edit::Rect(Some(rect))]);
            }
        }
        "RectRotResetBtn" | "RectRotStep90Btn" => crate::inspector_2d::selection::rotate(state, app, name),
        _ => return false,
    }
    true
}

pub(crate) fn select_in_hierarchy(state: &mut EditorState, app: &App, entity: Entity) {
    let mut parent = app.world.get::<ParentEntity>(entity);
    for _ in 0..app.world.entities().len() {
        let Some(ancestor) = parent else { break; };
        state.collapsed_nodes.remove(&ancestor.0.to_bits());
        parent = app.world.get::<ParentEntity>(ancestor.0);
    }
    state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
    state.select_entity(Some(entity), app);
    state.focus_panel = FocusPanel::Hierarchy;
}

pub(crate) fn apply_picker(state: &mut EditorState, app: &mut App, entity: Entity, picker: &str, value: &str) -> bool {
    match picker {
        CAMERA_PICKER => {
            if state.canvas_picker.as_deref() != Some(CAMERA_PICKER)
                || crate::inspector_actions::components::current_owner(state, app) != Some(entity)
            {
                return true;
            }
            state.close_menus();
            if value == "none" { bind_camera(state, app, entity, None); }
            else if let Ok(bits) = value.parse() && let Some(camera) = Entity::try_from_bits(bits) { bind_camera(state, app, entity, Some(camera)); }
        }
        MODE_PICKER => {
            state.focus_panel = FocusPanel::Inspector;
            state.canvas_controls.focus = Some(MODE_PICKER.into());
            if let Some(&mode) = value.parse::<usize>().ok().and_then(|i| MODES.get(i)).map(|(mode, _)| mode)
                && let Some(mut canvas) = app.world.get::<UiCanvas>(entity).copied() && canvas.render_mode != mode
            {
                canvas.render_mode = mode;
                edit_components(state, app, entity, "Change Canvas Render Mode", [Edit::Canvas(Some(canvas))]);
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn issue_color(reason: CanvasIssue) -> [f32; 4] {
    match reason {
        CanvasIssue::CameraMissing | CanvasIssue::InvalidCanvasTransform | CanvasIssue::InvalidPlaneDistance | CanvasIssue::InvalidProjection => pk::ERR,
        _ => pk::WARN,
    }
}

pub(crate) fn badge(world: &World, entity: Entity) -> Option<(String, [f32; 4])> {
    use me_scene::{ContentFitMode, ContentSizeFitter};
    use crate::canvas_layout_actions::{content_fit as fit, frame};
    if world.get::<UiCanvas>(entity).is_some() && let Some(reason) = issue(world, entity) {
        let caption = match reason {
            CanvasIssue::CameraRequired | CanvasIssue::NoPresentedSceneCamera => "NoCam",
            CanvasIssue::CameraMissing => "MissCam",
            CanvasIssue::CameraInactive => "CamOff",
            CanvasIssue::CameraComponentMissing => "NoComp",
            CanvasIssue::CameraNotPresented => "NotPres",
            CanvasIssue::InvalidPlaneDistance => "Plane",
            CanvasIssue::InvalidCanvasTransform => "BadTRS",
            CanvasIssue::InvalidProjection => "BadProj",
            _ => return None,
        };
        return Some((caption.into(), issue_color(reason)));
    }
    let group = world.get::<me_scene::UiLayoutGroup>(entity);
    if frame(world).is_some_and(|frame| frame.content_fit_issues().iter().any(|&issue| fit::diagnostics_for(issue, entity))) {
        return Some(("⚠ Fit".into(), pk::WARN));
    }
    if let Some(fitter) = world.get::<ContentSizeFitter>(entity).filter(|fitter| fitter.enabled) {
        let modes = [fitter.horizontal_fit, fitter.vertical_fit].map(|mode| mode != ContentFitMode::Unconstrained);
        let axes = match modes { [true, true] => "HV", [true, false] => "H", [false, true] => "V", _ => "" };
        if !axes.is_empty() {
            let caption = group.filter(|group| group.enabled).map_or_else(|| format!("Fit:{axes}"), |group| {
                format!("{}·Fit", ["HBox", "VBox", "Grid"][crate::canvas_layout_actions::kind_index(group.kind)])
            });
            return Some((caption, pk::IC_CANVAS));
        }
    }
    if let Some(group) = group {
        let name = ["HBox", "VBox", "Grid"][crate::canvas_layout_actions::kind_index(group.kind)];
        let clip = world.get::<me_scene::UiImage>(entity).is_some_and(|image| image.clip_children);
        return Some(if !group.enabled { (format!("{name}·Off"), pk::MUTED) }
            else if clip { (format!("{name}·Clip"), pk::IC_CANVAS) } else { (name.into(), pk::IC_CANVAS) });
    }
    if let Some(element) = world.get::<me_scene::UiLayoutElement>(entity) {
        return Some(if element.ignore_layout { ("Ignore".into(), pk::WARN) }
            else if [element.flexible_width, element.flexible_height].into_iter().flatten().any(|v| v.is_finite() && v > 0.0) { ("Flex".into(), pk::OK) }
            else { ("Elem".into(), pk::IC_CANVAS) });
    }
    if let Some(canvas) = world.get::<UiCanvas>(entity) {
        let name = match canvas.render_mode { Mode::ScreenSpaceOverlay => "Overlay", Mode::ScreenSpaceCamera => "Cam", Mode::WorldSpace => "World" };
        return Some((if canvas.sorting_order == 0 { name.into() } else { format!("{name}:{}", canvas.sorting_order) }, pk::IC_CANVAS));
    }
    world.get::<me_scene::UiImage>(entity).filter(|i| i.clip_children).map(|_| {
        let rotated = world.get::<RectTransform>(entity).is_some_and(|rect| rect.rotation_degrees != 0.0);
        (if rotated { "Clip·Rot" } else { "Clip" }.into(), pk::IC_CANVAS)
    })
}
