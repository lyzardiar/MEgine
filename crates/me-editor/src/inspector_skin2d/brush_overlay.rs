//! Scene-only marks and read-only evidence from the live weight prediction.
use super::*;
use me_ui::UiRect;
use serde_json::{Value, json};

const CURRENT: [f32; 4] = crate::theme_ext::hex(0x38BDF8);
const CHANGE: [f32; 4] = crate::theme_ext::hex(0xFFB454);
const REGION: [f32; 4] = [0.45, 0.88, 0.98, 0.95];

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

pub(crate) fn weight_brush_probe(state: &EditorState, app: &App, view: UiRect) -> Value {
    let brush = &state.skin2d.brush;
    let preview = Preview::new(state, app, view);
    let guid = brush.rig.as_ref().map(|(guid, _)| *guid);
    let doc = guid.and_then(|guid| state.skin2d.drafts.get(&guid)?.as_ref().ok());
    let (undo_len, redo_len) = doc.map_or((0, 0), |doc| doc.history.lengths());
    json!({
        "status": preview.status, "rig_guid": guid.map(|guid| guid.to_string()),
        "joint_id": brush.active().then_some(brush.joint),
        "dirty": doc.is_some_and(|doc| doc.history.value != doc.saved),
        "undo_len": undo_len, "redo_len": redo_len, "captured": preview.status == "drag",
        "radius_px": preview.radius, "vertices": &*preview.vertices,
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
        if let Some(diagnostic) = preview.diagnostic { scene::caption(tree, parent, view, Vec2::new(8.0, view.height - 20.0), &diagnostic, pk::ERR); }
        return;
    };
    let projection = target.projection;
    let points = preview.points;
    let mut segments: Vec<_> = points.windows(2).map(|p| [p[0], p[1]]).collect();
    if let [point] = points { segments.push([*point, *point]); }

    const ARC_STEPS: usize = 48;
    // A chord midpoint lies inside its disk. Keep that chord while culling edges covered by other capsules.
    let chord_radius = preview.radius * ((std::f32::consts::PI / ARC_STEPS as f32).cos() - 1e-4);
    let mut boundary = |a: Vec2, b: Vec2| {
        let midpoint = (a + b) * 0.5;
        if segments.iter().all(|[from, to]| math::segment_distance(midpoint, *from, *to) >= chord_radius) {
            let points = [projection.point(a), projection.point(b)];
            crate::rect_tool_layout::named_stroke_segment(tree, parent, view, points, pk::EDITOR, 3.0, false, "scene_view::weight_brush_boundary_edge");
            crate::rect_tool_layout::named_stroke_segment(tree, parent, view, points, REGION, 1.35, false, "scene_view::weight_brush_boundary");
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
    let mut displayed = Vec::new();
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
        let free = displayed.iter().all(|&(x, y, w): &(f32, f32, f32)| (pos.y - y).abs() >= 16.0 || pos.x >= x + w || x >= pos.x + width);
        if free && pos.x + width <= view.width && pos.y + 16.0 <= view.height - 38.0 {
            scene::caption(tree, parent, view, pos, &text, color);
            displayed.push((pos.x, pos.y, width));
        } else {
            readout.push((text, color));
        }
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
    let count = ((view.height - 70.0) / 16.0).clamp(0.0, 6.0) as usize;
    let rows = readout.len().min(count);
    if rows > 0 {
        let max = readout.len() - rows;
        state.skin2d.brush.detail_max.set(max);
        let start = state.skin2d.brush.detail_scroll.min(max);
        let height = rows as f32 * 16.0;
        let width = view.width.min(180.0);
        let panel = tree.spawn("scene_view::weight_brush_details", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([8.0, view.height - 38.0 - height]), width: Some(width), height: Some(height), overlay: true, fill_color: pk::EDITOR, ..Default::default()
        });
        tree.add_child(parent, panel);
        let bounds = UiRect { x: 0.0, y: 0.0, width, height };
        for (row, (text, color)) in readout.iter().skip(start).take(rows).enumerate() {
            scene::caption(tree, panel, bounds, Vec2::new(0.0, row as f32 * 16.0), text, *color);
        }
    }
    if preview.status != "cancelled" && let Some(diagnostic) = preview.diagnostic {
        scene::caption(tree, parent, view, Vec2::new(8.0, view.height - 54.0 - rows as f32 * 16.0), &diagnostic, pk::WARN);
    }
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
