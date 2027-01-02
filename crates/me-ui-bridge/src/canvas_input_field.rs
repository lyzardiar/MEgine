//! Focused text editing, callbacks and caret geometry shared by both hosts.

use crate::canvas_font::CanvasTextGeometry;
use crate::canvas_a11y::replay::{CanvasA11yCallbackPayload, CanvasA11yCallbackTrace};
use crate::{CanvasFrame, CanvasNode, CanvasReceiver, CanvasRuntime};
use bevy_ecs::prelude::*;
use me_base::Vec2;
use me_platform::{KeyCode, Modifiers};
use me_scene::{CanvasBindingSlot, InputContentType, InputLineType, InputTextBinding, UiInputField, UiText};
use me_script::call_canvas_global_input;
use me_ui::rect_layout::{clip_bounds, intersect_rect};
use me_ui::text_edit::{CARET_WIDTH, TextEdit, TextEditDisplay, TextEditLayout, TextEditOptions, TextMove};
use me_ui::{CanvasFontQuery, CanvasTextLayout, CanvasTextStyle, FontKind, TextAlign, TextEngine, TextRun, UiRect};
use std::collections::HashMap;
use std::ops::Range;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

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
    pub end_edit: u32,
    /// Omitted for password fields. Keep the per-event values independent of later typing.
    pub last_value: Option<String>,
    pub last_changed: Option<String>,
    pub last_submitted: Option<String>,
    pub last_end_edit: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CanvasTextResult {
    pub consumed: bool,
    pub focused: Option<Entity>,
    pub value_changed: bool,
    pub submitted: bool,
    pub ended: bool,
    /// Host clipboard write request. Password fields never produce one.
    pub clipboard: Option<String>,
}

/// Current input geometry and committed value for host checkpoints.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasInputState {
    pub text_entity: Entity,
    pub placeholder_entity: Option<Entity>,
    pub focused: bool,
    pub composing: bool,
    pub password: bool,
    pub mask: Option<char>,
    /// Password values are omitted.
    pub committed_text: Option<String>,
    pub caret_index: Option<usize>,
    pub selection: Option<Range<usize>>,
    /// Stable window-pixel bounds, independent of the caret blink phase.
    pub caret: Option<UiRect>,
    pub selection_rects: Vec<UiRect>,
    pub preedit_underlines: Vec<UiRect>,
    pub scroll_x: f32,
    pub scroll_y: f32,
}

impl CanvasRuntime {
    pub fn input_state(&self, world: &World, owner: Entity) -> Option<CanvasInputState> {
        self.inputs.state(self.frame(), world, owner)
    }

    /// Returns the focused field's editing caret even when it has no text geometry.
    pub fn input_caret_index(&self, owner: Entity) -> Option<usize> {
        self.inputs.focus.as_ref().filter(|focus| focus.receiver.entity == owner).map(|focus| focus.edit.caret())
    }
}

struct FocusedInput {
    receiver: CanvasReceiver,
    snapshot: String,
    edit: TextEdit,
    scroll: [f32; 2],
    blink_start: Instant,
    read_only_flash: Option<Instant>,
    ime_guard_time: Option<u64>,
}

pub(crate) struct InputVisual {
    pub owner: Entity,
    pub password: bool,
    mask: Option<char>,
    pub text: String,
    pub layout: CanvasTextLayout,
    pub scroll: [f32; 2],
    geometry: Option<TextEditLayout>,
    text_space: CanvasTextGeometry,
    rect: UiRect,
    caret: Option<UiRect>,
    pub selections: Vec<UiRect>,
    pub underlines: Vec<UiRect>,
}

impl InputVisual {
    fn new(frame: &CanvasFrame, owner: Entity, node: &CanvasNode, text: &UiText, field: &UiInputField, focus: Option<&mut FocusedInput>, engine: &mut TextEngine) -> Self {
        let rect = if node.legacy { node.target_rect } else { node.local_rect.top_down() };
        let text_space = CanvasTextGeometry::new(frame, node, rect);
        let layout = input_text_layout(text, field, node.pixel_perfect);
        let password = field.content_type == InputContentType::Password;
        let query = frame.font_query(Some(node.entity));
        let (display, mask) = input_display(field, focus.as_ref().map(|focus| &focus.edit), engine, query);
        let mut visual = Self { owner, password, mask, text: display.text, layout, scroll: [0.0; 2], geometry: None, text_space, rect, caret: None, selections: Vec::new(), underlines: Vec::new() };
        if let Some(focus) = focus {
            let font_size = if text_space.logical { text.font_size } else { text.font_size * node.target_scale_y };
            let shape = text_space.shape;
            let run = TextRun { text: &visual.text, font_size, font: FontKind::Sans, color: text.color, rect: shape, clip: clip_bounds(shape), align: TextAlign::Left, ellipsis: false };
            let geometry = engine.layout_canvas_edit_text_with_fonts(run, CanvasTextStyle { layout, fonts: query });
            let [scale_x, scale_y] = text_space.scale;
            let width = field.effective_edit_style().caret_width as f32;
            let caret_scale = if node.legacy && !text_space.logical { frame.roots[node.root_index].layout.target_scale()[0] } else { 1.0 };
            let caret = geometry.caret_rect(display.caret).map(|caret| UiRect { width: width * caret_scale, ..caret });
            let visible = if node.legacy { node.clip.and_then(|clip| intersect_rect(rect, clip)).unwrap_or(rect) } else { rect };
            let [x, y] = text_space.to_shape([visible.x, visible.y]);
            let viewport = UiRect { x, y, width: visible.width / scale_x, height: visible.height / scale_y };
            focus.scroll = if layout.wrap {
                [0.0, geometry.vertical_scroll(display.caret, focus.scroll[1] / scale_y, viewport) * scale_y]
            } else if width == CARET_WIDTH {
                // Preserve existing scroll offsets for fields with the default-width caret.
                [geometry.horizontal_scroll(display.caret, focus.scroll[0] / scale_x, shape) * scale_x, 0.0]
            } else {
                // A mask may inset either edge of the text rectangle. Align scroll zero to its left edge.
                let offset = shape.x - viewport.x;
                let current = focus.scroll[0] / scale_x - offset;
                let scroll = caret.map_or(0.0, |caret| geometry.horizontal_scroll_for_rect(caret, current, UiRect { x: shape.x, ..viewport }) + offset);
                [scroll * scale_x, 0.0]
            };
            visual.scroll = focus.scroll;
            let shift = |decoration| {
                let mut rect = text_space.to_paint(decoration);
                rect.x -= focus.scroll[0];
                rect.y -= focus.scroll[1];
                rect
            };
            visual.caret = caret.map(|mut caret| {
                if layout.wrap && width != CARET_WIDTH {
                    // A wrapped line can fill the shaping rectangle exactly, leaving no trailing space.
                    caret.x = caret.x.min(shape.x + (shape.width - caret.width).max(0.0));
                }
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
    pub(super) end_callback_revision: u64,
    pub visuals: HashMap<Entity, InputVisual>,
    pub placeholder_opacity: HashMap<Entity, f32>,
}

impl CanvasInputFields {
    pub(crate) fn forget_virtual_control(&mut self, entity: Entity) { self.history.remove(&entity); }

    pub fn focused(&self) -> Option<Entity> { self.focus.as_ref().map(|state| state.receiver.entity) }

    #[cfg(any(test, feature = "devtools-probes"))]
    pub(crate) fn replay_edit_state(&self, entity: Entity, text: &str) -> (Option<usize>, String) {
        let Some(focus) = self.focus.as_ref().filter(|focus| focus.receiver.entity == entity) else { return (None, String::new()); };
        let display = focus.edit.display(text, me_ui::text_edit::InputContentType::Standard, false);
        let preedit: String = display.text.chars().skip(display.preedit.start).take(display.preedit.len()).collect();
        (Some(focus.edit.caret()), preedit)
    }

    pub(crate) fn layout_display(&self, owner: Entity, field: &UiInputField, engine: &mut TextEngine, query: CanvasFontQuery<'_>) -> String {
        let edit = self.focus.as_ref().filter(|focus| focus.receiver.entity == owner && field.interactable && !field.read_only).map(|focus| &focus.edit);
        input_display(field, edit, engine, query).0.text
    }

    pub(crate) fn layout_edit(&self) -> Option<(Entity, TextEdit)> {
        self.focus.as_ref().map(|focus| (focus.receiver.entity, focus.edit.clone()))
    }

    pub(crate) fn layout_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let Some(focus) = &self.focus else { return 0; };
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        focus.receiver.entity.to_bits().hash(&mut hasher);
        focus.receiver.canvas.to_bits().hash(&mut hasher);
        focus.edit.caret().hash(&mut hasher);
        focus.edit.selection().hash(&mut hasher);
        focus.edit.is_composing().hash(&mut hasher);
        let display = focus.edit.display("", me_ui::text_edit::InputContentType::Standard, false);
        display.text.hash(&mut hasher);
        display.preedit.hash(&mut hasher);
        hasher.finish()
    }

    fn state(&self, frame: &CanvasFrame, world: &World, owner: Entity) -> Option<CanvasInputState> {
        let field = world.get::<UiInputField>(owner)?;
        let text_entity = CanvasBindingSlot::InputText.resolve(world, owner).ok()?;
        let visual = self.visuals.get(&text_entity).filter(|visual| visual.owner == owner)?;
        let node = frame.node(text_entity)?;
        let focus = self.focus.as_ref().filter(|focus| focus.receiver.entity == owner);
        let project = |rect| intersect_rect(rect, visual.rect).and_then(|rect| frame.clipped_paint_rect(node, rect));
        Some(CanvasInputState {
            text_entity, placeholder_entity: CanvasBindingSlot::InputPlaceholder.resolve(world, owner).ok(),
            focused: focus.is_some(), composing: focus.is_some_and(|focus| focus.edit.is_composing()), password: visual.password, mask: visual.mask,
            committed_text: (!(visual.password || field.content_type == InputContentType::Password)).then(|| field.text.clone()),
            caret_index: focus.map(|focus| focus.edit.caret()), selection: focus.map(|focus| focus.edit.selection()),
            caret: visual.caret.and_then(project), selection_rects: visual.selections.iter().copied().filter_map(project).collect(),
            preedit_underlines: visual.underlines.iter().copied().filter_map(project).collect(),
            scroll_x: visual.scroll[0], scroll_y: visual.scroll[1],
        })
    }

    pub fn composing(&self) -> bool { self.focus.as_ref().is_some_and(|focus| focus.edit.is_composing()) }

    pub(crate) fn callback_counts(&self) -> (u64, u64) {
        self.history.values().fold((0, 0), |(changed, submitted), item| {
            (changed + u64::from(item.value_changed), submitted + u64::from(item.submitted))
        })
    }

    pub(crate) fn semantic_edit_blocked(&self, time: u64) -> bool {
        self.focus.as_ref().is_some_and(|focus| focus.edit.is_composing() || focus.ime_guard_time == Some(time))
    }

    pub(crate) fn replace_committed(&mut self, frame: &CanvasFrame, world: &mut World, owner: Entity, text: &str) -> CanvasTextResult {
        let Some(mut field) = world.get_mut::<UiInputField>(owner) else { return CanvasTextResult::default(); };
        let opts = options(&field);
        let mut temporary = TextEdit::default();
        let edit = self.focus.as_mut().filter(|focus| focus.receiver.entity == owner).map_or(&mut temporary, |focus| &mut focus.edit);
        edit.select_all(&field.text);
        let changed = if text.is_empty() { edit.delete(&mut field.text, false, opts) } else { edit.insert(&mut field.text, text, opts) };
        self.finish(frame, world, owner, changed, CanvasTextResult { consumed: true, ..Default::default() })
    }

    pub(crate) fn confirm_editing(&mut self, frame: &CanvasFrame, world: &mut World) -> CanvasTextResult {
        let Some(mut focus) = self.take_valid_focus(frame, world) else { return CanvasTextResult::default(); };
        let owner = focus.receiver.entity;
        let Some(mut field) = world.get_mut::<UiInputField>(owner) else { return CanvasTextResult::default(); };
        let (submitted, changed) = confirm_text(&mut focus, &mut field, Modifiers::default());
        if !submitted {
            focus.blink_start = Instant::now();
            self.focus = Some(focus);
        }
        self.finish(frame, world, owner, changed, CanvasTextResult { consumed: true, submitted, ended: submitted, ..Default::default() })
    }

    pub fn history(&self, world: &World, entity: Entity) -> CanvasInputHistory {
        let mut history = self.history.get(&entity).cloned().unwrap_or_default();
        if world.get::<UiInputField>(entity).is_none_or(|field| field.content_type == InputContentType::Password) {
            history.last_value = None;
            history.last_changed = None;
            history.last_submitted = None;
            history.last_end_edit = None;
        }
        history
    }

    pub fn blur(&mut self, world: &mut World) {
        let Some(focus) = self.focus.take() else { return; };
        // Only the committed value belongs to the session. Never publish IME preedit.
        self.notify(world, focus.receiver.entity, false, false, true);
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

    pub fn refresh(&mut self, frame: &CanvasFrame, world: &mut World) {
        if self.focus.as_ref().is_some_and(|focus| !input_valid(frame, world, focus.receiver)) { self.blur(world); }
        self.refresh_visuals(frame, world);
    }

    pub(crate) fn refresh_visuals(&mut self, frame: &CanvasFrame, world: &World) {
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
            let visual = frame.with_layout_text(|engine| InputVisual::new(frame, node.entity, text_node, text, field, focus, engine));
            self.visuals.insert(entity, visual);
        }
    }

    pub fn focus(&mut self, frame: &CanvasFrame, world: &mut World, receiver: CanvasReceiver) -> bool {
        if !input_valid(frame, world, receiver) { return false; }
        if self.focus.as_ref().is_none_or(|focus| focus.receiver != receiver) {
            self.blur(world);
            if !input_valid(frame, world, receiver) { return false; }
            let Some(field) = world.get::<UiInputField>(receiver.entity) else { return false; };
            self.focus = Some(FocusedInput {
                receiver, snapshot: field.text.clone(), edit: TextEdit::new(field.text.chars().count()),
                scroll: [0.0; 2], blink_start: Instant::now(), read_only_flash: None, ime_guard_time: None,
            });
        }
        true
    }

    pub fn focus_at(&mut self, frame: &CanvasFrame, world: &mut World, receiver: CanvasReceiver, position: [f32; 2]) {
        if !self.focus(frame, world, receiver) { return; }
        self.cancel_preedit();
        let prior_scroll = self.focus.as_ref().map_or([0.0; 2], |focus| focus.scroll);
        self.refresh(frame, world);
        self.move_caret_at(frame, world, receiver, position, prior_scroll, false);
    }

    pub fn is_text_hit(&self, frame: &CanvasFrame, world: &World, owner: Entity, position: [f32; 2]) -> bool {
        CanvasBindingSlot::InputText.resolve(world, owner).ok().and_then(|text| frame.window_to_local(text, position))
            .is_some_and(|point| point.in_rect && point.in_clip && point.in_frustum && point.in_view)
    }

    pub fn extend_selection_at(&mut self, frame: &CanvasFrame, world: &mut World, receiver: CanvasReceiver, position: [f32; 2]) {
        let scroll = self.focus.as_ref().map_or([0.0; 2], |focus| focus.scroll);
        self.move_caret_at(frame, world, receiver, position, scroll, true);
    }

    fn move_caret_at(&mut self, frame: &CanvasFrame, world: &mut World, receiver: CanvasReceiver, position: [f32; 2], scroll: [f32; 2], extend: bool) {
        let next_caret = (|| {
            let text_entity = CanvasBindingSlot::InputText.resolve(world, receiver.entity).ok()?;
            let visual = self.visuals.get(&text_entity)?;
            let node = frame.node(text_entity)?;
            let point = frame.window_to_local(text_entity, position)?;
            let [x, y] = if node.legacy { point.target } else { [point.local[0], -point.local[1]] };
            visual.geometry.as_ref()?.hit_test(visual.text_space.to_shape([x + scroll[0], y + scroll[1]]))
        })();
        if let Some(focus) = self.focus.as_mut().filter(|focus| focus.receiver == receiver) {
            focus.scroll = scroll;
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
        let Some(mut field) = world.get_mut::<UiInputField>(focus.receiver.entity) else {
            self.notify(world, focus.receiver.entity, false, false, true);
            return CanvasTextResult::default();
        };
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
            KeyCode::Enter | KeyCode::NumpadEnter => {
                (result.submitted, changed) = confirm_text(&mut focus, &mut field, modifiers);
                keep_focus = !result.submitted;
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
        result.ended = !keep_focus;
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

    fn take_valid_focus(&mut self, frame: &CanvasFrame, world: &mut World) -> Option<FocusedInput> {
        let focus = self.focus.take()?;
        if input_valid(frame, world, focus.receiver) { return Some(focus); }
        self.notify(world, focus.receiver.entity, false, false, true);
        self.refresh(frame, world);
        None
    }

    fn edit_text(&mut self, frame: &CanvasFrame, world: &mut World, edit: impl FnOnce(&mut FocusedInput, &mut UiInputField, TextEditOptions) -> bool) -> CanvasTextResult {
        let Some(mut focus) = self.take_valid_focus(frame, world) else { return CanvasTextResult::default() };
        let owner = focus.receiver.entity;
        let changed = {
            let Some(mut field) = world.get_mut::<UiInputField>(owner) else { return CanvasTextResult::default(); };
            let opts = options(&field);
            edit(&mut focus, &mut field, opts)
        };
        focus.blink_start = Instant::now();
        self.focus = Some(focus);
        self.finish(frame, world, owner, changed, CanvasTextResult { consumed: true, ..Default::default() })
    }

    fn notify(&mut self, world: &mut World, owner: Entity, changed: bool, submitted: bool, ended: bool) {
        if !changed && !submitted && !ended { return; }
        let Some(field) = world.get::<UiInputField>(owner) else { return; };
        // Snapshot both callbacks and the final value before a script can change
        // the field. Escape has already restored the snapshot at this point.
        let password = field.content_type == InputContentType::Password;
        let shown = TextEdit::default().display(&field.text, options(field).content_type, true).text;
        let value = || (!password).then(|| shown.clone());
        let change = changed.then(|| field.on_value_changed.clone());
        let submit = submitted.then(|| field.on_submit.clone());
        let end = ended.then(|| field.on_end_edit.clone());
        let history = self.history.entry(owner).or_default();
        history.last_value = value();
        if let Some(binding) = change {
            history.value_changed = history.value_changed.saturating_add(1);
            history.last_changed = value();
            let count = history.value_changed;
            CanvasA11yCallbackTrace::record(world, owner, || CanvasA11yCallbackPayload::TextValueChanged { count, value: value() });
            dispatch(world, owner, binding, &shown, count);
        }
        if let Some(binding) = submit {
            history.submitted = history.submitted.saturating_add(1);
            history.last_submitted = value();
            let count = history.submitted;
            CanvasA11yCallbackTrace::record(world, owner, || CanvasA11yCallbackPayload::TextSubmitted { count, value: value() });
            dispatch(world, owner, binding, &shown, count);
        }
        if let Some(binding) = end {
            history.end_edit = history.end_edit.saturating_add(1);
            history.last_end_edit = value();
            let count = history.end_edit;
            if !matches!(binding, InputTextBinding::None) && world.get::<UiInputField>(owner).is_some() {
                self.end_callback_revision = self.end_callback_revision.wrapping_add(1);
                CanvasA11yCallbackTrace::record(world, owner, || CanvasA11yCallbackPayload::TextEndEdit { count, value: value() });
                dispatch(world, owner, binding, &shown, count);
            }
        }
    }

    fn finish(&mut self, frame: &CanvasFrame, world: &mut World, owner: Entity, changed: bool, mut result: CanvasTextResult) -> CanvasTextResult {
        self.notify(world, owner, changed, result.submitted, result.ended);
        self.refresh(frame, world);
        result.focused = self.focused();
        result.value_changed = changed;
        result
    }

    pub fn visible_caret(&self, owner: Entity, visual: &InputVisual, interval_ms: u32) -> Option<UiRect> {
        let focus = self.focus.as_ref().filter(|focus| focus.receiver.entity == owner)?;
        (focus.edit.is_composing() || caret_phase_visible(focus.blink_start.elapsed().as_millis(), interval_ms))
            .then_some(visual.caret).flatten()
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
            let width = world.get::<UiInputField>(owner)?.effective_edit_style().caret_width as f32;
            let scale = if node.legacy && width != CARET_WIDTH { frame.roots[node.root_index].layout.target_scale()[0] } else { 1.0 };
            UiRect { width: rect.width.min(width * scale), ..rect }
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

pub(crate) fn input_text_layout(text: &UiText, field: &UiInputField, pixel_perfect: bool) -> CanvasTextLayout {
    CanvasTextLayout { wrap: field.line_type != InputLineType::SingleLine, ..crate::canvas_content_fit::canvas_text_layout(text, pixel_perfect) }
}

pub(crate) fn input_display(field: &UiInputField, edit: Option<&TextEdit>, engine: &mut TextEngine, query: CanvasFontQuery<'_>) -> (TextEditDisplay, Option<char>) {
    let mask = (field.content_type == InputContentType::Password).then(|| if engine.supports_canvas_password_bullet(FontKind::Sans, query) { '•' } else { '*' });
    let display = edit.unwrap_or(&TextEdit::default()).display(&field.text, options(field).content_type, mask == Some('•'));
    (display, mask)
}

fn confirm_text(focus: &mut FocusedInput, field: &mut UiInputField, modifiers: Modifiers) -> (bool, bool) {
    let submit = match field.line_type {
        InputLineType::SingleLine => true,
        InputLineType::MultiLineSubmit => !modifiers.shift,
        InputLineType::MultiLineNewline => modifiers.ctrl,
    };
    if submit { return (true, false); }
    let opts = options(field);
    if opts.read_only { focus.read_only_flash = Some(Instant::now()); }
    (false, focus.edit.insert(&mut field.text, "\n", opts))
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
            if let Ok(target) = InputTextBinding::sync_target(world, &target_name) {
                me_scene::localization::set_literal_text(world, target, prefix + text);
            }
        }
        InputTextBinding::ScriptCallback { fn_name } => {
            if crate::SCRIPT_CALLBACKS && !fn_name.trim().is_empty() { let _ = call_canvas_global_input(world, owner, &fn_name, text, count); }
        }
    }
}

fn caret_phase_visible(elapsed_ms: u128, interval_ms: u32) -> bool {
    interval_ms == 0 || (elapsed_ms / u128::from(interval_ms)).is_multiple_of(2)
}

#[test]
fn input_field_edit_style_blink_uses_interval_and_keeps_zero_visible() {
    for (elapsed, interval, visible) in [(0, 530, true), (529, 530, true), (530, 530, false),
        (800, 400, true), (800, 500, false), (50_000, 0, true)] {
        assert_eq!(caret_phase_visible(elapsed, interval), visible);
    }
}
