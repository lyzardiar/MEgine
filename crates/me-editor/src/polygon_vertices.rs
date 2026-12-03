//! Scene 2D polygon authoring. Pointer previews live outside the scene document.

use crate::{canvas_ops::edit_op, rect_tool::{screen_at, world_at}, state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_base::{Mat4, Vec2};
use me_ecs::{DetectChanges, Entity};
use me_physics::{Collider2D, ColliderShape2D, live_physics_transform_2d, polygon2d::{MAX_POLYGON_VERTICES, MIN_POLYGON_VERTICES, PolygonError, PolygonMapping, validate_polygon}};
use me_scene::{TransactionBatch, transaction::CanvasComponentEdit::Collider2D as EditCollider};
use me_ui::{UiRect, UiTree};
use winit::event::{ElementState, MouseButton};

mod overlay;
pub(crate) use overlay::draw;

const HIT_RADIUS: f32 = 8.0;
const RESTORED: &str = "Edit rejected · outline restored";
const DEGENERATE: &str = "! Degenerate transform · vertex drag unavailable";
const MINIMUM: &str = "Minimum 3 vertices";
const MAXIMUM: &str = "Maximum 64 vertices";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum HandleId { Vertex(usize), Midpoint(usize) }

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HandleSnapshot {
    pub id: HandleId,
    pub screen: [f32; 2],
}

#[derive(Clone, Debug)]
pub(crate) struct RejectedOutline {
    pub vertices: Vec<[f32; 2]>,
    pub error: PolygonError,
}

#[derive(Clone, Debug)]
pub(crate) struct PolygonSnapshot {
    pub entity: Entity,
    pub vertices: Vec<[f32; 2]>,
    pub screen_vertices: Vec<Option<[f32; 2]>>,
    pub handles: Vec<HandleSnapshot>,
    pub hovered: Option<HandleId>,
    pub selected: Option<usize>,
    pub dragging: bool,
    pub error: Option<PolygonError>,
    pub rejected: Option<RejectedOutline>,
    pub mapping_degenerate: bool,
}

impl PolygonSnapshot {
    pub(crate) fn hit_test(&self, cursor: [f32; 2]) -> Option<HandleId> { pick_handle(&self.handles, cursor.into()) }
}

#[derive(Clone, Debug)]
pub(crate) struct InspectorStatus {
    pub vertex_count: usize,
    pub can_toggle: bool,
    pub active: bool,
    pub selected: Option<usize>,
    pub error: Option<PolygonError>,
    pub rejected: bool,
    pub locked: Option<&'static str>,
    pub messages: Vec<String>,
}

#[derive(Default)]
pub(crate) struct PolygonVertexTool {
    source: Option<Source>,
    selected: Option<usize>,
    pointer: Option<Vec2>,
    focused: bool,
    draft: Option<Draft>,
    rejected: Option<RejectedOutline>,
    // A canceled gesture still owns its matching release, including across document changes.
    pending_release: bool,
}

struct Source { entity: Entity, collider: Collider2D, changed: u32 }

struct Draft {
    index: usize,
    vertices: Vec<[f32; 2]>,
    start: Vec2,
    grab_offset: Vec2,
    viewport: UiRect,
    matrix: Mat4,
    error: Option<PolygonError>,
}

fn vertices(collider: &Collider2D) -> Option<&[[f32; 2]]> {
    match &collider.shape { ColliderShape2D::Polygon { vertices } => Some(vertices), _ => None }
}

fn component(app: &App, entity: Entity) -> Option<(&Collider2D, u32)> {
    let value = app.world.get_entity(entity).ok()?.get_ref::<Collider2D>()?;
    vertices(&value)?;
    let changed = value.last_changed().get();
    Some((value.into_inner(), changed))
}

fn equal_points(a: &[[f32; 2]], b: &[[f32; 2]]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits))
}

impl Source {
    fn matches(&self, component: (&Collider2D, u32)) -> bool {
        let (b, changed) = component;
        let a = &self.collider;
        self.changed == changed && a.enabled == b.enabled && a.is_sensor == b.is_sensor && a.collision_mask == b.collision_mask
            && a.offset.map(f32::to_bits) == b.offset.map(f32::to_bits) && a.friction.to_bits() == b.friction.to_bits()
            && a.restitution.to_bits() == b.restitution.to_bits() && a.density.to_bits() == b.density.to_bits()
            && vertices(a).zip(vertices(b)).is_some_and(|(a, b)| equal_points(a, b))
    }
}

fn eligible(state: &EditorState, app: &App, entity: Entity) -> bool {
    !state.is_playing && state.scene_is_2d && state.selected == Some(entity) && state.tile_brush.mode().is_none()
        && !state.hidden_entities.contains(&entity.to_bits()) && !state.locked_entities.contains(&entity.to_bits()) && EditorState::is_entity_active(app, entity)
}

pub(crate) fn is_editing(state: &EditorState, app: &App, entity: Entity) -> bool {
    state.polygon_vertices.source.as_ref().is_some_and(|source| source.entity == entity) && eligible(state, app, entity)
}

pub(crate) fn toggle(state: &mut EditorState, app: &App, entity: Entity) -> bool {
    reconcile(state, app);
    if state.polygon_vertices.source.as_ref().is_some_and(|source| source.entity == entity) {
        close(state);
        return true;
    }
    if !eligible(state, app, entity) { return false; }
    let Some((collider, changed)) = component(app, entity) else { return false; };
    close(state);
    state.polygon_vertices.source = Some(Source { entity, collider: collider.clone(), changed });
    state.polygon_vertices.focused = true;
    state.hovered_gizmo_axis = None;
    state.focus_panel = FocusPanel::Scene;
    true
}

pub(crate) fn cancel(state: &mut EditorState) -> bool {
    let tool = &mut state.polygon_vertices;
    tool.pointer = None;
    let captured = tool.draft.take().is_some();
    if captured { tool.rejected = None; }
    captured
}

pub(crate) fn blur(state: &mut EditorState) {
    cancel(state);
    state.polygon_vertices.focused = false;
}

pub(crate) fn close(state: &mut EditorState) {
    let pending_release = state.polygon_vertices.pending_release;
    state.polygon_vertices = PolygonVertexTool { pending_release, ..Default::default() };
}

pub(crate) fn before_history(state: &mut EditorState) {
    cancel(state);
    state.polygon_vertices.selected = None;
    state.polygon_vertices.rejected = None;
}

pub(crate) fn reconcile(state: &mut EditorState, app: &App) {
    let Some(source) = state.polygon_vertices.source.as_ref() else { return; };
    let entity = source.entity;
    let Some(current) = component(app, entity).filter(|_| eligible(state, app, entity)) else { close(state); return; };
    if !source.matches(current) {
        cancel(state);
        state.polygon_vertices.selected = None;
        state.polygon_vertices.rejected = None;
        state.polygon_vertices.source = Some(Source { entity, collider: current.0.clone(), changed: current.1 });
    } else if state.polygon_vertices.draft.as_ref().is_some_and(|draft| draft.matrix != live_physics_transform_2d(&app.world, entity).0) {
        cancel(state);
    }
}

/// Current authoring status for a Polygon row, including retained rejection feedback.
pub(crate) fn inspector_status(state: &EditorState, app: &App, entity: Entity) -> Option<InspectorStatus> {
    let current = component(app, entity)?;
    let authored = vertices(current.0)?;
    let tool = &state.polygon_vertices;
    let can_toggle = eligible(state, app, entity);
    let active = can_toggle && tool.source.as_ref().is_some_and(|source| source.entity == entity);
    let same_source = active && tool.source.as_ref().is_some_and(|source| source.matches(current));
    let (matrix, _) = live_physics_transform_2d(&app.world, entity);
    let mapping = PolygonMapping::from_world(matrix, current.0.offset);
    let saved = validate_polygon(authored);
    let draft = tool.draft.as_ref().filter(|draft| same_source && draft.matrix == matrix);
    let rejected = tool.rejected.as_ref().filter(|_| same_source);
    let error = draft.map(|draft| draft.error).unwrap_or_else(|| rejected.map(|outline| outline.error).or(saved.as_ref().err().copied()));
    let locked = state.is_playing.then_some(if state.is_paused { "Locked · Paused" } else { "Locked · Play" });
    let selected = tool.selected.filter(|_| same_source);
    let mut messages = Vec::new();
    if let Some(locked) = locked { messages.push(locked.into()); }
    if saved.is_err() { messages.push("! Invalid polygon · collider inactive".into()); }
    if let Some(error) = error { messages.push(format!("! {}", error_text(error))); }
    if let Some(saved_error) = saved.as_ref().err().copied().filter(|saved| Some(*saved) != error) { messages.push(format!("Author outline · {}", error_text(saved_error))); }
    if mapping.is_none() { messages.push(DEGENERATE.into()); }
    else if saved.as_ref().is_ok_and(|polygon| mapping.is_some_and(|mapping| mapping.solver_polygon(polygon).is_err())) {
        messages.push("! Effective polygon is degenerate · collider inactive".into());
    }
    if rejected.is_some() { messages.push(RESTORED.into()); }
    if let Some(index) = selected { messages.push(format!("Vertex {index}")); }
    if authored.len() == MIN_POLYGON_VERTICES { messages.push(MINIMUM.into()); }
    if authored.len() == MAX_POLYGON_VERTICES { messages.push(MAXIMUM.into()); }
    Some(InspectorStatus { vertex_count: authored.len(), can_toggle, active, selected, error, rejected: rejected.is_some(), locked, messages })
}

pub(crate) fn error_text(error: PolygonError) -> String {
    match error {
        PolygonError::VertexCount { count } => format!("{count} vertices · expected 3 to 64"),
        PolygonError::NonFiniteVertex { vertex } => format!("Vertex {vertex} · non-finite coordinate"),
        PolygonError::ShortEdge { edge } => format!("Edge {edge} is too short"),
        PolygonError::DuplicateVertices { vertices: [a, b] } => format!("Vertices {a} and {b} overlap"),
        PolygonError::IntersectingEdges { edges: [a, b] } => format!("Edges {a} and {b} intersect"),
        PolygonError::AreaTooSmall => "Polygon area is too small".into(),
        PolygonError::DecompositionFailed => "Polygon decomposition failed".into(),
    }
}

pub(crate) fn shows_author_outline(state: &EditorState, entity: Entity) -> bool {
    state.scene_is_2d && !state.is_playing && state.selected == Some(entity) && !state.hidden_entities.contains(&entity.to_bits())
}

fn project(state: &EditorState, viewport: UiRect, matrix: Mat4, offset: [f32; 2], mapping: Option<PolygonMapping>, vertex: [f32; 2]) -> Option<Vec2> {
    let point = if let Some(mapping) = mapping { mapping.author_to_world(vertex)? }
        else { matrix.transform_point3((Vec2::from_array(vertex) + Vec2::from_array(offset)).extend(0.0)).truncate() };
    let screen = screen_at(state, point.extend(0.0), viewport);
    screen.is_finite().then_some(screen)
}

fn midpoint(a: [f32; 2], b: [f32; 2]) -> [f32; 2] { Vec2::from_array(a).as_dvec2().midpoint(Vec2::from_array(b).as_dvec2()).as_vec2().to_array() }

/// Project the author outline or current draft into the supplied Scene viewport.
/// Handle coordinates include the viewport origin and match the pointer router.
pub(crate) fn snapshot(state: &EditorState, app: &App, viewport: UiRect) -> Option<PolygonSnapshot> {
    let entity = state.selected?;
    if !shows_author_outline(state, entity) || viewport.width <= 0.0 || viewport.height <= 0.0 { return None; }
    let current = component(app, entity)?;
    let (matrix, enabled) = live_physics_transform_2d(&app.world, entity);
    if !enabled { return None; }
    let mapping = PolygonMapping::from_world(matrix, current.0.offset);
    let tool = &state.polygon_vertices;
    let active = is_editing(state, app, entity);
    let same_source = active && tool.source.as_ref().is_some_and(|source| source.matches(current));
    let draft = tool.draft.as_ref().filter(|draft| same_source && draft.matrix == matrix);
    let points = draft.map_or(vertices(current.0)?, |draft| draft.vertices.as_slice());
    let at = |point| project(state, viewport, matrix, current.0.offset, mapping, point);
    let screen_vertices: Vec<_> = points.iter().map(|&p| at(p).map(|p| p.to_array())).collect();
    let mut handles = Vec::new();
    if active && mapping.is_some() {
        handles.extend(screen_vertices.iter().enumerate().filter_map(|(i, p)| Some(HandleSnapshot { id: HandleId::Vertex(i), screen: (*p)? })));
        if points.len() < MAX_POLYGON_VERTICES && points.len() >= 2 && draft.is_none() {
            handles.extend(points.iter().zip(points.iter().cycle().skip(1)).enumerate().filter_map(|(i, (&a, &b))|
                Some(HandleSnapshot { id: HandleId::Midpoint(i), screen: at(midpoint(a, b))?.to_array() })));
        }
        handles.retain(|handle| viewport.contains(handle.screen[0], handle.screen[1]));
    }
    let hovered = tool.pointer.filter(|_| active && draft.is_none()).and_then(|p| pick_handle(&handles, p + Vec2::new(viewport.x, viewport.y)));
    let error = draft.map(|draft| draft.error).unwrap_or_else(|| validate_polygon(points).err());
    Some(PolygonSnapshot { entity, vertices: points.to_vec(), screen_vertices, handles, hovered, selected: tool.selected.filter(|_| same_source),
        dragging: draft.is_some(), error, rejected: tool.rejected.clone().filter(|_| same_source), mapping_degenerate: mapping.is_none() })
}

fn pick_handle(handles: &[HandleSnapshot], cursor: Vec2) -> Option<HandleId> {
    handles.iter().filter_map(|h| {
        let distance = cursor.distance_squared(h.screen.into());
        (distance <= HIT_RADIUS * HIT_RADIUS).then_some((distance, h.id))
    }).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|(_, id)| id)
}

pub(crate) fn pointer_motion(state: &mut EditorState, app: &App, cursor: [f32; 2], tree: Option<&UiTree>, hover_allowed: bool) -> bool {
    let had_draft = state.polygon_vertices.draft.is_some();
    reconcile(state, app);
    if had_draft {
        state.hovered_gizmo_axis = None;
        move_draft(state, cursor.into());
        return true;
    }
    let scene = if hover_allowed && state.polygon_vertices.source.is_some() {
        tree.and_then(|tree| scene_pointer(tree, cursor))
    } else { None };
    state.polygon_vertices.pointer = scene.map(|(_, point)| point);
    let hovered = state.polygon_vertices.focused && state.focus_panel == FocusPanel::Scene
        && scene.is_some_and(|(viewport, _)| snapshot(state, app, viewport).is_some_and(|model| model.hovered.is_some()));
    if hovered { state.hovered_gizmo_axis = None; }
    hovered
}

fn scene_pointer(tree: &UiTree, cursor: [f32; 2]) -> Option<(UiRect, Vec2)> {
    crate::controls_ctx::region_at(tree, cursor[0], cursor[1], &["scene_view"])?;
    let viewport = crate::controls_ctx::find_named_rect(tree, "scene_view")?;
    Some((viewport, Vec2::from_array(cursor) - Vec2::new(viewport.x, viewport.y)))
}

fn move_draft(state: &mut EditorState, cursor: Vec2) {
    let Some(draft) = state.polygon_vertices.draft.as_ref() else { return; };
    let source = state.polygon_vertices.source.as_ref().expect("drag has a source");
    let Some(mapping) = PolygonMapping::from_world(draft.matrix, source.collider.offset) else { cancel(state); return; };
    let original = vertices(&source.collider).expect("polygon source")[draft.index];
    let next = if cursor == draft.start { Some(original) }
        else { mapping.world_to_author(world_at(state, (cursor + draft.grab_offset).to_array(), draft.viewport).truncate()) };
    let Some(next) = next else { cancel(state); return; };
    let draft = state.polygon_vertices.draft.as_mut().expect("drag remains captured");
    if draft.vertices[draft.index] != next {
        draft.vertices[draft.index] = next;
        draft.error = validate_polygon(&draft.vertices).err();
    }
}

pub(crate) fn press(state: &mut EditorState, app: &mut App, cursor: [f32; 2], viewport: UiRect) -> bool {
    reconcile(state, app);
    if state.polygon_vertices.source.is_none() { return false; }
    let Some(model) = snapshot(state, app, viewport) else { return false; };
    let Some(hit) = model.hit_test(cursor).filter(|_| viewport.contains(cursor[0], cursor[1])) else {
        state.polygon_vertices.focused = false;
        return false;
    };
    state.hovered_gizmo_axis = None;
    let tool = &mut state.polygon_vertices;
    tool.focused = true;
    tool.pending_release = true;
    tool.rejected = None;
    match hit {
        HandleId::Vertex(index) => {
            tool.selected = Some(index);
            let start = Vec2::from_array(cursor);
            let screen = Vec2::from_array(model.screen_vertices[index].expect("hit vertex is visible"));
            let matrix = live_physics_transform_2d(&app.world, model.entity).0;
            tool.draft = Some(Draft { index, vertices: model.vertices, start, grab_offset: screen - start, viewport, matrix, error: model.error });
        }
        HandleId::Midpoint(edge) => {
            let mut points = model.vertices;
            let middle = midpoint(points[edge], points[(edge + 1) % points.len()]);
            points.insert(edge + 1, middle);
            commit(state, app, points, Some(edge + 1), "Insert Polygon Vertex");
        }
    }
    true
}

pub(crate) fn pointer_button(state: &mut EditorState, app: &mut App, tree: &UiTree, cursor: [f32; 2], button: MouseButton, event: ElementState) -> bool {
    reconcile(state, app);
    if event == ElementState::Pressed && state.polygon_vertices.source.is_some() && state.polygon_vertices.draft.is_none()
        && crate::controls_ctx::region_at(tree, cursor[0], cursor[1], &["scene_view"]).is_none() { blur(state); }
    if button != MouseButton::Left { return state.polygon_vertices.draft.is_some(); }
    if event == ElementState::Pressed {
        if state.polygon_vertices.draft.is_some() { return true; }
        state.polygon_vertices.pending_release = false;
        return false;
    }
    if !std::mem::take(&mut state.polygon_vertices.pending_release) { return false; }
    move_draft(state, cursor.into());
    if let Some(draft) = state.polygon_vertices.draft.take() {
        commit(state, app, draft.vertices, Some(draft.index), "Move Polygon Vertex");
    }
    state.polygon_vertices.pointer = state.polygon_vertices.source.as_ref().and_then(|_| scene_pointer(tree, cursor).map(|(_, point)| point));
    true
}

pub(crate) fn delete_selected(state: &mut EditorState, app: &mut App, repeat: bool) -> bool {
    reconcile(state, app);
    let tool = &state.polygon_vertices;
    if !tool.focused || state.focus_panel != FocusPanel::Scene || state.focused_input != FocusedInput::None
        || state.active_modal != ActiveModal::None || state.open_menu != OpenMenu::None { return false; }
    let Some(source) = tool.source.as_ref() else { return false; };
    if repeat || tool.draft.is_some() { return true; }
    let Some(index) = tool.selected else { return true; };
    let mut points = vertices(&source.collider).expect("polygon source").to_vec();
    if points.len() <= MIN_POLYGON_VERTICES { state.status_message = MINIMUM.into(); return true; }
    points.remove(index);
    commit(state, app, points, None, "Delete Polygon Vertex");
    true
}

fn commit(state: &mut EditorState, app: &mut App, points: Vec<[f32; 2]>, selected: Option<usize>, label: &str) {
    let Some(source) = state.polygon_vertices.source.as_ref() else { return; };
    if equal_points(vertices(&source.collider).expect("polygon source"), &points) { return; }
    if let Err(error) = validate_polygon(&points) {
        state.polygon_vertices.rejected = Some(RejectedOutline { vertices: points, error });
        return;
    }
    let entity = source.entity;
    let mut collider = source.collider.clone();
    collider.shape = ColliderShape2D::Polygon { vertices: points };
    let batch = TransactionBatch { label: label.into(), ops: vec![edit_op(entity, EditCollider(Some(collider)))] };
    if state.commit_tx(app, batch).is_some() {
        reconcile(state, app);
        state.polygon_vertices.selected = selected;
    }
}

#[cfg(test)]
mod tests;
