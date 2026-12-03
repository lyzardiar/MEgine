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
            crate::rect_tool_layout::named_stroke_segment(tree, parent, view, [projection.point(a), projection.point(b)], REGION, 1.35, false, "scene_view::weight_brush_boundary");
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
            let point = |i| center + Vec2::from_angle(i as f32 * std::f32::consts::TAU / ARC_STEPS as f32) * preview.radius;
            boundary(point(i), point(i + 1));
        }
    }

    let mut hits = 0;
    let mut changed = 0;
    let mut readout = Vec::new();
    for vertex in preview.vertices.iter() {
        let center = projection.point(Vec2::from_array(vertex.pos_px));
        let hit = vertex.distance.is_some_and(|distance| distance < preview.radius);
        hits += usize::from(hit);
        changed += usize::from(vertex.changed);
        if !view.contains(center.x, center.y) { continue; }
        let old = math::target_weight(&vertex.before, target.joint);
        let next = math::target_weight(&vertex.after, target.joint);
        let color = if vertex.changed { CHANGE } else { CURRENT };
        if vertex.changed {
            scene::ring(tree, parent, "scene_view::weight_brush_changed_outline", center, 7.0, CHANGE, pk::EDITOR, false);
        }
        let mut fill = color;
        fill[3] = 0.2 + 0.8 * next;
        scene::ring(tree, parent, "scene_view::weight_brush_vertex", center, 3.8, color, fill, false);
        if hit && readout.len() < 8 { readout.push(format!("v{} {:.2} → {:.2}", vertex.index, old, next)); }
        else if points.is_empty() && preview.vertices.len() <= 24 {
            scene::caption(tree, parent, view, center + Vec2::new(5.0, -16.0), &format!("v{} {:.2}", vertex.index, old), color);
        }
    }
    let joint_name = state.skin2d.drafts.get(&target.guid).and_then(|doc| doc.as_ref().ok()).and_then(|doc| doc.history.value.skeleton.joints.iter().find(|joint| joint.id == target.joint)).map_or("", |joint| joint.name.as_str());
    let status = match preview.status { "drag" => "Stroke", "hover" => "Preview", "cancelled" => "Cancelled", _ => "Ready" };
    let sign = if state.skin2d.brush.settings.remove { "−" } else { "+" };
    let footer = format!("{status} · #{}, {joint_name} · {sign}{:.1}px · {hits} hit / {changed} changed", target.joint, preview.radius);
    scene::caption(tree, parent, view, Vec2::new(8.0, view.height - 20.0), &footer, if changed > 0 { CHANGE } else { CURRENT });
    let count = ((view.height - 44.0) / 16.0).max(0.0).min(8.0) as usize;
    for (row, text) in readout.iter().take(count).enumerate() {
        scene::caption(tree, parent, view, Vec2::new(8.0, view.height - 38.0 - row as f32 * 16.0), text, CHANGE);
    }
    let rows = readout.len().min(count);
    if let Some(diagnostic) = preview.diagnostic {
        scene::caption(tree, parent, view, Vec2::new(8.0, view.height - 38.0 - rows as f32 * 16.0), &diagnostic, pk::WARN);
    }
}
