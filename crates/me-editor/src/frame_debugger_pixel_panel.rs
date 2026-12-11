use super::*;
use crate::tool_state::frame_debugger_pixel_history::PixelFocus;
use me_render::frame_debugger::{PixelHistoryRow, PixelHistoryStatus, PixelHistoryValue};

const LINE_HEIGHT: f32 = 18.0;
const INSET: f32 = 8.0;

pub(super) fn pick_button(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let fd = &state.tools.frame_dbg;
    let history = &fd.pixel_history;
    let mode = if fd.pixel_readiness().is_err() { Button::Disabled }
        else if history.focus == PixelFocus::PickButton { Button::Pink } else { active(history.picking) };
    button(tree, parent, "Btn_FdPickPixel", "Pick Pixel", 75.0, mode, state);
}

pub(super) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32, h: f32) {
    let fd = &state.tools.frame_dbg;
    let history = &fd.pixel_history;
    let pane = node(tree, parent, "FdPixelHistory", UiStyle { width: Some(w), height: Some(h), gap: 0.0, clip_children: true, ..Default::default() });
    let scroll_node = node(tree, pane, "FdPixelHistoryScroll", UiStyle { width: Some(w), height: Some(h), gap: 0.0, clip_children: true, ..Default::default() });
    let body_w = (w - 2.0 * INSET).max(1.0);
    let rows = history.result.as_ref().map_or(&[][..], |result| result.rows.as_slice());
    let readable = rows.iter().filter(|row| matches!(row.status, PixelHistoryStatus::Value(_))).count();
    let status = if history.selected.is_none() { fd.pixel_readiness().err().unwrap_or("Pick a pixel in Color0 to view its Pass history").to_owned() }
        else if let Some(error) = &history.error { format!("Pixel readback failed · {error}") }
        else if history.result.is_none() { history.status().to_owned() }
        else if rows.is_empty() { "No Pass outputs for this target".into() }
        else if readable == 0 { format!("0 of {} readable · No readable values", rows.len()) }
        else { format!("{readable} of {} readable", rows.len()) };
    let status_color = if history.error.is_some() || history.selected.is_some() && history.result.is_some() && !rows.is_empty() && readable == 0 { pk::WARN } else { pk::MUTED };
    let summary = history.selected.map(|query| format!("Color0 · ({}, {}) · {}×{}", query.pixel[0], query.pixel[1], query.source_size[0], query.source_size[1]));
    let target = history.selected.map(|query| format!("Target {} · {}", query.target_id, history.target_name));
    let limit_reached = rows.iter().any(|row| matches!(row.status, PixelHistoryStatus::BudgetExceeded));
    let mut lines = Vec::new();
    if let Some(summary) = summary { append(&mut lines, &summary, body_w, pk::HI); }
    if let Some(target) = target { append(&mut lines, &target, body_w, pk::MUTED); }
    let status_start = lines.len();
    append(&mut lines, &status, body_w, status_color);
    if status == "Cannot identify the Color0 target" { append(&mut lines, "TargetIdentityUnavailable", body_w, pk::MUTED); }
    if history.selected.is_some() && let Err(reason) = fd.pixel_readiness() { append(&mut lines, reason, body_w, pk::WARN); }
    if limit_reached { append(&mut lines, "Readback limit reached (128 texels / 32 KiB)", body_w, pk::WARN); }
    let header_h = 32.0 + lines.len() as f32 * LINE_HEIGHT;
    let mut total = header_h;
    let mut focused_rect = None;
    let wide = w >= 400.0;
    let mut layouts = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let focused = history.focus == PixelFocus::Rows && history.focused_row == index;
        let layout = RowLayout::new(row, body_w, wide, history.expanded_row == Some(index), focused, fd.pixel_row_pass(row).is_some());
        let height = layout.height();
        if index == history.focused_row { focused_rect = Some((total, height)); }
        layouts.push(layout);
        total += height;
    }
    let max = (total - h).max(0.0);
    history.scroll_max.set(max);
    let mut scroll = history.scroll.get();
    if history.scroll_to_row.replace(false) && let Some((y, height)) = focused_rect {
        if y < scroll || height > h { scroll = y; }
        else if y + height > scroll + h { scroll = y + height - h; }
    }
    scroll = scroll.clamp(0.0, max);
    history.scroll.set(scroll);
    if scroll < header_h {
        let header = node(tree, scroll_node, "FdPixelHistory::Header", box_style(w, header_h, -scroll, CARD));
        let toolbar = bar(tree, header, "FdPixelHistory::Actions", 30.0, CARD);
        pick_button(tree, toolbar, state);
        for (i, line) in lines.iter().enumerate() {
            let id = if i == status_start { "FdPixelHistoryStatus".into() } else { format!("FdPixelHistory::HeaderLine_{i}") };
            caption(tree, header, id, &line.0, line.1, Some(body_w), FontKind::Sans);
        }
    }
    let mut y = header_h - scroll;
    for (i, layout) in layouts.iter().enumerate() {
        if y >= h { break; }
        let height = layout.height();
        if y + height > 0.0 { draw_row(tree, scroll_node, state, i, layout, [w, y, height]); }
        y += height;
    }
}

type Line = (String, [f32; 4]);

struct RowLayout {
    first: String,
    value: Vec<Line>,
    remaining: Vec<Line>,
    wide: bool,
    body_w: f32,
}

impl RowLayout {
    fn new(row: &PixelHistoryRow, body_w: f32, wide: bool, expanded: bool, focused: bool, available: bool) -> Self {
        let first = format!("S{}/P{} · {}", row.submit_index, row.pass_index, row.pass_name);
        let mut value = Vec::new();
        let summary_width = if wide { body_w * 0.52 - 5.0 } else { body_w };
        let description = row_value(&row.status);
        let color = if matches!(row.status, PixelHistoryStatus::Value(_)) { pk::HI } else { pk::WARN };
        append(&mut value, &description, summary_width, color);
        let size = if row.size.contains(&0) { "—".into() } else { format!("{}×{}", row.size[0], row.size[1]) };
        let coord = row.pixel.map_or_else(|| "—".into(), |[x, y]| format!("({x}, {y})"));
        let event = row.last_event.map_or_else(|| "—".into(), |id| format!("#{id}"));
        let format = if row.format.is_empty() { "—" } else { &row.format };
        let mut remaining = Vec::new();
        append(&mut remaining, &format!("{size} · {format} · {coord} · Event {event}"), body_w, pk::MUTED);
        if !available { append(&mut remaining, "Pass unavailable", body_w, pk::WARN); }
        if expanded || focused && kit::measure(&first, 11.0, FontKind::SansSemibold) > if wide { body_w * 0.48 } else { body_w } {
            append(&mut remaining, &row.pass_name, body_w, pk::TEXT);
        }
        if expanded {
            if row.last_event.is_none() { append(&mut remaining, "No captured event", body_w, pk::INFO); }
            let detail = match row.status {
                PixelHistoryStatus::Value(PixelHistoryValue::Unorm { linear, srgb, .. }) =>
                    format!("{} {}", if srgb { "Linear RGB / Alpha" } else { "Normalized RGBA" }, linear.map(float_text).join(", ")),
                PixelHistoryStatus::Value(PixelHistoryValue::Float16 { bits, .. }) => format!("Binary16 {}", bits.map(|value| format!("0x{value:04X}")).join(", ")),
                ref status => format!("{status:?}"),
            };
            append(&mut remaining, &detail, body_w, pk::MUTED);
        }
        Self { first, value, remaining, wide, body_w }
    }

    fn height(&self) -> f32 {
        let count = self.value.len() + self.remaining.len() + usize::from(!self.wide);
        count as f32 * LINE_HEIGHT + 9.0
    }
}

fn box_style(w: f32, h: f32, y: f32, fill: [f32; 4]) -> UiStyle {
    UiStyle { width: Some(w), height: Some(h), absolute_pos: Some([0.0, y]), pad: Some([INSET, 3.0, INSET, 3.0]), gap: 0.0,
        fill_color: fill, corner_radius: 0.0, ..Default::default() }
}

fn draw_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, index: usize, layout: &RowLayout, [w, y, h]: [f32; 3]) {
    let id = format!("FdPixelHistoryRow_{index}");
    let history = &state.tools.frame_dbg.pixel_history;
    let expanded = history.expanded_row == Some(index);
    let focused = history.focus == PixelFocus::Rows && history.focused_row == index;
    let bg = if expanded || focused { pk::SEL } else if state.hovered == id { pk::HOVER } else if index % 2 == 0 { pk::ZEBRA } else { pk::EDITOR };
    let mut style = box_style(w, h, y, bg);
    if focused { style.border_width = 1.0; style.border_color = pk::PINK; }
    let row = node(tree, parent, &id, style);
    let title = if focused { format!("▸ {}", layout.first) } else if expanded { format!("✓ {}", layout.first) } else { layout.first.clone() };
    let body_w = layout.body_w;
    if layout.wide {
        let item = node(tree, row, format!("{id}::Summary"), UiStyle { direction: FlexDir::Row, gap: 5.0, ..Default::default() });
        caption(tree, item, format!("{id}::Pass"), &title, pk::TEXT, Some(body_w * 0.48), FontKind::SansSemibold);
        let values = node(tree, item, format!("{id}::Values"), UiStyle { width: Some(body_w * 0.52 - 5.0), gap: 0.0, ..Default::default() });
        draw_lines(tree, values, &id, "Value", &layout.value, body_w * 0.52 - 5.0);
    } else {
        caption(tree, row, format!("{id}::Pass"), &title, pk::TEXT, Some(body_w), FontKind::SansSemibold);
        draw_lines(tree, row, &id, "Value", &layout.value, body_w);
    }
    draw_lines(tree, row, &id, "Metadata", &layout.remaining, body_w);
}

fn draw_lines(tree: &mut UiTree, parent: UiNodeId, id: &str, kind: &str, lines: &[Line], width: f32) {
    for (index, (text, color)) in lines.iter().enumerate() {
        caption(tree, parent, format!("{id}::{kind}_{index}"), text, *color, Some(width), FontKind::Sans);
    }
}

fn append(lines: &mut Vec<Line>, text: &str, width: f32, color: [f32; 4]) {
    lines.extend(wrap(text, width).map(|line| (line, color)));
}

pub(super) fn wrap(text: &str, width: f32) -> impl Iterator<Item = String> {
    let width = (width - 6.0).max(1.0);
    let fits = |value: &str| kit::measure(value, 11.0, FontKind::Sans) <= width;
    let mut lines = Vec::new();
    for mut line in wrap_details(&[text.to_owned()], width) {
        // Long identifiers can exceed the column without containing any breakable space.
        while !line.is_empty() && !fits(&line) {
            let mut end = line.chars().next().map_or(0, char::len_utf8);
            for (next, _) in line.char_indices().skip(1) {
                if !fits(&line[..next]) { break; }
                end = next;
            }
            lines.push(line[..end].to_owned());
            line = line[end..].to_owned();
        }
        if !line.is_empty() { lines.push(line); }
    }
    lines.into_iter()
}

fn row_value(status: &PixelHistoryStatus) -> String {
    match status {
        PixelHistoryStatus::Value(PixelHistoryValue::Unorm { rgba, srgb, .. }) =>
            format!("{} {}", if *srgb { "sRGB code" } else { "RGBA" }, rgba.map(|value| value.to_string()).join(", ")),
        PixelHistoryStatus::Value(PixelHistoryValue::Float16 { linear, .. }) => format!("RGBA {}", linear.map(float_text).join(", ")),
        PixelHistoryStatus::InvalidAttachment => "— Invalid attachment view or size".into(),
        PixelHistoryStatus::Discarded => "— Output discarded at Pass end".into(),
        PixelHistoryStatus::UndefinedContents => "— Pixel contents undefined".into(),
        PixelHistoryStatus::UnresolvedMsaa => "— Selected output is unresolved MSAA".into(),
        PixelHistoryStatus::UnsupportedFormat => "— Unsupported color format".into(),
        PixelHistoryStatus::ReadbackUnavailable => "— Attachment cannot be copied for readback".into(),
        PixelHistoryStatus::BudgetExceeded => "— Readback limit reached".into(),
        PixelHistoryStatus::ReadbackFailed => "— Pixel readback failed".into(),
    }
}

fn float_text(value: f32) -> String {
    if value.is_nan() { "NaN".into() }
    else if value == f32::INFINITY { "+Inf".into() }
    else if value == f32::NEG_INFINITY { "-Inf".into() }
    else { value.to_string() }
}
