use super::*;
use crate::controls::ActiveDrag;
use crate::controls_ctx::hover_name;
use crate::inspector_2d::inspector_ui_mask_actions::{self as mask, UiMaskCutoffDragSession};
use crate::inspector_canvas_group_actions::{AlphaDragSession, SLIDER as GROUP_ALPHA};
use crate::inspector_image_fill_actions as fills;
use crate::inspector_sprite_mask::{CUTOFF as SPRITE_MASK_CUTOFF, CutoffDrag};
use me_scene::transaction::TransactionLog;
use me_ui::{UiRect, UiTree};
use std::{cell::RefCell, rc::Rc};
use winit::event::{ElementState, MouseButton};

#[derive(Clone)]
pub(crate) enum FieldDrag {
    GroupAlpha,
    DragDropAlpha,
    ImageFill,
    UiMaskCutoff,
    SpriteMaskCutoff,
    VirtualList(crate::inspector_virtual_list::input::Drag),
    Other(ScalarDrag),
}

impl std::fmt::Debug for FieldDrag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self { Self::GroupAlpha => f.write_str("CanvasGroupAlphaDrag"), Self::DragDropAlpha => f.write_str("DragPreviewAlphaDrag"), Self::ImageFill => f.write_str("ImageFillAmountDrag"), Self::UiMaskCutoff => f.write_str("UiMaskCutoffDrag"), Self::SpriteMaskCutoff => f.write_str("SpriteMaskCutoffDrag"), Self::VirtualList(drag) => drag.fmt(f), Self::Other(drag) => drag.fmt(f) }
    }
}

impl FieldDrag {
    pub fn begin(name: &str, rect: UiRect, x: f32, state: &EditorState, app: &App) -> Option<Self> {
        if name == GROUP_ALPHA { AlphaDragSession::begin(state, app, state.inspected_entity()?, rect).map(|_| Self::GroupAlpha) }
        else if name == drag_drop::ALPHA { drag_drop::AlphaDrag::begin(state, app, rect).then_some(Self::DragDropAlpha) }
        else if name == mask::SLIDER { UiMaskCutoffDragSession::begin(state, app, rect).then_some(Self::UiMaskCutoff) }
        else if name == SPRITE_MASK_CUTOFF { CutoffDrag::begin(state, app, rect).then_some(Self::SpriteMaskCutoff) }
        else if name == fills::SLIDER { fills::begin_drag(state, app, rect).then_some(Self::ImageFill) }
        else if crate::inspector_virtual_list::input::is_field(name) { crate::inspector_virtual_list::input::Drag::begin(name, x, state, app).map(Self::VirtualList) }
        else {
            let drag = ScalarDrag::begin(name, rect, x, state, app)?;
            if drag.is_softness() {
                let mut active = state.canvas_controls.mask_softness_drag.borrow_mut();
                if active.is_some() { return None; }
                *active = Some(drag.clone());
            }
            Some(Self::Other(drag))
        }
    }

    fn is_softness(&self) -> bool { matches!(self, Self::Other(drag) if drag.is_softness()) }

    pub(crate) fn update_from_pointer(&self, x: f32, shift: bool, state: &mut EditorState, app: &mut App) {
        self.update(x, shift, state, app);
        if matches!(self, Self::Other(drag) if drag.is_softness() && drag.preview.borrow().moved) { cancel_softness_draft(state); }
    }

    pub fn update(&self, x: f32, shift: bool, state: &EditorState, app: &mut App) {
        match self { Self::GroupAlpha => AlphaDragSession::update(state, app, x), Self::DragDropAlpha => drag_drop::AlphaDrag::update(state, x), Self::ImageFill => fills::update_drag(state, app, x, shift), Self::UiMaskCutoff => UiMaskCutoffDragSession::update(state, app, x), Self::SpriteMaskCutoff => CutoffDrag::update(state, app, x), Self::VirtualList(drag) => drag.update(x, state, app), Self::Other(drag) => drag.update(x, state, app) }
    }

    pub fn finish(self, x: f32, shift: bool, state: &mut EditorState, app: &mut App, save: bool) {
        match self { Self::GroupAlpha => AlphaDragSession::finish(state, app, x, save), Self::DragDropAlpha => drag_drop::AlphaDrag::finish(state, app, x, save), Self::ImageFill => fills::finish_drag(state, app, x, shift, save), Self::UiMaskCutoff => UiMaskCutoffDragSession::finish(state, app, x, save), Self::SpriteMaskCutoff => CutoffDrag::finish(state, app, x, save), Self::VirtualList(drag) => drag.finish(x, state, app, save), Self::Other(drag) => drag.finish(x, state, app, save) }
    }
}

impl crate::controls::EditorInputController {
    pub(crate) fn begin_canvas_field(&mut self, name: &str, rect: UiRect, state: &mut EditorState, app: &mut App) -> bool {
        if state.numeric_field.as_deref() == Some(name) && !SOFTNESS.contains(&name) { return false; }
        let Some(drag) = FieldDrag::begin(name, rect, self.cursor_px[0], state, app) else { return false };
        if drag.is_softness() { state.focus_panel = FocusPanel::Inspector; }
        drag.update(self.cursor_px[0], self.modifiers.shift_key(), state, app);
        self.active_drag = Some(ActiveDrag::CanvasField(drag));
        true
    }

    pub(crate) fn mask_softness_pointer(&mut self, tree: &UiTree, button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App) -> bool {
        if self.mask_softness_drag() {
            if button == MouseButton::Left && event == ElementState::Released
                && let Some(ActiveDrag::CanvasField(drag)) = self.active_drag.take() {
                drag.finish(self.cursor_px[0], self.modifiers.shift_key(), state, app, true);
            }
            return true;
        }
        if event.is_pressed() && softness_draft(state).is_some_and(|id| hover_name(tree, self.cursor_px[0], self.cursor_px[1]) != id) {
            cancel_softness_draft(state);
        }
        false
    }

    pub(crate) fn canvas_range_drag(&self, state: &EditorState) -> bool {
        matches!(self.active_drag, Some(ActiveDrag::CanvasField(FieldDrag::GroupAlpha | FieldDrag::DragDropAlpha | FieldDrag::UiMaskCutoff | FieldDrag::SpriteMaskCutoff)))
            || self.image_fill_drag(state) || self.mask_softness_drag()
    }
    pub(crate) fn mask_softness_drag(&self) -> bool {
        matches!(&self.active_drag, Some(ActiveDrag::CanvasField(drag)) if drag.is_softness())
    }
    pub(crate) fn image_fill_drag(&self, state: &EditorState) -> bool {
        matches!(self.active_drag, Some(ActiveDrag::CanvasField(FieldDrag::ImageFill))) && fills::drag_active(state)
    }
}

pub(crate) fn cancel_range_previews(state: &EditorState, app: &mut App) -> bool {
    AlphaDragSession::cancel(state, app);
    let drag_alpha = state.canvas_controls.drag_drop_alpha.take().is_some();
    let cutoff = UiMaskCutoffDragSession::cancel(state, app);
    let sprite_cutoff = CutoffDrag::cancel(state);
    let softness = cancel_softness_preview(state, app);
    fills::cancel_drag(state, app) || cutoff || sprite_cutoff || softness || drag_alpha
}

pub(crate) fn cancel_softness_preview(state: &EditorState, app: &mut App) -> bool {
    let Some(drag) = state.canvas_controls.mask_softness_drag.take() else { return false };
    let _ = drag.preview.borrow_mut().log.undo(&mut app.world);
    true
}

#[derive(Default)]
struct ScalarPreview { log: TransactionLog, moved: bool }

#[derive(Clone)]
pub(crate) struct ScalarDrag {
    owner: Entity,
    id: &'static str,
    initial: f32,
    start: f32,
    slider: Option<UiRect>,
    step: f32,
    preview: Rc<RefCell<ScalarPreview>>,
}

impl std::fmt::Debug for ScalarDrag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("CanvasFieldDrag").field("id", &self.id).finish() }
}

impl ScalarDrag {
    fn begin(name: &str, rect: UiRect, start: f32, state: &EditorState, app: &App) -> Option<Self> {
        let owner = state.inspected_entity()?;
        let preview = Rc::new(RefCell::new(ScalarPreview::default()));
        if let Some((id, initial, step)) = standard::drag_initial(&app.world, owner, name) {
            return Some(Self { owner, id, initial, start, slider: step.is_none().then_some(rect), step: step.unwrap_or_default(), preview });
        }
        let (id, slider) = match name {
            "Slider_CanvasScrollNorm0" => (NORM[0], Some(rect)),
            "Slider_CanvasScrollNorm1" => (NORM[1], Some(rect)),
            _ => (PADDING.into_iter().chain(SOFTNESS).chain(NORM).chain(["Input_ScrollSensitivity", "Input_ScrollDragThreshold", "Input_FieldCharLimit", "Input_FieldBlinkInterval", "Input_FieldCaretWidth"]).find(|&id| id == name)?, None),
        };
        if !axis_editable(state, &app.world, owner, id) { return None; }
        let initial = number(&value(&app.world, owner, id)?)?;
        let initial = if SOFTNESS.contains(&id) { initial.min(1024.0) } else { initial };
        Some(Self { owner, id, initial, start, slider, step: step(id)?, preview })
    }

    fn is_softness(&self) -> bool { SOFTNESS.contains(&self.id) }

    fn current_softness(&self, state: &EditorState) -> bool {
        state.canvas_controls.mask_softness_drag.borrow().as_ref().is_some_and(|drag| Rc::ptr_eq(&self.preview, &drag.preview))
    }

    fn draft(&self, world: &World, x: f32) -> Option<String> {
        if let Some(rect) = self.slider {
            let fraction = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
            let value = if standard::is_field(self.id) { standard::drag_value(world, self.owner, fraction)? } else { fraction };
            return Some(value.to_string());
        }
        let delta = x - self.start;
        (delta.abs() >= 3.0).then(|| {
            if !standard::is_field(self.id) {
                let value = self.initial + (delta / 3.0).trunc() * self.step;
                if self.id == "Input_FieldBlinkInterval" {
                    return value.clamp(0.0, me_scene::InputFieldEditStyle::MAX_CARET_BLINK_INTERVAL_MS as f32).to_string();
                }
                if self.id == "Input_FieldCaretWidth" {
                    return value.clamp(me_scene::InputFieldEditStyle::MIN_CARET_WIDTH as f32, me_scene::InputFieldEditStyle::MAX_CARET_WIDTH as f32).to_string();
                }
                return value.to_string();
            }
            let value = f64::from(self.initial) + f64::from((delta / 3.0).trunc()) * f64::from(self.step);
            (value.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32).to_string()
        })
    }

    pub fn update(&self, x: f32, state: &EditorState, app: &mut App) {
        if self.is_softness() {
            if !self.current_softness(state) { return; }
            if !axis_editable(state, &app.world, self.owner, self.id) {
                cancel_softness_preview(state, app);
                return;
            }
        }
        let mut preview = self.preview.borrow_mut();
        let _ = preview.log.undo(&mut app.world);
        if self.id == "Input_FieldCaretWidth" && !axis_editable(state, &app.world, self.owner, self.id) { return; }
        let Some(draft) = self.draft(&app.world, x) else { return; };
        preview.moved = true;
        if let Some((label, ops)) = standard::field_ops(&app.world, self.owner, self.id, &draft) && !ops.is_empty() {
            let _ = preview.log.apply(&mut app.world, TransactionBatch { label: label.into(), ops });
        } else if let Some((label, edit, movement)) = field_change(&app.world, self.owner, self.id, &draft) {
            let ops = edit_ops(app, self.owner, edit, movement);
            let _ = preview.log.apply(&mut app.world, TransactionBatch { label: label.into(), ops });
        }
    }

    pub fn finish(self, x: f32, state: &mut EditorState, app: &mut App, save: bool) {
        if self.is_softness() {
            if !self.current_softness(state) { return; }
            cancel_softness_preview(state, app);
            if !axis_editable(state, &app.world, self.owner, self.id) { return; }
        } else {
            let _ = self.preview.borrow_mut().log.undo(&mut app.world);
        }
        if self.id == "Input_FieldCaretWidth" && !axis_editable(state, &app.world, self.owner, self.id) { return; }
        if !save { return; }
        if let Some(draft) = self.draft(&app.world, x) {
            if self.is_softness() { cancel_softness_draft(state); }
            edit_field(state, app, self.owner, self.id, &draft);
        } else if !self.is_softness() || !self.preview.borrow().moved && softness_draft(state) != Some(self.id) {
            start_field(state, app, self.owner, self.id);
        }
    }
}
