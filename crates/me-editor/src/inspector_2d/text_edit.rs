//! Editing state for the Inspector's authored Text and Input Field values.
//! Keep the form's draft string until a single authoring transaction succeeds.
use super::{inline_sprites, text_overflow};
use crate::inspector_2d_actions::{self as actions, object_locked};
use crate::inspector_canvas_control_actions as controls;
use crate::inspector_panel::script_console;
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusedInput};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_scene::{UiInputField, UiText};
use me_ui::text_edit::{InputContentType, InputLineType, TextEdit, TextEditDisplay, TextEditLayout, TextEditOptions, TextMove};
use me_ui::{FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::cell::Cell;
use winit::keyboard::{KeyCode, ModifiersState};

pub(crate) const INITIAL: &str = "Input_FieldInitialText";
const SOURCE: &str = "CanvasEdit_UiText";
const SIZE: f32 = 12.0;

pub(crate) struct Draft {
    owner: Entity,
    original: String,
    options: Option<TextEditOptions>,
    cursor: TextEdit,
    preedit: Option<(usize, usize)>,
    width: Cell<f32>,
    scroll: Cell<[f32; 2]>,
    dragging: bool,
}

impl Draft {
    fn id(&self) -> &'static str { if self.options.is_some() { INITIAL } else { SOURCE } }

    fn matches(&self, state: &EditorState) -> bool {
        state.focused_input == FocusedInput::InspectorCanvas
            && state.numeric_field.as_deref() == Some(if self.options.is_some() { INITIAL } else { "UiText" })
    }

    fn valid(&self, text: &str) -> bool {
        self.original == text || self.options.is_none_or(|options| options.normalize(text) == text)
    }

    fn current(&self, state: &EditorState, app: &App) -> bool {
        let world = &app.world;
        if state.inspected_entity() != Some(self.owner) || object_locked(state, world, self.owner) { return false; }
        if let Some(options) = self.options {
            world.get::<UiInputField>(self.owner).is_some_and(|input|
                input.text == self.original && controls::text_options(input) == options)
        } else {
            world.get::<UiText>(self.owner).is_some_and(|text|
                text.text == self.original && !inline_sprites::source_read_only(state, text))
                && !matches!(text_overflow::input_role(world, self.owner), Some(text_overflow::InputRole::Body(_)))
        }
    }
}

pub(crate) fn begin(state: &mut EditorState, owner: Entity, value: &str, options: Option<TextEditOptions>) {
    state.ime_preedit.clear();
    state.canvas_controls.text_edit = Some(Draft {
        owner, original: value.into(), options, cursor: TextEdit::new(value.chars().count()),
        preedit: None, width: Cell::new(200.0), scroll: Cell::default(), dragging: false,
    });
}

fn active(state: &EditorState) -> Option<&Draft> {
    state.canvas_controls.text_edit.as_ref().filter(|draft| draft.matches(state))
}

pub(crate) fn initial_value<'a>(state: &'a EditorState, owner: Entity, input: &'a UiInputField) -> &'a str {
    if active(state).is_some_and(|d| d.owner == owner && d.id() == INITIAL) { &state.numeric_draft } else { &input.text }
}

pub(crate) fn caret_id(state: &EditorState) -> Option<&'static str> {
    Some(if active(state)?.id() == INITIAL { "Input_FieldInitialText::caret" } else { "CanvasEdit_UiText::caret" })
}

pub(crate) fn preedit_cursor(state: &mut EditorState, cursor: Option<(usize, usize)>) {
    if active(state).is_some() { state.canvas_controls.text_edit.as_mut().unwrap().preedit = cursor; }
}

fn clear(state: &mut EditorState) {
    state.canvas_controls.text_edit = None;
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.numeric_draft.clear();
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
}

/// Handle only our own drafts. Never normalize an unchanged loaded value just
/// because the user clicked it after tightening Character Limit or Line Type.
pub(crate) fn finish(state: &mut EditorState, app: &mut App) -> bool {
    let Some(draft) = active(state) else { return false };
    if state.numeric_draft == draft.original { clear(state); return true; }
    let valid = draft.valid(&state.numeric_draft);
    if !valid || !draft.current(state, app) {
        state.canvas_controls.text_edit.as_mut().unwrap().dragging = false;
        state.status_message = if !valid { "Check Content Type, Line Type and Character Limit before submitting." }
            else { "Text target changed or locked. Draft retained. Press Escape to cancel." }.into();
        return true;
    }
    let entity = draft.owner;
    let value = state.numeric_draft.clone();
    let is_input = draft.options.is_some();
    if is_input {
        controls::edit_field(state, app, entity, INITIAL, &value);
    } else {
        let mut text = app.world.get::<UiText>(entity).unwrap().clone();
        text.text.clone_from(&value);
        crate::canvas_ops::edit_components(state, app, entity, "Edit 2D Component",
            [me_scene::transaction::CanvasComponentEdit::Text(Some(text))]);
    }
    let applied = if is_input { app.world.get::<UiInputField>(entity).is_some_and(|v| v.text == value) }
        else { app.world.get::<UiText>(entity).is_some_and(|v| v.text == value) };
    if applied {
        clear(state);
    } else {
        state.status_message = "Could not commit text. Draft retained.".into();
    }
    true
}

pub(crate) fn insert(state: &mut EditorState, input: &str) -> bool {
    if active(state).is_none() { return false; }
    let draft = state.canvas_controls.text_edit.as_mut().unwrap();
    draft.preedit = None;
    let text = &mut state.numeric_draft;
    let input = input.replace("\r\n", "\n").replace('\r', "\n");
    if input.is_empty() { return true; }
    if let Some(options) = draft.options {
        // An entirely rejected paste must leave the selection intact. The
        // shared runtime filter otherwise replaces it with an empty string.
        let mut cursor = draft.cursor.clone();
        let mut next = text.clone();
        cursor.insert(&mut next, &input, options);
        if cursor.caret() == draft.cursor.selection().start {
            state.status_message = "Text rejected by Input Field constraints.".into();
            return true;
        }
        draft.cursor = cursor;
        *text = next;
    } else {
        // UiText is a scene string, not a runtime InputField with a 4096-char quota.
        let clean: String = input.chars().filter(|&c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        if clean.is_empty() { return true; }
        let range = draft.cursor.selection();
        let byte = |i| text.char_indices().nth(i).map_or(text.len(), |(offset, _)| offset);
        let bytes = byte(range.start)..byte(range.end);
        text.replace_range(bytes, &clean);
        draft.cursor.move_to(text, range.start + clean.chars().count(), false);
    }
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, modifiers: ModifiersState) -> bool {
    use KeyCode::*;
    let Some(draft) = active(state) else { return false };
    let ctrl = modifiers.control_key() || modifiers.super_key();
    let shift = modifiers.shift_key();
    let code = input.code;
    if !state.ime_preedit.is_empty() {
        if code == Some(Escape) { state.ime_preedit.clear(); }
        return true;
    }
    let options = draft.options.unwrap_or_default();
    match code {
        Some(Escape) => { if !input.repeat { clear(state); } }
        Some(Tab) if !ctrl && !modifiers.alt_key() => { actions::tab_field(state, app, shift); }
        Some(Enter | NumpadEnter) if shift && !ctrl => {
            if draft.options.is_none() || options.line_type != InputLineType::SingleLine { insert(state, "\n"); }
        }
        Some(Enter | NumpadEnter) => { if !input.repeat { finish(state, app); } }
        Some(KeyA) if ctrl => state.canvas_controls.text_edit.as_mut().unwrap().cursor.select_all(&state.numeric_draft),
        Some(KeyC | KeyX) if ctrl => {
            if let Some(copy) = draft.cursor.copy_selection(&state.numeric_draft, options).map(str::to_owned) {
                if script_console::copy_clipboard(&copy) {
                    state.clipboard_text = copy;
                    if code == Some(KeyX) {
                        state.canvas_controls.text_edit.as_mut().unwrap().cursor.delete(&mut state.numeric_draft, true, options);
                    }
                } else { state.status_message = "Could not copy to clipboard. Selection retained.".into(); }
            }
        }
        Some(KeyV) if ctrl => {
            if let Some(value) = paste() { insert(state, &value); }
            else { state.status_message = "Clipboard text unavailable.".into(); }
        }
        Some(Backspace | Delete) => {
            state.canvas_controls.text_edit.as_mut().unwrap().cursor.delete(&mut state.numeric_draft, code == Some(Backspace), options);
        }
        Some(ArrowUp | ArrowDown) => {
            let display = display(state, Some(draft), draft.owner, &state.numeric_draft, draft.options);
            let layout = layout(&display.text, draft.width.get(), draft.options);
            if let Some(index) = layout.caret_on_adjacent_line(draft.cursor.caret(), code == Some(ArrowDown)) {
                state.canvas_controls.text_edit.as_mut().unwrap().cursor.move_to(&state.numeric_draft, index, shift);
            }
        }
        Some(Home | End) if ctrl => state.canvas_controls.text_edit.as_mut().unwrap().cursor
            .move_to(&state.numeric_draft, if code == Some(Home) { 0 } else { usize::MAX }, shift),
        Some(key @ (ArrowLeft | ArrowRight | Home | End)) => {
            let direction = match key { ArrowLeft => TextMove::Left, ArrowRight => TextMove::Right, Home => TextMove::Home, _ => TextMove::End };
            state.canvas_controls.text_edit.as_mut().unwrap().cursor.move_caret(&state.numeric_draft, direction, shift);
        }
        Some(KeyS | KeyO) if ctrl => { finish(state, app); return active(state).is_some(); }
        _ if (!ctrl || modifiers.alt_key()) && input.text.is_some() => { insert(state, input.text.unwrap()); }
        _ => {}
    }
    true
}

#[cfg(test)]
std::thread_local! {
    pub(crate) static TEST_PASTE: Cell<Option<&'static str>> = const { Cell::new(None) };
}

fn paste() -> Option<String> {
    #[cfg(test)]
    if let Some(text) = TEST_PASTE.get() { return Some(text.into()); }
    script_console::paste_text()
}

fn display(state: &EditorState, draft: Option<&Draft>, owner: Entity, value: &str, options: Option<TextEditOptions>) -> TextEditDisplay {
    let mut cursor = draft.map(|d| d.cursor.clone()).unwrap_or_default();
    if let Some(draft) = draft {
        cursor.set_preedit(&state.ime_preedit, draft.preedit, options.unwrap_or_default());
    }
    let mut display = cursor.display(value, InputContentType::Standard, true);
    // Preserve line boundaries and scalar indices, masking composition as well.
    if options.is_some_and(|o| o.content_type == InputContentType::Password) && state.canvas_controls.show_password != Some(owner) {
        display.text = display.text.chars().map(|c| if matches!(c, '\r' | '\n') { c } else { '•' }).collect();
    }
    display
}

fn wrap(options: Option<TextEditOptions>) -> bool {
    options.is_none_or(|o| o.line_type != InputLineType::SingleLine)
}

fn layout(value: &str, width: f32, options: Option<TextEditOptions>) -> TextEditLayout {
    crate::kit::edit_layout(value, SIZE, UiRect { x: 0.0, y: 0.0, width, height: SIZE * 1.35 }, wrap(options))
}

pub(crate) fn field(tree: &mut UiTree, state: &EditorState, body: UiNodeId, row: UiNodeId, owner: Entity,
    value: &str, options: Option<TextEditOptions>, height: f32,
) {
    let id = if options.is_some() { INITIAL } else { SOURCE };
    let draft = active(state).filter(|d| d.owner == owner && d.id() == id);
    let value = if draft.is_some() { &state.numeric_draft } else { value };
    let display = display(state, draft, owner, value, options);
    let button = crate::insp_widgets::field_box(tree, id, state.hovered == id);
    let style = tree.get(button).unwrap().style;
    let border_color = match draft {
        Some(d) if !d.valid(value) => pk::ERR,
        Some(_) => pk::PINK,
        None => style.border_color,
    };
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    let available = crate::insp_widgets::inspector_available_width(tree, body) - left - right;
    let width = if available.is_finite() { (available - 16.0).floor().max(16.0) } else { 160.0 };
    let view = UiRect { x: 0.0, y: 0.0, width, height: height - 6.0 };
    tree.set_style(button, UiStyle { height: Some(height), border_color, pad: Some([6.0, 3.0, 6.0, 3.0]), clip_children: true, ..style });
    let viewport = tree.spawn(format!("{id}::viewport"), WidgetKind::Panel, UiStyle {
        width: Some(0.0), flex_grow: 1.0, height: Some(view.height), clip_children: true, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(button, viewport);
    tree.add_child(row, button);

    let geometry = layout(&display.text, width, options);
    let [sx, sy] = if let Some(draft) = draft {
        draft.width.set(width);
        let [x, y] = draft.scroll.get();
        let scroll = [
            if wrap(options) { 0.0 } else { geometry.horizontal_scroll(display.caret, x, view) },
            geometry.vertical_scroll(display.caret, y, view),
        ];
        draft.scroll.set(scroll);
        scroll
    } else { [0.0; 2] };
    let mark = |tree: &mut UiTree, label: &str, rect: UiRect, color| {
        if rect.y + rect.height <= sy || rect.y >= sy + view.height { return; }
        let node = tree.spawn(format!("{id}::{label}"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([rect.x - sx, rect.y - sy]), width: Some(rect.width), height: Some(rect.height),
            fill_color: color, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(viewport, node);
    };
    for rect in geometry.selection_rects(display.selection.clone()) {
        mark(tree, "selection", rect, crate::theme_ext::hex(0x345779));
    }
    let lines = geometry.lines();
    let text_width = if wrap(options) { width } else {
        lines.iter().flat_map(|line| &line.spans).map(|s| s.leading.max(s.trailing) + 4.0).fold(width, f32::max).ceil()
    };
    let text_height = lines.last().map_or(SIZE * 1.35, |line| line.top + line.height).ceil();
    let part = match (options.is_some(), draft.is_some()) {
        (true, true) => "Draft", (true, false) => "Value", (false, true) => "draft", (false, false) => "value",
    };
    // The stock TextInput appends a literal '|' when focused. Paint only its
    // glyphs here. The selection, caret and composition share the shaped layout.
    let kind = if draft.is_some() {
        WidgetKind::TextInput { value: display.text, placeholder: String::new(), focused: false, ime_preedit: String::new() }
    } else { WidgetKind::Label { text: display.text, font_size: SIZE } };
    let node = tree.spawn(format!("{id}::{part}"), kind, UiStyle {
        absolute_pos: Some([-sx, -sy]), width: Some(text_width), height: Some(text_height),
        font: FontKind::Sans, font_size: SIZE, text_color: pk::HI, text_align: TextAlign::Left,
        ellipsis: false, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(viewport, node);
    if draft.is_some() {
        for line in geometry.preedit_underlines(display.preedit) { mark(tree, "preedit", line, pk::IC_CANVAS); }
        if let Some(caret) = geometry.caret_rect(display.caret) { mark(tree, "caret", caret, pk::HI); }
    }
}

fn locate(state: &mut EditorState, tree: &UiTree, point: [f32; 2], extend: bool) {
    let Some(draft) = active(state) else { return };
    let id = draft.id();
    let Some(view) = crate::workspace::find_rect(tree, &format!("{id}::viewport")) else { return };
    let part = if id == SOURCE { "value" } else { "Value" };
    let width = crate::workspace::find_rect(tree, &format!("{id}::{part}"))
        .filter(|_| wrap(draft.options)).map_or(draft.width.get(), |r| r.width);
    draft.width.set(width);
    let display = display(state, Some(draft), draft.owner, &state.numeric_draft, draft.options);
    let geometry = layout(&display.text, width, draft.options);
    let [sx, sy] = draft.scroll.get();
    if let Some(index) = geometry.hit_test([point[0] - view.x + sx, point[1] - view.y + sy]) {
        let draft = state.canvas_controls.text_edit.as_mut().unwrap();
        draft.cursor.move_to(&state.numeric_draft, index, extend);
        draft.dragging = true;
    }
}

pub(crate) fn press(state: &mut EditorState, app: &App, name: &str, tree: &UiTree, point: [f32; 2], extend: bool) {
    if state.ime_preedit.is_empty() && active(state).is_some_and(|draft| draft.id() == name && draft.current(state, app)) {
        locate(state, tree, point, extend);
    }
}

pub(crate) fn motion(state: &mut EditorState, tree: Option<&UiTree>, point: [f32; 2]) -> bool {
    if !active(state).is_some_and(|draft| draft.dragging) { return false; }
    if let Some(tree) = tree { locate(state, tree, point, true); }
    true
}

/// Resolve blur before other panels can replace the shared form buffer. Capture
/// release even when the pointer has left the Inspector.
pub(crate) fn pointer_boundary(state: &mut EditorState, app: &mut App, tree: &UiTree, point: [f32; 2], pressed: bool) -> bool {
    let Some(draft) = active(state) else { return false };
    if !pressed {
        return std::mem::take(&mut state.canvas_controls.text_edit.as_mut().unwrap().dragging);
    }
    if crate::controls_ctx::hover_name(tree, point[0], point[1]) == draft.id() { return false; }
    finish(state, app);
    active(state).is_some()
}
