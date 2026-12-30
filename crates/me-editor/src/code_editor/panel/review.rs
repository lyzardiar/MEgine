use super::{Document, EDITOR, EditorState, LINE, STATUS, TABS, TOOLS, cell, hex, ic, icon_button, kit, mark, pk, strip, text};
use crate::code_editor::{assistant::Change, buffer};
use me_ui::{FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const RED: [f32; 4] = hex(0xF48782);

fn actions(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, icons: bool, change: &Change, hunk: Option<usize>) {
    let inline = hunk.is_some();
    let all = !inline && change.diff.hunks.len() > 1;
    for (action, label, glyph, primary) in [("Apply", "Accept", ic::CHECK, true), ("Reject", "Reject", ic::UNDO_2, false)] {
        let id = match hunk {
            Some(i) => format!("CodeHunk{action}_{}_{i}", change.id),
            None => format!("CodeReview{action}_{}", change.id),
        };
        let title = if all { format!("{label} All") } else { label.to_owned() };
        let enabled = !state.agent_busy() && (!primary || !state.is_playing);
        let button = kit::text_btn(tree, state, &id, icons.then_some(glyph), &title, false, if inline { LINE } else { 23.0 }, true, primary && enabled, if enabled { pk::HI } else { pk::DIM });
        let node = tree.get_mut(button).unwrap();
        node.accessible_label = Some(match hunk {
            Some(i) => format!("{label} change {} in {}", i + 1, change.target.relative),
            None => format!("{label} all changes in {}", change.target.relative),
        });
        if !enabled { node.kind = WidgetKind::Panel; }
        tree.add_child(parent, button);
    }
}

// Source and gutter are transparent to hits. Keep one target per visible hunk,
// including the blank space between its buttons.
fn hunk_controls(tree: &mut UiTree, body: UiNodeId, state: &EditorState, change: &Change, top: usize, [gutter, width, height]: [f32; 3]) -> Option<(usize, usize)> {
    let diff = &change.diff;
    let end = diff.rows.len().min(top + (height / LINE).ceil() as usize);
    let mut reserved = None;
    let mut row = top;
    while row < end {
        let Some(index) = diff.hunk_at(row) else { row += 1; continue };
        let start = row;
        while row < end && (diff.rows[row].old.is_none() || diff.rows[row].new.is_none()) { row += 1; }
        let y = (start - top) as f32 * LINE;
        let h = ((row - start) as f32 * LINE).min(height - y);
        let key = format!("{}_{index}", change.id);
        text::region(tree, body, &format!("CodeHunk_{key}"), [0.0, y, gutter + width, h], pk::CLEAR, false);
        if !matches!(state.hovered.split_once('_'), Some(("CodeHunk" | "CodeHunkApply" | "CodeHunkReject" | "CodeHunkTools", id)) if id == key) { continue; }

        // Prefer free space within the block. Reserve the button area even when every line is long.
        let icons = width >= 310.0;
        let tools_w = kit::text_btn_width("Accept", icons, false) + kit::text_btn_width("Reject", icons, false) + 3.0;
        let cells = ((width - tools_w - 14.0) / cell()).max(0.0) as usize;
        let line = (start..row).find(|&i| (i - top + 1) as f32 * LINE <= height && buffer::width(&diff.rows[i].text) <= change.left + cells).unwrap_or(start);
        let x = (gutter + width - tools_w - 4.0).max(0.0);
        let y = ((line - top) as f32 * LINE).min((height - LINE).max(0.0));
        let tools = tree.spawn(format!("CodeHunkTools_{key}"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([x, y]), width: Some(tools_w), height: Some(LINE), direction: FlexDir::Row, gap: 3.0, overlay: true, ..Default::default()
        });
        tree.add_child(body, tools);
        actions(tree, tools, state, icons, change, Some(index));
        reserved = Some((line, cells));
    }
    reserved
}

pub(super) fn add(tree: &mut UiTree, root: UiNodeId, state: &EditorState, change: &Change, doc: &Document, w: f32, h: f32) {
    let diff = &change.diff;
    let tools = strip(tree, "CodeReviewTools", TOOLS, 6.0);
    if w >= 345.0 {
        let icon = kit::icon(tree, "CodeReviewIcon", ic::SPARKLES, 14.0, pk::ACCENT);
        tree.add_child(tools, icon);
        let path = kit::text_grow(tree, "CodeReviewPath", &doc.relative, 12.0, pk::TEXT, FontKind::Sans);
        tree.add_child(tools, path);
    }
    if diff.hunks.len() > 1 && w >= 290.0 {
        let index = format!("{} / {}", change.hunk + 1, diff.hunks.len());
        let counter = kit::text(tree, "CodeReviewIndex", &index, 11.5, pk::TEXT, FontKind::Sans, None);
        tree.add_child(tools, counter);
        for (id, glyph, title) in [("CodeReviewPrev", ic::CHEVRON_UP, "Previous change"), ("CodeReviewNext", ic::CHEVRON_DOWN, "Next change")] {
            let button = icon_button(tree, state, id, glyph, title, 22.0, false, pk::HI);
            tree.add_child(tools, button);
        }
    }
    actions(tree, tools, state, w >= 480.0, change, None);
    let close = icon_button(tree, state, "CodeReviewClose", ic::X, "Close review (Esc)", 22.0, false, pk::MUTED);
    tree.add_child(tools, close);
    tree.add_child(root, tools);

    let error = &state.code.status;
    let status_h = if error.is_empty() { STATUS } else {
        (kit::wrapped_text_height(error, 11.5, FontKind::Sans, (w - 16.0).max(1.0)).ceil() + 8.0).clamp(STATUS, 72.0)
    };
    let height = (h - TABS - TOOLS - status_h).max(0.0);
    let count = diff.rows.len();
    let visible = ((height / LINE).floor() as usize).max(1);
    let top = change.top.min(count.saturating_sub(visible));
    let last = &diff.rows[count - 1];
    let digits = last.old.max(last.new).unwrap_or(1).max(count).ilog10() + 1;
    let number = (digits as f32 * cell() + 10.0).max(26.0);
    let gutter = 2.0 * number + 22.0;
    let width = (w - gutter - 12.0).max(0.0);
    let columns = ((width / cell()).floor() as usize).max(1);
    state.code.viewport.set((visible, columns));
    let body = tree.spawn("CodeReviewBody", WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(height), flex_shrink: 0.0, fill_color: EDITOR, clip_children: true, ..Default::default()
    });
    tree.get_mut(body).unwrap().accessible_label = Some(format!("Review changes to {}", doc.relative));
    tree.add_child(root, body);
    let gutter_node = text::region(tree, body, "CodeReviewGutter", [0.0, 0.0, gutter, height], hex(0x29292A), true);
    let source = text::region(tree, body, "CodeReviewSource", [gutter, 0.0, width, height], EDITOR, true);
    let reserved = hunk_controls(tree, body, state, change, top, [gutter, width, height]);
    for (i, row) in diff.rows.iter().enumerate().skip(top).take(visible + 1) {
        let y = (i - top) as f32 * LINE;
        let (sign, fg, bg) = match (row.old, row.new) {
            (None, _) => ("+", pk::OK, hex(0x213D2B)),
            (_, None) => ("-", RED, hex(0x482A2C)),
            _ => ("", pk::MUTED, pk::CLEAR),
        };
        if !sign.is_empty() {
            mark(tree, gutter_node, format!("CodeReviewMargin_{i}"), [0.0, y, gutter, LINE], bg);
            mark(tree, source, format!("CodeReviewLine_{i}"), [0.0, y, width, LINE], bg);
            text::label(tree, gutter_node, format!("CodeReviewSign_{i}"), sign.into(), [gutter - 16.0, y, 14.0, LINE], TextAlign::Left, fg);
        }
        for (col, line) in [row.old, row.new].into_iter().enumerate() {
            if let Some(n) = line {
                text::label(tree, gutter_node, format!("CodeReviewNumber_{i}_{col}"), n.to_string(), [number * col as f32, y, number, LINE], TextAlign::Right, fg);
            }
        }
        let trimmed = row.text.trim_end_matches([' ', '\t']);
        let mut shown = trimmed.to_owned();
        for ch in row.text[trimmed.len()..].chars() { shown.push(if ch == '\t' { '→' } else { '·' }); }
        let cells = reserved.filter(|(row, _)| *row == i).map_or(columns, |(_, cells)| cells);
        text::draw_review(tree, source, i, y, change.left..change.left + cells, &shown, &doc.ext);
    }
    text::scrollbar(tree, body, state, w, height, top, visible, count);
    let bar = strip(tree, "CodeReviewStatus", status_h, 8.0);
    if error.is_empty() {
        let status = if w >= 420.0 { "Code review   ·   F7 next change   ·   Esc to return to code" } else { "Code review   ·   Read-only" };
        let title = kit::text_grow(tree, "CodeReviewTitle", status, 11.5, pk::TEXT, FontKind::Sans);
        tree.add_child(bar, title);
        for (sign, n, color) in [("+", diff.added, pk::OK), ("-", diff.removed, RED)] {
            let stat = kit::text(tree, format!("CodeReviewCount{sign}"), &format!("{sign}{n}"), 12.0, color, FontKind::Mono, None);
            tree.add_child(bar, stat);
        }
    } else {
        let label = kit::text_grow(tree, "CodeReviewError", error, 11.5, pk::WARN, FontKind::Sans);
        let node = tree.get_mut(label).unwrap();
        node.style.ellipsis = false;
        node.style.height = Some(status_h - 4.0);
        node.accessible_label = Some(error.clone());
        tree.add_child(bar, label);
    }
    tree.add_child(root, bar);
}
