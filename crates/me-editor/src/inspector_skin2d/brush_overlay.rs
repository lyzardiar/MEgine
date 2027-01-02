//! Scene-only marks and read-only evidence from the live weight prediction.
use super::*;
use me_ui::UiRect;
#[cfg(any(test, feature = "qa-harness"))]
use serde_json::{Value, json};

const CURRENT: [f32; 4] = crate::theme_ext::hex(0x38BDF8);
const CHANGE: [f32; 4] = crate::theme_ext::hex(0xFFB454);
const REGION: [f32; 4] = [0.45, 0.88, 0.98, 0.95];
const LINE_HEIGHT: f32 = 17.0;
const READOUT: &str = "scene_view::weight_brush_readout";

struct Preview<'a> {
    status: &'static str,
    target: Option<Target>,
    points: &'a [Vec2],
    vertices: std::borrow::Cow<'a, [Vertex]>,
    radius: f32,
    diagnostic: Option<String>,
}

impl<'a> Preview<'a> {
    fn new(state: &'a EditorState, app: &App, view: UiRect) -> Self {
        let brush = &state.skin2d.brush;
        let mut preview = Self { status: "inactive", target: None, points: &[], vertices: Default::default(), radius: brush.settings.radius, diagnostic: brush.feedback.clone() };
        if !brush.active() { return preview; }
        let (target, doc) = match target(state, app, view) {
            Ok(context) => context,
            Err(reason) => {
                preview.status = "disabled";
                preview.diagnostic = Some(reason);
                return preview;
            }
        };
        preview.target = Some(target);
        if let Some(stroke) = &brush.stroke
            && stroke.target.entity == target.entity && stroke.target.guid == target.guid && stroke.target.joint == target.joint {
            preview.status = "drag";
            preview.points = &stroke.points;
            preview.vertices = std::borrow::Cow::Borrowed(&stroke.vertices);
            preview.radius = stroke.settings.radius;
        } else {
            let mut vertices: Vec<_> = doc.history.value.mesh.vertices.iter().enumerate().map(|(index, vertex)| Vertex::new(index, vertex)).collect();
            preview.status = if brush.cancelled { "cancelled" } else { "ready" };
            if let Some(point) = &brush.hover {
                preview.status = "hover";
                preview.points = std::slice::from_ref(point);
                for vertex in &mut vertices { vertex.extend(*point, *point, target.joint, brush.settings); }
            }
            preview.vertices = std::borrow::Cow::Owned(vertices);
        }
        if brush.settings.remove && preview.vertices.iter().any(|vertex| {
            vertex.alpha > 0.0 && vertex.before.iter().filter(|slot| slot.weight > 0.0).count() == 1
                && math::target_weight(&vertex.before, target.joint) > 0.0
        }) {
            preview.diagnostic = Some("Sole influence has no other joint to receive weight".into());
        }
        preview
    }
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn weight_brush_probe(state: &EditorState, app: &App, view: UiRect) -> Value {
    let brush = &state.skin2d.brush;
    let preview = Preview::new(state, app, view);
    let guid = brush.rig.as_ref().map(|(guid, _)| *guid);
    let doc = guid.and_then(|guid| state.skin2d.drafts.get(&guid)?.as_ref().ok());
    let (undo_len, redo_len) = doc.map_or((0, 0), |doc| doc.history.lengths());
    json!({
        "status": preview.status, "rig_guid": guid.map(|guid| guid.to_string()),
        "joint_id": brush.active().then_some(brush.joint),
        "dirty": doc.is_some_and(Draft::dirty),
        "undo_len": undo_len, "redo_len": redo_len, "captured": preview.status == "drag",
        "radius_px": preview.radius, "vertices": &*preview.vertices,
        "inspector_focus": brush.focus.filter(|_| state.focus_panel == FocusPanel::Inspector),
        "source_to_device": preview.target.map(|target| json!({
            "origin": target.projection.origin.to_array(), "x_axis": target.projection.x_axis.to_array(), "y_axis": target.projection.y_axis.to_array(),
        })),
        "diagnostic": preview.diagnostic,
    })
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, size: [f32; 2]) {
    let view = UiRect { x: 0.0, y: 0.0, width: size[0], height: size[1] };
    let preview = Preview::new(state, app, view);
    state.skin2d.brush.detail_max.set(0);
    let Some(target) = preview.target else {
        if let Some(diagnostic) = preview.diagnostic { disabled_caption(tree, parent, view, &diagnostic); }
        return;
    };
    let projection = target.projection;
    let points = preview.points;
    let mut segments: Vec<_> = points.windows(2).map(|p| [p[0], p[1]]).collect();
    if let [point] = points { segments.push([*point, *point]); }

    const ARC_STEPS: usize = 48;
    // A chord midpoint lies inside its disk. Keep that chord while culling edges covered by other capsules.
    let chord_radius = preview.radius * ((std::f32::consts::PI / ARC_STEPS as f32).cos() - 1e-4);
    let mut outline = Vec::new();
    let mut boundary = |a: Vec2, b: Vec2| {
        let midpoint = (a + b) * 0.5;
        if segments.iter().all(|[from, to]| math::segment_distance(midpoint, *from, *to) >= chord_radius) {
            outline.push([projection.point(a), projection.point(b)]);
        }
    };
    for &[from, to] in &segments {
        let axis = (to - from).normalize_or_zero();
        for normal in [axis.perp(), -axis.perp()] {
            if from != to { boundary(from + normal * preview.radius, to + normal * preview.radius); }
        }
    }
    for &center in points {
        for i in 0..ARC_STEPS {
            if preview.status == "hover" && i % 4 >= 2 { continue; }
            let point = |i| center + Vec2::from_angle(i as f32 * std::f32::consts::TAU / ARC_STEPS as f32) * preview.radius;
            boundary(point(i), point(i + 1));
        }
    }

    let mut hits = 0;
    let mut changed = 0;
    let mut readout = Vec::new();
    let mut displayed: Vec<UiRect> = Vec::new();
    let warning = preview.diagnostic.filter(|_| preview.status != "cancelled");
    let detail_bottom = view.height - 38.0 - if warning.is_some() { LINE_HEIGHT } else { 0.0 };
    let free = |rect: UiRect| {
        let padding = Vec2::splat(2.0);
        let min = Vec2::new(rect.x, rect.y) - padding;
        let size = Vec2::new(rect.width, rect.height) + 2.0 * padding;
        rect.x >= 0.0 && rect.y >= 0.0 && rect.x + rect.width <= view.width && rect.y + rect.height <= detail_bottom
            && outline.iter().all(|&[a, b]| crate::physics_2d::clip_outline_segment(a - min, b - a, size).is_none())
    };
    for vertex in preview.vertices.iter() {
        let center = projection.point(Vec2::from_array(vertex.pos_px));
        let hit = vertex.distance.is_some_and(|distance| distance <= preview.radius);
        hits += usize::from(hit);
        changed += usize::from(vertex.changed);
        if !view.contains(center.x, center.y) { continue; }
        let old = math::target_weight(&vertex.before, target.joint);
        let next = math::target_weight(&vertex.after, target.joint);
        if vertex.changed {
            diamond(tree, parent, center);
        } else {
            let (edge, fill) = if hit { (CURRENT, pk::EDITOR) } else { (pk::EDITOR, CURRENT) };
            scene::ring(tree, parent, "scene_view::weight_brush_vertex", center, 3.8, edge, fill, false);
        }
        let text = if vertex.changed { format!("v{} {}", vertex.index, prediction_text(old, next)) } else { format!("v{} {}", vertex.index, weight_text(old, 3)) };
        let color = if vertex.changed { CHANGE } else { CURRENT };
        let pos = center + Vec2::new(6.0, if center.y < 20.0 { 4.0 } else { -19.0 });
        let width = kit::measure(&text, 11.0, FontKind::Mono) + 8.0;
        let rect = UiRect { x: pos.x, y: pos.y, width, height: LINE_HEIGHT };
        if free(rect) && displayed.iter().all(|&other| !overlaps(rect, other)) {
            scene::named_caption(tree, parent, view, pos, &text, color, READOUT);
            displayed.push(rect);
        } else {
            readout.push((text, color));
        }
    }
    for points in outline.iter().copied() {
        crate::rect_tool_layout::named_stroke_segment(tree, parent, view, points, pk::EDITOR, 3.0, false, "scene_view::weight_brush_boundary_edge");
        crate::rect_tool_layout::named_stroke_segment(tree, parent, view, points, REGION, 1.35, false, "scene_view::weight_brush_boundary");
    }
    let joint_name = state.skin2d.drafts.get(&target.guid).and_then(|doc| doc.as_ref().ok()).and_then(|doc| doc.history.value.skeleton.joints.iter().find(|joint| joint.id == target.joint)).map_or("", |joint| joint.name.as_str());
    let status = match preview.status { "drag" => "Stroke", "hover" => "Preview", "cancelled" => "Stroke canceled", _ => "Ready" };
    let mode = if state.skin2d.brush.settings.remove { "Subtract" } else { "Add" };
    let footer = format!("{status} · {mode} · {joint_name} (#{})", target.joint);
    scene::caption(tree, parent, view, Vec2::new(8.0, view.height - 20.0), &footer, if changed > 0 { CHANGE } else { CURRENT });
    let noun = if changed == 1 { "vertex" } else { "vertices" };
    if !points.is_empty() {
        let counts = format!("{changed} {noun} will change · {hits} in range");
        scene::caption(tree, parent, view, Vec2::new(8.0, view.height - 38.0), &counts, CURRENT);
    }
    let width = readout.iter().map(|(text, _)| kit::measure(text, 11.0, FontKind::Mono) + 8.0).fold(0.0, f32::max).min((view.width - 16.0).max(0.0));
    let place = (1..=readout.len().min(6)).rev().find_map(|rows| {
        let height = rows as f32 * LINE_HEIGHT;
        let bottom = detail_bottom - height;
        [bottom, 8.0].into_iter().flat_map(|y| [8.0, view.width - width - 8.0].map(|x| UiRect { x, y, width, height }))
            .find(|&rect| free(rect) && displayed.iter().all(|&other| !overlaps(rect, other))).map(|rect| (rows, rect))
    });
    if let Some((rows, UiRect { x, y, width, height })) = place {
        let max = readout.len() - rows;
        state.skin2d.brush.detail_max.set(max);
        let start = state.skin2d.brush.detail_scroll.min(max);
        let panel = tree.spawn("scene_view::weight_brush_details", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([x, y]), width: Some(width), height: Some(height), overlay: true, fill_color: pk::EDITOR, ..Default::default()
        });
        tree.add_child(parent, panel);
        let bounds = UiRect { x: 0.0, y: 0.0, width, height };
        for (row, (text, color)) in readout.iter().skip(start).take(rows).enumerate() {
            scene::named_caption(tree, panel, bounds, Vec2::new(0.0, row as f32 * LINE_HEIGHT), text, *color, READOUT);
        }
    }
    if let Some(diagnostic) = warning {
        scene::caption(tree, parent, view, Vec2::new(8.0, detail_bottom), &diagnostic, pk::WARN);
    }
}

fn overlaps(a: UiRect, b: UiRect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

fn disabled_caption(tree: &mut UiTree, parent: UiNodeId, view: UiRect, diagnostic: &str) {
    let width = (view.width - 16.0).min(400.0);
    if width <= 16.0 { return; }
    let panel = tree.spawn("scene_view::weight_brush_disabled", WidgetKind::Panel, UiStyle {
        width: Some(width), direction: FlexDir::Column, pad: Some([6.0, 4.0, 6.0, 4.0]),
        overlay: true, fill_color: pk::EDITOR, hit_test_transparent: true, ..Default::default()
    });
    wrapped(tree, panel, "scene_view::weight_brush_reason", diagnostic, pk::ERR, width - 16.0);
    let rows = tree.get(panel).unwrap().children.len();
    let height = rows as f32 * LINE_HEIGHT + 8.0;
    tree.set_style(panel, UiStyle { absolute_pos: Some([8.0, (view.height - height - 4.0).max(0.0)]), height: Some(height), ..tree.get(panel).unwrap().style });
    tree.add_child(parent, panel);
}

fn weight_text(weight: f32, decimals: usize) -> String {
    let text = format!("{weight:.decimals$}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn prediction_text(before: f32, after: f32) -> String {
    let old = weight_text(before, 3);
    let next = weight_text(after, 3);
    if old == next { format!("{before} → {after}") } else { format!("{old} → {next}") }
}

fn diamond(tree: &mut UiTree, parent: UiNodeId, center: Vec2) {
    for (name, size, color) in [
        ("scene_view::weight_brush_diamond_edge", 18.0, pk::EDITOR),
        ("scene_view::weight_brush_changed_outline", 14.0, CHANGE),
    ] {
        let mark = kit::text(tree, name, "◆", size, color, FontKind::Mono, Some(size));
        let x = center.x - kit::measure("◆", size, FontKind::Mono) * 0.5;
        tree.set_style(mark, UiStyle { absolute_pos: Some([x, center.y - size * 0.6]), overlay: true, ..tree.get(mark).unwrap().style });
        tree.add_child(parent, mark);
    }
}
