use super::{End, scene3d};
use crate::{gizmo_drag, kit, rect_tool_layout::named_stroke_segment, state::EditorState, theme_ext::pk};
use me_app::App;
use me_base::{Mat4, Vec2, Vec3, Vec4};
use me_ecs::Entity;
use me_render::{NavPathGizmo, SceneRenderer};
use me_scene::{NAV_LINK_QUERY_EXTENTS_3D, NavLinkDirection3D, NavMeshAssetStatus3D, NavMeshLinkDiagnostic3D,
    NavMeshLinkStatus3D as Status, NavMeshRegistry3D, NavPathStatus3D, NavProjection3D};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

#[derive(Clone, Copy)]
pub(crate) struct Diagnosis {
    pub result: NavMeshLinkDiagnostic3D,
    pub preview: bool,
    pub stale: bool,
}

pub(crate) fn diagnosis(app: &App, state: &EditorState, owner: Entity) -> Option<Diagnosis> {
    if let Some((entity, value)) = *state.nav.link.diagnosis.borrow() && entity == owner { return Some(value); }
    let draft = state.nav.link.drag.as_ref().filter(|drag| drag.owner == owner && drag.valid(state, app)).map(|drag| drag.draft);
    let result = if state.is_playing { me_scene::published_navmesh_link_diagnostic_3d(&app.world, owner) }
        else { me_scene::resolve_navmesh_link_3d(&app.world, owner, draft) }?;
    let stale = app.world.get_resource::<NavMeshRegistry3D>().is_some_and(|r| r.status == NavMeshAssetStatus3D::StaleGeometry && r.loaded_mesh.is_some());
    let value = Diagnosis { result, preview: draft.is_some(), stale };
    *state.nav.link.diagnosis.borrow_mut() = Some((owner, value));
    Some(value)
}

pub(crate) fn direction(both: bool) -> &'static str { if both { "Both Ways" } else { "Start → End" } }

impl Diagnosis {
    pub(crate) fn world(self, end: End) -> Option<Vec3> {
        match end { End::Start => self.result.start_world, End::End => self.result.end_world }
    }

    pub(crate) fn projection(self, end: End) -> Option<NavProjection3D> {
        match end { End::Start => self.result.start_projection, End::End => self.result.end_projection }
    }

    pub(crate) fn failed(self, end: End) -> bool {
        matches!((self.result.status, end), (Status::InvalidStartEndpoint, End::Start) | (Status::InvalidEndEndpoint, End::End))
    }

    pub(crate) fn feedback(self, end: End) -> &'static str {
        if !self.failed(end) { "Projection not evaluated" }
        else if self.world(end).is_some() { "No projection in range" } else { "Endpoint is not finite" }
    }

    pub(crate) fn message(self) -> String {
        match self.result.status {
            Status::Inactive if !self.result.enabled => "Link disabled".into(),
            Status::Inactive => "Object inactive in hierarchy".into(),
            Status::MeshUnavailable => "No NavMesh loaded · Open Navigation > Bake".into(),
            Status::InvalidCost => "Cost multiplier must be from 0.01 to 100".into(),
            Status::InvalidStartEndpoint => "Start cannot project".into(),
            Status::InvalidEndEndpoint => "End cannot project".into(),
            Status::SameIsland => format!("Both endpoints are on Island #{}", self.result.start_projection.unwrap().island_id),
            Status::DegenerateSpan => "Projected span is too short".into(),
            Status::Ready => format!("Ready · {}", direction(self.result.bidirectional)),
        }
    }

    pub(crate) fn color(self) -> [f32; 4] {
        match self.result.status {
            Status::Inactive | Status::MeshUnavailable => pk::MUTED,
            Status::Ready => pk::TEXT,
            Status::SameIsland | Status::DegenerateSpan => pk::WARN,
            _ => pk::ERR,
        }
    }
}

struct View { matrix: Mat4, size: Vec2 }

impl View {
    fn new(state: &EditorState, size: [f32; 2]) -> Self {
        let camera = state.build_scene_camera((size[0] / size[1].max(1.0)).max(0.25));
        Self { matrix: camera.proj * camera.view, size: size.into() }
    }

    fn screen(&self, point: Vec4) -> Vec2 {
        (Vec2::new(point.x, -point.y) / point.w + Vec2::ONE) * self.size * 0.5
    }

    fn point(&self, world: Vec3) -> Option<Vec2> {
        let clip = self.matrix * world.extend(1.0);
        if !clip.is_finite() || clip.w <= 0.0 || !(0.0..=clip.w).contains(&clip.z) { return None; }
        let point = self.screen(clip);
        (point.cmpge(Vec2::ZERO).all() && point.cmple(self.size).all()).then_some(point)
    }

    fn segment(&self, [start, end]: [Vec3; 2]) -> Option<[Vec2; 2]> {
        let mut ends = [start, end].map(|point| self.matrix * point.extend(1.0));
        for plane in [Vec4::Z, Vec4::W - Vec4::Z, Vec4::W + Vec4::X, Vec4::W - Vec4::X, Vec4::W + Vec4::Y, Vec4::W - Vec4::Y] {
            let [a, b] = ends.map(|point| plane.dot(point));
            if !a.is_finite() || !b.is_finite() || (a < 0.0 && b < 0.0) { return None; }
            if a < 0.0 { ends[0] = ends[0].lerp(ends[1], a / (a - b)); }
            if b < 0.0 { ends[1] = ends[1].lerp(ends[0], b / (b - a)); }
        }
        ends.iter().all(|point| point.w > 0.0).then(|| ends.map(|point| self.screen(point)))
    }

    fn rect(&self) -> UiRect { UiRect { x: 0.0, y: 0.0, width: self.size.x, height: self.size.y } }
}

pub(crate) fn occluded(state: &EditorState, app: &mut App, renderer: Option<&SceneRenderer>, point: Vec3, screen: [f32; 2], viewport: UiRect) -> bool {
    let ray = gizmo_drag::scene_ray(state, screen, viewport);
    let allow = |entity: Entity| !state.hidden_entities.contains(&entity.to_bits());
    let hit = match renderer {
        Some(renderer) => renderer.pick_entity_ray_exact(&mut app.world, ray, allow),
        None => me_render::gizmo::pick_entity_ray_filtered(&mut app.world, ray, allow),
    };
    hit.is_some_and(|hit| hit.distance + 0.025 < (point - ray.origin).dot(ray.direction))
}

pub(super) fn handle_visible(state: &EditorState, app: &mut App, renderer: Option<&SceneRenderer>, tip: Vec3, viewport: UiRect) -> bool {
    let view = View::new(state, [viewport.width, viewport.height]);
    view.point(tip).is_some_and(|screen| !occluded(state, app, renderer, tip, [screen.x + viewport.x, screen.y + viewport.y], viewport))
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &mut App, state: &EditorState, size: [f32; 2]) {
    if !scene3d(state) || !state.show_gizmos || size[0] < 8.0 || size[1] < 8.0 { return; }
    let view = View::new(state, size);
    let path = super::super::viewport::displayed_path(app, state).filter(|path| !path.result.link_spans.is_empty());
    let selected = state.selected.and_then(|owner| diagnosis(app, state, owner).map(|diag| (owner, diag)));
    if selected.is_none() && path.is_none() { return; }
    // Keep the guide strokes out of UI picking so Scene can ray-pick the live axes.
    let overlay = tree.spawn("scene_view::nav_link_overlay", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]),
        width: Some(size[0]), height: Some(size[1]), overlay: true, hit_test_transparent: true, ..Default::default() });
    tree.add_child(parent, overlay);
    if let Some((owner, diag)) = selected {
        let overlap = path.as_ref().is_some_and(|path| path.result.link_spans.iter().any(|span| Some(span.link_id) == diag.result.link_id
            && diag.projection(End::Start).zip(diag.projection(End::End)).is_some_and(|(start, end)| {
                let [entry, exit] = if span.direction == NavLinkDirection3D::StartToEnd { [start, end] } else { [end, start] };
                path.result.waypoints.get(span.entry_index) == Some(&entry.position) && path.result.waypoints.get(span.exit_index) == Some(&exit.position)
            })));
        author(tree, overlay, app, state, &view, owner, diag, overlap);
    }
    if let Some(path) = path { query(tree, overlay, &view, &path); }
}

#[allow(clippy::too_many_arguments)]
fn author(tree: &mut UiTree, parent: UiNodeId, app: &mut App, state: &EditorState, view: &View, owner: Entity, diag: Diagnosis, overlap: bool) {
    let mut anchor = None;
    for end in End::BOTH {
        let color = if diag.failed(end) { pk::ERR } else if diag.result.status == Status::Inactive || diag.result.status == Status::MeshUnavailable { pk::MUTED } else { pk::TEXT };
        let world = diag.world(end);
        let author = world.and_then(|world| view.point(world));
        if let Some(hit) = diag.projection(end) {
            if let Some(world) = world && let Some(line) = view.segment([world, hit.position]) && line[0].distance_squared(line[1]) > 4.0 {
                named_stroke_segment(tree, parent, view.rect(), line, color, 1.0, true, "NavLinkProjectionConnector");
            }
            if let Some(point) = view.point(hit.position) {
                let point = author.filter(|author| author.distance_squared(point) <= 4.0).unwrap_or(point);
                dot(tree, parent, point, "NavLinkProjectionPoint", color);
            }
        }
        if let Some(point) = author {
            let color = if world.is_some_and(|world| occluded(state, app, None, world, point.to_array(), view.rect())) { [color[0], color[1], color[2], 0.38] } else { color };
            anchor = anchor.or(Some(point));
            let half = if end == End::Start { 4.0 } else { 6.0 };
            let corners = if end == End::Start { [Vec2::new(-half, -half), Vec2::new(half, -half), Vec2::splat(half), Vec2::new(-half, half)] }
                else { [Vec2::new(0.0, -half), Vec2::new(half, 0.0), Vec2::new(0.0, half), Vec2::new(-half, 0.0)] };
            for (a, b) in corners.into_iter().zip(corners.into_iter().cycle().skip(1)) {
                named_stroke_segment(tree, parent, view.rect(), [point + a, point + b], color, 1.3, false, "NavLinkAuthorMarker");
            }
            label(tree, parent, view, point + Vec2::new(8.0, -8.0), "NavLinkEndpointLetter", if end == End::Start { "S" } else { "E" }, color);
        }
        if diag.failed(end) && let Some(world) = world {
            if let Some(point) = author {
                label(tree, parent, view, point + Vec2::new(-6.0, -20.0), "NavLinkInvalidEndpoint", "×", pk::ERR);
            }
            let extents = Vec3::from_array(NAV_LINK_QUERY_EXTENTS_3D);
            let corners: [Vec3; 8] = std::array::from_fn(|i| world + extents * Vec3::new(if i & 1 == 0 { -1.0 } else { 1.0 },
                if i & 2 == 0 { -1.0 } else { 1.0 }, if i & 4 == 0 { -1.0 } else { 1.0 }));
            for i in 0..8 {
                for axis in [1, 2, 4] {
                    if i & axis == 0 && let Some(line) = view.segment([corners[i], corners[i | axis]]) {
                        named_stroke_segment(tree, parent, view.rect(), line, pk::ERR, 1.0, false, "NavLinkProjectionEnvelope");
                    }
                }
            }
        }
        if state.nav.link.mode == Some((owner, end)) && let Some(world) = world
            && !state.canvas_fields_folded.contains(super::FOLD)
            && app.world.get::<me_scene::NavMeshLink3D>(owner).is_some_and(|link| super::mode_reason(state, app, owner, end, link).is_empty())
            && let Some(point) = author {
            let scale = gizmo_drag::gizmo_scale_at(state, world);
            for (i, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
                let tip = world + axis * scale * 0.90;
                if let Some(screen) = view.point(tip) && !occluded(state, app, None, tip, screen.to_array(), view.rect()) {
                    let color = [pk::ERR, [0.35, 0.85, 0.36, 1.0], [0.32, 0.63, 1.0, 1.0]][i];
                    named_stroke_segment(tree, parent, view.rect(), [point, screen], color, 2.0, false, "NavLinkHandle");
                    arrow(tree, parent, view, [point, screen], 1.0, color, "NavLinkHandleTip");
                }
            }
        }
    }
    let [Some(start), Some(end)] = End::BOTH.map(|end| diag.projection(end).map(|hit| hit.position)) else {
        return status(tree, parent, view, anchor, diag);
    };
    if let Some(line) = view.segment([start, end]) {
        match diag.result.status {
            Status::Ready if !overlap => {
                named_stroke_segment(tree, parent, view.rect(), line, pk::TEXT, 2.0, false, "NavLinkAuthorSpan");
                if line[0].distance(line[1]) >= if diag.result.bidirectional { 42.0 } else { 14.0 } {
                    arrow(tree, parent, view, line, 0.6, pk::TEXT, "NavLinkAuthorStartToEnd");
                    if diag.result.bidirectional { arrow(tree, parent, view, [line[1], line[0]], 0.6, pk::TEXT, "NavLinkAuthorEndToStart"); }
                } else {
                    label(tree, parent, view, line[0] + Vec2::new(4.0, -16.0), "NavLinkDirectionLabel", if diag.result.bidirectional { "S ↔ E" } else { "S → E" }, pk::TEXT);
                }
            }
            Status::SameIsland => named_stroke_segment(tree, parent, view.rect(), line, pk::WARN, 1.5, true, "NavLinkSameIsland"),
            Status::DegenerateSpan => label(tree, parent, view, line[0], "NavLinkDegenerate", "!", pk::WARN),
            _ => {}
        }
    }
    status(tree, parent, view, anchor, diag);
}

fn status(tree: &mut UiTree, parent: UiNodeId, view: &View, anchor: Option<Vec2>, diag: Diagnosis) {
    let point = anchor.map_or(Vec2::new(8.0, 28.0), |point| point + Vec2::new(8.0, 12.0));
    let mut message = diag.message();
    for end in End::BOTH {
        if diag.failed(end) { message.push_str(&format!(" · {}", diag.feedback(end))); }
    }
    if diag.preview { message.push_str(" · Preview"); }
    label(tree, parent, view, point, "NavLinkSceneStatus", &message, diag.color());
    if diag.stale { label(tree, parent, view, point + Vec2::new(0.0, 16.0), "NavLinkSceneStale", "Out of Date · Using last baked NavMesh", pk::WARN); }
}

fn query(tree: &mut UiTree, parent: UiNodeId, view: &View, path: &NavPathGizmo) {
    let spans = &path.result.link_spans;
    let ground_segments = path.result.waypoints.len().saturating_sub(1);
    for (i, (line, color)) in path.line_segments().enumerate() {
        if i < ground_segments && spans.iter().any(|span| span.entry_index == i) { continue; }
        if let Some(line) = view.segment(line) { named_stroke_segment(tree, parent, view.rect(), line, color, 1.5, false, "NavLinkQueryGround"); }
    }
    let color = if path.result.status == NavPathStatus3D::Complete { [0.34, 0.89, 0.54, 0.95] } else { [0.96, 0.65, 0.14, 0.95] };
    for span in spans {
        let Some((&entry, &exit)) = path.result.waypoints.get(span.entry_index).zip(path.result.waypoints.get(span.exit_index)) else { continue; };
        let [entry, exit] = [entry + Vec3::Y * 0.035, exit + Vec3::Y * 0.035];
        let Some(line) = view.segment([entry, exit]) else { continue; };
        named_stroke_segment(tree, parent, view.rect(), line, color, 2.0, true, "NavLinkQuerySpan");
        let tangent = (line[1] - line[0]).normalize_or_zero();
        let normal = Vec2::new(-tangent.y, tangent.x) * 4.0;
        for (point, name) in [(entry, "NavLinkQueryEntry"), (exit, "NavLinkQueryExit")] {
            if let Some(point) = view.point(point) { named_stroke_segment(tree, parent, view.rect(), [point - normal, point + normal], color, 2.0, false, name); }
        }
        let name = match span.direction { NavLinkDirection3D::StartToEnd => "NavLinkQueryStartToEnd", NavLinkDirection3D::EndToStart => "NavLinkQueryEndToStart" };
        arrow(tree, parent, view, line, 0.6, color, name);
    }
}

fn arrow(tree: &mut UiTree, parent: UiNodeId, view: &View, [a, b]: [Vec2; 2], t: f32, color: [f32; 4], name: &str) {
    let tip = a.lerp(b, t);
    let dir = (b - a).normalize_or_zero();
    if dir == Vec2::ZERO { return; }
    let normal = Vec2::new(-dir.y, dir.x);
    // The paint pass culls subtrees by their bounds. Wings use viewport-local coordinates.
    let node = tree.spawn(name, WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(view.size.x),
        height: Some(view.size.y), overlay: true, hit_test_transparent: true, ..Default::default() });
    tree.add_child(parent, node);
    for wing in [-1.0, 1.0] {
        named_stroke_segment(tree, node, view.rect(), [tip, tip - dir * 7.0 + normal * wing * 4.0], color, 1.7, false, "NavLinkArrowWing");
    }
}

fn dot(tree: &mut UiTree, parent: UiNodeId, point: Vec2, name: &str, color: [f32; 4]) {
    let node = tree.spawn(name, WidgetKind::Panel, UiStyle { absolute_pos: Some((point - Vec2::splat(2.5)).to_array()), width: Some(5.0),
        height: Some(5.0), corner_radius: 2.5, overlay: true, hit_test_transparent: true, fill_color: color, ..Default::default() });
    tree.add_child(parent, node);
}

fn label(tree: &mut UiTree, parent: UiNodeId, view: &View, point: Vec2, name: &str, text: &str, color: [f32; 4]) {
    let node = kit::text(tree, name, text, 11.0, color, FontKind::SansSemibold, None);
    let width = (text.chars().count() as f32 * 6.2 + 2.0).min(view.size.x);
    let position = point.clamp(Vec2::ZERO, (view.size - Vec2::new(width, 15.0)).max(Vec2::ZERO));
    tree.set_style(node, UiStyle { absolute_pos: Some(position.to_array()), overlay: true, hit_test_transparent: true, ..tree.get(node).unwrap().style });
    tree.add_child(parent, node);
}
