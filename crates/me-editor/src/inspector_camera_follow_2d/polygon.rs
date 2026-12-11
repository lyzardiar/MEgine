//! Inspector draft for world-space polygon bounds, shared with Scene handles.

use super::{Panel, actions, geometry};
use crate::{game_input::{GameCameraFrame, GameScreenPlan}, kit, state::{EditorState, FocusPanel, FocusedInput, ViewportTab}, theme_ext::pk};
use me_app::App;
use me_base::{Vec2, Vec4, camera_polygon_2d::{ConvexPolygon2D, MAX_POLYGON_VERTICES, PolygonError, PolygonViewport2D}};
use me_ecs::Entity;
use me_render::{Camera3D, CameraFollow2D, CameraFollowBoundsShape, CameraPolygonStatus2D, CameraProjection, FrameCamera};
use me_ui::{FontKind, UiNodeId, UiRect, WidgetKind, icons::lucide as ic};
use winit::keyboard::KeyCode;

pub(super) const ENABLED: &str = "CamFollow2DBoundsEnabled";
const SHAPE: &str = "CamFollow2DPolygonShape";
const RECTANGLE: &str = "CamFollow2DPolygonShapeRectangle";
const POLYGON: &str = "CamFollow2DPolygonShapeConvex";
const LIST: &str = "CamFollow2DPolygonVertices";
const VERTEX: &str = "CamFollow2DPolygonVertex:";
const ADD: &str = "CamFollow2DPolygonAdd";
const FROM_VIEW: &str = "CamFollow2DPolygonSetView";
const SCENE: &str = "CamFollow2DPolygonEditScene";
const LOCATE: &str = "CamFollow2DPolygonLocate";
const APPLY: &str = "CamFollow2DPolygonApply";
const CANCEL: &str = "CamFollow2DPolygonCancel";
const MAX: usize = MAX_POLYGON_VERTICES;

type Vertex = [String; 2];

pub(crate) struct Draft {
    pub(crate) camera: Entity,
    before: CameraFollow2D,
    pub(crate) shape: CameraFollowBoundsShape,
    pub(crate) enabled: bool,
    vertices: Vec<Vertex>,
    pub(crate) selected: Option<usize>,
    pub(crate) scene: bool,
    pub(crate) scene_focus: bool,
    drag: Option<Drag>,
}

struct Drag {
    index: usize,
    viewport: UiRect,
    start: Vec2,
    point: Vec2,
    vertices: Vec<Vertex>,
    selected: Option<usize>,
}

impl Draft {
    fn new(camera: Entity, before: &CameraFollow2D) -> Self {
        Self { camera, before: before.clone(), shape: before.bounds_shape, enabled: before.bounds_enabled,
            vertices: before.bounds_vertices.iter().copied().map(as_vertex).collect(), selected: None, scene: false, scene_focus: false, drag: None }
    }

    pub(crate) fn points(&self, state: &EditorState) -> Vec<[f32; 2]> {
        let active = editing(state);
        self.vertices.iter().enumerate().map(|(i, vertex)| std::array::from_fn(|axis| {
            let value = if active == Some((i, axis)) { &state.numeric_draft } else { &vertex[axis] };
            value.trim().parse().unwrap_or(f32::NAN)
        })).collect()
    }

    fn changed_points(&self, state: &EditorState) -> bool {
        let points = self.points(state);
        if !same_vertices(&points, &self.before.bounds_vertices) { return true; }
        let active = editing(state);
        self.before.bounds_vertices.iter().enumerate().any(|(i, point)| point.iter().enumerate().any(|(axis, value)| {
            let text = if active == Some((i, axis)) { &state.numeric_draft } else { &self.vertices[i][axis] };
            !value.is_finite() && text != &value.to_string()
        }))
    }

    fn disables_existing_polygon(&self, state: &EditorState) -> bool {
        self.before.bounds_shape == CameraFollowBoundsShape::ConvexPolygon && self.before.bounds_enabled
            && !self.enabled && !self.changed_points(state)
    }

    pub(crate) fn changed(&self, state: &EditorState) -> bool {
        self.shape != self.before.bounds_shape || self.enabled != self.before.bounds_enabled || self.changed_points(state)
    }

    fn stale(&self, follow: &CameraFollow2D) -> bool {
        let before = &self.before;
        follow.bounds_shape != before.bounds_shape || follow.bounds_enabled != before.bounds_enabled
            || follow.bounds_min.map(f32::to_bits) != before.bounds_min.map(f32::to_bits)
            || follow.bounds_max.map(f32::to_bits) != before.bounds_max.map(f32::to_bits)
            || !same_vertices(&follow.bounds_vertices, &before.bounds_vertices)
    }

    fn error(&self, state: &EditorState) -> Option<PolygonError> { ConvexPolygon2D::new(&self.points(state)).err() }
}

fn same_vertices(a: &[[f32; 2]], b: &[[f32; 2]]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.iter().zip(b).all(|(&a, &b)| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()))
}

fn as_vertex(point: [f32; 2]) -> Vertex { point.map(|value| value.to_string()) }

fn control(i: usize, suffix: &str) -> String { format!("{VERTEX}{i}:{suffix}") }

fn vertex_control(id: &str) -> Option<(usize, &str)> {
    let (i, axis) = id.strip_prefix(VERTEX)?.split_once(':')?;
    Some((i.parse().ok()?, axis))
}

pub(super) fn field(id: &str) -> Option<(usize, usize)> {
    let (i, axis) = vertex_control(id)?;
    Some((i, match axis { "X" => 0, "Y" => 1, _ => return None }))
}

fn editing(state: &EditorState) -> Option<(usize, usize)> {
    (state.focused_input == FocusedInput::InspectorCanvas).then_some(())?;
    field(state.numeric_field.as_deref()?)
}

fn clear_editing(state: &mut EditorState) {
    if editing(state).is_none() { return; }
    state.numeric_field = None;
    state.focused_input = FocusedInput::None;
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
}

pub(crate) fn finish_field(state: &mut EditorState) -> bool {
    let Some((i, axis)) = editing(state) else { return false; };
    if let Some(vertex) = state.camera_follow.polygon.as_mut().and_then(|draft| draft.vertices.get_mut(i)) {
        vertex[axis] = state.numeric_draft.clone();
    }
    clear_editing(state);
    true
}

fn focus(state: &mut EditorState, id: String) {
    state.camera_follow.focus = Some(id.clone());
    state.camera_follow.reveal.set(Some(id));
    state.focus_panel = FocusPanel::Inspector;
}

fn focus_vertex(state: &mut EditorState, i: usize, axis: usize) {
    let Some(draft) = state.camera_follow.polygon.as_mut() else { return; };
    let Some(vertex) = draft.vertices.get(i) else { return; };
    draft.selected = Some(i);
    draft.scene_focus = false;
    let id = control(i, if axis == 0 { "X" } else { "Y" });
    state.numeric_draft = vertex[axis].clone();
    state.numeric_field = Some(id.clone());
    state.focused_input = FocusedInput::InspectorCanvas;
    state.canvas_replace_draft = true;
    focus(state, id);
}

pub(crate) fn discard(state: &mut EditorState, notify: bool) {
    let Some(draft) = state.camera_follow.polygon.take() else {
        state.camera_follow.polygon_shape_menu = false;
        return;
    };
    let changed = draft.changed(state);
    clear_editing(state);
    state.camera_follow.polygon_shape_menu = false;
    if notify && changed { state.log("INFO", "Unapplied bounds changes discarded"); }
}

fn close_to(state: &mut EditorState, id: &str) {
    discard(state, false);
    focus(state, id.into());
}

fn allow_shape(app: &App, camera: Entity) -> bool {
    let Some(host) = app.world.get::<Camera3D>(camera) else { return false; };
    let Some(pose) = geometry::pose(&app.world, camera, 128) else { return false; };
    me_render::supports_polygon_view(host, pose) && me_scene::camera_follow_polygon_screen_role(&app.world, camera)
}

#[derive(Clone, Copy)]
pub(crate) struct Presentation {
    pub(crate) frame: Option<FrameCamera>,
    candidate_center: Option<[f64; 2]>,
    pub(crate) status: Option<CameraPolygonStatus2D>,
    pub(crate) virtual_active: bool,
    pub(crate) pixel_suspended: bool,
}

pub(crate) fn presentation(app: &App, camera: Entity) -> Presentation {
    let member = app.world.get_resource::<GameScreenPlan>().and_then(|plan| plan.0.as_ref()).and_then(|plan| plan.plan.members().first())
        .filter(|member| member.entity() == Some(camera));
    let virtual_active = member.is_some_and(|member| member.virtual_view_active);
    let snapshot = app.world.get_resource::<GameCameraFrame>();
    let frame = snapshot.filter(|_| !virtual_active).and_then(|snapshot| snapshot.frame)
        .filter(|frame| frame.entity == Some(camera))
        .filter(|frame| frame.projection == CameraProjection::Orthographic && frame.forward.truncate().length() <= 1e-5);
    let candidate_center = frame.and_then(|_| snapshot?.candidate_center);
    let status = member.and_then(|member| member.polygon_status).or_else(|| (!allow_shape(app, camera)).then_some(CameraPolygonStatus2D::UnsupportedPolygonView));
    Presentation { frame, candidate_center, status, virtual_active, pixel_suspended: member.is_some_and(|member| member.pixel_perfect_suspended_by_polygon) }
}

pub(crate) fn corners(frame: FrameCamera) -> Option<[[f32; 2]; 4]> {
    let [px, py, pw, ph] = frame.projection_rect.map(|value| value as f64);
    let [x, y, w, h] = frame.visible_rect.map(f64::from);
    if pw <= 0.0 || ph <= 0.0 || w <= 0.0 || h <= 0.0 { return None; }
    let left = (2.0 * (x - px) / pw - 1.0) as f32;
    let right = (2.0 * (x + w - px) / pw - 1.0) as f32;
    let top = (1.0 - 2.0 * (y - py) / ph) as f32;
    let bottom = (1.0 - 2.0 * (y + h - py) / ph) as f32;
    let mut corners = [[0.0; 2]; 4];
    for (point, [x, y]) in corners.iter_mut().zip([[left, bottom], [right, bottom], [right, top], [left, top]]) {
        let world = frame.inv_view_proj * Vec4::new(x, y, 0., 1.);
        let xy = world.truncate().truncate() / world.w;
        if !xy.is_finite() { return None; }
        *point = xy.to_array();
    }
    Some(corners)
}

pub(crate) fn preview(draft: &Draft, state: &EditorState, present: Presentation) -> Option<([[f32; 2]; 4], f64)> {
    if !draft.enabled { return None; }
    let points = corners(present.frame?)?.map(|point| Vec2::from_array(point).as_dvec2());
    let origin = (points[0] + points[1] + points[2] + points[3]) * 0.25;
    let right = (points[1] - points[0]) * 0.5;
    let up = (points[3] - points[0]) * 0.5;
    let view = PolygonViewport2D { half: [right.length(), up.length()], right: right.try_normalize()?.to_array(), up: up.try_normalize()?.to_array() };
    let result = ConvexPolygon2D::new(&draft.points(state)).ok()?.solve(view, present.candidate_center?);
    let centers = points.map(|point| {
        let offset = point - origin;
        [(result.center[0] + offset.x) as f32, (result.center[1] + offset.y) as f32]
    });
    Some((centers, if result.too_large { result.max_overflow } else { 0.0 }))
}

pub(crate) fn status_text(present: Presentation) -> Option<(String, [f32; 4])> {
    if present.virtual_active { return Some(("Virtual view active".into(), pk::MUTED)); }
    match present.status {
        Some(CameraPolygonStatus2D::InvalidPolygon(error)) => Some((format!("InvalidPolygon · {error}"), pk::ERR)),
        Some(CameraPolygonStatus2D::UnsupportedPolygonView) => Some(("UnsupportedPolygonView".into(), pk::WARN)),
        Some(CameraPolygonStatus2D::ViewportTooLarge { max_overflow }) => Some((format!("Viewport too large · Max overflow {max_overflow:.6} u"), pk::WARN)),
        _ if present.frame.is_none() => Some(("Game view unavailable".into(), pk::MUTED)),
        _ => None,
    }
}

pub(super) fn build(ui: &mut Panel<'_>, app: &App, body: UiNodeId, camera: Entity, follow: &CameraFollow2D, view: Option<geometry::View>) {
    let state = ui.state;
    let draft = state.camera_follow.polygon.as_ref().filter(|draft| draft.camera == camera);
    let shape = draft.map_or(follow.bounds_shape, |draft| draft.shape);
    let enabled = draft.map_or(follow.bounds_enabled, |draft| draft.enabled);
    let editable = ui.editable && !state.is_playing;
    if draft.is_none() && shape == CameraFollowBoundsShape::Rectangle { ui.toggle(body, ENABLED, "Bounds Enabled", enabled); }
    else { ui.button(body, ENABLED, "Bounds Enabled", Some(if enabled { ic::CHECK } else { ic::SQUARE }), ui.inner, 24.0, editable, pk::TEXT, enabled); }
    if allow_shape(app, camera) || shape == CameraFollowBoundsShape::ConvexPolygon || draft.is_some() {
        let label = if shape == CameraFollowBoundsShape::Rectangle { "Rectangle" } else { "Convex Polygon" };
        let (row, width) = ui.labeled(body, "CamFollow2DPolygonShapeRow", "Shape", 45.0);
        ui.button(row, SHAPE, label, Some(ic::CHEVRON_DOWN), width, 24.0, editable, pk::HI, state.camera_follow.polygon_shape_menu);
        if state.camera_follow.polygon_shape_menu {
            ui.full(body, RECTANGLE, "Rectangle", editable && !draft.is_some_and(|draft| draft.changed_points(state)));
            ui.full(body, POLYGON, "Convex Polygon", editable && allow_shape(app, camera));
        }
    }
    let mut can_apply = editable;
    if shape == CameraFollowBoundsShape::Rectangle {
        let saved_editable = ui.editable;
        ui.editable &= draft.is_none();
        ui.pair(body, follow, 7, "Bounds Min", ["X", "Y"]);
        ui.pair(body, follow, 9, "Bounds Max", ["X", "Y"]);
        if (0..2).any(|i| !follow.bounds_min[i].is_finite() || !follow.bounds_max[i].is_finite() || follow.bounds_min[i] > follow.bounds_max[i]) {
            ui.note(body, "CamFollow2DBoundsInvertedNote", "Bounds contain reversed or non-finite values.", ui.inner, pk::WARN);
            ui.full(body, "CamFollow2DNormalizeBoundsBtn", "Normalize Bounds", ui.editable);
        }
        ui.full(body, "CamFollow2DSetViewBoundsBtn", "Set From Current View", ui.editable && view.is_some());
        if let Some(view) = view { ui.summaries(body, follow, view); }
        ui.editable = saved_editable;
    } else {
        let present = presentation(app, camera);
        let points = draft.map_or_else(|| follow.bounds_vertices.clone(), |draft| draft.points(state));
        let err = ConvexPolygon2D::new(&points).err();
        can_apply &= err.is_none() || draft.is_some_and(|draft| draft.disables_existing_polygon(state));
        let rows = err.map_or_else(Vec::new, |err| err.vertices(points.len()));
        let title = format!("Vertices · {} / {MAX} · World XY", points.len());
        ui.note(body, LIST, &title, ui.inner, if state.camera_follow.focus.as_deref() == Some(LIST) { pk::PINK } else { pk::TEXT });
        if points.is_empty() {
            ui.note(body, "CamFollow2DPolygonEmpty", "Add 3 to 64 vertices or use Set From Current View", ui.inner, pk::MUTED);
        }
        let saved_editable = ui.editable;
        ui.editable = editable;
        for (i, point) in points.iter().enumerate() {
            let warn = rows.contains(&i);
            let selected = draft.is_some_and(|draft| draft.selected == Some(i));
            let line = if ui.width >= 300.0 { ui.row(body, &format!("CamFollow2DPolygonRow{i}"), 24.0, [0.0; 2]) } else { body };
            let text = kit::text(ui.tree, format!("{VERTEX}{i}:Label"), &format!("#{}", i + 1), 11.0, if warn { pk::ERR } else if selected { pk::PINK } else { pk::TEXT }, FontKind::Sans, Some(if line == body { ui.inner } else { 27.0 }));
            ui.tree.add_child(line, text);
            let axis_line = if (260.0..300.0).contains(&ui.width) { ui.row(body, &format!("CamFollow2DPolygonAxes{i}"), 24.0, [0.0; 2]) } else { line };
            let width = if ui.width >= 300.0 { (ui.inner - 103.0) * 0.5 } else if ui.width >= 260.0 { (ui.inner - 4.0) * 0.5 } else { ui.inner };
            for (axis, name) in ["X", "Y"].into_iter().enumerate() {
                let id = control(i, name);
                let number = ui.number(axis_line, &id, name, point[axis], width, false);
                let is_editing = editing(state) == Some((i, axis));
                if warn && !is_editing || !point[axis].is_finite() {
                    let style = ui.tree.get(number).unwrap().style;
                    ui.tree.set_style(number, me_ui::UiStyle { border_color: pk::ERR, ..style });
                }
                if !is_editing {
                    let value = ui.tree.get(number).and_then(|node| node.children.last().copied());
                    if let Some(node) = value.and_then(|id| ui.tree.get_mut(id)) && let WidgetKind::Label { text, .. } = &mut node.kind {
                        *text = draft.and_then(|draft| draft.vertices.get(i)).map_or_else(|| point[axis].to_string(), |vertex| vertex[axis].clone());
                    }
                }
            }
            ui.button(line, &control(i, "Remove"), "Remove", None, if line == body { ui.inner } else { 64.0 }, 24.0, editable, pk::HI, false);
        }
        ui.full(body, ADD, "Add Vertex", editable && points.len() < MAX);
        ui.full(body, FROM_VIEW, "Set From Current View", editable && present.frame.is_some() && allow_shape(app, camera));
        if present.frame.is_none() { ui.note(body, "CamFollow2DPolygonViewRequired", "Requires a valid Game view from this camera", ui.inner, pk::MUTED); }
        let scene = draft.is_some_and(|draft| draft.scene);
        ui.full(body, SCENE, if scene { "Exit Scene Editing" } else { "Edit in Scene" }, editable && can_edit_scene(state, app, camera));
        if let Some(error) = err {
            let self_error = if draft.is_none() && enabled { format!("InvalidPolygon · {error}") } else { error.to_string() };
            ui.note(body, "CamFollow2DPolygonError", &format!("⚠ {self_error}"), ui.inner, pk::ERR);
            ui.full(body, LOCATE, "Locate", editable);
        }
        if follow.bounds_enabled && follow.bounds_shape == CameraFollowBoundsShape::ConvexPolygon {
            if !matches!(present.status, Some(CameraPolygonStatus2D::InvalidPolygon(_))) && let Some((text, color)) = status_text(present) {
                ui.note(body, "CamFollow2DPolygonStatus", &text, ui.inner, color);
            }
            if present.pixel_suspended {
                ui.note(body, "CamFollow2DPixelSummary", "Pixel Perfect suspended by Convex Polygon", ui.inner, pk::IC_CANVAS);
            }
        }
        ui.editable = saved_editable;
    }
    if let Some(draft) = draft {
        if draft.stale(follow) { ui.note(body, "CamFollow2DPolygonConflict", "Bounds changed. Close this draft and open it again.", ui.inner, pk::ERR); }
        if draft.changed(state) { ui.note(body, "CamFollow2DPolygonPending", "Unapplied changes", ui.inner, pk::WARN); }
        ui.full(body, APPLY, "Apply", can_apply && !draft.stale(follow) && draft.changed(state));
        ui.full(body, CANCEL, "Cancel", true);
    }
}

fn start<'a>(state: &'a mut EditorState, camera: Entity, follow: &CameraFollow2D) -> &'a mut Draft {
    state.camera_follow.polygon.get_or_insert_with(|| Draft::new(camera, follow))
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App, camera: Entity, follow: &CameraFollow2D) -> bool {
    let active = state.camera_follow.polygon.as_ref().filter(|draft| draft.camera == camera);
    let shape = active.map_or(follow.bounds_shape, |draft| draft.shape);
    if !id.starts_with("CamFollow2DPolygon") && !(id == ENABLED && (active.is_some() || shape == CameraFollowBoundsShape::ConvexPolygon)) { return false; }
    if state.is_playing || state.locked_entities.contains(&camera.to_bits()) { return true; }
    if state.camera_follow.polygon.as_ref().is_some_and(|draft| draft.camera != camera) { discard(state, true); }
    if state.numeric_field.as_deref() != Some(id) { finish_field(state); }
    match id {
        SHAPE => state.camera_follow.polygon_shape_menu = !state.camera_follow.polygon_shape_menu,
        RECTANGLE | POLYGON => {
            state.camera_follow.polygon_shape_menu = false;
            let next = if id == RECTANGLE { CameraFollowBoundsShape::Rectangle } else { CameraFollowBoundsShape::ConvexPolygon };
            if next != shape {
                if next == CameraFollowBoundsShape::ConvexPolygon && !allow_shape(app, camera) { return true; }
                if next == CameraFollowBoundsShape::Rectangle && state.camera_follow.polygon.as_ref().is_some_and(|draft| draft.changed_points(state)) { return true; }
                let draft = start(state, camera, follow);
                draft.shape = next;
                draft.scene = false;
            }
            focus(state, SHAPE.into());
        }
        ENABLED => {
            if let Some(draft) = state.camera_follow.polygon.as_mut() { draft.enabled = !draft.enabled; }
            else if !follow.bounds_enabled && ConvexPolygon2D::new(&follow.bounds_vertices).is_err() {
                start(state, camera, follow);
            } else {
                let mut next = follow.clone();
                next.bounds_enabled = !next.bounds_enabled;
                actions::write(state, app, camera, next, "Toggle Camera Follow 2D Bounds");
            }
        }
        APPLY => {
            if let Some(draft) = state.camera_follow.polygon.as_ref() {
                if draft.stale(follow) { state.log("WARN", "Bounds changed. Close this draft and open it again."); return true; }
                if !draft.changed(state) { return true; }
                let mut value = follow.clone();
                value.bounds_shape = draft.shape;
                value.bounds_enabled = draft.enabled;
                if draft.shape == CameraFollowBoundsShape::ConvexPolygon {
                    let points = draft.points(state);
                    if ConvexPolygon2D::new(&points).is_ok() { value.bounds_vertices = points; }
                    else if !draft.disables_existing_polygon(state) { return true; }
                }
                if actions::write(state, app, camera, value, "Apply Camera Follow 2D Bounds") { close_to(state, SHAPE); }
            }
        }
        CANCEL => close_to(state, SHAPE),
        ADD if shape == CameraFollowBoundsShape::ConvexPolygon => {
            let center = geometry::pose(&app.world, camera, 128).map_or([0.; 2], |pose| me_base::Vec3::from(pose.translation).truncate().to_array());
            let draft = start(state, camera, follow);
            if draft.vertices.len() >= MAX { return true; }
            let i = draft.selected.map_or(draft.vertices.len(), |i| (i + 1).min(draft.vertices.len()));
            let point = i.checked_sub(1).map_or_else(|| as_vertex(center), |prev| draft.vertices[prev].clone());
            draft.vertices.insert(i, point);
            focus_vertex(state, i, 0);
        }
        FROM_VIEW if shape == CameraFollowBoundsShape::ConvexPolygon => {
            if let Some(points) = presentation(app, camera).frame.and_then(corners).filter(|_| allow_shape(app, camera)) {
                let draft = start(state, camera, follow);
                draft.vertices = points.into_iter().map(as_vertex).collect();
                draft.enabled = true;
                draft.selected = None;
            }
        }
        SCENE if shape == CameraFollowBoundsShape::ConvexPolygon => {
            if !can_edit_scene(state, app, camera) { return true; }
            let draft = start(state, camera, follow);
            draft.scene = !draft.scene;
            if draft.scene {
                state.scene_is_2d = true;
                state.scene_is_iso = false;
                state.show_gizmos = true;
                state.viewport_tab = ViewportTab::Scene;
                state.focus_panel = FocusPanel::Scene;
                state.open_dock_panel("scene_view", "Scene", &["game_view"]);
            } else { focus(state, SCENE.into()); }
        }
        LOCATE if shape == CameraFollowBoundsShape::ConvexPolygon => {
            start(state, camera, follow);
            locate(state);
        }
        _ if shape == CameraFollowBoundsShape::ConvexPolygon => {
            if let Some((i, axis)) = field(id) {
                if editing(state) != Some((i, axis)) {
                    start(state, camera, follow);
                    focus_vertex(state, i, axis);
                }
            } else if let Some((i, "Remove")) = vertex_control(id) {
                start(state, camera, follow);
                remove(state, i, true);
            }
        }
        _ => {}
    }
    true
}

fn locate(state: &mut EditorState) {
    let Some(draft) = state.camera_follow.polygon.as_ref() else { return; };
    let points = draft.points(state);
    let target = draft.error(state).and_then(|error| match error {
        PolygonError::NonFinite { vertex, axis } => Some((vertex, axis)),
        other => other.vertices(points.len()).first().copied().map(|i| (i, 0)),
    });
    if let Some((i, axis)) = target { focus_vertex(state, i, axis); }
    else { focus(state, LIST.into()); }
}

fn remove(state: &mut EditorState, i: usize, inspector: bool) {
    let Some(draft) = state.camera_follow.polygon.as_mut() else { return; };
    if i >= draft.vertices.len() { return; }
    draft.vertices.remove(i);
    draft.selected = draft.vertices.len().checked_sub(1).map(|last| i.min(last));
    let next = draft.selected;
    if inspector {
        if let Some(i) = next { focus_vertex(state, i, 0); }
        else { focus(state, ADD.into()); }
    }
}

pub(super) fn key(state: &mut EditorState, app: &App, code: Option<KeyCode>, ctrl: bool) -> bool {
    if editing(state).is_some() {
        match code {
            Some(KeyCode::Escape) => { clear_editing(state); return true; }
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => return finish_field(state),
            Some(KeyCode::KeyZ) if ctrl => {
                let (i, axis) = editing(state).unwrap();
                if let Some(vertex) = state.camera_follow.polygon.as_ref().and_then(|draft| draft.vertices.get(i)) { state.numeric_draft = vertex[axis].clone(); }
                return true;
            }
            Some(KeyCode::KeyY) if ctrl => return true,
            _ => return false,
        }
    }
    if ctrl { return false; }
    if code == Some(KeyCode::Escape) {
        if finish_drag(state, false) { return true; }
        if state.camera_follow.polygon_shape_menu {
            state.camera_follow.polygon_shape_menu = false;
            focus(state, SHAPE.into());
            return true;
        }
        if let Some(draft) = state.camera_follow.polygon.as_mut() {
            if draft.scene {
                draft.scene = false;
                draft.scene_focus = false;
                focus(state, SCENE.into());
            } else { close_to(state, SHAPE); }
            return true;
        }
    }
    if code == Some(KeyCode::Delete) && state.focus_panel == FocusPanel::Scene
        && let Some(draft) = state.camera_follow.polygon.as_ref().filter(|draft| draft.scene && draft.scene_focus && can_edit_scene(state, app, draft.camera))
    {
        if draft.drag.is_none() && let Some(i) = draft.selected { remove(state, i, false); }
        return true;
    }
    false
}

pub(crate) fn can_edit_scene(state: &EditorState, app: &App, camera: Entity) -> bool {
    state.selected == Some(camera) && !state.is_playing && !state.hidden_entities.contains(&camera.to_bits())
        && !state.locked_entities.contains(&camera.to_bits()) && EditorState::is_entity_active(app, camera)
}

pub(crate) fn handle_points(points: &[[f32; 2]], insert: bool) -> impl Iterator<Item = (usize, bool, Vec2)> + '_ {
    let vertices = points.iter().copied().enumerate().map(|(i, point)| (i, false, Vec2::from_array(point)));
    let edges = points.iter().copied().enumerate().take(if insert && (2..MAX).contains(&points.len()) { points.len() } else { 0 })
        .map(|(i, point)| (i, true, 0.5 * Vec2::from_array(point) + 0.5 * Vec2::from_array(points[(i + 1) % points.len()])));
    vertices.chain(edges).filter(|(_, _, point)| point.is_finite())
}

pub(crate) fn scene_press(state: &mut EditorState, app: &App, cursor: [f32; 2], viewport: UiRect) -> bool {
    let Some(draft) = state.camera_follow.polygon.as_ref().filter(|draft| state.scene_is_2d && state.show_gizmos && draft.scene && can_edit_scene(state, app, draft.camera)) else { return false; };
    let cursor_px = Vec2::from_array(cursor);
    let points = draft.points(state);
    let hit = handle_points(&points, true).filter_map(|(i, edge, point)| {
        let screen = crate::rect_tool::screen_at(state, point.extend(0.0), viewport);
        let distance = cursor_px.distance_squared(screen);
        (distance <= if edge { 36.0 } else { 64.0 }).then_some((edge, distance, i, point))
    }).min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    finish_field(state);
    let start = crate::rect_tool::world_at(state, cursor, viewport).truncate();
    let draft = state.camera_follow.polygon.as_mut().unwrap();
    draft.scene_focus = hit.is_some();
    let Some((edge, _, i, point)) = hit else { return false; };
    let index = i + usize::from(edge);
    draft.drag = Some(Drag { index, viewport, start, point, vertices: draft.vertices.clone(), selected: draft.selected });
    if edge { draft.vertices.insert(index, as_vertex(point.to_array())); }
    draft.selected = Some(index);
    true
}

pub(crate) fn dragging(state: &EditorState) -> bool { state.camera_follow.polygon.as_ref().is_some_and(|draft| draft.drag.is_some()) }

pub(crate) fn motion(state: &mut EditorState, cursor: [f32; 2]) -> bool {
    let Some(drag) = state.camera_follow.polygon.as_ref().and_then(|draft| draft.drag.as_ref()) else { return false; };
    let point = crate::rect_tool::world_at(state, cursor, drag.viewport).truncate() - drag.start + drag.point;
    let index = drag.index;
    if point.is_finite() { state.camera_follow.polygon.as_mut().unwrap().vertices[index] = as_vertex(point.to_array()); }
    true
}

pub(crate) fn finish_drag(state: &mut EditorState, keep: bool) -> bool {
    let Some(draft) = state.camera_follow.polygon.as_mut() else { return false; };
    let Some(drag) = draft.drag.take() else { return false; };
    if !keep {
        draft.vertices = drag.vertices;
        draft.selected = drag.selected;
    }
    true
}
