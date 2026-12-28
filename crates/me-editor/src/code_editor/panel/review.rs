use super::{Document, EDITOR, EditorState, LINE, STATUS, TABS, TOOLS, cell, hex, ic, icon_button, kit, mark, pk, strip, text};
use crate::code_editor::assistant::Change;
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const RED: [f32; 4] = hex(0xF48782);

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
    for (action, title, glyph, primary) in [("Apply", "Accept", ic::CHECK, true), ("Reject", "Reject", ic::UNDO_2, false)] {
        let id = format!("CodeReview{action}_{}", change.id);
        let enabled = !state.agent_busy() && (!primary || !state.is_playing);
        let button = kit::text_btn(tree, state, &id, (w >= 435.0).then_some(glyph), title, false, 23.0, true, primary && enabled, if enabled { pk::HI } else { pk::DIM });
        if !enabled { tree.get_mut(button).unwrap().kind = WidgetKind::Panel; }
        tree.add_child(tools, button);
    }
    let close = icon_button(tree, state, "CodeReviewClose", ic::X, "Close review (Esc)", 22.0, false, pk::MUTED);
    tree.add_child(tools, close);
    tree.add_child(root, tools);

    let height = (h - TABS - TOOLS - STATUS).max(0.0);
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
        text::draw_review(tree, source, i, y, change.left..change.left + columns, &shown, &doc.ext);
    }
    text::scrollbar(tree, body, state, w, height, top, visible, count);
    let bar = strip(tree, "CodeReviewStatus", STATUS, 8.0);
    let status = if w >= 420.0 { "Copilot review   ·   F7 next change   ·   Esc to return to code" } else { "Copilot review   ·   Read-only" };
    let title = kit::text_grow(tree, "CodeReviewTitle", status, 11.5, pk::TEXT, FontKind::Sans);
    tree.add_child(bar, title);
    for (sign, n, color) in [("+", diff.added, pk::OK), ("-", diff.removed, RED)] {
        let stat = kit::text(tree, format!("CodeReviewCount{sign}"), &format!("{sign}{n}"), 12.0, color, FontKind::Mono, None);
        tree.add_child(bar, stat);
    }
    tree.add_child(root, bar);
}
