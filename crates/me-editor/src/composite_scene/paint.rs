use super::{Kind, SceneOutline, STROKE_PREFIX};
use crate::{kit, physics_2d::{SOLID, clip_outline_segment}, rect_tool_layout::named_stroke_segment, state::EditorState, theme_ext::pk};
use me_base::{Mat4, Vec2};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

impl Kind {
    const ALL: [Self; 4] = [Self::Outer, Self::Hole, Self::Authored, Self::Fallback];

    fn stroke(self) -> (&'static [f32], f32, [f32; 4], &'static str) {
        match self {
            Self::Outer => (&[], 1.5, SOLID, "Outer boundary"),
            Self::Hole => (&[5.0, 4.0], 1.3, SOLID, "Hole"),
            Self::Authored => (&[1.0, 3.0], 1.0, pk::IC_CANVAS, "Authored source"),
            Self::Fallback => (&[11.0, 4.0, 1.0, 4.0], 1.4, pk::WARN, "Independent fallback"),
        }
    }
}

impl SceneOutline {
    pub(crate) fn draw(&self, tree: &mut UiTree, parent: UiNodeId, app: &me_app::App, state: &EditorState, size: [f32; 2]) {
        let Some(group) = self.group_label.as_deref() else { return; };
        let [w, h] = size;
        if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) { return; }
        let [rw, rh] = crate::viewport_dimensions(&app.world, size);
        let camera = state.build_scene_camera((rw as f32 / rh as f32).max(0.05));
        let matrix = camera.proj * camera.view;
        let dpi = crate::game_input::game_viewport_metrics(&app.world).dpi_scale;
        let dpi = if dpi.is_finite() && dpi > 0.0 { dpi } else { 1.0 };
        let viewport = UiRect { x: 0.0, y: 0.0, width: w, height: h };
        let mut visible = [false; 4];
        let mut tags = Vec::new();
        // Preserve the published solid boundary wherever the optional author line overlaps.
        for kind in [Kind::Authored, Kind::Outer, Kind::Hole, Kind::Fallback] {
            let (pattern, width, color, label) = kind.stroke();
            let name = format!("{STROKE_PREFIX}{kind:?}");
            let style = Stroke { viewport, pattern, width, color, name: &name, dpi };
            for outline in self.outlines.iter().filter(|outline| outline.kind == kind) {
                let closed = outline.points.iter().map(|&point| project(matrix, viewport, point));
                let points: Vec<_> = closed.collect();
                let mut phase = 0.0;
                let mut anchor = None;
                for (&a, &b) in crate::polygon_vertices::topology_pairs(&points, outline.open) {
                    if let Some((length, point)) = style.edge(tree, parent, a, b, &mut phase)
                        && anchor.is_none_or(|(previous, _)| length > previous) { anchor = Some((length, point)); }
                }
                let Some((_, anchor)) = anchor else { continue; };
                visible[kind as usize] = true;
                if let Some(text) = outline.label.as_deref() {
                    let text = match kind { Kind::Authored | Kind::Fallback => format!("{text} · {label}"), _ => text.to_owned() };
                    tags.push((anchor, color, text));
                }
            }
        }
        if !visible.contains(&true) && self.notes.is_empty() { return; }
        let mut occupied: Vec<_> = legend(tree, parent, viewport, dpi, group, visible, &self.notes).into_iter().collect();
        for (index, (anchor, color, text)) in tags.into_iter().enumerate() {
            if let Some(rect) = tag_rect(viewport, dpi, anchor, &text, &occupied) {
                occupied.push(rect);
                let panel = plate(tree, parent, format!("scene_view::composite_label::{index}"), rect);
                label_at(tree, panel, &text, [5.0 * dpi, 0.0], rect.width - 10.0 * dpi, dpi, color);
            }
        }
    }
}

fn project(matrix: Mat4, viewport: UiRect, point: Vec2) -> Vec2 {
    let ndc = matrix * point.extend(0.0).extend(1.0);
    Vec2::new((ndc.x + 1.0) * viewport.width, (1.0 - ndc.y) * viewport.height) * 0.5
}

struct Stroke<'a> {
    viewport: UiRect,
    pattern: &'static [f32],
    width: f32,
    color: [f32; 4],
    name: &'a str,
    dpi: f32,
}

impl Stroke<'_> {
    fn edge(&self, tree: &mut UiTree, parent: UiNodeId, a: Vec2, b: Vec2, phase: &mut f64) -> Option<(f32, Vec2)> {
        let delta = b - a;
        let length = delta.length();
        if !length.is_finite() || length <= f32::EPSILON { return None; }
        let logical_length = f64::from(length / self.dpi);
        let period: f64 = self.pattern.iter().copied().map(f64::from).sum();
        let start_phase = *phase;
        if period > 0.0 { *phase = (start_phase + logical_length).rem_euclid(period); }
        let [start, end] = clip_outline_segment(a, delta, Vec2::new(self.viewport.width, self.viewport.height))?;
        if start >= end { return None; }
        let mut stroke = |start, end| named_stroke_segment(tree, parent, self.viewport, [a + delta * start, a + delta * end], self.color, self.width * self.dpi, false, self.name);
        if period == 0.0 { stroke(start, end); }
        else {
            let mut cursor = f64::from(start) * logical_length;
            let end = f64::from(end) * logical_length;
            let mut within = (start_phase + cursor).rem_euclid(period);
            let mut slot = 0;
            while within >= f64::from(self.pattern[slot]) {
                within -= f64::from(self.pattern[slot]);
                slot = (slot + 1) % self.pattern.len();
            }
            while cursor < end {
                let next = (cursor + f64::from(self.pattern[slot]) - within).min(end);
                if next <= cursor { break; }
                if slot % 2 == 0 { stroke((cursor / logical_length) as f32, (next / logical_length) as f32); }
                cursor = next;
                slot = (slot + 1) % self.pattern.len();
                within = 0.0;
            }
        }
        Some(((end - start) * length, a + delta * ((start + end) * 0.5)))
    }
}

fn legend(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, dpi: f32, title: &str, visible: [bool; 4], notes: &[String]) -> Option<UiRect> {
    let kinds: Vec<_> = Kind::ALL.into_iter().filter(|kind| visible[*kind as usize]).collect();
    let inset = 8.0 * dpi;
    let row = 18.0 * dpi;
    let sample_w = 30.0 * dpi;
    let limit = ((viewport.height - 2.0 * inset - 4.0 * dpi) / row).floor() as usize;
    let count = (1 + kinds.len() + notes.len()).min(limit);
    let measure = |text| kit::measure(text, 11.0 * dpi, FontKind::Sans) + 12.0 * dpi;
    let width = kinds.iter().map(|kind| measure(kind.stroke().3) + sample_w)
        .chain(notes.iter().map(|text| measure(text))).fold(measure(title), f32::max).min(viewport.width - 2.0 * inset);
    if count == 0 || width < 24.0 * dpi { return None; }
    let height = count as f32 * row + 4.0 * dpi;
    let rect = UiRect { x: inset, y: viewport.height - inset - height, width, height };
    let panel = plate(tree, parent, "scene_view::composite_legend".into(), rect);
    label_at(tree, panel, title, [6.0 * dpi, 2.0 * dpi], width - 12.0 * dpi, dpi, pk::HI);
    let mut line = 1;
    for kind in kinds.into_iter().take(count - 1) {
        let (pattern, width_px, color, label) = kind.stroke();
        let y = 2.0 * dpi + line as f32 * row;
        let style = Stroke { viewport: UiRect { x: 0.0, y: 0.0, width, height }, pattern, width: width_px, color, name: "scene_view::composite_stroke::legend", dpi };
        style.edge(tree, panel, Vec2::new(6.0 * dpi, y + row * 0.5), Vec2::new(sample_w, y + row * 0.5), &mut 0.0);
        if width > sample_w + 12.0 * dpi { label_at(tree, panel, label, [sample_w + 5.0 * dpi, y], width - sample_w - 11.0 * dpi, dpi, color); }
        line += 1;
    }
    for note in notes.iter().take(count - line) {
        label_at(tree, panel, note, [6.0 * dpi, 2.0 * dpi + line as f32 * row], width - 12.0 * dpi, dpi, pk::WARN);
        line += 1;
    }
    Some(rect)
}

fn tag_rect(viewport: UiRect, dpi: f32, anchor: Vec2, text: &str, occupied: &[UiRect]) -> Option<UiRect> {
    let margin = 6.0 * dpi;
    let height = 18.0 * dpi;
    let width = (kit::measure(text, 11.0 * dpi, FontKind::Sans) + 10.0 * dpi).min(viewport.width - 2.0 * margin);
    let bottom = viewport.height - height - margin;
    if !anchor.is_finite() || bottom < margin || width < 18.0 * dpi { return None; }
    let x = (anchor.x + margin).clamp(margin, viewport.width - width - margin);
    let above = (anchor.y - height - 3.0 * dpi).clamp(margin, bottom);
    let below = (anchor.y + 3.0 * dpi).clamp(margin, bottom);
    let rows = (viewport.height / height).ceil() as usize;
    let columns = [x, (anchor.x - width - margin).clamp(margin, viewport.width - width - margin)];
    columns.into_iter().flat_map(|x| (0..=rows).flat_map(move |index| [above - index as f32 * height, below + index as f32 * height].map(|y| UiRect { x, y, width, height })))
        .filter(|rect| rect.y >= margin && rect.y <= bottom)
        .find(|rect| occupied.iter().all(|other| rect.x + width <= other.x || other.x + other.width <= rect.x || rect.y + height <= other.y || other.y + other.height <= rect.y))
}

fn plate(tree: &mut UiTree, parent: UiNodeId, name: String, rect: UiRect) -> UiNodeId {
    let panel = tree.spawn(name, WidgetKind::Panel, UiStyle { absolute_pos: Some([rect.x, rect.y]), width: Some(rect.width), height: Some(rect.height),
        fill_color: pk::FLOAT_BG, border_color: pk::FLOAT_BORDER, border_width: 1.0, corner_radius: 3.0, clip_children: true, overlay: true, hit_test_transparent: true, ..Default::default() });
    tree.add_child(parent, panel);
    panel
}

fn label_at(tree: &mut UiTree, parent: UiNodeId, text: &str, pos: [f32; 2], width: f32, dpi: f32, color: [f32; 4]) {
    let node = kit::text(tree, "scene_view::composite_text", text, 11.0 * dpi, color, FontKind::Sans, Some(width));
    let style = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { absolute_pos: Some(pos), hit_test_transparent: true, ..style });
    tree.add_child(parent, node);
}
