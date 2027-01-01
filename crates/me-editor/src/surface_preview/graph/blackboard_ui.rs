//! Collapsible left Blackboard panel for Shader Graph v4 properties and keywords.
use super::{Document, EditorState, editable, input, view};
use crate::{kit, theme_ext::{pk, with_alpha}};
use me_asset::surface_shader::graph::{GraphKeyword, GraphProperty, GraphPropertyKind, Kind, Port};
use me_ui::{FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(super) const PANEL_W: f32 = 228.0;
const PROP_TYPES: [&str; 8] = ["Float", "Range", "Color", "HDR", "Vec2", "Vec3", "Vec4", "Bool"];

fn next_prop_name(doc: &Document, prefix: &str) -> String {
    for i in 1..1000 {
        let candidate = format!("{prefix}_{i}");
        if doc.graph.properties.iter().all(|p| p.name != candidate) {
            return candidate;
        }
    }
    format!("{prefix}_{}", doc.graph.properties.len() + 1)
}

fn next_keyword_name(doc: &Document) -> String {
    for i in 1..1000 {
        let candidate = format!("KEYWORD_{i}");
        if doc.graph.keywords.iter().all(|k| k.name != candidate) {
            return candidate;
        }
    }
    format!("KEYWORD_{}", doc.graph.keywords.len() + 1)
}

pub(super) fn make_default_property(index: usize, doc: &Document) -> Option<GraphProperty> {
    let (prefix, display_prefix, kind) = match index {
        0 => ("Float", "Float", GraphPropertyKind::Float(0.5)),
        1 => ("Range", "Range", GraphPropertyKind::Range { value: 0.5, min: 0.0, max: 1.0, power: 1.0 }),
        2 => ("Color", "Color", GraphPropertyKind::Color([0.85, 0.45, 0.25, 1.0])),
        3 => ("Hdr", "HDR Color", GraphPropertyKind::HdrColor { color: [1.0, 0.7, 0.3], intensity: 2.0 }),
        4 => ("Vec2", "Vec2", GraphPropertyKind::Vec2([1.0, 1.0])),
        5 => ("Vec3", "Vec3", GraphPropertyKind::Vec3([0.0, 1.0, 0.0])),
        6 => ("Vec4", "Vec4", GraphPropertyKind::Vec4([0.0, 0.0, 0.0, 1.0])),
        7 => ("Toggle", "Bool", GraphPropertyKind::Bool(false)),
        _ => return None,
    };
    let name = next_prop_name(doc, prefix);
    let display_name = format!("{display_prefix} {}", name.rsplit('_').next().unwrap_or("1"));
    Some(GraphProperty {
        name,
        display_name,
        group: "Surface".into(),
        tooltip: String::new(),
        exposed: true,
        kind,
    })
}

fn step_property(prop: &mut GraphProperty, axis: usize, delta: f32) -> bool {
    let step = |v: &mut f32, d: f32, lo: Option<f32>, hi: Option<f32>| {
        let mut next = ((*v + d) * 100.0).round() * 0.01;
        if let Some(min) = lo { next = next.max(min); }
        if let Some(max) = hi { next = next.min(max); }
        if (*v - next).abs() > f32::EPSILON { *v = next; true } else { false }
    };
    match &mut prop.kind {
        GraphPropertyKind::Float(v) if axis == 0 => step(v, delta, None, None),
        GraphPropertyKind::Range { value, min, max, .. } if axis == 0 => step(value, delta, Some(*min), Some(*max)),
        GraphPropertyKind::Color(c) if axis < 4 => step(&mut c[axis], delta, Some(0.0), Some(1.0)),
        GraphPropertyKind::HdrColor { color, intensity } => {
            if axis < 3 { step(&mut color[axis], delta, Some(0.0), Some(1.0)) }
            else if axis == 3 { step(intensity, delta, Some(0.0), Some(16.0)) }
            else { false }
        }
        GraphPropertyKind::Vec2(v) if axis < 2 => step(&mut v[axis], delta, None, None),
        GraphPropertyKind::Vec3(v) if axis < 3 => step(&mut v[axis], delta, None, None),
        GraphPropertyKind::Vec4(v) if axis < 4 => step(&mut v[axis], delta, None, None),
        _ => false,
    }
}

pub(super) fn handle_click(doc: &mut Document, name: &str, canvas: Option<UiRect>) -> bool {
    if !name.starts_with("GraphBB") {
        return false;
    }
    if let Some(idx) = name.strip_prefix("GraphBBAdd_").and_then(|s| s.parse::<usize>().ok()) {
        if let Some(prop) = make_default_property(idx, doc) {
            let before = doc.graph.clone();
            let pname = prop.name.clone();
            doc.graph.properties.push(prop);
            doc.changed(before);
            doc.notice = format!("Added property '{pname}'");
        }
        return true;
    }
    if let Some(idx) = name.strip_prefix("GraphBBSpawn_").and_then(|s| s.parse::<usize>().ok()) {
        if let (Some(prop), Some(rect)) = (doc.graph.properties.get(idx).cloned(), canvas) {
            input::add(doc, Kind::Property(prop.name), rect);
        }
        return true;
    }
    if let Some(idx) = name.strip_prefix("GraphBBDel_").and_then(|s| s.parse::<usize>().ok()) {
        if idx < doc.graph.properties.len() {
            let before = doc.graph.clone();
            let removed = doc.graph.properties.remove(idx).name;
            let dead_ids: Vec<u32> = doc.graph.nodes.iter()
                .filter_map(|n| matches!(&n.kind, Kind::Property(p) if p == &removed).then_some(n.id))
                .collect();
            doc.graph.nodes.retain(|n| !dead_ids.contains(&n.id));
            doc.graph.links.retain(|l| !dead_ids.contains(&l.from) && !dead_ids.contains(&l.to));
            doc.selected_nodes.retain(|id| !dead_ids.contains(id));
            if doc.selection.is_some_and(|id| dead_ids.contains(&id)) {
                doc.select(doc.selected_nodes.iter().copied().next());
            }
            doc.changed(before);
            doc.notice = format!("Removed property '{removed}'");
        }
        return true;
    }
    if let Some(idx) = name.strip_prefix("GraphBBBool_").and_then(|s| s.parse::<usize>().ok()) {
        let before = doc.graph.clone();
        if let Some(GraphProperty { kind: GraphPropertyKind::Bool(b), .. }) = doc.graph.properties.get_mut(idx) {
            *b = !*b;
            doc.changed_property_value(before);
        }
        return true;
    }
    if let Some(rest) = name.strip_prefix("GraphBBInc_").or_else(|| name.strip_prefix("GraphBBDec_")) {
        let delta = if name.starts_with("GraphBBInc_") { 0.1 } else { -0.1 };
        if let Some((i_str, a_str)) = rest.split_once('_')
            && let (Ok(idx), Ok(axis)) = (i_str.parse::<usize>(), a_str.parse::<usize>())
        {
            let before = doc.graph.clone();
            if let Some(prop) = doc.graph.properties.get_mut(idx)
                && step_property(prop, axis, delta)
            {
                doc.changed_property_value(before);
            }
        }
        return true;
    }
    if name == "GraphBBKwAdd" {
        let before = doc.graph.clone();
        let kw_name = next_keyword_name(doc);
        doc.graph.keywords.push(GraphKeyword {
            name: kw_name.clone(),
            display_name: kw_name.clone(),
            default_enabled: false,
        });
        doc.changed(before);
        doc.notice = format!("Added keyword '{kw_name}'");
        return true;
    }
    if let Some(idx) = name.strip_prefix("GraphBBKwToggle_").and_then(|s| s.parse::<usize>().ok()) {
        let before = doc.graph.clone();
        if let Some(kw) = doc.graph.keywords.get_mut(idx) {
            kw.default_enabled = !kw.default_enabled;
            doc.changed(before);
        }
        return true;
    }
    if let Some(idx) = name.strip_prefix("GraphBBKwSpawn_").and_then(|s| s.parse::<usize>().ok()) {
        if let (Some(kw), Some(rect)) = (doc.graph.keywords.get(idx).cloned(), canvas) {
            input::add(doc, Kind::KeywordBranch(kw.name), rect);
        }
        return true;
    }
    if let Some(idx) = name.strip_prefix("GraphBBKwDel_").and_then(|s| s.parse::<usize>().ok()) {
        if idx < doc.graph.keywords.len() {
            let before = doc.graph.clone();
            let removed = doc.graph.keywords.remove(idx).name;
            doc.changed(before);
            doc.notice = format!("Removed keyword '{removed}'");
        }
        return true;
    }
    false
}

fn kind_summary(kind: &GraphPropertyKind) -> String {
    match kind {
        GraphPropertyKind::Float(v) => format!("{v:.2}"),
        GraphPropertyKind::Range { value, min, max, .. } => format!("{value:.2} [{min:.1}..{max:.1}]"),
        GraphPropertyKind::Color([r, g, b, a]) => format!("({r:.2}, {g:.2}, {b:.2}, {a:.2})"),
        GraphPropertyKind::HdrColor { color: [r, g, b], intensity } => format!("({r:.2},{g:.2},{b:.2})×{intensity:.1}"),
        GraphPropertyKind::Vec2([x, y]) => format!("({x:.2}, {y:.2})"),
        GraphPropertyKind::Vec3([x, y, z]) => format!("({x:.2}, {y:.2}, {z:.2})"),
        GraphPropertyKind::Vec4([x, y, z, w]) => format!("({x:.2}, {y:.2}, {z:.2}, {w:.2})"),
        GraphPropertyKind::Bool(b) => if *b { "true".into() } else { "false".into() },
    }
}

fn kind_badge(kind: &GraphPropertyKind) -> (&'static str, [f32; 4]) {
    match kind.port() {
        Port::Float => if matches!(kind, GraphPropertyKind::Range { .. }) { ("Rng", pk::IC_FONT) } else { ("F32", pk::IC_FONT) },
        Port::Vec2 => ("V2", pk::IC_CANVAS),
        Port::Rgb => ("V3", pk::IC_IMAGE),
        Port::Vec4 => if matches!(kind, GraphPropertyKind::HdrColor { .. }) { ("HDR", pk::WARN) }
            else if matches!(kind, GraphPropertyKind::Color(_)) { ("Col", pk::IC_LIGHT) } else { ("V4", pk::IC_LIGHT) },
        Port::Bool => ("Bool", [0.85, 0.42, 0.62, 1.0]),
    }
}

pub(super) fn draw_panel(
    tree: &mut UiTree,
    state: &EditorState,
    doc: &Document,
    root: UiNodeId,
    rect: [f32; 4],
) {
    let [_, _, w, h] = rect;
    let can_edit = editable(state);
    let panel = view::panel(tree, root, "GraphBlackboard", rect, pk::SIDE, true);
    let right_line = view::panel(tree, panel, "GraphBBRule", [w - 1.0, 0.0, 1.0, h], pk::LINE, false);
    tree.get_mut(right_line).unwrap().style.hit_test_transparent = true;

    let inner = (w - 16.0).max(40.0);
    let mut y = 8.0;
    view::label(tree, panel, "GraphBBTitle", [8.0, y, inner, 20.0], "Blackboard", 12.5, pk::HI, FontKind::SansSemibold);
    y += 22.0;

    // 4x2 grid of Add Property buttons.
    let btn_w = (inner - 9.0) * 0.25;
    for (i, label) in PROP_TYPES.iter().enumerate() {
        let col = (i % 4) as f32;
        let row = (i / 4) as f32;
        view::button(
            tree,
            state,
            panel,
            &format!("GraphBBAdd_{i}"),
            [8.0 + col * (btn_w + 3.0), y + row * 22.0, btn_w, 20.0],
            label,
            None,
            can_edit,
            false,
        );
    }
    y += 49.0;

    let used_floats: usize = doc.graph.properties.iter().map(|p| p.kind.float_count()).sum();
    view::label(
        tree,
        panel,
        "GraphBBHdr",
        [8.0, y, inner, 16.0],
        format!("Properties ({used_floats}/16 floats)"),
        10.0,
        pk::MUTED,
        FontKind::SansSemibold,
    );
    y += 18.0;

    if doc.graph.properties.is_empty() {
        view::label(tree, panel, "GraphBBEmpty", [8.0, y, inner, 18.0], "Add properties above to expose uniforms.", 10.0, pk::DIM, FontKind::Sans);
        y += 22.0;
    }
    for (i, prop) in doc.graph.properties.iter().enumerate() {
        if y + 44.0 > h - 108.0 {
            break;
        }
        let card = tree.spawn(
            format!("GraphBBProp_{i}"),
            WidgetKind::Panel,
            UiStyle {
                absolute_pos: Some([8.0, y]),
                width: Some(inner),
                height: Some(40.0),
                fill_color: pk::INPUT,
                border_color: pk::LINE,
                border_width: 1.0,
                corner_radius: 3.0,
                clip_children: true,
                ..Default::default()
            },
        );
        tree.add_child(panel, card);
        let (badge, bcol) = kind_badge(&prop.kind);
        let pill = view::panel(tree, card, "GraphBBBadge", [4.0, 4.0, 30.0, 14.0], with_alpha(bcol, 0.22), true);
        tree.get_mut(pill).unwrap().style.corner_radius = 2.0;
        let bl = view::label(tree, pill, "GraphBBBadgeText", [1.0, 0.0, 28.0, 14.0], badge, 9.0, bcol, FontKind::SansSemibold);
        tree.get_mut(bl).unwrap().style.text_align = TextAlign::Center;
        view::label(tree, card, "GraphBBPropName", [38.0, 2.0, (inner - 84.0).max(20.0), 17.0], &prop.name, 10.5, pk::HI, FontKind::SansSemibold);
        view::button(tree, state, card, &format!("GraphBBSpawn_{i}"), [inner - 42.0, 2.0, 19.0, 17.0], "+", None, can_edit, false);
        view::button(tree, state, card, &format!("GraphBBDel_{i}"), [inner - 21.0, 2.0, 19.0, 17.0], "×", None, can_edit, false);

        if matches!(prop.kind, GraphPropertyKind::Bool(true | false)) {
            let is_on = matches!(prop.kind, GraphPropertyKind::Bool(true));
            view::button(tree, state, card, &format!("GraphBBBool_{i}"), [4.0, 21.0, inner - 8.0, 16.0], if is_on { "True" } else { "False" }, None, can_edit, is_on);
        } else {
            view::button(tree, state, card, &format!("GraphBBDec_{i}_0"), [4.0, 21.0, 19.0, 16.0], "-", None, can_edit, false);
            let val_txt = view::label(tree, card, "GraphBBVal", [26.0, 21.0, (inner - 52.0).max(20.0), 16.0], kind_summary(&prop.kind), 9.5, pk::TEXT, FontKind::Mono);
            tree.get_mut(val_txt).unwrap().style.text_align = TextAlign::Center;
            view::button(tree, state, card, &format!("GraphBBInc_{i}_0"), [inner - 23.0, 21.0, 19.0, 16.0], "+", None, can_edit, false);
        }
        y += 44.0;
    }

    y += 6.0;
    let kw_hdr_w = (inner - 64.0).max(20.0);
    view::label(tree, panel, "GraphBBKwHdr", [8.0, y, kw_hdr_w, 20.0], "Keywords", 10.5, pk::MUTED, FontKind::SansSemibold);
    view::button(tree, state, panel, "GraphBBKwAdd", [8.0 + kw_hdr_w + 4.0, y, 60.0, 20.0], "+ Key", None, can_edit, false);
    y += 24.0;
    for (i, kw) in doc.graph.keywords.iter().enumerate() {
        if y + 24.0 > h - 6.0 {
            break;
        }
        let name_w = (inner - 76.0).max(24.0);
        let kw_lbl = kit::text(tree, "GraphBBKwName", &kw.name, 10.0, pk::HI, FontKind::Mono, Some(name_w));
        let style = &mut tree.get_mut(kw_lbl).unwrap().style;
        style.absolute_pos = Some([8.0, y + 3.0]);
        style.height = Some(18.0);
        style.ellipsis = true;
        tree.add_child(panel, kw_lbl);
        view::button(tree, state, panel, &format!("GraphBBKwToggle_{i}"), [8.0 + name_w + 2.0, y, 30.0, 20.0], if kw.default_enabled { "On" } else { "Off" }, None, can_edit, kw.default_enabled);
        view::button(tree, state, panel, &format!("GraphBBKwSpawn_{i}"), [8.0 + name_w + 34.0, y, 19.0, 20.0], "+", None, can_edit, false);
        view::button(tree, state, panel, &format!("GraphBBKwDel_{i}"), [8.0 + name_w + 55.0, y, 19.0, 20.0], "×", None, can_edit, false);
        y += 24.0;
    }
}
