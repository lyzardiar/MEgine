//! Collapsible live WGSL code & compiler telemetry drawer for Shader Graph v4.
use super::{Document, view};
use crate::theme_ext::pk;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(super) const DRAWER_H: f32 = 176.0;
const STATS_H: f32 = 24.0;
const LINE_H: f32 = 15.0;

pub(super) fn draw_drawer(
    tree: &mut UiTree,
    doc: &Document,
    root: UiNodeId,
    rect: [f32; 4],
) {
    let [_, _, w, h] = rect;
    let panel = view::panel(tree, root, "GraphWgslDrawer", rect, pk::MENU_BAR, true);
    let top_line = view::panel(tree, panel, "GraphWgslRule", [0.0, 0.0, w, 1.0], pk::ACCENT, false);
    tree.get_mut(top_line).unwrap().style.hit_test_transparent = true;

    let stats_text = if let Some(s) = doc.last_stats {
        format!(
            "Nodes: {}  ·  Folded: {}  ·  CSE: {}  ·  Tex: {}  ·  ALU: {}  ·  Compile: {} µs  ·  PSO: {}  ·  Hot: {}",
            s.reachable_nodes,
            s.folded_constants,
            s.cse_hits,
            s.texture_samples,
            s.estimated_alu,
            s.compile_us,
            doc.pipeline_rebuilds,
            doc.param_hot_updates,
        )
    } else {
        format!(
            "No compiled WGSL stats yet  ·  PSO: {}  ·  Hot: {}",
            doc.pipeline_rebuilds,
            doc.param_hot_updates,
        )
    };
    let stats_bar = view::panel(tree, panel, "GraphWgslStatsBar", [0.0, 1.0, w, STATS_H], pk::TAB_BAR, true);
    view::label(tree, stats_bar, "GraphWgslBadge", [10.0, 0.0, 44.0, STATS_H], "WGSL", 10.5, pk::ACCENT, FontKind::SansSemibold);
    view::label(tree, stats_bar, "GraphWgslStats", [56.0, 0.0, (w - 66.0).max(20.0), STATS_H], stats_text, 10.5, pk::HI, FontKind::Mono);

    let body_y = STATS_H + 3.0;
    let body_h = (h - body_y - 2.0).max(0.0);
    let code_bg = tree.spawn(
        "GraphWgslCode",
        WidgetKind::Panel,
        UiStyle {
            absolute_pos: Some([6.0, body_y]),
            width: Some((w - 12.0).max(0.0)),
            height: Some(body_h),
            fill_color: pk::INPUT,
            border_color: pk::LINE,
            border_width: 1.0,
            corner_radius: 3.0,
            clip_children: true,
            ..Default::default()
        },
    );
    tree.add_child(panel, code_bg);

    let source = if doc.last_wgsl.is_empty() {
        "// Compile the graph to inspect generated WGSL."
    } else {
        doc.last_wgsl.as_str()
    };
    let visible_lines = (body_h / LINE_H).floor().max(1.0) as usize;
    let total_lines = source.lines().count();
    let max_scroll = total_lines.saturating_sub(visible_lines);
    let start = doc.wgsl_scroll.min(max_scroll);
    for (row, line) in source.lines().skip(start).take(visible_lines).enumerate() {
        let ly = 2.0 + row as f32 * LINE_H;
        view::label(
            tree,
            code_bg,
            "GraphWgslLineNo",
            [6.0, ly, 34.0, LINE_H],
            format!("{:>3}", row + start + 1),
            10.0,
            pk::DIM,
            FontKind::Mono,
        );
        view::label(
            tree,
            code_bg,
            "GraphWgslLine",
            [44.0, ly, (w - 64.0).max(20.0), LINE_H],
            line,
            10.0,
            pk::TEXT,
            FontKind::Mono,
        );
    }
}
