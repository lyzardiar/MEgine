//! Graphic-effect drafts, pointer ownership, and keyboard routing.

use super::*;
use crate::{controls_ctx::resolve_hit, state::{ColorTarget, FocusedInput}};
use me_ui::UiTree;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

pub(super) struct Draft {
    pub(super) kind: Kind,
    pub(super) targets: Vec<Target>,
    pub(super) mode: Mode,
}

pub(super) enum Mode {
    Number { field: Field, text: Text, pointer: Option<Pointer> },
    Color { channel: usize, text: Option<Text> },
}

pub(super) struct Pointer { x: f32, moved: bool }

pub(crate) struct Text {
    pub(crate) value: String,
    cursor: usize,
    replace: bool,
    undo: Vec<String>,
    redo: Vec<String>,
}

impl Text {
    pub(crate) fn new(value: impl ToString) -> Self {
        let value = value.to_string();
        Self { cursor: value.len(), value, replace: true, undo: Vec::new(), redo: Vec::new() }
    }

    pub(super) fn number(&self) -> Option<f32> { self.value.trim().parse::<f32>().ok() }

    fn remember(&mut self) {
        self.undo.push(self.value.clone());
        self.redo.clear();
    }

    pub(crate) fn insert(&mut self, value: &str) {
        self.remember();
        if std::mem::take(&mut self.replace) { self.value.clear(); self.cursor = 0; }
        self.value.insert_str(self.cursor, value);
        self.cursor += value.len();
    }

    pub(crate) fn key(&mut self, code: KeyCode, ctrl: bool, shift: bool) -> bool {
        if ctrl && matches!(code, KeyCode::KeyZ | KeyCode::KeyY) {
            let (from, to) = if shift || code == KeyCode::KeyY { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
            if let Some(value) = from.pop() { to.push(std::mem::replace(&mut self.value, value)); self.cursor = self.value.len(); }
            self.replace = false;
            return true;
        }
        if ctrl && code == KeyCode::KeyA { self.replace = true; return true; }
        if ctrl { return false; }
        let left = self.value[..self.cursor].char_indices().next_back().map_or(0, |(i, _)| i);
        let right = self.cursor + self.value[self.cursor..].chars().next().map_or(0, char::len_utf8);
        match code {
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.value.len(),
            KeyCode::ArrowLeft => self.cursor = if self.replace { 0 } else { left },
            KeyCode::ArrowRight => self.cursor = if self.replace { self.value.len() } else { right },
            KeyCode::Backspace | KeyCode::Delete => {
                self.remember();
                if self.replace { self.value.clear(); self.cursor = 0; }
                else if code == KeyCode::Backspace { self.value.replace_range(left..self.cursor, ""); self.cursor = left; }
                else { self.value.replace_range(self.cursor..right, ""); }
            }
            _ => return false,
        }
        self.replace = false;
        true
    }
}

fn shared_text(targets: &[Target], read: impl Fn(Effect) -> f32) -> Text {
    let first = read(targets[0].value);
    if targets.iter().skip(1).any(|t| read(t.value) != first) { Text::new(MIXED) } else { Text::new(first) }
}

impl Draft {
    pub(super) fn current(&self, state: &EditorState, world: &World) -> bool {
        self.targets.iter().map(|t| t.entity).eq(state.inspected_entities().iter().copied())
            && self.targets.iter().all(|t| editable(state, t.entity) && self.kind.read(world, t.entity) == Some(t.before))
    }

    pub(super) fn valid_color(&self) -> bool { self.targets.iter().all(|t| t.value.color().into_iter().all(channel_valid)) }

    pub(super) fn invalid(&self) -> bool {
        match &self.mode {
            Mode::Number { field, text, .. } => text.value != MIXED && !text.number().is_some_and(|value| field.valid(value)),
            Mode::Color { text: Some(text), .. } => text.value != MIXED && !text.number().is_some_and(channel_valid),
            Mode::Color { text: None, .. } => false,
        }
    }

    fn text(&mut self) -> Option<&mut Text> {
        match &mut self.mode { Mode::Number { text, .. } => Some(text), Mode::Color { text, .. } => text.as_mut() }
    }

    fn preview_text(&mut self) {
        match &self.mode {
            Mode::Number { field, text, .. } => {
                if text.value == MIXED {
                    for t in &mut self.targets { t.value = t.before; }
                } else if let Some(value) = text.number().filter(|&value| field.valid(value)) {
                    for t in &mut self.targets { t.value = field.put(t.before, value); }
                }
            }
            Mode::Color { channel, text: Some(text) } => {
                let value = text.number().filter(|&value| channel_valid(value)).map(zero_normalized);
                if value.is_none() && text.value != MIXED { return; }
                for t in &mut self.targets {
                    let mut color = t.value.color();
                    color[*channel] = value.unwrap_or_else(|| t.before.color()[*channel]);
                    t.value = t.value.with_color(color);
                }
            }
            Mode::Color { .. } => {}
        }
    }
}

fn begin(state: &mut EditorState, app: &App, kind: Kind, make_mode: impl FnOnce(&[Target]) -> Mode) {
    let Some(targets) = capture(state, app, kind) else { return; };
    state.graphic_effects.draft = Some(Draft { kind, mode: make_mode(&targets), targets });
    state.focus_panel = FocusPanel::Inspector;
}

pub(super) fn begin_number(state: &mut EditorState, app: &App, field: Field, x: Option<f32>) {
    if state.graphic_effects.draft.is_some() { cancel(state); }
    begin(state, app, field.kind(), |targets| Mode::Number { field, text: shared_text(targets, |v| field.get(v)), pointer: x.map(|x| Pointer { x, moved: false }) });
    if state.graphic_effects.draft.is_some() {
        state.focused_input = FocusedInput::InspectorCanvas;
        state.numeric_field = Some(field.id().into());
        state.canvas_controls.focus = Some(field.id().into());
    }
}

pub(super) fn open_color(state: &mut EditorState, app: &mut App, kind: Kind) {
    finish_text(state, app);
    state.close_menus();
    begin(state, app, kind, |_| Mode::Color { channel: 0, text: None });
    if state.graphic_effects.draft.is_some() {
        state.color_target = Some(ColorTarget::GraphicEffect(kind));
        state.open_menu = OpenMenu::ColorPicker;
        state.canvas_controls.focus = Some(kind.color().into());
    }
}

pub(crate) fn cancel(state: &mut EditorState) -> bool { take(state).is_some() }

fn take(state: &mut EditorState) -> Option<Draft> {
    let draft = state.graphic_effects.draft.take()?;
    match draft.mode {
        Mode::Number { field, .. } => {
            state.numeric_field = None;
            state.canvas_controls.focus = Some(field.id().into());
        }
        Mode::Color { .. } => {
            state.color_target = None;
            if state.open_menu == OpenMenu::ColorPicker { state.open_menu = OpenMenu::None; }
            state.canvas_controls.focus = Some(draft.kind.color().into());
        }
    }
    state.focused_input = FocusedInput::None;
    state.ime_preedit.clear();
    Some(draft)
}

fn finish(state: &mut EditorState, app: &mut App) {
    let Some(draft) = take(state) else { return; };
    if draft.current(state, &app.world) && !draft.invalid() { commit(state, app, draft.kind, &draft.targets); }
}

pub(crate) fn finish_text(state: &mut EditorState, app: &mut App) -> bool {
    if !state.graphic_effects.draft.as_ref().is_some_and(|draft| matches!(draft.mode, Mode::Number { .. })) { return false; }
    finish(state, app);
    true
}

pub(crate) fn insert_text(state: &mut EditorState, value: &str) -> bool {
    let Some(draft) = &mut state.graphic_effects.draft else { return false; };
    let Some(text) = draft.text() else { return false; };
    text.insert(value);
    draft.preview_text();
    true
}

pub(crate) fn color(state: &EditorState, app: &App, kind: Kind) -> [f32; 4] {
    let rgba = state.inspected_entity().and_then(|entity| effective(state, &app.world, entity, kind)).unwrap_or_else(|| kind.default_value()).color();
    rgba.map(|value| if channel_valid(value) { value } else { 0.0 })
}

pub(crate) fn mixed_channels(state: &EditorState) -> [bool; 4] {
    let Some(draft) = &state.graphic_effects.draft else { return [false; 4] };
    let first = draft.targets[0].value.color();
    std::array::from_fn(|i| draft.targets.iter().skip(1).any(|t| t.value.color()[i] != first[i]))
}

pub(crate) fn stage_color(state: &mut EditorState, app: &App, color: [f32; 4], channel: Option<usize>) {
    if !color.into_iter().all(channel_valid) { return; }
    let current = state.graphic_effects.draft.as_ref().is_some_and(|draft| draft.current(state, &app.world));
    if current && let Some(draft) = &mut state.graphic_effects.draft && let Mode::Color { text, .. } = &mut draft.mode {
        *text = None;
        for t in &mut draft.targets {
            let mut next = t.value.color();
            if let Some(i) = channel { next[i] = zero_normalized(color[i]); } else { next = color.map(zero_normalized); }
            t.value = t.value.with_color(next);
        }
    }
}

pub(crate) fn color_command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(state.color_target, Some(ColorTarget::GraphicEffect(_))) { return false; }
    match id {
        "CgeColorApply" => {
            if state.graphic_effects.draft.as_ref().is_some_and(|draft| !draft.invalid() && draft.valid_color()) { finish(state, app); }
        }
        "CgeColorCancel" => { cancel(state); }
        _ => {
            let Some(channel) = id.strip_prefix("CgeColorChannel").and_then(|n| n.parse::<usize>().ok()).filter(|&n| n < 4) else { return false; };
            if let Some(draft) = &mut state.graphic_effects.draft {
                draft.mode = Mode::Color { channel, text: Some(shared_text(&draft.targets, |v| v.color()[channel])) };
                state.focused_input = FocusedInput::InspectorCanvas;
            }
        }
    }
    true
}

pub(crate) fn pointer_button(tree: &UiTree, point: [f32; 2], button: MouseButton, phase: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    if button != MouseButton::Left { return dragging(state); }
    match phase {
        ElementState::Pressed => pointer_press(tree, point, state, app),
        ElementState::Released => pointer_release(state, app, point[0]),
    }
}

fn pointer_press(tree: &UiTree, [x, y]: [f32; 2], state: &mut EditorState, app: &mut App) -> bool {
    let name = tree.hit_test(x, y).and_then(|id| resolve_hit(tree, id)).map(|(id, _)| id).unwrap_or_default();
    if color_command(&name, state, app) { return true; }
    if matches!(state.color_target, Some(ColorTarget::GraphicEffect(_))) {
        if name.starts_with("ColorSwatch_") {
            return crate::control_actions::handle_unity_command(&name, state, app, None);
        }
        if !name.starts_with("Slider_Color") && name != "ColorPickerPopover" { cancel(state); }
    }
    if let Some(field) = Field::ALL.into_iter().find(|field| field.id() == name) {
        let same_field = state.graphic_effects.draft.as_ref().is_some_and(|draft| matches!(draft.mode, Mode::Number { field: current, .. } if current == field));
        if same_field && let Some(Draft { mode: Mode::Number { pointer, .. }, .. }) = &mut state.graphic_effects.draft {
            *pointer = Some(Pointer { x, moved: false });
        } else {
            crate::keyboard::finish_text_focus(state, app);
            state.close_menus();
            begin_number(state, app, field, Some(x));
        }
        return true;
    }
    if ["EntityRow_", "ProjItem_", "ProjDir_", "AssetRow_", "DockTab_"].iter().any(|prefix| name.starts_with(prefix))
        || matches!(name.as_str(), "scene_view" | "HierSceneRoot" | "PlayButton" | "StepButton" | "InspLockBtn") { cancel(state); }
    else { finish_text(state, app); }
    false
}

pub(crate) fn pointer_move(state: &mut EditorState, app: &App, x: f32) -> bool {
    let Some(draft) = &state.graphic_effects.draft else { return false; };
    if !draft.current(state, &app.world) { cancel(state); return false; }
    let Some(draft) = &mut state.graphic_effects.draft else { return false; };
    let Mode::Number { field, text, pointer: Some(pointer) } = &mut draft.mode else { return false; };
    let dx = x - pointer.x;
    if !dx.is_finite() || (!pointer.moved && dx.abs() < 4.0) { return true; }
    pointer.moved = true;
    let (lo, hi) = field.range();
    for t in &mut draft.targets {
        let start = field.get(t.before);
        let value = (if start.is_finite() { start } else { 0.0 }) + dx * 0.1;
        t.value = field.put(t.before, value.clamp(lo, hi));
    }
    *text = shared_text(&draft.targets, |v| field.get(v));
    true
}

fn pointer_release(state: &mut EditorState, app: &mut App, x: f32) -> bool {
    if !pointer_move(state, app, x) { return false; }
    let Some(draft) = &mut state.graphic_effects.draft else { return false; };
    let Mode::Number { pointer, .. } = &mut draft.mode else { return false; };
    if pointer.take().is_some_and(|pointer| pointer.moved) { finish(state, app); }
    true
}

pub(crate) fn dragging(state: &EditorState) -> bool {
    state.graphic_effects.draft.as_ref().is_some_and(|draft| matches!(draft.mode, Mode::Number { pointer: Some(_), .. }))
}

pub(crate) fn key(code: KeyCode, ctrl: bool, shift: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(draft) = &mut state.graphic_effects.draft {
        if code == KeyCode::Escape { return cancel(state); }
        let enter = matches!(code, KeyCode::Enter | KeyCode::NumpadEnter);
        if !ctrl && !alt && (enter || code == KeyCode::Tab) {
            if draft.invalid() { return true; }
            match &mut draft.mode {
                Mode::Number { .. } => {
                    finish(state, app);
                    if !enter {
                        if let Some(control) = state.canvas_controls.focus.clone() && state.prefab_ui.tab_order.borrow().contains(&control) {
                            state.prefab_ui.keyboard = Some(control);
                        }
                        if !crate::inspector_panel::prefab::prefab_ops::key(code, shift, state, app) {
                            crate::inspector_2d_actions::tab_field(state, app, shift);
                        }
                    }
                }
                Mode::Color { channel, text } if code == KeyCode::Tab => {
                    *channel = (*channel + if shift { 5 } else { 1 }) % 6;
                    *text = None;
                    state.focused_input = FocusedInput::None;
                }
                Mode::Color { channel: 4, .. } => return color_command("CgeColorApply", state, app),
                Mode::Color { channel: 5, .. } => return color_command("CgeColorCancel", state, app),
                Mode::Color { channel, text } => {
                    if text.is_some() { *text = None; state.focused_input = FocusedInput::None; }
                    else {
                        *text = Some(shared_text(&draft.targets, |v| v.color()[*channel]));
                        state.focused_input = FocusedInput::InspectorCanvas;
                    }
                }
            }
            return true;
        }
        if !alt && draft.text().is_some_and(|text| text.key(code, ctrl, shift)) {
            draft.preview_text();
            return true;
        }
        return false;
    }
    if ctrl || alt || state.focus_panel != FocusPanel::Inspector || state.open_menu != OpenMenu::None
        || !matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) { return false; }
    let Some(id) = state.canvas_controls.focus.clone().filter(|id| ui::tab_control(state, id)) else { return false; };
    if let Some(prefab) = crate::inspector_panel::prefab::prefab_ops::keyboard_target(state) && prefab != id { return false; }
    if Kind::ALL.into_iter().any(|kind| id == kind.menu()) {
        return crate::inspector_actions::handle_inspector_command(&id, state, app, None);
    }
    command(&id, state, app)
}
