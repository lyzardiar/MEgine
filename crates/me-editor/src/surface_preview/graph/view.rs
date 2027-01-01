use super::*;
use crate::{kit, theme_ext::{pk, with_alpha}};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, icons::lucide as ic};

const TITLE_H: f32 = 34.0;
const TOOLS_H: f32 = 40.0;
const FOOT_H: f32 = 25.0;
const NODE_W: f32 = 164.0;
const NODE_HEADER: f32 = 26.0;
const PORT_X: f32 = 8.0;
const PORT_Y: f32 = 40.0;
const PORT_STEP: f32 = 18.0;

fn placed([x, y, w, h]: [f32; 4], mut style: UiStyle) -> UiStyle {
    style.absolute_pos = Some([x, y]);
    style.width = Some(w.max(0.0));
    style.height = Some(h.max(0.0));
    style
}

fn child(tree: &mut UiTree, parent: UiNodeId, name: impl Into<String>, kind: WidgetKind, rect: [f32; 4], style: UiStyle) -> UiNodeId {
    let id = tree.spawn(name, kind, placed(rect, style));
    tree.add_child(parent, id);
    id
}

pub(super) fn panel(tree: &mut UiTree, parent: UiNodeId, name: impl Into<String>, rect: [f32; 4], fill_color: [f32; 4], clip_children: bool) -> UiNodeId {
    child(tree, parent, name, WidgetKind::Panel, rect, UiStyle { fill_color, clip_children, corner_radius: 0.0, ..Default::default() })
}

fn mark(tree: &mut UiTree, parent: UiNodeId, rect: [f32; 4], fill_color: [f32; 4], corner_radius: f32) {
    child(tree, parent, "GraphMark", WidgetKind::Panel, rect, UiStyle { fill_color, corner_radius, hit_test_transparent: true, ..Default::default() });
}

pub(super) fn label(tree: &mut UiTree, parent: UiNodeId, name: &str, rect: [f32; 4], text: impl Into<String>, font_size: f32, text_color: [f32; 4], font: FontKind) -> UiNodeId {
    child(tree, parent, name, WidgetKind::Label { text: text.into(), font_size }, rect, UiStyle { text_color, font, text_align: TextAlign::Left, ellipsis: true, hit_test_transparent: true, ..Default::default() })
}

pub(super) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, name: &str, rect: [f32; 4], text: &str, glyph: Option<char>, enabled: bool, primary: bool) {
    let color = if enabled { pk::HI } else { pk::DIM };
    let id = if let Some(glyph) = glyph.filter(|_| rect[2] < 42.0) {
        kit::icon_btn(tree, state, name, glyph, rect[3], 14.0, enabled && primary, color)
    } else {
        kit::text_btn(tree, state, name, glyph, text, false, rect[3], true, primary, color)
    };
    let node = tree.get_mut(id).unwrap();
    node.style = placed(rect, node.style);
    node.style.clip_children = true;
    if !enabled { node.style.fill_color = pk::CLEAR; }
    if name == "GraphQuit" && state.hovered == name { node.style.fill_color = pk::CLOSE_HOVER; }
    node.accessible_label = Some(text.into());
    let children = node.children.clone();
    for id in children { tree.get_mut(id).unwrap().style.hit_test_transparent = true; }
    tree.add_child(parent, id);
}

fn top(tree: &mut UiTree, state: &EditorState, doc: &Document, root: UiNodeId, width: f32) -> f32 {
    let title = panel(tree, root, "GraphTitle", [0.0, 0.0, width, TITLE_H], pk::TITLE, true);
    child(tree, title, "GraphTitleIcon", WidgetKind::Icon { glyph: ic::BOX, size: 14.0 }, [10.0, 0.0, 18.0, TITLE_H], UiStyle { text_color: pk::IC_CANVAS, hit_test_transparent: true, ..Default::default() });
    label(tree, title, "GraphTitleText", [34.0, 0.0, 99.0, TITLE_H], if doc.is_subgraph() { "SubGraph" } else { "Material Graph" }, 12.0, pk::HI, FontKind::SansSemibold);
    let file = doc.path.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    label(tree, title, "GraphFile", [136.0, 0.0, width - 258.0, TITLE_H], file, 11.5, pk::MUTED, FontKind::Sans);
    mark(tree, title, [126.0, 10.0, 1.0, 14.0], pk::DIM, 0.0);
    for (index, (id, text, glyph)) in [("GraphMin", "Minimize", ic::MINUS), ("GraphMax", "Maximize or restore", ic::SQUARE), ("GraphQuit", "Quit editor", ic::X)].into_iter().enumerate() {
        button(tree, state, title, id, [width - (3 - index) as f32 * 36.0, 2.0, 36.0, 30.0], text, Some(glyph), true, false);
    }
    let tools = panel(tree, root, "GraphTools", [0.0, TITLE_H, width, TOOLS_H], pk::TAB_BAR, true);
    let can_edit = editable(state);
    let can_delete = doc.graph.nodes.iter().find(|n| Some(n.id) == doc.selection).is_some_and(|n| doc.can_delete_node(n));
    let mut x = 10.0;
    let compact = width < 540.0;
    for (id, text, glyph, wide, enabled) in [
        ("GraphClose", "Back", ic::ARROW_LEFT, 68.0, true),
        ("GraphSave", "Save", ic::SAVE, 68.0, can_edit),
        ("GraphReload", "Reload", ic::ROTATE_CW, 77.0, can_edit),
        ("GraphUndo", "Undo", ic::UNDO_2, 30.0, can_edit && !doc.undo.is_empty()),
        ("GraphRedo", "Redo", ic::REDO_2, 30.0, can_edit && !doc.redo.is_empty()),
        ("GraphDelete", "Delete selected node", ic::TRASH_2, 30.0, can_edit && can_delete),
        ("GraphFit", "Frame all nodes", ic::MAXIMIZE_2, 30.0, true),
    ] {
        let w = if compact { 32.0 } else { wide };
        button(tree, state, tools, id, [x, 6.0, w, 28.0], text, Some(glyph), enabled, id == "GraphSave" && doc.dirty());
        x += w + if matches!(id, "GraphClose" | "GraphReload") { 10.0 } else { 4.0 };
    }
    if !doc.is_subgraph() {
        let pbr = doc.graph.nodes.iter().any(|node| node.kind == Kind::Pbr);
        let output_width = (width - x - 8.0).clamp(0.0, 84.0);
        button(tree, state, tools, "GraphOutput", [x, 6.0, output_width, 28.0], if pbr { "Use Tint" } else { "Use PBR" }, None, can_edit, false);
        x += output_width + 4.0;
    }
    let (revision, color) = if !can_edit { ("Read-only", pk::WARN) } else if doc.dirty() { ("Unsaved changes", pk::WARN) } else { ("Saved", pk::MUTED) };
    label(tree, tools, "GraphRevision", [x + 6.0, 0.0, width - x - 16.0, TOOLS_H], revision, 11.5, color, FontKind::Sans);

    let mut buttons = Vec::with_capacity(ADD.len() + 2);
    let mut x = 54.0;
    let mut y = 4.0;
    let mut push_add = |index: usize, label: &'static str| {
        let w = kit::text_btn_width(label, false, false).min((width - 20.0).max(24.0));
        if x + w + 10.0 > width && x > 10.0 { x = 10.0; y += 25.0; }
        buttons.push((index, label, [x, y, w, 22.0]));
        x += w + 4.0;
    };
    for (index, kind) in ADD.iter().enumerate() {
        let label = match kind { Kind::Sample(_) => "Sample", Kind::Channel(_) => "Channel", _ => kind.label() };
        push_add(index, label);
    }
    push_add(ADD_CUSTOM_INDEX, "Custom");
    push_add(ADD_SUBGRAPH_INDEX, "SubGraph");
    let can_add = can_edit && doc.graph.nodes.len() < MAX_NODES;
    let (sub_in_buttons, add_h) = ext_ui::draw_subgraph_add_buttons(doc, width, x, y, can_add);
    let state_h = if doc.is_subgraph() {
        ext_ui::draw_subgraph_bar(tree, state, doc, root, TITLE_H + TOOLS_H, width)
    } else {
        render_state_ui::draw_bar(tree, state, doc, root, TITLE_H + TOOLS_H, width)
    };
    let add_top = TITLE_H + TOOLS_H + state_h;
    let add = panel(tree, root, "GraphAddBar", [0.0, add_top, width, add_h], pk::MENU_BAR, true);
    label(tree, add, "GraphAddLabel", [11.0, 4.0, 41.0, 22.0], "Add", 11.0, pk::MUTED, FontKind::SansSemibold);
    for (index, name, rect) in buttons {
        button(tree, state, add, &format!("GraphAdd_{index}"), rect, name, None, can_add, false);
    }
    for (id, name, rect, enabled) in sub_in_buttons {
        button(tree, state, add, &id, rect, &name, None, enabled, false);
    }
    add_top + add_h
}

fn node_height(doc: &Document, item: &Node) -> f32 { PORT_Y + 14.0 + doc.node_inputs(item).len().saturating_sub(1) as f32 * PORT_STEP }

fn node_at(doc: &Document, node: &Node) -> [f32; 2] {
    [doc.pan[0] + node.at[0] * doc.zoom, doc.pan[1] + node.at[1] * doc.zoom]
}

fn node_span(doc: &Document, node: &Node) -> [f32; 2] {
    let top = node_at(doc, node)[1];
    [top, top + node_height(doc, node) * doc.zoom]
}

fn port_at(doc: &Document, node: &Node, input: Option<u8>) -> [f32; 2] {
    let at = node_at(doc, node);
    let x = if input.is_some() { PORT_X } else { NODE_W - PORT_X };
    [at[0] + x * doc.zoom, at[1] + (PORT_Y + f32::from(input.unwrap_or_default()) * PORT_STEP) * doc.zoom]
}

fn port_style(port: Port) -> (&'static str, [f32; 4]) {
    match port { Port::Float => ("Float", pk::IC_FONT), Port::Vec2 => ("Vec2", pk::IC_CANVAS), Port::Rgb => ("RGB", pk::IC_IMAGE) }
}

fn input_name(id: u32, index: usize) -> String { format!("GraphIn_{id}_{index}") }

fn wire_points(a: [f32; 2], b: [f32; 2], zoom: f32, spans: Option<[[f32; 2]; 2]>) -> [[f32; 2]; 6] {
    let gap = 20.0 * zoom;
    if b[0] - a[0] >= gap {
        let middle = (a[0] + b[0]) * 0.5;
        return [a, [middle, a[1]], [middle, b[1]], b, b, b];
    }
    let y = if let Some([[from_top, from_bottom], [to_top, to_bottom]]) = spans {
        let upper_bottom = from_bottom.min(to_bottom);
        let lower_top = from_top.max(to_top);
        if upper_bottom < lower_top { (upper_bottom + lower_top) * 0.5 } else { from_top.min(to_top) - 12.0 * zoom }
    } else {
        a[1].min(b[1]) - (PORT_Y + 12.0) * zoom
    };
    [a, [a[0] + gap, a[1]], [a[0] + gap, y], [b[0] - gap, y], [b[0] - gap, b[1]], b]
}

#[test]
fn reverse_wire_uses_the_space_between_node_bounds() {
    let above = [91.0, 159.0];
    let below = [232.0, 346.0];
    for (a, b, spans) in [
        ([499.0, 283.0], [371.0, 141.0], [below, above]),
        ([499.0, 141.0], [371.0, 328.0], [above, below]),
    ] {
        let points = wire_points(a, b, 1.27, Some(spans));
        assert_eq!((points[0], points[5]), (a, b));
        assert_eq!([points[2][1], points[3][1]], [195.5; 2]);
    }
}

#[test]
fn forward_and_drag_wires_keep_their_routes() {
    let a = [30.0, 80.0];
    let b = [120.0, 70.0];
    assert_eq!(wire_points(a, b, 1.0, Some([[40.0, 94.0], [30.0, 84.0]])), [a, [75.0, 80.0], [75.0, 70.0], b, b, b]);
    assert_eq!(wire_points(b, a, 1.0, None), [b, [140.0, 70.0], [140.0, 18.0], [10.0, 18.0], [10.0, 80.0], a]);
}

fn wire(tree: &mut UiTree, canvas: UiNodeId, points: [[f32; 2]; 6], color: [f32; 4], zoom: f32) {
    let width = (1.7 * zoom).clamp(1.3, 2.6);
    for (size, fill) in [(width + 1.8, pk::TITLE), (width, color)] {
        for pair in points.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            if a == b { continue; }
            mark(tree, canvas, [a[0].min(b[0]) - size * 0.5, a[1].min(b[1]) - size * 0.5, (a[0] - b[0]).abs() + size, (a[1] - b[1]).abs() + size], fill, size * 0.5);
        }
    }
}

fn grid(tree: &mut UiTree, canvas: UiNodeId, doc: &Document, w: f32, h: f32) {
    let step = 24.0 * doc.zoom;
    for (spacing, color) in [(step, with_alpha(pk::HI, 0.035)), (step * 4.0, with_alpha(pk::HI, 0.05))] {
        let mut x = doc.pan[0].rem_euclid(spacing);
        while x < w {
            mark(tree, canvas, [x.floor(), 0.0, 1.0, h], color, 0.0);
            x += spacing;
        }
        let mut y = doc.pan[1].rem_euclid(spacing);
        while y < h {
            mark(tree, canvas, [0.0, y.floor(), w, 1.0], color, 0.0);
            y += spacing;
        }
    }
}

fn swatch(tree: &mut UiTree, parent: UiNodeId, name: impl Into<String>, rect: [f32; 4], linear: [f32; 3], radius: f32) {
    // Invert the SDF UI shader's 2.2 transfer so the chip matches the linear WGSL output.
    let [r, g, b] = linear.map(|v| v.clamp(0.0, 1.0).powf(1.0 / 2.2));
    child(tree, parent, name, WidgetKind::Panel, rect, UiStyle { fill_color: [r, g, b, 1.0], corner_radius: radius, hit_test_transparent: true, ..Default::default() });
}

fn port(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: String, name: &str, at: [f32; 2], kind: Port, zoom: f32, connected: bool) {
    let (ty, color) = port_style(kind);
    let size = 16.0 * zoom;
    let hit = panel(tree, parent, &id, [at[0] - size * 0.5, at[1] - size * 0.5, size, size], pk::CLEAR, false);
    tree.get_mut(hit).unwrap().accessible_label = Some(format!("{name} ({ty})"));
    let r = (4.0 * zoom).max(2.5);
    let x = size * 0.5 - r;
    if state.hovered == id { mark(tree, hit, [0.0, 0.0, size, size], with_alpha(color, 0.3), size * 0.5); }
    mark(tree, hit, [x, x, r * 2.0, r * 2.0], color, r);
    if !connected { mark(tree, hit, [x + 1.0, x + 1.0, (r - 1.0) * 2.0, (r - 1.0) * 2.0], pk::INPUT, r - 1.0); }
}

fn node(tree: &mut UiTree, state: &EditorState, doc: &Document, canvas: UiNodeId, item: &Node) {
    let [x, y] = node_at(doc, item);
    let z = doc.zoom;
    let w = NODE_W * z;
    let selected = doc.selection == Some(item.id);
    let node = child(tree, canvas, format!("GraphNode_{}", item.id), WidgetKind::Panel, [x, y, w, node_height(doc, item) * z],
        UiStyle { fill_color: pk::INPUT, border_color: if selected { pk::ACCENT } else { pk::TITLE }, border_width: if selected { 1.5 } else { 1.0 }, corner_radius: 5.0 * z, ..Default::default() });
    let header = ext_ui::node_header_color(&item.kind, selected);
    mark(tree, node, [1.5, 1.5, w - 3.0, NODE_HEADER * z - 1.5], header, 4.0 * z);
    label(tree, node, "GraphNodeTitle", [9.0 * z, 1.0, w - 18.0 * z, NODE_HEADER * z - 1.0], doc.node_title(item), (12.0 * z).max(7.0), pk::HI, FontKind::SansSemibold);
    match &item.kind {
        Kind::Color(rgb) => {
            swatch(tree, node, format!("GraphSwatch_{}", item.id), [18.0 * z, (PORT_Y - 6.0) * z, 30.0 * z, 12.0 * z], *rgb, 3.0 * z);
        }
        Kind::Float(value) => {
            label(tree, node, "GraphConstant", [18.0 * z, (PORT_Y - 8.0) * z, 74.0 * z, 16.0 * z], format!("{value:.3}"), (10.5 * z).max(7.0), pk::HI, FontKind::Mono);
        }
        _ => {}
    }
    let out_port = doc.node_output(item);
    for (index, (name, ty)) in doc.node_inputs(item).iter().enumerate() {
        let y = (PORT_Y + PORT_STEP * index as f32) * z;
        let connected = doc.graph.links.iter().any(|link| link.to == item.id && usize::from(link.input) == index);
        let warning = out_port.is_none() && item.kind.required(index) && !connected;
        label(tree, node, "GraphInputLabel", [17.0 * z, y - 8.0 * z, (NODE_W - 82.0) * z, 16.0 * z], name.as_ref(), (10.5 * z).max(7.0), if warning { pk::WARN } else { pk::TEXT }, FontKind::Sans);
        port(tree, state, node, input_name(item.id, index), name.as_ref(), [PORT_X * z, y], *ty, z, connected);
    }
    if let Some(output) = out_port {
        let (name, color) = port_style(output);
        let text = label(tree, node, "GraphOutputLabel", [(NODE_W - 66.0) * z, (PORT_Y - 8.0) * z, 48.0 * z, 16.0 * z], name, (10.5 * z).max(7.0), color, FontKind::Sans);
        tree.get_mut(text).unwrap().style.text_align = TextAlign::Right;
        let connected = doc.graph.links.iter().any(|link| link.from == item.id);
        port(tree, state, node, format!("GraphOut_{}", item.id), "Output", [(NODE_W - PORT_X) * z, PORT_Y * z], output, z, connected);
    }
}

fn draw_graph(tree: &mut UiTree, state: &EditorState, doc: &Document, canvas: UiNodeId, rect: UiRect) {
    grid(tree, canvas, doc, rect.width, rect.height);
    let find = |id| doc.graph.nodes.iter().find(|node| node.id == id);
    for link in &doc.graph.links {
        let (Some(from), Some(to)) = (find(link.from), find(link.to)) else { continue };
        let Some(ty) = doc.node_output(from) else { continue };
        let points = wire_points(port_at(doc, from, None), port_at(doc, to, Some(link.input)), doc.zoom, Some([node_span(doc, from), node_span(doc, to)]));
        wire(tree, canvas, points, port_style(ty).1, doc.zoom);
    }
    if let Some(Drag::Wire { from, cursor }) = doc.drag {
        if let Some(source) = find(from) {
            if let Some(ty) = doc.node_output(source) {
                let points = wire_points(port_at(doc, source, None), [cursor[0] - rect.x, cursor[1] - rect.y], doc.zoom, None);
                wire(tree, canvas, points, port_style(ty).1, doc.zoom);
            }
        }
    }
    for item in doc.graph.nodes.iter().filter(|item| Some(item.id) != doc.selection).chain(doc.selection.and_then(find)) {
        node(tree, state, doc, canvas, item);
    }
}

fn sidebar(tree: &mut UiTree, state: &EditorState, doc: &Document, root: UiNodeId, rect: [f32; 4]) {
    let [_, _, w, h] = rect;
    let side = panel(tree, root, "GraphSidebar", rect, pk::SIDE, true);
    let inner = w - 28.0;
    let mode_width = 40.0;
    let mode_gap = 4.0;
    let mode_x = w - 14.0 - 2.0 * mode_width - mode_gap;
    let maps = doc.graph.nodes.iter().any(|node| matches!(node.kind, Kind::Sample(_)));
    if doc.animated() {
        let playing = doc.playing_since.is_some();
        button(tree, state, side, "GraphPreviewPlay", [14.0, 5.0, mode_x - 19.0, 26.0], if playing { "Pause" } else { "Play" }, None, editable(state) && doc.number.is_none(), playing);
    } else {
        label(tree, side, "GraphPreviewLabel", [14.0, 5.0, mode_x - 22.0, 27.0], if maps { "Reference maps" } else { "Draft preview" }, 12.5, pk::HI, FontKind::SansSemibold);
    }
    button(tree, state, side, "GraphPreviewUv", [mode_x, 5.0, mode_width, 26.0], "UV", None, true, matches!(doc.mode, PreviewMode::Uv));
    button(tree, state, side, "GraphPreviewLit", [mode_x + mode_width + mode_gap, 5.0, mode_width, 26.0], "Lit", None, true, matches!(doc.mode, PreviewMode::Lit));
    let error = doc.preview_error.as_deref().or(doc.error.as_deref());
    let status = error.unwrap_or(&doc.notice);
    let status_h = if status.is_empty() {
        0.0
    } else {
        kit::wrapped_text_height(status, 11.0, FontKind::Sans, inner.max(1.0)).clamp(17.0, 45.0)
    };
    let reserve = ext_ui::sidebar_reserve(doc, status_h);
    let edge = (h - reserve).min(inner - 2.0).clamp(0.0, 196.0);
    let frame = child(tree, side, "GraphPreviewFrame", WidgetKind::Panel, [14.0, 34.0, inner, edge + 2.0],
        UiStyle { clip_children: true, fill_color: pk::INPUT, border_color: pk::LINE, border_width: 1.0, corner_radius: 3.0, ..Default::default() });
    if edge >= 1.0 {
        child(tree, frame, "GraphPreview", WidgetKind::ViewportSlot { view_id: super::super::VIEW_ID, title: doc.path.to_string_lossy().into_owned() },
            [(inner - edge) * 0.5, 1.0, edge, edge], UiStyle { hit_test_transparent: true, ..Default::default() });
    }
    let mut y = 42.0 + edge;
    let (preview_state, color) = if doc.busy() { ("Compiling draft", pk::ACCENT) }
        else if error.is_some() && doc.published().is_some() { ("Last valid preview", pk::WARN) }
        else if error.is_some() { ("Preview unavailable", pk::ERR) }
        else if doc.animated() && maps { ("Reference maps", pk::OK) }
        else if doc.published().is_some() { ("Preview ready", pk::OK) } else { ("Waiting for preview", pk::MUTED) };
    mark(tree, side, [15.0, y + 7.0, 6.0, 6.0], color, 3.0);
    label(tree, side, if status.is_empty() { "GraphStatus" } else { "GraphPreviewState" }, [28.0, y, inner - 14.0, 20.0], preview_state, 11.0, pk::HI, FontKind::SansSemibold);
    y += 20.0;
    if !status.is_empty() {
        let id = label(tree, side, "GraphStatus", [14.0, y, inner, status_h], status, 11.0, if error.is_some() { pk::ERR } else { pk::MUTED }, FontKind::Sans);
        let style = &mut tree.get_mut(id).unwrap().style;
        style.ellipsis = false;
        style.clip_children = true;
        y += status_h;
    }
    y += 9.0;
    mark(tree, side, [14.0, y, inner, 1.0], pk::LINE, 0.0);
    y += 6.0;
    let selected = doc.graph.nodes.iter().find(|node| Some(node.id) == doc.selection);
    let title = selected.map_or_else(|| "Node parameters".to_owned(), |node| doc.node_title(node));
    label(tree, side, "GraphSelection", [14.0, y, inner, 22.0], title, 12.5, pk::HI, FontKind::SansSemibold);
    y += 24.0;
    let Some(selected) = selected else {
        label(tree, side, "GraphSelectionHelp", [14.0, y, inner, 22.0], "Select a node to inspect its values.", 11.0, pk::MUTED, FontKind::Sans);
        return;
    };
    let axes = match &selected.kind {
        Kind::Color(rgb) => {
            swatch(tree, side, "GraphSelectionSwatch", [w - 39.0, y - 20.0, 25.0, 14.0], *rgb, 3.0);
            &["R", "G", "B"][..]
        }
        Kind::Float(_) => &["Value"][..],
        Kind::Time => &["Sec"][..],
        Kind::Sample(slot) => {
            let cell = (inner - 4.0) * 0.5;
            for (index, name) in ["Albedo", "Normal", "ORM", "Emissive"].into_iter().enumerate() {
                let rect = [14.0 + (cell + 4.0) * (index % 2) as f32, y + 26.0 * (index / 2) as f32, cell, 23.0];
                button(tree, state, side, &format!("GraphSlot_{index}"), rect, name, None, editable(state), SLOTS[index] == *slot);
            }
            let help = if *slot == Slot::Orm { "R · AO     G · Roughness     B · Metallic" } else { "Uses material UV unless connected." };
            label(tree, side, "GraphSlotHelp", [14.0, y + 51.0, inner, 20.0], help, 10.5, pk::MUTED, FontKind::Sans);
            return;
        }
        Kind::Channel(channel) => {
            let cell = (inner - 8.0) / 3.0;
            for (index, name) in ["R", "G", "B"].into_iter().enumerate() {
                button(tree, state, side, &format!("GraphChannel_{index}"), [14.0 + (cell + 4.0) * index as f32, y, cell, 25.0], name, None, editable(state), CHANNELS[index] == *channel);
            }
            return;
        }
        Kind::Custom(spec) => {
            ext_ui::draw_custom_inspector(tree, state, doc, side, spec, y, inner, h);
            return;
        }
        Kind::SubGraph(r) => {
            ext_ui::draw_subgraph_inspector(tree, state, doc, side, r, y, inner);
            return;
        }
        Kind::Pbr => {
            let help = label(tree, side, "GraphSelectionHelp", [14.0, y, inner, 88.0], "Connect Base Color. Other inputs inherit the material. Normal uses encoded tangent-space RGB. Optional: Clearcoat, Clearcoat Roughness, Anisotropy, Subsurface.", 11.0, pk::MUTED, FontKind::Sans);
            tree.get_mut(help).unwrap().style.ellipsis = false;
            return;
        }
        _ => {
            label(tree, side, "GraphSelectionHelp", [14.0, y, inner, 22.0], "Adjust this node through its inputs.", 11.0, pk::MUTED, FontKind::Sans);
            return;
        }
    };
    let cell = (inner - (axes.len() - 1) as f32 * 5.0) / axes.len() as f32;
    for (axis, name) in axes.iter().enumerate() {
        let Some(value) = doc.value(axis) else { continue };
        let x = 14.0 + (cell + 5.0) * axis as f32;
        let id = format!("GraphValue_{axis}");
        let editing = doc.number.as_ref().filter(|number| number.axis == axis);
        let field = child(tree, side, id.as_str(), WidgetKind::Panel, [x, y, cell, 27.0],
            UiStyle { fill_color: pk::INPUT, border_color: if editing.is_some() { pk::ACCENT } else if state.hovered == id { pk::DIM } else { pk::INPUT_BORDER }, border_width: 1.0, corner_radius: 3.0, clip_children: true, ..Default::default() });
        tree.get_mut(field).unwrap().accessible_label = Some((*name).into());
        let value_x = if axes.len() == 1 { 49.0 } else { 17.0 };
        label(tree, field, "GraphAxis", [6.0, 0.0, value_x - 6.0, 27.0], *name, 10.5, pk::MUTED, FontKind::SansSemibold);
        let value = editing.map_or_else(|| format!("{value:.3}"), |number| {
            if state.ime_preedit.is_empty() { number.text.clone() }
            else if number.replace { state.ime_preedit.clone() }
            else { format!("{}{}", number.text, state.ime_preedit) }
        });
        label(tree, field, "GraphNumber", [value_x, 0.0, cell - value_x - 3.0, 27.0], value, 11.0, pk::HI, FontKind::Mono);
    }
    let help = if selected.kind == Kind::Time { "Drag to scrub · Preview only" } else { "Click to type · Drag to adjust" };
    label(tree, side, "GraphValueHelp", [14.0, y + 29.0, inner, 21.0], help, 10.5, pk::MUTED, FontKind::Sans);
}

fn confirm(tree: &mut UiTree, state: &EditorState, root: UiNodeId, width: f32, height: f32, action: Confirm) {
    let backdrop = child(tree, root, "GraphConfirmation", WidgetKind::Panel, [0.0, 0.0, width, height],
        UiStyle { fill_color: with_alpha(pk::TITLE, 0.72), corner_radius: 0.0, popup: true, ..Default::default() });
    let w = (width - 20.0).clamp(0.0, 386.0);
    let h = 146.0;
    let modal = child(tree, backdrop, "GraphConfirmPanel", WidgetKind::Panel, [(width - w) * 0.5, ((height - h) * 0.5).max(0.0), w, h],
        UiStyle { fill_color: pk::POPOVER, border_color: pk::DIM, border_width: 1.0, corner_radius: 6.0, clip_children: true, ..Default::default() });
    label(tree, modal, "GraphConfirmTitle", [17.0, 10.0, w - 34.0, 27.0], "Save changes to Material Graph?", 14.0, pk::HI, FontKind::SansSemibold);
    let message = match action {
        Confirm::Close => "Choose what to do with your draft before closing.",
        Confirm::Reload => "Reloading replaces the draft with the version on disk.",
        Confirm::Quit => "Choose what to do with your draft before quitting.",
    };
    let copy = label(tree, modal, "GraphConfirmText", [17.0, 38.0, w - 34.0, 44.0], message, 12.0, pk::TEXT, FontKind::Sans);
    tree.get_mut(copy).unwrap().style.ellipsis = false;
    let x = (w - 276.0).max(10.0);
    button(tree, state, modal, "GraphCancel", [x, 101.0, 66.0, 29.0], "Cancel", None, true, false);
    button(tree, state, modal, "GraphDiscard", [x + 73.0, 101.0, 72.0, 29.0], "Discard", None, true, false);
    button(tree, state, modal, "GraphSaveChanges", [x + 152.0, 101.0, 109.0, 29.0], "Save changes", None, editable(state), editable(state));
}

pub(super) fn build(state: &EditorState, doc: &Document, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("GraphWorkspace", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), fill_color: pk::TITLE, clip_children: true, corner_radius: 0.0, ..Default::default() });
    tree.set_root(root);
    let y = top(&mut tree, state, doc, root, width);
    let side = (width * 0.266).min(252.0).max(182.0).min(width * 0.52);
    let w = (width - side - 1.0).max(0.0);
    let h = (height - y - FOOT_H).max(0.0);
    let canvas = panel(&mut tree, root, "GraphCanvas", [0.0, y, w, h], pk::CANVAS, true);
    draw_graph(&mut tree, state, doc, canvas, UiRect { x: 0.0, y, width: w, height: h });
    sidebar(&mut tree, state, doc, root, [w + 1.0, y, side, h]);
    let foot = panel(&mut tree, root, "GraphFooter", [0.0, y + h, width, FOOT_H], pk::TITLE, true);
    let hint = if matches!(doc.drag, Some(Drag::Wire { .. })) { "Drop on a matching input · Esc to cancel" }
        else { "Drag to pan · Scroll to zoom · Connect output to input · Right-click input to disconnect" };
    label(&mut tree, foot, "GraphHint", [12.0, 0.0, width - 78.0, FOOT_H], hint, 11.0, pk::MUTED, FontKind::Sans);
    let zoom = label(&mut tree, foot, "GraphZoom", [width - 61.0, 0.0, 48.0, FOOT_H], format!("{:.0}%", doc.zoom * 100.0), 11.0, pk::TEXT, FontKind::Mono);
    tree.get_mut(zoom).unwrap().style.text_align = TextAlign::Right;
    if let Some(action) = doc.confirm { confirm(&mut tree, state, root, width, height, action); }
    tree.compute_layout(width, height);
    tree
}

pub(super) fn fit(doc: &mut Document, canvas: UiRect) {
    if doc.graph.nodes.is_empty() || canvas.width <= 0.0 || canvas.height <= 0.0 { return; }
    let (mut min, mut max) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for node in &doc.graph.nodes {
        min[0] = min[0].min(node.at[0]);
        min[1] = min[1].min(node.at[1]);
        max[0] = max[0].max(node.at[0] + NODE_W);
        max[1] = max[1].max(node.at[1] + node_height(doc, node));
    }
    let [w, h] = [canvas.width, canvas.height];
    doc.zoom = (((w - 64.0) / (max[0] - min[0])).min((h - 64.0) / (max[1] - min[1]))).clamp(0.5, 1.75);
    doc.pan = [(w - (min[0] + max[0]) * doc.zoom) * 0.5, (h - (min[1] + max[1]) * doc.zoom) * 0.5];
}
