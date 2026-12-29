use std::{ops::Range, sync::OnceLock};

use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use unicode_segmentation::UnicodeSegmentation;

use super::{BORDER, Document, EDITOR, EditorState, Field, FocusedInput, hex, kit, mark, pk};
use crate::code_editor::{buffer, language::{Token, highlight}};

pub(in crate::code_editor) const LINE: f32 = 20.0;
const SIZE: f32 = 13.0;
const SCROLL: f32 = 12.0;

pub(in crate::code_editor) fn cell() -> f32 {
    static CELL: OnceLock<f32> = OnceLock::new();
    const SAMPLE: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    *CELL.get_or_init(|| (kit::measure(SAMPLE, SIZE, FontKind::Mono) / SAMPLE.len() as f32).max(1.0))
}

pub(super) fn add(tree: &mut UiTree, root: UiNodeId, state: &EditorState, doc: &Document, w: f32, h: f32) -> Option<[f32; 2]> {
    let count = doc.buffer.line_count();
    let debug = doc.debuggable() && state.code.debugger.native_breakpoints();
    let saved = !doc.dirty();
    let debug_gutter = if debug { 18.0 } else { 0.0 };
    let paused_line = state.code.debugger.paused.as_ref().filter(|site| saved && site.location.script_path == doc.relative).map(|site| site.location.line);
    let unit = cell();
    let gutter_w = ((count.ilog10() + 1) as f32 * unit + 24.0 + debug_gutter).max(43.0).min(w * 0.3);
    let body_w = (w - gutter_w - SCROLL).max(0.0);
    let visible = ((h / LINE).floor() as usize).max(1);
    let columns = ((body_w / unit).floor() as usize).max(1);
    state.code.viewport.set((visible, columns));
    let viewport = tree.spawn("CodeViewport", WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(h), flex_shrink: 0.0, corner_radius: 0.0, clip_children: true, ..Default::default()
    });
    tree.add_child(root, viewport);
    if h <= 0.0 || body_w <= 0.0 { return None; }
    let body = region(tree, viewport, "CodeBody", [gutter_w, 0.0, body_w, h], EDITOR, false);
    tree.get_mut(body).unwrap().accessible_label = Some("Code editor".into());
    let gutter = region(tree, viewport, "CodeGutter", [0.0, 0.0, gutter_w, h], hex(0x29292A), true);
    mark(tree, gutter, "CodeGutter::divider", [(gutter_w - 1.0).max(0.0), 0.0, 1.0, h], BORDER);
    scrollbar(tree, viewport, state, w, h, doc.top, visible, count);

    let (caret_row, caret_col) = doc.buffer.position();
    let focus = state.focused_input == FocusedInput::CodeEditor && state.code.field == Field::Body && !state.code.close && !state.code.reload;
    let first = doc.top.min(count.saturating_sub(1));
    let last = first.saturating_add((h / LINE).ceil() as usize).min(count);
    let right = doc.left.saturating_add((body_w / unit).ceil() as usize);
    let selected = doc.buffer.selection();
    let mut caret_anchor = None;
    let tabs = buffer::expand("\t");
    for row in first..last {
        let y = (row - first) as f32 * LINE;
        let line = doc.buffer.line(row);
        let start = doc.buffer.line_start(row);
        let active = row == caret_row;
        let line_number = row as u32 + 1;
        let paused = paused_line == Some(line_number);
        let composing = active && focus && !state.ime_preedit.is_empty();
        let compose_over_selection = composing && selected.start >= start && selected.end <= start + line.len();
        if active {
            let fill = hex(0x303031);
            mark(tree, gutter, "CodeGutter::current", [0.0, y, (gutter_w - 1.0).max(0.0), LINE], fill);
            mark(tree, body, "CodeBody::current", [0.0, y, body_w, LINE], fill);
        }
        if paused { mark(tree, body, "CodeBody::paused", [0.0, y, body_w, LINE], hex(0x463818)); }
        if debug && gutter_w >= 18.0 {
            let name = format!("CodeBreakpoint_{line_number}");
            let point = saved.then(|| state.code.debugger.local_breakpoint(&doc.relative, line_number)).flatten();
            let bound = point.as_ref().and_then(Option::as_ref);
            let action = if !saved { "Save script before changing breakpoints".into() }
                else if let Some(binding) = bound {
                    binding.location.as_ref().map_or_else(|| binding.message.clone().unwrap_or_else(|| "Breakpoint pending".into()), |loc| format!("Breakpoint bound to line {}", loc.line))
                } else if point.is_some() { "Breakpoint pending VM binding".into() } else { format!("Toggle breakpoint at line {line_number}") };
            let hit = region(tree, viewport, &name, [0.0, y, 18.0, LINE], pk::CLEAR, false);
            tree.get_mut(hit).unwrap().accessible_label = Some(action);
            if paused || point.is_some() || saved && state.hovered == name {
                let (text, tint) = if paused { ("▶", pk::WARN) } else if bound.is_some_and(|binding| binding.location.is_some()) { ("●", pk::ERR) } else { ("○", pk::ERR) };
                label(tree, hit, format!("{name}::marker"), text.into(), [2.0, 0.0, 15.0, LINE], TextAlign::Left, tint);
            }
        }
        label(tree, gutter, format!("CodeGutter::row_{row}"), (row + 1).to_string(), [0.0, y, (gutter_w - 10.0).max(0.0), LINE], TextAlign::Right, if active { pk::HI } else { pk::DIM });

        if !compose_over_selection && !selected.is_empty() && selected.end > start && selected.start < doc.buffer.line_start(row + 1) {
            let first_col = buffer::width(&line[..selected.start.saturating_sub(start).min(line.len())]);
            let last_byte = selected.end - start;
            let last_col = buffer::width(&line[..last_byte.min(line.len())]) + usize::from(last_byte > line.len());
            let color = if focus { pk::SEL } else { pk::SEL_UNFOCUSED };
            columns_mark(tree, body, format!("CodeBody::selection_{row}"), first_col..last_col, doc.left..right, y, LINE, color);
        }

        let composed = composing.then(|| {
            let index = (doc.buffer.caret - start).min(line.len());
            let (begin, end) = if compose_over_selection { (selected.start - start, selected.end - start) } else { (index, index) };
            let preedit = state.ime_preedit.replace(['\n', '\r'], " ");
            let shown = format!("{}{preedit}{}", &line[..begin], &line[end..]);
            (shown, begin..begin + preedit.len())
        });
        let (shown, preedit) = composed.as_ref().map_or((line, 0..0), |(shown, range)| (shown.as_str(), range.clone()));
        let view = RowPaint { row, y, view: doc.left..right, tabs: &tabs };
        view.draw(tree, body, shown, &doc.ext, &preedit);
        if active && focus {
            let mut col = caret_col;
            if !preedit.is_empty() {
                let start_col = buffer::width(&shown[..preedit.start]);
                col = buffer::width(&shown[..preedit.end]);
                columns_mark(tree, body, "CodeBody::preedit", start_col..col, doc.left..right, y + LINE - 2.0, 1.0, pk::ACCENT);
            }
            let x = col.saturating_sub(doc.left) as f32 * unit;
            if col >= doc.left && x < body_w {
                if !composing && doc.buffer.caret == start + line.len()
                    && let Some(item) = state.code.items.first().filter(|item| item.model) {
                    label(tree, body, "CodeSuggestion".into(), item.insert.clone(), [x, y, body_w - x, LINE], TextAlign::Left, pk::MUTED);
                }
                mark(tree, body, "CodeCaret", [x, y + 2.0, 1.5, LINE - 4.0], pk::HI);
                caret_anchor = Some([gutter_w + x, y]);
            }
        }
    }
    caret_anchor
}

pub(super) fn region(tree: &mut UiTree, parent: UiNodeId, name: &str, rect: [f32; 4], fill: [f32; 4], transparent: bool) -> UiNodeId {
    let node = tree.spawn(name, WidgetKind::Panel, UiStyle {
        absolute_pos: Some([rect[0], rect[1]]), width: Some(rect[2]), height: Some(rect[3]),
        fill_color: fill, corner_radius: 0.0, clip_children: true, hit_test_transparent: transparent, ..Default::default()
    });
    tree.add_child(parent, node);
    node
}

#[allow(clippy::too_many_arguments)]
pub(super) fn scrollbar(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32, h: f32, top: usize, visible: usize, lines: usize) {
    let rail = region(tree, parent, "CodeScroll", [w - SCROLL, 0.0, SCROLL, h], hex(0x2C2C2D), false);
    tree.get_mut(rail).unwrap().accessible_label = Some("Code scroll bar".into());
    mark(tree, rail, "CodeScroll::divider", [0.0, 0.0, 1.0, h], BORDER);
    if lines <= visible { return; }
    let thumb_h = (h * visible as f32 / lines as f32).clamp(18.0_f32.min(h), h);
    let max_top = lines - visible;
    let y = (h - thumb_h) * top.min(max_top) as f32 / max_top as f32;
    let color = if state.hovered == "CodeScroll" { pk::MUTED } else { hex(0x626263) };
    mark(tree, rail, "CodeScroll::thumb", [3.0, y, SCROLL - 5.0, thumb_h], color);
}

#[allow(clippy::too_many_arguments)]
fn columns_mark(tree: &mut UiTree, parent: UiNodeId, name: impl Into<String>, span: Range<usize>, view: Range<usize>, y: f32, h: f32, color: [f32; 4]) {
    let start = span.start.max(view.start);
    let end = span.end.min(view.end);
    if end > start { mark(tree, parent, name, [(start - view.start) as f32 * cell(), y, (end - start) as f32 * cell(), h], color); }
}

pub(super) fn label(tree: &mut UiTree, parent: UiNodeId, name: String, text: String, rect: [f32; 4], align: TextAlign, color: [f32; 4]) {
    let node = tree.spawn(name, WidgetKind::Label { text, font_size: SIZE }, UiStyle {
        absolute_pos: Some([rect[0], rect[1]]), width: Some(rect[2]), height: Some(rect[3]),
        font: FontKind::Mono, text_align: align, text_color: color, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(parent, node);
}

pub(super) fn draw_review(tree: &mut UiTree, parent: UiNodeId, row: usize, y: f32, view: Range<usize>, text: &str, ext: &str) {
    RowPaint { row, y, view, tabs: &buffer::expand("\t") }.draw(tree, parent, text, ext, &(0..0));
}

struct RowPaint<'a> {
    row: usize,
    y: f32,
    view: Range<usize>,
    tabs: &'a str,
}

impl RowPaint<'_> {
    fn draw(&self, tree: &mut UiTree, parent: UiNodeId, line: &str, ext: &str, preedit: &Range<usize>) {
        let mut tokens = highlight(self.lexical_prefix(line), ext).into_iter().peekable();
        let (mut col, mut run_start, mut run_color) = (0, self.view.start, pk::TEXT);
        let mut run = String::new();
        for (byte, grapheme) in line.grapheme_indices(true) {
            let start = col;
            let cells = self.cells(grapheme, col);
            col += cells;
            if cells == 0 || col <= self.view.start { continue; }
            if start >= self.view.end { break; }
            while tokens.peek().is_some_and(|(range, _)| range.end <= byte) { tokens.next(); }
            let color = if preedit.contains(&byte) { pk::ACCENT } else {
                tokens.peek().filter(|(range, _)| range.contains(&byte)).map_or(pk::TEXT, |(_, token)| match token {
                    Token::Keyword => hex(0xC5A8E0), Token::Comment => hex(0x95AA91), Token::String => hex(0xE7B79E),
                    Token::Number => hex(0xBBD99F), Token::Function => hex(0xE4D6A6), Token::Type => hex(0x8AD2C5),
                })
            };
            if color != run_color || !grapheme.is_ascii() {
                self.flush(tree, parent, run_start, start, std::mem::take(&mut run), run_color);
                run_start = start.max(self.view.start);
                run_color = color;
            }
            if grapheme == "\t" {
                run.push_str(&self.tabs[..col.min(self.view.end) - start.max(self.view.start)]);
            } else if grapheme.is_ascii() {
                run.push_str(grapheme);
            } else {
                // Place each fallback glyph on the editor's measured grid so it cannot shift the following token.
                self.flush(tree, parent, start, col, grapheme.to_owned(), color);
                run_start = col;
            }
        }
        self.flush(tree, parent, run_start, col.min(self.view.end), run, run_color);
    }

    fn cells(&self, grapheme: &str, col: usize) -> usize {
        if grapheme == "\t" { self.tabs.len() - col % self.tabs.len() } else { buffer::width(grapheme) }
    }

    fn lexical_prefix<'a>(&self, line: &'a str) -> &'a str {
        if line.len() <= 2048 { return line; }
        let mut col = 0;
        for (byte, grapheme) in line.grapheme_indices(true) {
            col += self.cells(grapheme, col);
            if col < self.view.end { continue; }
            // Preserve short lookahead for the final visible token's classification.
            let mut end = (byte + grapheme.len() + 64).min(line.len());
            while !line.is_char_boundary(end) { end -= 1; }
            return &line[..end];
        }
        line
    }

    fn flush(&self, tree: &mut UiTree, parent: UiNodeId, start: usize, end: usize, text: String, color: [f32; 4]) {
        if text.trim().is_empty() { return; }
        let x = (start as f32 - self.view.start as f32) * cell();
        let w = end.saturating_sub(start) as f32 * cell() + 2.0;
        label(tree, parent, format!("CodeBody::row_{}_{}", self.row, start), text, [x, self.y, w, LINE], TextAlign::Left, color);
    }
}
