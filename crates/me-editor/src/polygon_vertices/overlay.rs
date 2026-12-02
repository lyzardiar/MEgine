use super::{DEGENERATE, HandleId, PolygonSnapshot, RESTORED, project, snapshot};
use crate::{kit, rect_tool_layout::named_stroke_segment, state::EditorState, theme_ext::pk};
use me_app::App;
use me_base::Vec2;
use me_physics::{Collider2D, live_physics_transform_2d, polygon2d::{PolygonError, PolygonMapping}};
use me_ui::{Align, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

const TAG_HEIGHT: f32 = 16.0;
const HANDLE: f32 = 8.0;
const HOVER: f32 = 12.0;
const SELECTED: f32 = 14.0;

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2]) {
    let viewport = UiRect { x: 0.0, y: 0.0, width, height };
    let Some(model) = snapshot(state, app, viewport) else { return; };
    let mut paint = Overlay { tree, parent, viewport, tags: Vec::new() };
    let saved_invalid = model.error.is_some() && !model.dragging;
    paint.outline(&model.screen_vertices, model.error, saved_invalid || model.mapping_degenerate, false);
    if let Some(rejected) = &model.rejected {
        let collider = app.world.get::<Collider2D>(model.entity).expect("snapshot requires collider");
        let (matrix, _) = live_physics_transform_2d(&app.world, model.entity);
        let mapping = PolygonMapping::from_world(matrix, collider.offset);
        let points: Vec<_> = rejected.vertices.iter().map(|&p| project(state, viewport, matrix, collider.offset, mapping, p).map(|p| p.to_array())).collect();
        paint.outline(&points, Some(rejected.error), true, true);
    }
    paint.handles(&model);
    for (i, message) in [(model.rejected.is_some(), RESTORED), (model.mapping_degenerate, DEGENERATE)].into_iter()
        .filter_map(|(show, message)| show.then_some(message)).enumerate()
    {
        paint.tag(0, Vec2::new(8.0, (height - 22.0 - i as f32 * 20.0).max(0.0)), message.into(), pk::WARN, true);
    }
    paint.labels(&model);
}

struct Tag { priority: u8, anchor: Vec2, text: String, color: [f32; 4], fixed: bool }

struct Overlay<'a> { tree: &'a mut UiTree, parent: UiNodeId, viewport: UiRect, tags: Vec<Tag> }

impl Overlay<'_> {
    fn line(&mut self, a: Vec2, b: Vec2, color: [f32; 4], width: f32, dashed: bool, name: &str) {
        named_stroke_segment(self.tree, self.parent, self.viewport, [a, b], color, width, dashed, name);
    }

    fn outline(&mut self, points: &[Option<[f32; 2]>], error: Option<PolygonError>, dashed: bool, rejected_only: bool) {
        let (bad_edges, bad_vertices, whole) = match error {
            Some(PolygonError::ShortEdge { edge }) => ([Some(edge), None], [None; 2], false),
            Some(PolygonError::IntersectingEdges { edges }) => (edges.map(Some), [None; 2], false),
            Some(PolygonError::NonFiniteVertex { vertex }) => ([None; 2], [Some(vertex), None], false),
            Some(PolygonError::DuplicateVertices { vertices }) => ([None; 2], vertices.map(Some), false),
            Some(_) => ([None; 2], [None; 2], true),
            None => ([None; 2], [None; 2], false),
        };
        for (i, (&a, &b)) in points.iter().zip(points.iter().cycle().skip(1)).enumerate() {
            let marked = bad_edges.contains(&Some(i));
            let Some((a, b)) = a.zip(b).map(|(a, b)| (Vec2::from_array(a), Vec2::from_array(b))) else { continue; };
            if !rejected_only || marked || whole {
                let (color, width, name) = if marked || whole { (pk::ERR, 2.0, "scene_view::polygon_error_edge") }
                    else { (pk::TEXT, 1.0, "scene_view::polygon_outline") };
                self.line(a, b, color, width, dashed || marked || whole, name);
            }
            if marked { self.tag(0, a.midpoint(b), format!("E{i}"), pk::ERR, false); }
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
    }

    fn handles(&mut self, model: &PolygonSnapshot) {
        for handle in &model.handles {
            let point = Vec2::from_array(handle.screen);
            let hovered = model.hovered == Some(handle.id);
            match handle.id {
                HandleId::Vertex(i) => {
                    let selected = model.selected == Some(i);
                    self.square(point, HANDLE, pk::TEXT, 0.0, "scene_view::polygon_vertex");
                    if hovered { self.square(point, HOVER, pk::WHITE, 1.0, "scene_view::polygon_hover_ring"); }
                    if selected {
                        self.square(point, SELECTED, pk::WHITE, 1.0, "scene_view::polygon_selection_ring");
                        self.square(point, 10.0, pk::WHITE, 1.0, "scene_view::polygon_selection_inner");
                    }
                    if hovered || selected { self.tag(if selected { 1 } else { 2 }, point, format!("Vertex {i}"), pk::WHITE, false); }
                }
                HandleId::Midpoint(i) => {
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
                self.tag(if model.selected == Some(i) { 1 } else { 3 }, p, format!("V{i}"), pk::TEXT, false);
            }
        }
    }

    fn square(&mut self, point: Vec2, size: f32, color: [f32; 4], border: f32, name: &str) {
        let id = self.tree.spawn(name, WidgetKind::Panel, UiStyle {
            absolute_pos: Some((point - size * 0.5).to_array()), width: Some(size), height: Some(size), overlay: true,
            hit_test_transparent: true, corner_radius: 0.0, fill_color: if border == 0.0 { color } else { [0.0; 4] },
            border_color: color, border_width: border, ..Default::default()
        });
        self.tree.add_child(self.parent, id);
    }

    fn diamond(&mut self, point: Vec2, size: f32, color: [f32; 4], name: &str) {
        let radius = size * 0.5;
        let points = [point - Vec2::Y * radius, point + Vec2::X * radius, point + Vec2::Y * radius, point - Vec2::X * radius];
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) { self.line(a, b, color, 1.0, false, name); }
    }

    fn tag(&mut self, priority: u8, anchor: Vec2, text: String, color: [f32; 4], fixed: bool) {
        if fixed || self.viewport.contains(anchor.x, anchor.y) { self.tags.push(Tag { priority, anchor, text, color, fixed }); }
    }

    fn labels(&mut self, model: &PolygonSnapshot) {
        // Place error indices first, then selection, hover, and ordinary vertex labels.
        self.tags.sort_by_key(|tag| (tag.priority, !tag.fixed));
        let mut occupied: Vec<_> = model.handles.iter().map(|handle| {
            let [x, y] = handle.screen;
            UiRect { x: x - SELECTED * 0.5, y: y - SELECTED * 0.5, width: SELECTED, height: SELECTED }
        }).collect();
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
