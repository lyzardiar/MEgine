use super::{DEGENERATE, HandleId, PolygonSnapshot, VertexError, edge_read_only, error_text, project, snapshot, topology_pairs};
use crate::{kit, rect_tool_layout::named_stroke_segment, state::EditorState, theme_ext::pk};
use me_app::App;
use me_base::Vec2;
use me_physics::{Collider2D, edge2d::EdgeError, live_physics_transform_2d, polygon2d::{PolygonError, PolygonMapping}};
use me_ui::{Align, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

const TAG_HEIGHT: f32 = 16.0;
const HANDLE: f32 = 8.0;
const HOVER: f32 = 12.0;
const SELECTED: f32 = 14.0;
const CROSS_RADIUS: f32 = 6.0;

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2], replace_outline: bool) {
    let viewport = UiRect { x: 0.0, y: 0.0, width, height };
    let mut paint = Overlay { tree, parent, viewport, tags: Vec::new() };
    let Some(model) = snapshot(state, app, viewport) else { return; };
    if state.is_playing {
        if !replace_outline { paint.read_only_edge(&model); }
        paint.status(0, edge_read_only(state), pk::MUTED);
        paint.labels(&[], [None; 2]);
        return;
    }
    if model.open && model.mapping_degenerate {
        paint.fixed_status(0, "Editing unavailable");
        paint.fixed_status(1, "Degenerate transform · check Transform scale");
        paint.labels(&[], [None; 2]);
        return;
    }
    // Draw non-active MultiPolygon paths dimmed behind the active editable contour.
    for other in &model.other_screen_paths {
        for (&a, &b) in topology_pairs(other, false) {
            if let Some((a, b)) = a.zip(b) {
                paint.line(a.into(), b.into(), pk::MUTED, 1.0, false, "scene_view::polygon_inactive_path");
            }
        }
    }
    let restored_error = model.rejected.as_ref().filter(|_| model.open).map(|rejected| rejected.error);
    let saved_invalid = model.error.is_some() && !model.dragging;
    let crossing = if !replace_outline || model.dragging || restored_error.is_some() || state.polygon_vertices.source.is_some() && (saved_invalid || model.mapping_degenerate) {
        paint.outline(&model.vertices, &model.screen_vertices, model.open, restored_error.or(model.error), saved_invalid || model.mapping_degenerate, false)
    } else { None };
    let rejected_crossing = model.rejected.as_ref().filter(|_| !model.open).and_then(|rejected| {
        let collider = app.world.get::<Collider2D>(model.entity).expect("snapshot requires collider");
        let (matrix, _) = live_physics_transform_2d(&app.world, model.entity);
        let mapping = PolygonMapping::from_world(matrix, collider.offset);
        let points: Vec<_> = rejected.vertices.iter().map(|&p| project(state, viewport, matrix, collider.offset, mapping, p).map(|p| p.to_array())).collect();
        paint.outline(&rejected.vertices, &points, model.open, Some(rejected.error), true, true)
    });
    paint.handles(&model);
    let crossings = [crossing, rejected_crossing];
    for point in crossings.into_iter().flatten() { paint.intersection(point); }
    let mut messages = Vec::new();
    if let Some(rejected) = &model.rejected { messages.push(rejected.message(model.open).into()); }
    if model.mapping_degenerate { messages.push(DEGENERATE.into()); }
    if model.open && let Some(error) = restored_error.or(model.error) { messages.push(format!("! {}", error_text(error))); }
    for (i, message) in messages.iter().enumerate() { paint.fixed_status(i, message); }
    paint.labels(&model.handles, crossings);
}

fn intersection(vertices: &[[f32; 2]], points: &[Option<[f32; 2]>], [i, j]: [usize; 2]) -> Option<Vec2> {
    let next = |edge| (edge + 1) % vertices.len();
    let [a, b, c, d] = [i, next(i), j, next(j)].map(|index| Vec2::from_array(vertices[index]).as_dvec2());
    let ab = b - a;
    let cd = d - c;
    let cross = ab.perp_dot(cd);
    // For collinear backtracking, mark the middle of the shared segment.
    let t = if cross == 0.0 {
        let start = (c - a).dot(ab) / ab.length_squared();
        let end = (d - a).dot(ab) / ab.length_squared();
        (start.min(end).max(0.0) + start.max(end).min(1.0)) * 0.5
    } else { (c - a).perp_dot(cd) / cross };
    // Scene 2D uses an affine projection. Interpolate on the same projected edge we draw.
    let (a, b) = (Vec2::from_array(points[i]?).as_dvec2(), Vec2::from_array(points[next(i)]?).as_dvec2());
    let point = a.lerp(b, t.clamp(0.0, 1.0)).as_vec2();
    point.is_finite().then_some(point)
}

struct Tag { priority: u8, anchor: Vec2, text: String, color: [f32; 4], fixed: bool }

struct Overlay<'a> { tree: &'a mut UiTree, parent: UiNodeId, viewport: UiRect, tags: Vec<Tag> }

impl Overlay<'_> {
    fn line(&mut self, a: Vec2, b: Vec2, color: [f32; 4], width: f32, dashed: bool, name: &str) {
        named_stroke_segment(self.tree, self.parent, self.viewport, [a, b], color, width, dashed, name);
    }

    fn outline(&mut self, vertices: &[[f32; 2]], points: &[Option<[f32; 2]>], open: bool, error: Option<VertexError>, dashed: bool, rejected_only: bool) -> Option<Vec2> {
        let (bad_edges, bad_vertices, whole) = match error {
            Some(VertexError::Polygon(PolygonError::ShortEdge { edge }) | VertexError::Edge(EdgeError::ShortSegment(edge))) => ([Some(edge), None], [None; 2], false),
            Some(VertexError::Polygon(PolygonError::IntersectingEdges { edges })) => (edges.map(Some), [None; 2], false),
            Some(VertexError::Edge(EdgeError::AdjacentOverlap(a, b) | EdgeError::NonAdjacentIntersection(a, b))) => ([Some(a), Some(b)], [None; 2], false),
            Some(VertexError::Polygon(PolygonError::NonFiniteVertex { vertex }) | VertexError::Edge(EdgeError::NonFinite(vertex))) => ([None; 2], [Some(vertex), None], false),
            Some(VertexError::Polygon(PolygonError::DuplicateVertices { vertices })) => ([None; 2], vertices.map(Some), false),
            Some(VertexError::Edge(EdgeError::DuplicatePoint(a, b))) => ([None; 2], [Some(a), Some(b)], false),
            Some(_) => ([None; 2], [None; 2], true),
            None => ([None; 2], [None; 2], false),
        };
        for (i, (&a, &b)) in topology_pairs(points, open).enumerate() {
            let marked = bad_edges.contains(&Some(i));
            let Some((a, b)) = a.zip(b).map(|(a, b)| (Vec2::from_array(a), Vec2::from_array(b))) else { continue; };
            if !rejected_only || marked || whole {
                let (color, width, name) = if marked || whole { (pk::ERR, 2.0, "scene_view::polygon_error_edge") }
                    else { (pk::TEXT, 1.0, "scene_view::polygon_outline") };
                self.line(a, b, color, width, dashed || marked || whole, name);
            }
            if marked { self.tag(0, a.midpoint(b), if open { format!("! E{i}") } else { format!("E{i}") }, pk::ERR, false); }
        }
        for i in bad_vertices.into_iter().flatten() {
            if let Some(p) = points.get(i).copied().flatten().map(Vec2::from_array) {
                let p = p - Vec2::splat(7.0);
                for d in [Vec2::new(2.5, 2.5), Vec2::new(2.5, -2.5)] {
                    self.line(p - d, p + d, pk::ERR, 1.5, false, "scene_view::polygon_error_vertex");
                }
                self.tag(0, p, format!("V{i}"), pk::ERR, false);
            }
        }
        if open { return None; }
        let [Some(a), Some(b)] = bad_edges else { return None; };
        intersection(vertices, points, [a, b]).filter(|p| self.viewport.contains(p.x, p.y))
    }

    fn intersection(&mut self, point: Vec2) {
        for (color, width, name) in [(pk::SIDE, 5.0, "scene_view::polygon_intersection_backdrop"), (pk::ERR, 2.0, "scene_view::polygon_error_intersection")] {
            for d in [Vec2::splat(CROSS_RADIUS), Vec2::new(CROSS_RADIUS, -CROSS_RADIUS)] {
                self.line(point - d, point + d, color, width, false, name);
            }
        }
    }

    fn handles(&mut self, model: &PolygonSnapshot) {
        for handle in &model.handles {
            let point = Vec2::from_array(handle.screen);
            let hovered = model.hovered == Some(handle.id);
            match handle.id {
                HandleId::Vertex(i) => {
                    let selected = model.selected == Some(i);
                    if model.open {
                        self.edge_vertex(point, i, model.vertices.len(), if selected { pk::WHITE } else { pk::TEXT }, selected);
                        if selected {
                            self.marker(point, SELECTED, SELECTED * 0.5, pk::WHITE, 1.0, "scene_view::polygon_edge_selection");
                        } else if hovered {
                            for corner in [Vec2::ONE, -Vec2::ONE, Vec2::new(-1., 1.), Vec2::new(1., -1.)] {
                                let start = point + corner * 7.0;
                                for d in [Vec2::new(corner.x, 0.), Vec2::new(0., corner.y)] {
                                    self.line(start, start - d * 3.0, pk::WHITE, 1.0, false, "scene_view::polygon_edge_hover");
                                }
                            }
                        }
                        continue;
                    }
                    self.square(point, HANDLE, pk::TEXT, 0.0, "scene_view::polygon_vertex");
                    if hovered { self.square(point, HOVER, pk::WHITE, 1.0, "scene_view::polygon_hover_ring"); }
                    if selected {
                        self.square(point, SELECTED, pk::WHITE, 1.0, "scene_view::polygon_selection_ring");
                        self.square(point, 10.0, pk::WHITE, 1.0, "scene_view::polygon_selection_inner");
                    }
                    if hovered || selected { self.tag(if selected { 1 } else { 2 }, point, format!("Vertex {i}"), pk::WHITE, false); }
                }
                HandleId::Midpoint(i) => {
                    if model.open {
                        let color = if hovered { pk::WHITE } else { pk::TEXT };
                        self.diamond(point, 10.0, color, "scene_view::polygon_edge_insert_diamond");
                        for d in [Vec2::X * 2.0, Vec2::Y * 2.0] {
                            self.line(point - d, point + d, color, 1.0, false, "scene_view::polygon_edge_insert_plus");
                        }
                        if hovered { self.tag(2, point, format!("Insert after #{i}"), color, false); }
                        continue;
                    }
                    self.diamond(point, HANDLE, pk::TEXT, "scene_view::polygon_midpoint");
                    if hovered {
                        self.diamond(point, HOVER, pk::WHITE, "scene_view::polygon_hover_ring");
                        self.tag(2, point, format!("Insert on edge {i}"), pk::WHITE, false);
                    }
                }
            }
        }
        for (i, point) in model.screen_vertices.iter().enumerate() {
            if let Some(p) = point.map(Vec2::from_array).filter(|p| self.viewport.contains(p.x, p.y)) {
                let priority = if model.selected == Some(i) { 1 } else if model.open && (i == 0 || i + 1 == model.vertices.len()) { 2 } else { 3 };
                self.tag(priority, p, if model.open { format!("#{i}") } else { format!("V{i}") }, pk::TEXT, false);
            }
        }
    }

    fn square(&mut self, point: Vec2, size: f32, color: [f32; 4], border: f32, name: &str) {
        self.marker(point, size, 0.0, color, border, name);
    }

    fn marker(&mut self, point: Vec2, size: f32, radius: f32, color: [f32; 4], border: f32, name: &str) {
        let id = self.tree.spawn(name, WidgetKind::Panel, UiStyle {
            absolute_pos: Some((point - size * 0.5).to_array()), width: Some(size), height: Some(size), overlay: true,
            hit_test_transparent: true, corner_radius: radius, fill_color: if border == 0.0 { color } else { [0.0; 4] },
            border_color: color, border_width: border, ..Default::default()
        });
        self.tree.add_child(self.parent, id);
    }

    fn diamond(&mut self, point: Vec2, size: f32, color: [f32; 4], name: &str) {
        let radius = size * 0.5;
        let points = [point - Vec2::Y * radius, point + Vec2::X * radius, point + Vec2::Y * radius, point - Vec2::X * radius];
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) { self.line(a, b, color, 1.0, false, name); }
    }

    fn edge_vertex(&mut self, point: Vec2, index: usize, count: usize, color: [f32; 4], selected: bool) {
        if index == 0 {
            let points = [point - Vec2::Y * 5.0, point + Vec2::new(5.0, 4.0), point + Vec2::new(-5.0, 4.0)];
            let name = "scene_view::polygon_edge_first_triangle";
            for (&a, &b) in topology_pairs(&points, false) { self.line(a, b, color, 1.25, false, name); }
            if selected {
                for y in -4..4 {
                    let radius = (y + 5) as f32 * 5.0 / 9.0;
                    let center = point + Vec2::Y * y as f32;
                    self.line(center - Vec2::X * radius, center + Vec2::X * radius, color, 1.0, false, name);
                }
            }
        } else {
            let (radius, name) = if index + 1 == count { (0.0, "scene_view::polygon_edge_last_square") } else { (5.0, "scene_view::polygon_edge_middle_circle") };
            self.marker(point, 10.0, radius, color, if selected { 0.0 } else { 1.25 }, name);
        }
    }

    fn read_only_edge(&mut self, model: &PolygonSnapshot) {
        if model.mapping_degenerate { return; }
        for (&a, &b) in topology_pairs(&model.screen_vertices, true) {
            if let Some((a, b)) = a.zip(b) {
                self.line(a.into(), b.into(), pk::MUTED, 1.0, false, "scene_view::polygon_edge_read_only");
            }
        }
        if let Some(last) = model.screen_vertices.len().checked_sub(1) {
            for i in [0, last].into_iter().take(model.screen_vertices.len()) {
                if let Some(point) = model.screen_vertices[i].map(Vec2::from_array).filter(|p| self.viewport.contains(p.x, p.y)) {
                    self.edge_vertex(point, i, model.screen_vertices.len(), pk::MUTED, false);
                }
            }
        }
    }

    fn fixed_status(&mut self, line: usize, text: &str) {
        self.status(line, text, pk::WARN);
    }

    fn status(&mut self, line: usize, text: &str, color: [f32; 4]) {
        self.tag(0, Vec2::new(8.0, (self.viewport.height - 22.0 - line as f32 * 20.0).max(0.0)), text.into(), color, true);
    }

    fn tag(&mut self, priority: u8, anchor: Vec2, text: String, color: [f32; 4], fixed: bool) {
        if fixed || self.viewport.contains(anchor.x, anchor.y) { self.tags.push(Tag { priority, anchor, text, color, fixed }); }
    }

    fn labels(&mut self, handles: &[super::HandleSnapshot], crossings: [Option<Vec2>; 2]) {
        // Place error indices first, then selection, hover, and ordinary vertex labels.
        self.tags.sort_by_key(|tag| (tag.priority, !tag.fixed));
        let mut occupied: Vec<_> = handles.iter().map(|handle| {
            let [x, y] = handle.screen;
            UiRect { x: x - SELECTED * 0.5, y: y - SELECTED * 0.5, width: SELECTED, height: SELECTED }
        }).collect();
        occupied.extend(crossings.into_iter().flatten().map(|point| {
            let r = CROSS_RADIUS + 3.0;
            UiRect { x: point.x - r, y: point.y - r, width: 2.0 * r, height: 2.0 * r }
        }));
        for Tag { anchor, text, color, fixed, .. } in self.tags.drain(..) {
            let width = (kit::measure(&text, 10.0, FontKind::Mono) + 8.0).min(self.viewport.width);
            let height = TAG_HEIGHT.min(self.viewport.height);
            let max = Vec2::new(self.viewport.width - width, self.viewport.height - height);
            let candidates = [Vec2::new(9.0, -22.0), Vec2::new(-width - 9.0, -22.0), Vec2::new(9.0, 9.0),
                Vec2::new(-width - 9.0, 9.0), Vec2::new(9.0, -43.0), Vec2::new(-width - 9.0, 28.0)];
            let positions = if fixed { [Vec2::ZERO; 6] } else { candidates };
            let slot = positions.into_iter().map(|delta| {
                let p = (anchor + delta).clamp(Vec2::ZERO, max);
                UiRect { x: p.x, y: p.y, width, height }
            }).find(|rect| fixed || occupied.iter().all(|old| {
                rect.x >= old.x + old.width || old.x >= rect.x + rect.width || rect.y >= old.y + old.height || old.y >= rect.y + rect.height
            }));
            let Some(rect) = slot else { continue; };
            occupied.push(rect);
            let tag = self.tree.spawn("scene_view::polygon_tag", WidgetKind::Panel, UiStyle {
                absolute_pos: Some([rect.x, rect.y]), width: Some(rect.width), height: Some(rect.height), overlay: true,
                hit_test_transparent: true, corner_radius: 0.0, align_items: Some(Align::Center), justify: Some(Align::Center),
                fill_color: pk::SIDE, ..Default::default()
            });
            let label = kit::text(self.tree, "scene_view::polygon_label", &text, 10.0, color, FontKind::Mono, Some((width - 6.0).max(1.0)));
            if let Some(node) = self.tree.get_mut(label) { node.style.hit_test_transparent = true; }
            self.tree.add_child(tag, label);
            self.tree.add_child(self.parent, tag);
        }
    }
}
