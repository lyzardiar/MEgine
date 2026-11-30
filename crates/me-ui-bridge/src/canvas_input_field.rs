//! Focused text editing, callbacks and caret geometry shared by both hosts.

use crate::canvas_actions::named_target;
use crate::{CanvasFrame, CanvasNode, CanvasReceiver};
use bevy_ecs::prelude::*;
use me_base::Vec2;
use me_platform::{KeyCode, Modifiers};
use me_scene::{CanvasBindingSlot, InputContentType, InputLineType, InputTextBinding, UiInputField, UiText, UiTextAlignV};
use me_script::call_canvas_global_input;
use me_ui::rect_layout::{clip_bounds, intersect_rect};
use me_ui::text_edit::{CARET_BLINK_INTERVAL_MS, TextEdit, TextEditLayout, TextEditOptions, TextMove};
use me_ui::{CanvasTextLayout, FontKind, TextAlign, TextAlignV, TextEngine, TextRun, UiRect};
use std::collections::HashMap;
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
pub struct CanvasKeySample {
    pub key: KeyCode,
    pub modifiers: Modifiers,
    /// Use a shared timestamp for keyboard and IME events from the same host batch.
    pub time: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasImeEvent<'a> {
    Preedit(&'a str, Option<(usize, usize)>),
    Commit(&'a str),
    Disabled,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CanvasInputHistory {
    pub value_changed: u32,
    pub submitted: u32,
    /// Omitted for password fields.
    pub last_value: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CanvasTextResult {
    pub consumed: bool,
    pub focused: Option<Entity>,
    pub value_changed: bool,
    pub submitted: bool,
    /// Host clipboard write request. Password fields never produce one.
    pub clipboard: Option<String>,
}

struct FocusedInput {
    receiver: CanvasReceiver,
    snapshot: String,
    edit: TextEdit,
    scroll_x: f32,
    blink_start: Instant,
    read_only_flash: Option<Instant>,
    ime_guard_time: Option<u64>,
}

pub(crate) struct InputVisual {
    pub owner: Entity,
    pub password: bool,
    pub text: String,
    pub layout: CanvasTextLayout,
    pub scroll_x: f32,
    geometry: Option<TextEditLayout>,
    rect: UiRect,
    caret: Option<UiRect>,
    pub selections: Vec<UiRect>,
    pub underlines: Vec<UiRect>,
}

impl InputVisual {
    fn new(frame: &CanvasFrame, owner: Entity, node: &CanvasNode, text: &UiText, field: &UiInputField, focus: Option<&mut FocusedInput>, engine: &mut TextEngine) -> Self {
        let rect = if node.legacy { node.target_rect } else { node.local_rect.top_down() };
        let single_line = field.line_type == InputLineType::SingleLine;
        let vertical = match text.v_align {
            UiTextAlignV::Top => TextAlignV::Top,
            UiTextAlignV::Middle => TextAlignV::Middle,
            UiTextAlignV::Bottom => TextAlignV::Bottom,
        };
        let layout = CanvasTextLayout { line_height_scale: text.line_height_scale, vertical, wrap: !single_line, pixel_perfect: node.pixel_perfect };
        let password = field.content_type == InputContentType::Password;
        let bullet = password && engine.supports_password_bullet(FontKind::Sans);
        let default_edit = TextEdit::default();
        let edit = focus.as_ref().map_or(&default_edit, |focus| &focus.edit);
        let display = edit.display(&field.text, options(field).content_type, bullet);
        let mut visual = Self { owner, password, text: display.text, layout, scroll_x: 0.0, geometry: None, rect, caret: None, selections: Vec::new(), underlines: Vec::new() };
        if let Some(focus) = focus {
            let run = TextRun { text: &visual.text, font_size: text.font_size * node.target_scale_y, font: FontKind::Sans, color: text.color, rect, clip: clip_bounds(rect), align: TextAlign::Left, ellipsis: false };
            let geometry = engine.layout_canvas_edit_text(run, layout);
            focus.scroll_x = if single_line { geometry.horizontal_scroll(display.caret, focus.scroll_x, rect) } else { 0.0 };
            visual.scroll_x = focus.scroll_x;
            let scale_x = if node.legacy { frame.roots[node.root_index].layout.target_scale()[0] } else { 1.0 };
            let shift = |mut decoration: UiRect| { decoration.x -= focus.scroll_x; decoration };
            visual.caret = geometry.caret_rect(display.caret).map(|mut caret| {
                caret.width *= scale_x;
                shift(caret)
            });
            visual.selections = geometry.selection_rects(display.selection).into_iter().map(shift).collect();
            visual.underlines = geometry.preedit_underlines(display.preedit).into_iter().map(|rect| {
                let mut rect = shift(rect);
                let height = underline_height(frame, node, rect);
                rect.y += rect.height - height;
                rect.height = height;
                rect
            }).collect();
            visual.geometry = Some(geometry);
        }
        visual
    }
}

#[derive(Default)]
pub(crate) struct CanvasInputFields {
    focus: Option<FocusedInput>,
    history: HashMap<Entity, CanvasInputHistory>,
    pub visuals: HashMap<Entity, InputVisual>,
    pub placeholder_opacity: HashMap<Entity, f32>,
    engine: Option<TextEngine>,
}

impl CanvasInputFields {
    pub fn focused(&self) -> Option<Entity> { self.focus.as_ref().map(|state| state.receiver.entity) }

    pub(crate) fn replay_edit_state(&self, entity: Entity, text: &str) -> (Option<usize>, String) {
        let Some(focus) = self.focus.as_ref().filter(|focus| focus.receiver.entity == entity) else { return (None, String::new()); };
        let display = focus.edit.display(text, me_ui::text_edit::InputContentType::Standard, false);
        let preedit: String = display.text.chars().skip(display.preedit.start).take(display.preedit.len()).collect();
        (Some(focus.edit.caret()), preedit)
    }

    pub fn composing(&self) -> bool { self.focus.as_ref().is_some_and(|focus| focus.edit.is_composing()) }

    pub fn history(&self, world: &World, entity: Entity) -> CanvasInputHistory {
        let mut history = self.history.get(&entity).cloned().unwrap_or_default();
        if world.get::<UiInputField>(entity).is_none_or(|field| field.content_type == InputContentType::Password) {
            history.last_value = None;
        }
        history
    }

    pub fn blur(&mut self) {
        if self.focus.take().is_none() { return; }
        // Refresh on the next layout or event. Suppress stale selection and preedit immediately.
        self.visuals.clear();
        self.placeholder_opacity.clear();
    }

    pub fn cancel_preedit(&mut self) {
        if let Some(focus) = &mut self.focus {
            focus.edit.cancel_preedit();
            focus.ime_guard_time = None;
            focus.blink_start = Instant::now();
        }
    }

    pub fn normalize_scene(world: &mut World) {
        for mut field in world.query::<&mut UiInputField>().iter_mut(world) {
            let normalized = options(&field).normalize(&field.text);
            if field.text != normalized { field.text = normalized; }
        }
    }

    pub fn refresh(&mut self, frame: &CanvasFrame, world: &World) {
        if self.focus.as_ref().is_some_and(|focus| !input_valid(frame, world, focus.receiver)) { self.blur(); }
        self.visuals.clear();
        self.placeholder_opacity.clear();
        for node in &frame.nodes {
            let Some(field) = world.get::<UiInputField>(node.entity) else { continue; };
            let mut focus = self.focus.as_mut().filter(|focus| focus.receiver.entity == node.entity);
            if field.read_only && let Some(focus) = focus.as_mut() { focus.edit.cancel_preedit(); }
            let has_value = !field.text.is_empty() || focus.as_ref().is_some_and(|focus| focus.edit.is_composing());
            let enabled = field.interactable && node.effective_group.effective_interactable;
            if let Ok(placeholder) = CanvasBindingSlot::InputPlaceholder.resolve(world, node.entity) && (has_value || !enabled) {
                self.placeholder_opacity.insert(placeholder, if has_value { 0.0 } else { input_text_opacity(field, enabled) });
            }
            let Ok(entity) = CanvasBindingSlot::InputText.resolve(world, node.entity) else { continue };
            let (Some(text_node), Some(text)) = (frame.node(entity), world.get::<UiText>(entity)) else { continue };
            let engine = self.engine.get_or_insert_with(TextEngine::new);
            let visual = InputVisual::new(frame, node.entity, text_node, text, field, focus, engine);
            self.visuals.insert(entity, visual);
        }
    }

    pub fn focus(&mut self, frame: &CanvasFrame, world: &World, receiver: CanvasReceiver) -> bool {
        if !input_valid(frame, world, receiver) { return false; }
        if self.focus.as_ref().is_none_or(|focus| focus.receiver != receiver) {
            let field = world.get::<UiInputField>(receiver.entity).unwrap();
            self.focus = Some(FocusedInput {
                receiver, snapshot: field.text.clone(), edit: TextEdit::new(field.text.chars().count()),
                scroll_x: 0.0, blink_start: Instant::now(), read_only_flash: None, ime_guard_time: None,
            });
        }
        true
    }

    pub fn focus_at(&mut self, frame: &CanvasFrame, world: &World, receiver: CanvasReceiver, position: [f32; 2]) {
        if !self.focus(frame, world, receiver) { return; }
        self.cancel_preedit();
        let prior_scroll = self.focus.as_ref().map_or(0.0, |focus| focus.scroll_x);
        self.refresh(frame, world);
        self.move_caret_at(frame, world, receiver, position, prior_scroll, false);
    }

    pub fn is_text_hit(&self, frame: &CanvasFrame, world: &World, owner: Entity, position: [f32; 2]) -> bool {
        CanvasBindingSlot::InputText.resolve(world, owner).ok().and_then(|text| frame.window_to_local(text, position))
            .is_some_and(|point| point.in_rect && point.in_clip && point.in_frustum && point.in_view)
    }

    pub fn extend_selection_at(&mut self, frame: &CanvasFrame, world: &World, receiver: CanvasReceiver, position: [f32; 2]) {
        let scroll = self.focus.as_ref().map_or(0.0, |focus| focus.scroll_x);
        self.move_caret_at(frame, world, receiver, position, scroll, true);
    }

    fn move_caret_at(&mut self, frame: &CanvasFrame, world: &World, receiver: CanvasReceiver, position: [f32; 2], scroll: f32, extend: bool) {
        let next_caret = (|| {
            let text_entity = CanvasBindingSlot::InputText.resolve(world, receiver.entity).ok()?;
            let visual = self.visuals.get(&text_entity)?;
            let node = frame.node(text_entity)?;
            let point = frame.window_to_local(text_entity, position)?;
            let [x, y] = if node.legacy { point.target } else { [point.local[0], -point.local[1]] };
            visual.geometry.as_ref()?.hit_test([x + scroll, y])
        })();
        if let Some(focus) = self.focus.as_mut().filter(|focus| focus.receiver == receiver) {
            focus.scroll_x = scroll;
            focus.blink_start = Instant::now();
            if let Some(caret) = next_caret && let Some(field) = world.get::<UiInputField>(receiver.entity) {
                focus.edit.move_to(&field.text, caret, extend);
            }
        }
        self.refresh(frame, world);
    }

    pub fn route_key(&mut self, frame: &CanvasFrame, world: &mut World, sample: CanvasKeySample, clipboard: Option<&str>) -> CanvasTextResult {
        let Some(mut focus) = self.take_valid_focus(frame, world) else { return CanvasTextResult::default() };
        let mut result = CanvasTextResult { consumed: true, focused: Some(focus.receiver.entity), ..Default::default() };
        if focus.edit.is_composing() || focus.ime_guard_time == Some(sample.time) {
            self.focus = Some(focus);
            return result;
        }
        let mut field = world.get_mut::<UiInputField>(focus.receiver.entity).unwrap();
        let opts = options(&field);
        let line_type = field.line_type;
        let mut keep_focus = true;
        let mut changed = false;
        let CanvasKeySample { key, modifiers, .. } = sample;
        let was_edit = matches!(key, KeyCode::Backspace | KeyCode::Delete)
            || (modifiers.ctrl && matches!(key, KeyCode::V | KeyCode::X));
        match key {
            KeyCode::Escape => {
                if field.text != focus.snapshot {
                    focus.snapshot.clone_into(&mut field.text);
                    changed = true;
                }
                keep_focus = false;
            }
            KeyCode::Enter if match line_type {
                InputLineType::SingleLine => true,
                InputLineType::MultiLineSubmit => !modifiers.shift,
                InputLineType::MultiLineNewline => modifiers.ctrl,
            } => {
                result.submitted = true;
                keep_focus = false;
            }
            KeyCode::Enter => {
                changed = focus.edit.insert(&mut field.text, "\n", opts);
                if opts.read_only { focus.read_only_flash = Some(Instant::now()); }
            }
            KeyCode::Backspace | KeyCode::Delete => changed = focus.edit.delete(&mut field.text, key == KeyCode::Backspace, opts),
            KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End => {
                let direction = match key {
                    KeyCode::ArrowLeft => TextMove::Left,
                    KeyCode::ArrowRight => TextMove::Right,
                    KeyCode::Home => TextMove::Home,
                    _ => TextMove::End,
                };
                focus.edit.move_caret(&field.text, direction, modifiers.shift);
            }
            KeyCode::ArrowUp | KeyCode::ArrowDown if line_type != InputLineType::SingleLine => {
                let geometry = field.text_entity.target().and_then(|entity| self.visuals.get(&entity))
                    .filter(|visual| visual.owner == focus.receiver.entity).and_then(|visual| visual.geometry.as_ref());
                if let Some(caret) = geometry.and_then(|geometry| geometry.caret_on_adjacent_line(focus.edit.caret(), key == KeyCode::ArrowDown)) {
                    focus.edit.move_to(&field.text, caret, modifiers.shift);
                }
            }
            KeyCode::A if modifiers.ctrl => focus.edit.select_all(&field.text),
            KeyCode::C if modifiers.ctrl => result.clipboard = focus.edit.copy_selection(&field.text, opts).map(str::to_owned),
            KeyCode::X if modifiers.ctrl => {
                result.clipboard = focus.edit.cut_selection(&mut field.text, opts);
                changed = result.clipboard.is_some();
            }
            KeyCode::V if modifiers.ctrl => {
                changed = clipboard.is_some_and(|text| focus.edit.insert(&mut field.text, text, opts));
            }
            _ => {}
        }
        if opts.read_only && was_edit { focus.read_only_flash = Some(Instant::now()); }
        let owner = focus.receiver.entity;
        if keep_focus {
            focus.blink_start = Instant::now();
            self.focus = Some(focus);
        }
        self.finish(frame, world, owner, changed, result)
    }

    pub fn route_text(&mut self, frame: &CanvasFrame, world: &mut World, text: &str, time: u64) -> CanvasTextResult {
        self.edit_text(frame, world, |focus, field, opts| {
            if focus.ime_guard_time == Some(time) || focus.edit.is_composing() { return false; }
            if opts.read_only && !text.is_empty() { focus.read_only_flash = Some(Instant::now()); }
            focus.edit.insert(&mut field.text, text, opts)
        })
    }

    pub fn route_ime(&mut self, frame: &CanvasFrame, world: &mut World, event: CanvasImeEvent<'_>, time: u64) -> CanvasTextResult {
        self.edit_text(frame, world, |focus, field, opts| {
            if focus.edit.is_composing() || !matches!(event, CanvasImeEvent::Disabled | CanvasImeEvent::Preedit("", _)) {
                focus.ime_guard_time = Some(time);
            }
            match event {
                CanvasImeEvent::Preedit(text, cursor) => { focus.edit.set_preedit(text, cursor, opts); false }
                CanvasImeEvent::Commit(text) => focus.edit.commit_preedit(&mut field.text, text, opts),
                CanvasImeEvent::Disabled => { focus.edit.cancel_preedit(); false }
            }
        })
    }

    fn take_valid_focus(&mut self, frame: &CanvasFrame, world: &World) -> Option<FocusedInput> {
        let focus = self.focus.take()?;
        if input_valid(frame, world, focus.receiver) { return Some(focus); }
        self.refresh(frame, world);
        None
    }

    fn edit_text(&mut self, frame: &CanvasFrame, world: &mut World, edit: impl FnOnce(&mut FocusedInput, &mut UiInputField, TextEditOptions) -> bool) -> CanvasTextResult {
        let Some(mut focus) = self.take_valid_focus(frame, world) else { return CanvasTextResult::default() };
        let owner = focus.receiver.entity;
        let changed = {
            let mut field = world.get_mut::<UiInputField>(owner).unwrap();
            let opts = options(&field);
            edit(&mut focus, &mut field, opts)
        };
        focus.blink_start = Instant::now();
        self.focus = Some(focus);
        self.finish(frame, world, owner, changed, CanvasTextResult { consumed: true, ..Default::default() })
    }

    fn finish(&mut self, frame: &CanvasFrame, world: &mut World, owner: Entity, changed: bool, mut result: CanvasTextResult) -> CanvasTextResult {
        if changed || result.submitted {
            let field = world.get::<UiInputField>(owner).unwrap();
            let binding = if changed { &field.on_value_changed } else { &field.on_submit }.clone();
            let password = field.content_type == InputContentType::Password;
            let shown = TextEdit::default().display(&field.text, options(field).content_type, true).text;
            let history = self.history.entry(owner).or_default();
            let count = if changed { &mut history.value_changed } else { &mut history.submitted };
            *count = count.saturating_add(1);
            history.last_value = (!password).then(|| shown.clone());
            dispatch(world, owner, binding, &shown, *count);
        }
        self.refresh(frame, world);
        result.focused = self.focused();
        result.value_changed = changed;
        result
    }

    pub fn visible_caret(&self, owner: Entity, visual: &InputVisual) -> Option<UiRect> {
        let focus = self.focus.as_ref().filter(|focus| focus.receiver.entity == owner)?;
        let interval = focus.blink_start.elapsed().as_millis() / u128::from(CARET_BLINK_INTERVAL_MS);
        (focus.edit.is_composing() || interval.is_multiple_of(2)).then_some(visual.caret).flatten()
    }

    pub fn read_only_flash(&self, owner: Entity) -> bool {
        self.focus.as_ref().is_some_and(|focus| focus.receiver.entity == owner
            && focus.read_only_flash.is_some_and(|start| start.elapsed().as_millis() < 160))
    }

    /// A host-window physical-pixel bounding box, independent of the blink phase.
    pub fn ime_cursor_area(&self, frame: &CanvasFrame, world: &World) -> Option<UiRect> {
        let owner = self.focused()?;
        let target = CanvasBindingSlot::InputText.resolve(world, owner).ok().unwrap_or(owner);
        let node = frame.node(target)?;
        if node.clipped_out { return None; }
        let rect = if let Some(visual) = self.visuals.get(&target) {
            intersect_rect(visual.caret?, visual.rect)?
        } else {
            let rect = if node.legacy { node.target_rect } else { node.local_rect.top_down() };
            UiRect { width: rect.width.min(2.0), ..rect }
        };
        frame.clipped_paint_rect(node, rect)
    }
}

fn underline_height(frame: &CanvasFrame, node: &CanvasNode, rect: UiRect) -> f32 {
    let Some(view) = frame.view() else { return rect.height; };
    if node.legacy { return rect.height * view.viewport.target_size[1] as f32 / view.viewport.window_slot.height; }
    let x = rect.x + rect.width * 0.5;
    let y = -rect.y - rect.height;
    let window = |p| frame.project_local(node.entity, p).and_then(|point| view.viewport.target_to_window(point)).map(Vec2::from_array);
    let Some((origin, down)) = window([x, y]).zip(window([x, y - 1.0])) else { return rect.height; };
    let Some(right) = window([x + 1.0, y]) else { return rect.height; };
    let tangent = right - origin;
    let scale = tangent.perp_dot(down - origin).abs() / tangent.length();
    if scale.is_finite() && scale > 0.0 { rect.height / scale } else { rect.height }
}

pub(crate) fn input_valid(frame: &CanvasFrame, world: &World, receiver: CanvasReceiver) -> bool {
    frame.group_interactable(receiver.entity) && world.get::<UiInputField>(receiver.entity).is_some_and(|field| field.interactable)
        && frame.active_in_world(world, receiver.entity, receiver.canvas)
        && frame.clipped_screen_rect(receiver.entity).is_some()
}

pub(crate) fn input_text_opacity(field: &UiInputField, enabled: bool) -> f32 {
    if enabled { 1.0 } else { field.disabled_color[3].clamp(0.0, 1.0) }
}

fn options(field: &UiInputField) -> TextEditOptions {
    use me_ui::text_edit::{InputContentType as Content, InputLineType as Line};
    TextEditOptions {
        character_limit: field.character_limit, read_only: field.read_only,
        line_type: match field.line_type {
            InputLineType::SingleLine => Line::SingleLine,
            InputLineType::MultiLineSubmit => Line::MultiLineSubmit,
            InputLineType::MultiLineNewline => Line::MultiLineNewline,
        },
        content_type: match field.content_type {
            InputContentType::Standard => Content::Standard,
            InputContentType::IntegerNumber => Content::IntegerNumber,
            InputContentType::DecimalNumber => Content::DecimalNumber,
            InputContentType::Password => Content::Password,
        },
    }
}

fn dispatch(world: &mut World, owner: Entity, binding: InputTextBinding, text: &str, count: u32) {
    match binding {
        InputTextBinding::None => {}
        InputTextBinding::SyncText { target_name, prefix } => {
            if let Some(target) = named_target::<UiText>(world, &target_name) && let Some(mut target) = world.get_mut::<UiText>(target) {
                target.text = prefix + text;
            }
        }
        InputTextBinding::ScriptCallback { fn_name } => {
            let _ = call_canvas_global_input(world, owner, &fn_name, text, count);
        }
    }
}
