//! Scene 2D vertex authoring. Pointer previews live outside the scene document.

use crate::{canvas_ops::edit_op, rect_tool::{screen_at, world_at}, state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_base::{Mat4, Vec2};
use me_ecs::{DetectChanges, Entity};
use me_physics::{BodyKind, Collider2D, ColliderShape2D, RigidBody2D, live_physics_transform_2d, edge2d::{EdgeError, map_edge, validate_edge}, polygon2d::{MAX_MULTIPOLYGON_PATHS, MAX_POLYGON_VERTICES, MIN_POLYGON_VERTICES, PolygonError, PolygonMapping, validate_multi_polygon, validate_polygon}};
use me_scene::{TransactionBatch, transaction::CanvasComponentEdit::Collider2D as EditCollider};
use me_ui::{UiRect, UiTree};
use winit::event::{ElementState, MouseButton};

mod overlay;
pub(crate) use overlay::draw;

const HIT_RADIUS: f32 = 8.0;
const RESTORED: &str = "Edit rejected · outline restored";
const EDGE_RESTORED: &str = "Move reverted";
const DEGENERATE: &str = "! Degenerate transform · vertex drag unavailable";
const MINIMUM: &str = "Minimum 3 vertices";
const MAXIMUM: &str = "Maximum 64 vertices";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum VertexError { Polygon(PolygonError), Edge(EdgeError) }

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
    pub error: VertexError,
    action: &'static str,
}

impl RejectedOutline {
    fn message(&self, open: bool) -> &'static str { if open && self.action == "Move" { EDGE_RESTORED } else { RESTORED } }
}

#[derive(Clone, Debug)]
pub(crate) struct PolygonSnapshot {
    pub entity: Entity,
    pub open: bool,
    pub active_path: usize,
    pub vertices: Vec<[f32; 2]>,
    pub screen_vertices: Vec<Option<[f32; 2]>>,
    pub other_screen_paths: Vec<Vec<Option<[f32; 2]>>>,
    pub handles: Vec<HandleSnapshot>,
    pub hovered: Option<HandleId>,
    pub selected: Option<usize>,
    pub dragging: bool,
    pub error: Option<VertexError>,
    pub rejected: Option<RejectedOutline>,
    pub mapping_degenerate: bool,
}

impl PolygonSnapshot {
    pub(crate) fn hit_test(&self, cursor: [f32; 2]) -> Option<HandleId> { pick_handle(&self.handles, cursor.into()) }
}

#[derive(Clone, Debug)]
pub(crate) struct InspectorStatus {
    pub vertex_count: usize,
    pub active_path: usize,
    pub path_count: usize,
    pub can_delete_vertex: bool,
    pub can_add_path: bool,
    pub can_remove_path: bool,
    pub can_toggle: bool,
    pub active: bool,
    #[cfg(any(test, feature = "qa-harness"))]
    pub selected: Option<usize>,
    #[cfg(any(test, feature = "qa-harness"))]
    pub error: Option<VertexError>,
    #[cfg(test)]
    pub locked: Option<&'static str>,
    pub messages: Vec<String>,
}

#[derive(Default)]
pub(crate) struct PolygonVertexTool {
    source: Option<Source>,
    active_path: usize,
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
    path: usize,
    index: usize,
    vertices: Vec<[f32; 2]>,
    start: Vec2,
    grab_offset: Vec2,
    viewport: UiRect,
    matrix: Mat4,
    error: Option<VertexError>,
}

fn path_slices(collider: &Collider2D) -> Option<Vec<&[[f32; 2]]>> {
    match &collider.shape {
        ColliderShape2D::Polygon { vertices } | ColliderShape2D::Edge { vertices } => Some(vec![vertices.as_slice()]),
        ColliderShape2D::MultiPolygon { paths } if !paths.is_empty() => Some(paths.iter().map(Vec::as_slice).collect()),
        _ => None,
    }
}

fn active_slice(collider: &Collider2D, path_idx: usize) -> Option<&[[f32; 2]]> {
    let paths = path_slices(collider)?;
    let clamped = path_idx.min(paths.len().saturating_sub(1));
    paths.get(clamped).copied()
}

fn is_open(collider: &Collider2D) -> bool { matches!(collider.shape, ColliderShape2D::Edge { .. }) }

fn minimum(open: bool) -> usize { if open { 2 } else { MIN_POLYGON_VERTICES } }

fn minimum_text(open: bool) -> &'static str { if open { "Minimum 2 vertices" } else { MINIMUM } }

fn validate(open: bool, points: &[[f32; 2]]) -> Result<(), VertexError> {
    if open { validate_edge(points).map_err(VertexError::Edge) }
    else { validate_polygon(points).map(|_| ()).map_err(VertexError::Polygon) }
}

pub(crate) fn topology_pairs<T>(points: &[T], open: bool) -> impl Iterator<Item = (&T, &T)> {
    points.iter().zip(points.iter().cycle().skip(1)).take(points.len().saturating_sub(usize::from(open)))
}

fn component(app: &App, entity: Entity) -> Option<(&Collider2D, u32)> {
    let value = app.world.get_entity(entity).ok()?.get_ref::<Collider2D>()?;
    path_slices(&value)?;
    let changed = value.last_changed().get();
    Some((value.into_inner(), changed))
}

fn equal_points(a: &[[f32; 2]], b: &[[f32; 2]]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits))
}

fn equal_paths(a: &[&[[f32; 2]]], b: &[&[[f32; 2]]]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(pa, pb)| equal_points(pa, pb))
}

impl Source {
    fn matches(&self, component: (&Collider2D, u32)) -> bool {
        let (b, changed) = component;
        let a = &self.collider;
        self.changed == changed && is_open(a) == is_open(b) && a.enabled == b.enabled && a.is_sensor == b.is_sensor && a.collision_mask == b.collision_mask
            && a.offset.map(f32::to_bits) == b.offset.map(f32::to_bits) && a.friction.to_bits() == b.friction.to_bits()
            && a.restitution.to_bits() == b.restitution.to_bits() && a.density.to_bits() == b.density.to_bits()
            && path_slices(a).zip(path_slices(b)).is_some_and(|(pa, pb)| equal_paths(&pa, &pb))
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

pub(crate) fn select_path(state: &mut EditorState, app: &App, entity: Entity, delta: isize) -> bool {
    let Some((collider, _)) = component(app, entity) else { return false; };
    let Some(paths) = path_slices(collider) else { return false; };
    let count = paths.len();
    if count <= 1 { return false; }
    let current = state.polygon_vertices.active_path.min(count - 1);
    let next = (current as isize + delta).rem_euclid(count as isize) as usize;
    state.polygon_vertices.active_path = next;
    state.polygon_vertices.selected = None;
    state.polygon_vertices.rejected = None;
    cancel(state);
    true
}

pub(crate) fn add_path(state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if state.is_playing || state.is_paused || state.locked_entities.contains(&entity.to_bits()) { return false; }
    let Some(existing) = app.world.get::<Collider2D>(entity).cloned() else { return false; };
    if is_open(&existing) { return false; }
    let Some(slices) = path_slices(&existing) else { return false; };
    if slices.len() >= MAX_MULTIPOLYGON_PATHS {
        state.status_message = format!("Maximum {MAX_MULTIPOLYGON_PATHS} polygon paths reached");
        return false;
    }
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for path in &slices {
        for &[x, y] in *path {
            if x.is_finite() { max_x = max_x.max(x); }
            if y.is_finite() { min_y = min_y.min(y); max_y = max_y.max(y); }
        }
    }
    let start_x = if max_x.is_finite() { max_x + 0.5 } else { 0.0 };
    let mid_y = if min_y.is_finite() && max_y.is_finite() { (min_y + max_y) * 0.5 } else { 0.0 };
    let new_square = vec![
        [start_x, mid_y - 0.5],
        [start_x + 1.0, mid_y - 0.5],
        [start_x + 1.0, mid_y + 0.5],
        [start_x, mid_y + 0.5],
    ];
    let mut paths: Vec<Vec<[f32; 2]>> = slices.into_iter().map(|s| s.to_vec()).collect();
    paths.push(new_square);
    if let Err(err) = validate_multi_polygon(&paths) {
        state.status_message = format!("Cannot add path: {}", err.code());
        return false;
    }
    let new_index = paths.len() - 1;
    let mut collider = existing;
    collider.shape = ColliderShape2D::from_polygon_paths(paths);
    let batch = TransactionBatch { label: "Add Polygon Path".into(), ops: vec![edit_op(entity, EditCollider(Some(collider)))] };
    if state.commit_tx(app, batch).is_some() {
        reconcile(state, app);
        state.polygon_vertices.active_path = new_index;
        state.polygon_vertices.selected = None;
        return true;
    }
    false
}

pub(crate) fn remove_path(state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if state.is_playing || state.is_paused || state.locked_entities.contains(&entity.to_bits()) { return false; }
    let Some(existing) = app.world.get::<Collider2D>(entity).cloned() else { return false; };
    if is_open(&existing) { return false; }
    let Some(slices) = path_slices(&existing) else { return false; };
    if slices.len() <= 1 {
        state.status_message = "Cannot remove the only polygon path".into();
        return false;
    }
    let remove_idx = state.polygon_vertices.active_path.min(slices.len() - 1);
    let mut paths: Vec<Vec<[f32; 2]>> = slices.into_iter().map(|s| s.to_vec()).collect();
    paths.remove(remove_idx);
    if let Err(err) = validate_multi_polygon(&paths) {
        state.status_message = format!("Cannot remove path: {}", err.code());
        return false;
    }
    let next_active = remove_idx.min(paths.len() - 1);
    let mut collider = existing;
    collider.shape = ColliderShape2D::from_polygon_paths(paths);
    let batch = TransactionBatch { label: "Remove Polygon Path".into(), ops: vec![edit_op(entity, EditCollider(Some(collider)))] };
    if state.commit_tx(app, batch).is_some() {
        reconcile(state, app);
        state.polygon_vertices.active_path = next_active;
        state.polygon_vertices.selected = None;
        return true;
    }
    false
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
    let active_path = state.polygon_vertices.active_path;
    state.polygon_vertices = PolygonVertexTool { pending_release, active_path, ..Default::default() };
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
    let count = path_slices(current.0).map_or(1, |p| p.len());
    if state.polygon_vertices.active_path >= count {
        state.polygon_vertices.active_path = count.saturating_sub(1);
    }
    if !source.matches(current) {
        cancel(state);
        state.polygon_vertices.selected = None;
        state.polygon_vertices.rejected = None;
        state.polygon_vertices.source = Some(Source { entity, collider: current.0.clone(), changed: current.1 });
    } else if state.polygon_vertices.draft.as_ref().is_some_and(|draft| draft.matrix != live_physics_transform_2d(&app.world, entity).0) {
        cancel(state);
    }
}

/// Current authoring status for a Polygon / MultiPolygon / Edge row, including retained rejection feedback.
pub(crate) fn inspector_status(state: &EditorState, app: &App, entity: Entity) -> Option<InspectorStatus> {
    let current = component(app, entity)?;
    let paths = path_slices(current.0)?;
    let path_count = paths.len();
    let tool = &state.polygon_vertices;
    let active_path = tool.active_path.min(path_count.saturating_sub(1));
    let authored = paths[active_path];
    let can_toggle = eligible(state, app, entity);
    let active = can_toggle && tool.source.as_ref().is_some_and(|source| source.entity == entity);
    let same_source = active && tool.source.as_ref().is_some_and(|source| source.matches(current));
    let (matrix, _) = live_physics_transform_2d(&app.world, entity);
    let mapping = PolygonMapping::from_world(matrix, current.0.offset);
    let open = is_open(current.0);
    let shape = if open { "edge" } else { "polygon" };
    let mut other_invalid: Vec<(usize, PolygonError)> = Vec::new();
    let (active_error, saved_error, effective_invalid) = if open {
        let saved = validate_edge(authored);
        let ineffective = saved.is_ok() && mapping.is_some_and(|mapping| map_edge(authored, mapping).is_err());
        let err = saved.err().map(VertexError::Edge);
        (err, err, ineffective)
    } else {
        let saved = validate_polygon(authored);
        let mut ineffective = saved.as_ref().is_ok_and(|polygon| mapping.is_some_and(|mapping| mapping.solver_polygon(polygon).is_err()));
        let active_err = saved.err().map(VertexError::Polygon);
        for (k, path) in paths.iter().enumerate() {
            if k == active_path { continue; }
            match validate_polygon(path) {
                Ok(polygon) => {
                    if mapping.is_some_and(|mapping| mapping.solver_polygon(&polygon).is_err()) {
                        ineffective = true;
                    }
                }
                Err(err) => other_invalid.push((k, err)),
            }
        }
        let combined = active_err.or_else(|| other_invalid.first().map(|(_, err)| VertexError::Polygon(*err)));
        (active_err, combined, ineffective)
    };
    let draft = tool.draft.as_ref().filter(|draft| same_source && draft.path == active_path && draft.matrix == matrix);
    let rejected = tool.rejected.as_ref().filter(|_| same_source);
    let error = draft.map(|draft| draft.error).unwrap_or_else(|| rejected.map(|outline| outline.error).or(saved_error));
    let locked = state.is_playing.then_some(if open { edge_read_only(state) } else if state.is_paused { "Locked · Paused" } else { "Locked · Play" });
    let selected = tool.selected.filter(|_| same_source);
    let mut messages = Vec::new();
    if let Some(locked) = locked { messages.push(locked.into()); }
    if saved_error.is_some() { messages.push(format!("! Invalid {shape} · collider inactive")); }
    if open && app.world.get::<RigidBody2D>(entity).is_some_and(|body| body.enabled && body.kind == BodyKind::Dynamic) {
        messages.push("! Edge requires a static or position kinematic body · collider inactive".into());
    }
    if let Some(error) = error
        && (other_invalid.is_empty() || active_error.is_some() || draft.is_some() || rejected.is_some())
    {
        messages.push(format!("! {}", error_text(error)));
    }
    for (k, err) in &other_invalid {
        messages.push(format!("! Path #{k} is invalid: {}", error_text(VertexError::Polygon(*err))));
    }
    if let Some(VertexError::Edge(error)) = error {
        messages.push(match error {
            EdgeError::PointCount(_) => "Keep 2 to 64 vertices".into(),
            EdgeError::NonFinite(i) => format!("Move #{i} to a finite position"),
            EdgeError::ShortSegment(i) => format!("Move #{i} or #{} apart", i + 1),
            EdgeError::DuplicatePoint(a, b) => format!("Move #{a} or #{b} apart"),
            EdgeError::AdjacentOverlap(..) => "Move the shared vertex to remove the overlap".into(),
            EdgeError::NonAdjacentIntersection(..) => "Move an endpoint of either segment to separate them".into(),
        });
    }
    if let Some(saved_error) = saved_error.filter(|saved| Some(*saved) != error) { messages.push(format!("Author outline · {}", error_text(saved_error))); }
    if mapping.is_none() {
        messages.push(DEGENERATE.into());
        if open { messages.push("Check Transform scale".into()); }
    }
    else if effective_invalid { messages.push(format!("! Effective {shape} is degenerate · collider inactive")); }
    if let Some(rejected) = rejected { messages.push(rejected.message(open).into()); }
    if let Some(index) = selected { messages.push(format!("Vertex {index}")); }
    if authored.len() == minimum(open) { messages.push(minimum_text(open).into()); }
    if authored.len() == MAX_POLYGON_VERTICES { messages.push(MAXIMUM.into()); }
    let writable = !state.is_playing && !state.is_paused && !state.locked_entities.contains(&entity.to_bits());
    let can_delete_vertex = writable && selected.is_some() && authored.len() > minimum(open);
    let can_add_path = writable && !open && path_count < MAX_MULTIPOLYGON_PATHS;
    let can_remove_path = writable && !open && path_count > 1;
    Some(InspectorStatus {
        vertex_count: authored.len(),
        active_path,
        path_count,
        can_delete_vertex,
        can_add_path,
        can_remove_path,
        can_toggle,
        active,
        #[cfg(any(test, feature = "qa-harness"))]
        selected,
        #[cfg(any(test, feature = "qa-harness"))]
        error,
        #[cfg(test)]
        locked,
        messages,
    })
}

pub(crate) fn error_text(error: VertexError) -> String {
    let error = match error {
        VertexError::Polygon(error) => error,
        VertexError::Edge(EdgeError::ShortSegment(i)) => return format!("Segment #{i} is too short"),
        VertexError::Edge(error) => return error.to_string(),
    };
    match error {
        PolygonError::VertexCount { count } => format!("{count} vertices · expected 3 to 64"),
        PolygonError::NonFiniteVertex { vertex } => format!("Vertex {vertex} · non-finite coordinate"),
        PolygonError::ShortEdge { edge } => format!("Edge {edge} is too short"),
        PolygonError::DuplicateVertices { vertices: [a, b] } => format!("Vertices {a} and {b} overlap"),
        PolygonError::IntersectingEdges { edges: [a, b] } => format!("Edges {a} and {b} intersect"),
        PolygonError::AreaTooSmall => "Polygon area is too small".into(),
        PolygonError::DecompositionFailed => "Polygon decomposition failed".into(),
        PolygonError::PathCount { count } => format!("{count} paths · expected 1 to {MAX_MULTIPOLYGON_PATHS}"),
    }
}

fn edge_read_only(state: &EditorState) -> &'static str {
    if state.is_paused { "Paused · Read only" } else { "Play · Read only" }
}

pub(crate) fn shows_author_outline(state: &EditorState, entity: Entity, open: bool) -> bool {
    state.scene_is_2d && (!state.is_playing || open) && state.selected == Some(entity) && !state.hidden_entities.contains(&entity.to_bits())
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
    let current = component(app, entity)?;
    let paths = path_slices(current.0)?;
    let path_count = paths.len();
    let open = is_open(current.0);
    if !shows_author_outline(state, entity, open) || viewport.width <= 0.0 || viewport.height <= 0.0 { return None; }
    let (matrix, enabled) = live_physics_transform_2d(&app.world, entity);
    if !enabled { return None; }
    let mapping = PolygonMapping::from_world(matrix, current.0.offset);
    let tool = &state.polygon_vertices;
    let active_path = tool.active_path.min(path_count.saturating_sub(1));
    let active = is_editing(state, app, entity);
    let same_source = active && tool.source.as_ref().is_some_and(|source| source.matches(current));
    let draft = tool.draft.as_ref().filter(|draft| same_source && draft.path == active_path && draft.matrix == matrix);
    let points = draft.map_or(paths[active_path], |draft| draft.vertices.as_slice());
    let at = |point| project(state, viewport, matrix, current.0.offset, mapping, point);
    let screen_vertices: Vec<_> = points.iter().map(|&p| at(p).map(|p| p.to_array())).collect();
    let other_screen_paths = paths.iter().enumerate()
        .filter(|&(i, _)| i != active_path)
        .map(|(_, path)| path.iter().map(|&p| at(p).map(|p| p.to_array())).collect())
        .collect();
    let mut handles = Vec::new();
    if active && mapping.is_some() {
        handles.extend(screen_vertices.iter().enumerate().filter_map(|(i, p)| Some(HandleSnapshot { id: HandleId::Vertex(i), screen: (*p)? })));
        if points.len() < MAX_POLYGON_VERTICES && points.len() >= 2 && draft.is_none() {
            handles.extend(topology_pairs(points, open).enumerate().filter_map(|(i, (&a, &b))|
                Some(HandleSnapshot { id: HandleId::Midpoint(i), screen: at(midpoint(a, b))?.to_array() })));
        }
        handles.retain(|handle| viewport.contains(handle.screen[0], handle.screen[1]));
    }
    let hovered = tool.pointer.filter(|_| active && draft.is_none()).and_then(|p| pick_handle(&handles, p + Vec2::new(viewport.x, viewport.y)));
    let error = draft.map(|draft| draft.error).unwrap_or_else(|| validate(open, points).err());
    Some(PolygonSnapshot {
        entity,
        open,
        active_path,
        vertices: points.to_vec(),
        screen_vertices,
        other_screen_paths,
        handles,
        hovered,
        selected: tool.selected.filter(|_| same_source),
        dragging: draft.is_some(),
        error,
        rejected: tool.rejected.clone().filter(|_| same_source),
        mapping_degenerate: mapping.is_none(),
    })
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
    let original = active_slice(&source.collider, draft.path).expect("vertex tool source")[draft.index];
    let open = is_open(&source.collider);
    let next = if cursor == draft.start { Some(original) }
        else { mapping.world_to_author(world_at(state, (cursor + draft.grab_offset).to_array(), draft.viewport).truncate()) };
    let Some(next) = next else { cancel(state); return; };
    let draft = state.polygon_vertices.draft.as_mut().expect("drag remains captured");
    if draft.vertices[draft.index] != next {
        draft.vertices[draft.index] = next;
        draft.error = validate(open, &draft.vertices).err();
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
            tool.draft = Some(Draft { path: model.active_path, index, vertices: model.vertices, start, grab_offset: screen - start, viewport, matrix, error: model.error });
        }
        HandleId::Midpoint(edge) => {
            let mut points = model.vertices;
            let middle = midpoint(points[edge], points[(edge + 1) % points.len()]);
            points.insert(edge + 1, middle);
            commit(state, app, model.active_path, points, Some(edge + 1), "Insert");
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
        commit(state, app, draft.path, draft.vertices, Some(draft.index), "Move");
    }
    state.polygon_vertices.pointer = state.polygon_vertices.source.as_ref().and_then(|_| scene_pointer(tree, cursor).map(|(_, point)| point));
    true
}

pub(crate) fn delete_selected_vertex(state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    reconcile(state, app);
    if state.is_playing || state.is_paused || state.locked_entities.contains(&entity.to_bits()) { return false; }
    let Some(source) = state.polygon_vertices.source.as_ref().filter(|s| s.entity == entity) else { return false; };
    let Some(index) = state.polygon_vertices.selected else { return false; };
    let Some(slices) = path_slices(&source.collider) else { return false; };
    let path_idx = state.polygon_vertices.active_path.min(slices.len() - 1);
    let mut points = slices[path_idx].to_vec();
    let open = is_open(&source.collider);
    if open && PolygonMapping::from_world(live_physics_transform_2d(&app.world, source.entity).0, source.collider.offset).is_none() {
        state.status_message = DEGENERATE.into();
        return false;
    }
    if points.len() <= minimum(open) {
        state.status_message = minimum_text(open).into();
        return false;
    }
    if index >= points.len() { return false; }
    points.remove(index);
    commit(state, app, path_idx, points, None, "Delete");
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
    let path_idx = tool.active_path;
    let Some(mut points) = active_slice(&source.collider, path_idx).map(|s| s.to_vec()) else { return true; };
    let open = is_open(&source.collider);
    if open && PolygonMapping::from_world(live_physics_transform_2d(&app.world, source.entity).0, source.collider.offset).is_none() {
        state.status_message = DEGENERATE.into();
        return true;
    }
    if points.len() <= minimum(open) { state.status_message = minimum_text(open).into(); return true; }
    if index >= points.len() { return true; }
    points.remove(index);
    commit(state, app, path_idx, points, None, "Delete");
    true
}

fn commit(state: &mut EditorState, app: &mut App, path_idx: usize, points: Vec<[f32; 2]>, selected: Option<usize>, action: &'static str) {
    let Some(source) = state.polygon_vertices.source.as_ref() else { return; };
    let open = is_open(&source.collider);
    let Some(slices) = path_slices(&source.collider) else { return; };
    let clamped = path_idx.min(slices.len() - 1);
    if equal_points(slices[clamped], &points) { return; }
    if let Err(error) = validate(open, &points) {
        state.polygon_vertices.rejected = Some(RejectedOutline { vertices: points, error, action });
        return;
    }
    let entity = source.entity;
    let mut collider = source.collider.clone();
    collider.shape = if open {
        ColliderShape2D::Edge { vertices: points }
    } else {
        let mut all_paths: Vec<Vec<[f32; 2]>> = slices.into_iter().map(|s| s.to_vec()).collect();
        all_paths[clamped] = points;
        ColliderShape2D::from_polygon_paths(all_paths)
    };
    let shape = if open { "Edge" } else { "Polygon" };
    let batch = TransactionBatch { label: format!("{action} {shape} Vertex"), ops: vec![edit_op(entity, EditCollider(Some(collider)))] };
    if state.commit_tx(app, batch).is_some() {
        reconcile(state, app);
        state.polygon_vertices.active_path = clamped;
        state.polygon_vertices.selected = selected;
    }
}

#[cfg(test)]
mod tests;
