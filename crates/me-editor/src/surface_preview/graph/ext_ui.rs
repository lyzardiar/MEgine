//! UI builders for `.mgraph.ron` Inspector, SubGraph interface bar, and Custom/SubGraph node panels.
use super::{Document, EditorState, TextTarget, editable, view};
use crate::{kit, project_panel::preview_stamp::FileStamp, theme_ext::{pk, with_alpha}};
use me_asset::surface_shader::graph::{
    CustomFunctionSpec, MAX_CUSTOM_INPUTS, MAX_SUBGRAPH_INPUTS, SubGraphAsset, SubGraphRef,
};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{io::Read, path::{Path, PathBuf}};

const ROW_H: f32 = 22.0;
const BAR_PAD: f32 = 3.0;
const PRESETS: [&str; 3] = ["Remap", "Posterize", "Gray"];
pub(super) const SUBGRAPH_PICK_PAGE: usize = 6;

pub(in crate::surface_preview) struct CachedSubGraphSummary {
    path: PathBuf,
    stamp: FileStamp,
    summary: Result<String, String>,
}

fn load_subgraph_summary(state: &EditorState, path: &Path) -> Result<String, String> {
    let observed = FileStamp::observe(path);
    if let Some(stamp) = observed
        && let Some(cached) = state.surface_preview.subgraph_summary.borrow().as_ref()
        && cached.path == path
        && cached.stamp == stamp
    {
        return cached.summary.clone();
    }
    let max_bytes = me_asset::surface_shader::MAX_BYTES as u64;
    let mut file = me_project::open_plain_file(path, false, false)
        .map_err(|e| format!("Could not read SubGraph: {e}"))?;
    let open_stamp = FileStamp::from_open(&file).or(observed);
    let mut text = String::new();
    (&mut file)
        .take(max_bytes + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("Could not read SubGraph: {e}"))?;
    let summary = if text.len() as u64 > max_bytes {
        Err("SubGraph source exceeds 256 KiB.".into())
    } else {
        SubGraphAsset::from_ron(&text).map(|asset| {
            let mut lines = vec![format!("Name: {}", asset.name), format!("Output: {}", asset.output.label())];
            if asset.inputs.is_empty() {
                lines.push("Inputs: (none)".into());
            } else {
                lines.push("Inputs:".into());
                for port in &asset.inputs {
                    lines.push(format!("  {} : {}", port.name, port.port.label()));
                }
            }
            lines.push(format!("Nodes: {}", asset.nodes.len()));
            lines.join("\n")
        })
    };
    if let Some(stamp) = open_stamp {
        *state.surface_preview.subgraph_summary.borrow_mut() = Some(CachedSubGraphSummary {
            path: path.to_owned(),
            stamp,
            summary: summary.clone(),
        });
    }
    summary
}

pub(in crate::surface_preview) fn build_inspector(
    tree: &mut UiTree,
    state: &EditorState,
    path: &Path,
    content: UiNodeId,
    inner: f32,
    error: Option<&str>,
) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let title = kit::text(tree, "SurfacePreviewTitle", &name, 14.0, pk::TEXT, FontKind::SansSemibold, Some(inner));
    tree.add_child(content, title);
    let info = kit::text(tree, "SurfacePreviewInfo", "Material SubGraph (.mgraph.ron)", 12.0, pk::MUTED, FontKind::Sans, Some(inner));
    tree.add_child(content, info);
    for (action, label) in [("Graph", "Open SubGraph"), ("Edit", "Edit RON")] {
        let row = kit::row(tree, format!("SurfacePreview{action}::row"), 23.0, 0.0, [0.0; 2]);
        let btn = kit::text_btn(tree, state, &super::super::control(action, path), None, label, false, 23.0, true, false, pk::TEXT);
        tree.add_child(row, btn);
        tree.add_child(content, row);
    }
    let (status, warn) = match error {
        Some(err) => (err.to_owned(), true),
        None => match load_subgraph_summary(state, path) {
            Ok(summary) => (summary, false),
            Err(err) => (err, true),
        },
    };
    let h = kit::wrapped_text_height(&status, 11.5, FontKind::Mono, inner).max(20.0);
    let msg = tree.spawn("SurfacePreviewDiagnostic", WidgetKind::Label { text: status, font_size: 11.5 }, UiStyle {
        width: Some(inner),
        height: Some(h),
        font: FontKind::Mono,
        text_align: TextAlign::Left,
        text_color: if warn { pk::WARN } else { pk::TEXT },
        flex_shrink: 0.0,
        ..Default::default()
    });
    tree.add_child(content, msg);
}

fn text_box(
    tree: &mut UiTree,
    state: &EditorState,
    doc: &Document,
    parent: UiNodeId,
    name: &str,
    rect: [f32; 4],
    target: TextTarget,
    fallback: &str,
    font: FontKind,
    multiline: bool,
) {
    let active = doc.text_field.as_ref().filter(|f| f.target == target);
    let display = match active {
        Some(f) if state.ime_preedit.is_empty() => f.text.clone(),
        Some(f) if f.replace => state.ime_preedit.clone(),
        Some(f) => format!("{}{}", f.text, state.ime_preedit),
        None => fallback.to_owned(),
    };
    let border = if active.is_some() { pk::ACCENT } else if state.hovered == name { pk::DIM } else { pk::INPUT_BORDER };
    let field = tree.spawn(name, WidgetKind::Panel, UiStyle {
        absolute_pos: Some([rect[0], rect[1]]),
        width: Some(rect[2].max(0.0)),
        height: Some(rect[3].max(0.0)),
        fill_color: pk::INPUT,
        border_color: border,
        border_width: 1.0,
        corner_radius: 3.0,
        clip_children: true,
        ..Default::default()
    });
    tree.add_child(parent, field);
    let pad_y = if multiline { 4.0 } else { 0.0 };
    let lbl = view::label(tree, field, &format!("{name}::text"), [5.0, pad_y, (rect[2] - 10.0).max(0.0), (rect[3] - pad_y * 2.0).max(0.0)], display, 10.5, pk::HI, font);
    let style = &mut tree.get_mut(lbl).unwrap().style;
    style.ellipsis = !multiline;
    if multiline { style.text_align = TextAlign::Left; }
}

pub(super) fn draw_subgraph_bar(
    tree: &mut UiTree,
    state: &EditorState,
    doc: &Document,
    root: UiNodeId,
    top_y: f32,
    width: f32,
) -> f32 {
    let Some(meta) = &doc.subgraph else { return 0.0 };
    let can_edit = editable(state);
    let mut x = 54.0;
    let mut y = BAR_PAD;
    let max_w = (width - 20.0).max(24.0);
    let mut place = |w: f32| {
        let w = w.min(max_w);
        if x + w + 10.0 > width && x > 10.0 {
            x = 10.0;
            y += ROW_H + 3.0;
        }
        let rect = [x, y, w, ROW_H];
        x += w + 4.0;
        rect
    };

    let name_rect = place(132.0);
    let out_label = format!("Out: {}", meta.output.label());
    let out_rect = place(kit::text_btn_width("Out: Float", false, false).max(68.0));
    let add_rect = place(kit::text_btn_width("+ Input", false, false).max(62.0));
    let mut chips = Vec::with_capacity(meta.inputs.len());
    for (i, p) in meta.inputs.iter().enumerate() {
        let rect = place(148.0);
        chips.push((i, p, rect));
    }
    let bar_h = y + ROW_H + BAR_PAD;
    let bar = view::panel(tree, root, "GraphSubInterfaceBar", [0.0, top_y, width, bar_h], pk::MENU_BAR, true);
    view::label(tree, bar, "GraphSubInterfaceLabel", [11.0, BAR_PAD, 41.0, ROW_H], "Iface", 11.0, pk::MUTED, FontKind::SansSemibold);
    text_box(tree, state, doc, bar, "GraphSubName", name_rect, TextTarget::SubGraphName, &meta.name, FontKind::Sans, false);
    view::button(tree, state, bar, "GraphSubOutType", out_rect, &out_label, None, can_edit, false);
    view::button(tree, state, bar, "GraphSubAddInput", add_rect, "+ Input", None, can_edit && meta.inputs.len() < MAX_SUBGRAPH_INPUTS, false);
    for (i, p, [cx, cy, cw, ch]) in chips {
        let del_w = 20.0;
        let ty_w = 44.0;
        let name_w = (cw - del_w - ty_w - 4.0).max(28.0);
        text_box(tree, state, doc, bar, &format!("GraphSubInName_{i}"), [cx, cy, name_w, ch], TextTarget::SubGraphInputName(i), &p.name, FontKind::Mono, false);
        view::button(tree, state, bar, &format!("GraphSubInType_{i}"), [cx + name_w + 2.0, cy, ty_w, ch], p.port.label(), None, can_edit, false);
        view::button(tree, state, bar, &format!("GraphSubInDel_{i}"), [cx + name_w + ty_w + 4.0, cy, del_w, ch], "×", None, can_edit, false);
    }
    bar_h
}

pub(super) fn draw_subgraph_add_buttons(
    doc: &Document,
    width: f32,
    mut x: f32,
    mut y: f32,
    can_add: bool,
) -> (Vec<(String, String, [f32; 4], bool)>, f32) {
    let mut out = Vec::new();
    let Some(meta) = &doc.subgraph else { return (out, y + 26.0) };
    for (i, port) in meta.inputs.iter().enumerate() {
        let lbl = format!("In: {}", port.name);
        let w = kit::text_btn_width(&lbl, false, false).min((width - 20.0).max(24.0));
        if x + w + 10.0 > width && x > 10.0 {
            x = 10.0;
            y += 25.0;
        }
        out.push((format!("GraphAddSubIn_{i}"), lbl, [x, y, w, 22.0], can_add));
        x += w + 4.0;
    }
    (out, y + 26.0)
}

pub(super) fn draw_custom_inspector(
    tree: &mut UiTree,
    state: &EditorState,
    doc: &Document,
    side: UiNodeId,
    spec: &CustomFunctionSpec,
    mut y: f32,
    inner: f32,
    side_h: f32,
) {
    let can_edit = editable(state);
    let compact = side_h - y < 150.0 + spec.inputs.len() as f32 * 22.0;
    let (name_h, name_step, pre_h, pre_step, hdr_h, hdr_step, in_h, in_step, expr_hdr_gap) = if compact {
        (20.0, 22.0, 18.0, 20.0, 17.0, 19.0, 17.0, 18.0, 0.0)
    } else {
        (23.0, 27.0, 20.0, 24.0, 20.0, 23.0, 20.0, 22.0, 2.0)
    };
    let out_w = 72.0;
    let name_w = (inner - out_w - 4.0).max(40.0);
    text_box(tree, state, doc, side, "GraphCustomName", [14.0, y, name_w, name_h], TextTarget::CustomName, &spec.name, FontKind::Sans, false);
    view::button(tree, state, side, "GraphCustomOutput", [14.0 + name_w + 4.0, y, out_w, name_h], spec.output.label(), None, can_edit, false);
    y += name_step;

    let preset_w = (inner - 8.0) / 3.0;
    for (i, name) in PRESETS.iter().enumerate() {
        view::button(tree, state, side, &format!("GraphCustomPreset_{i}"), [14.0 + (preset_w + 4.0) * i as f32, y, preset_w, pre_h], name, None, can_edit, false);
    }
    y += pre_step;

    view::label(tree, side, "GraphCustomInHdr", [14.0, y, inner - 66.0, hdr_h], "Inputs", 10.5, pk::MUTED, FontKind::SansSemibold);
    view::button(tree, state, side, "GraphCustomAddInput", [14.0 + inner - 60.0, y, 60.0, hdr_h], "+ Input", None, can_edit && spec.inputs.len() < MAX_CUSTOM_INPUTS, false);
    y += hdr_step;

    for (i, port) in spec.inputs.iter().enumerate() {
        let del_w = 20.0;
        let ty_w = 46.0;
        let nw = (inner - del_w - ty_w - 4.0).max(32.0);
        text_box(tree, state, doc, side, &format!("GraphCustomInName_{i}"), [14.0, y, nw, in_h], TextTarget::CustomInputName(i), &port.name, FontKind::Mono, false);
        view::button(tree, state, side, &format!("GraphCustomInType_{i}"), [14.0 + nw + 2.0, y, ty_w, in_h], port.port.label(), None, can_edit, false);
        view::button(tree, state, side, &format!("GraphCustomInDel_{i}"), [14.0 + nw + ty_w + 4.0, y, del_w, in_h], "×", None, can_edit, false);
        y += in_step;
    }

    y += expr_hdr_gap;
    view::label(tree, side, "GraphCustomExprHdr", [14.0, y, inner - 56.0, hdr_h], "WGSL expr", 10.5, pk::MUTED, FontKind::SansSemibold);
    view::button(tree, state, side, "GraphCustomApply", [14.0 + inner - 52.0, y, 52.0, hdr_h], "Apply", None, can_edit, false);
    y += hdr_step;
    let expr_h = (side_h - y - 4.0).clamp(24.0, 128.0);
    text_box(tree, state, doc, side, "GraphCustomExpr", [14.0, y, inner, expr_h], TextTarget::CustomExpr, &spec.expr, FontKind::Mono, true);
}

pub(super) fn draw_subgraph_inspector(
    tree: &mut UiTree,
    state: &EditorState,
    doc: &Document,
    side: UiNodeId,
    r: &SubGraphRef,
    mut y: f32,
    inner: f32,
) {
    let can_edit = editable(state);
    let sync_w = 48.0;
    let path_w = (inner - sync_w - 4.0).max(40.0);
    text_box(tree, state, doc, side, "GraphSubRefPath", [14.0, y, path_w, 23.0], TextTarget::SubGraphPath, &r.path, FontKind::Mono, false);
    view::button(tree, state, side, "GraphSubRefSync", [14.0 + path_w + 4.0, y, sync_w, 23.0], "Sync", None, can_edit, false);
    y += 27.0;

    let sig = if r.inputs.is_empty() {
        format!("() -> {}", r.output.label())
    } else {
        let ins: Vec<_> = r.inputs.iter().map(|p| format!("{}: {}", p.name, p.port.label())).collect();
        format!("({}) -> {}", ins.join(", "), r.output.label())
    };
    let sig_h = kit::wrapped_text_height(&sig, 10.5, FontKind::Mono, inner).clamp(16.0, 44.0);
    let sig_lbl = view::label(tree, side, "GraphSubRefSig", [14.0, y, inner, sig_h], sig, 10.5, pk::MUTED, FontKind::Mono);
    tree.get_mut(sig_lbl).unwrap().style.ellipsis = false;
    y += sig_h + 4.0;
    if !r.path.is_empty() {
        view::button(tree, state, side, "GraphSubRefOpen", [14.0, y, inner, 22.0], "Open SubGraph", None, true, false);
        y += 26.0;
    }

    if doc.available_subgraphs.is_empty() {
        view::label(tree, side, "GraphSubPickEmpty", [14.0, y, inner, 20.0], "No .mgraph.ron files found.", 10.5, pk::MUTED, FontKind::Sans);
        return;
    }
    let total = doc.available_subgraphs.len();
    let pages = total.div_ceil(SUBGRAPH_PICK_PAGE).max(1);
    let page = doc.subgraph_pick_page.min(pages - 1);
    let start = page * SUBGRAPH_PICK_PAGE;
    if pages > 1 {
        let btn_w = 22.0;
        let label_w = 34.0;
        let hdr_w = (inner - btn_w * 2.0 - label_w - 8.0).max(40.0);
        view::label(tree, side, "GraphSubPickHdr", [14.0, y, hdr_w, 18.0], "Project SubGraphs", 10.5, pk::MUTED, FontKind::SansSemibold);
        let px = 14.0 + hdr_w + 4.0;
        view::button(tree, state, side, "GraphSubPickPrev", [px, y, btn_w, 18.0], "<", None, can_edit && page > 0, false);
        let pg_lbl = view::label(tree, side, "GraphSubPickPage", [px + btn_w + 2.0, y, label_w, 18.0], format!("{}/{pages}", page + 1), 10.0, pk::MUTED, FontKind::Mono);
        tree.get_mut(pg_lbl).unwrap().style.text_align = TextAlign::Center;
        view::button(tree, state, side, "GraphSubPickNext", [px + btn_w + label_w + 4.0, y, btn_w, 18.0], ">", None, can_edit && page + 1 < pages, false);
    } else {
        view::label(tree, side, "GraphSubPickHdr", [14.0, y, inner, 18.0], "Project SubGraphs", 10.5, pk::MUTED, FontKind::SansSemibold);
    }
    y += 20.0;
    for (offset, (guid, path)) in doc.available_subgraphs.iter().skip(start).take(SUBGRAPH_PICK_PAGE).enumerate() {
        let idx = start + offset;
        let label = path.rsplit('/').next().unwrap_or(path);
        let selected = (r.guid.is_some() && r.guid == *guid) || (r.guid.is_none() && r.path == *path);
        view::button(tree, state, side, &format!("GraphSubPick_{idx}"), [14.0, y, inner, 21.0], label, None, can_edit, selected);
        y += 23.0;
    }
}

pub(super) fn node_header_color(kind: &me_asset::surface_shader::graph::Kind, selected: bool) -> [f32; 4] {
    use me_asset::surface_shader::graph::Kind;
    if selected { return pk::SEL; }
    match kind {
        Kind::Custom(_) => with_alpha(pk::IC_LIGHT, 0.24),
        Kind::SubGraph(_) => with_alpha(pk::IC_PHYSICS, 0.24),
        Kind::SubGraphInput(_) | Kind::SubGraphOutput => with_alpha(pk::IC_CANVAS, 0.20),
        Kind::Property(_) => with_alpha(pk::OK, 0.24),
        Kind::KeywordBranch(_) => with_alpha(pk::WARN, 0.24),
        Kind::Pbr | Kind::Unlit | Kind::Tint => with_alpha(pk::ACCENT, 0.24),
        Kind::Sample(_) | Kind::TriplanarSample(_) => with_alpha(pk::IC_AUDIO, 0.22),
        Kind::ValueNoise | Kind::GradientNoise | Kind::Voronoi | Kind::FbmNoise
        | Kind::Checkerboard | Kind::Brick | Kind::CircleSdf | Kind::RoundedRectSdf => with_alpha(pk::IC_ANIM, 0.22),
        _ => pk::SIDE,
    }
}

pub(super) fn sidebar_reserve(doc: &Document, status_h: f32) -> f32 {
    let channel_bar = 22.0;
    match doc.selected_kind() {
        Some(me_asset::surface_shader::graph::Kind::Custom(spec)) => {
            262.0 + channel_bar + status_h + spec.inputs.len() as f32 * 22.0
        }
        Some(me_asset::surface_shader::graph::Kind::SubGraph(_)) => 298.0 + channel_bar + status_h,
        Some(me_asset::surface_shader::graph::Kind::Sample(_)) => 172.0 + channel_bar + status_h,
        _ => 152.0 + channel_bar + status_h,
    }
}
