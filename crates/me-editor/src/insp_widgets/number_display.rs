//! Inspector numeric draft text and its selection, IME underline and caret.
use crate::{kit, state::EditorState, theme_ext::pk};
use me_ui::text_edit::{TextEdit, TextEditDisplay};
use me_ui::{FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(crate) fn line(tree: &mut UiTree, id: &str, viewport: &str, placeholder: &str, display: TextEditDisplay, height: f32, size: f32) -> UiNodeId {
    let view = tree.spawn(format!("{id}::{viewport}"), WidgetKind::Panel, UiStyle {
        width: Some(0.0), flex_grow: 1.0, height: Some(height), clip_children: true, hit_test_transparent: true, ..Default::default()
    });
    let text_width = kit::measure(&display.text, size, FontKind::Sans) + 4.0;
    let width = text_width.max(16.0);
    let top = ((height - size * 1.35) * 0.5).max(0.0);
    let layout = kit::edit_layout(&display.text, size, UiRect { x: 0.0, y: top, width, height }, false);
    let mark = |tree: &mut UiTree, part: &str, rect: UiRect, color| {
        let node = tree.spawn(format!("{id}::{part}"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([rect.x, rect.y]), width: Some(rect.width), height: Some(rect.height),
            fill_color: color, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(view, node);
    };
    for rect in layout.selection_rects(display.selection) { mark(tree, "selection", rect, crate::theme_ext::hex(0x345779)); }

    // This is also the logical text origin used by the shared number pointer editor.
    let input = tree.spawn(format!("{id}::input"), WidgetKind::TextInput {
        value: display.text, placeholder: placeholder.into(), focused: false, ime_preedit: String::new(),
    }, UiStyle {
        absolute_pos: Some([0.0, 0.0]), width: Some(width), height: Some(height), font: FontKind::Sans, font_size: size,
        text_align: TextAlign::Left, text_color: pk::HI, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(view, input);
    for rect in layout.preedit_underlines(display.preedit) { mark(tree, "preedit", rect, pk::IC_CANVAS); }
    if let Some(caret) = layout.caret_rect(display.caret) {
        mark(tree, "caret", UiRect { width: 1.0, ..caret }, pk::HI);
        // Shifts `{id}::input` and all mark leaves together so `name_edit::input_x`
        // (which reads `input.computed_rect.x`) stays aligned with the visible text.
        tree.follow_inline_edit_caret(view, caret.x.clamp(0.0, text_width));
    }
    view
}

pub(crate) fn canvas_line(tree: &mut UiTree, state: &EditorState, id: &str, viewport: &str, height: f32, size: f32) -> UiNodeId {
    let text = &state.numeric_draft;
    let mut cursor = TextEdit::new(text.chars().count());
    if state.canvas_replace_draft { cursor.select_all(text); }
    cursor.set_preedit(&state.ime_preedit, None, Default::default());
    line(tree, id, viewport, "", cursor.display(text, Default::default(), true), height, size)
}

#[cfg(test)]
mod tests;
