use super::*;
use crate::inspector_2d::inspector_ui_mask_actions::{self as mask, UiMaskCutoffDragSession};
use crate::inspector_canvas_group_actions::{AlphaDragSession, SLIDER as GROUP_ALPHA};
use crate::inspector_image_fill_actions as fills;
use crate::inspector_sprite_mask::{CUTOFF as SPRITE_MASK_CUTOFF, CutoffDrag};
use me_scene::transaction::TransactionLog;
use me_ui::UiRect;
use std::{cell::RefCell, rc::Rc};

#[derive(Clone)]
pub(crate) enum FieldDrag {
    GroupAlpha,
    ImageFill,
    UiMaskCutoff,
    SpriteMaskCutoff,
    Other(ScalarDrag),
}

impl std::fmt::Debug for FieldDrag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self { Self::GroupAlpha => f.write_str("CanvasGroupAlphaDrag"), Self::ImageFill => f.write_str("ImageFillAmountDrag"), Self::UiMaskCutoff => f.write_str("UiMaskCutoffDrag"), Self::SpriteMaskCutoff => f.write_str("SpriteMaskCutoffDrag"), Self::Other(drag) => drag.fmt(f) }
    }
}

impl FieldDrag {
    pub fn begin(name: &str, rect: UiRect, x: f32, state: &EditorState, app: &App) -> Option<Self> {
        if name == GROUP_ALPHA { AlphaDragSession::begin(state, app, state.inspected_entity()?, rect).map(|_| Self::GroupAlpha) }
        else if name == mask::SLIDER { UiMaskCutoffDragSession::begin(state, app, rect).then_some(Self::UiMaskCutoff) }
        else if name == SPRITE_MASK_CUTOFF { CutoffDrag::begin(state, app, rect).then_some(Self::SpriteMaskCutoff) }
        else if name == fills::SLIDER { fills::begin_drag(state, app, rect).then_some(Self::ImageFill) }
        else { ScalarDrag::begin(name, rect, x, state, app).map(Self::Other) }
    }

    pub fn update(&self, x: f32, shift: bool, state: &EditorState, app: &mut App) {
        match self { Self::GroupAlpha => AlphaDragSession::update(state, app, x), Self::ImageFill => fills::update_drag(state, app, x, shift), Self::UiMaskCutoff => UiMaskCutoffDragSession::update(state, app, x), Self::SpriteMaskCutoff => CutoffDrag::update(state, app, x), Self::Other(drag) => drag.update(x, state, app) }
    }

    pub fn finish(self, x: f32, shift: bool, state: &mut EditorState, app: &mut App, save: bool) {
        match self { Self::GroupAlpha => AlphaDragSession::finish(state, app, x, save), Self::ImageFill => fills::finish_drag(state, app, x, shift, save), Self::UiMaskCutoff => UiMaskCutoffDragSession::finish(state, app, x, save), Self::SpriteMaskCutoff => CutoffDrag::finish(state, app, x, save), Self::Other(drag) => drag.finish(x, state, app, save) }
    }
}

impl crate::controls::EditorInputController {
    pub(crate) fn canvas_range_drag(&self, state: &EditorState) -> bool {
        matches!(self.active_drag, Some(crate::controls::ActiveDrag::CanvasField(FieldDrag::GroupAlpha | FieldDrag::UiMaskCutoff | FieldDrag::SpriteMaskCutoff))) || self.image_fill_drag(state)
    }
    pub(crate) fn image_fill_drag(&self, state: &EditorState) -> bool {
        matches!(self.active_drag, Some(crate::controls::ActiveDrag::CanvasField(FieldDrag::ImageFill))) && fills::drag_active(state)
    }
}

pub(crate) fn cancel_range_previews(state: &EditorState, app: &mut App) -> bool {
    AlphaDragSession::cancel(state, app);
    let cutoff = UiMaskCutoffDragSession::cancel(state, app);
    let sprite_cutoff = CutoffDrag::cancel(state);
    fills::cancel_drag(state, app) || cutoff || sprite_cutoff
}

#[derive(Clone)]
pub(crate) struct ScalarDrag {
    owner: Entity,
    id: &'static str,
    initial: f32,
    start: f32,
    slider: Option<UiRect>,
    step: f32,
    preview: Rc<RefCell<TransactionLog>>,
}

impl std::fmt::Debug for ScalarDrag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("CanvasFieldDrag").field("id", &self.id).finish() }
}

impl ScalarDrag {
    fn begin(name: &str, rect: UiRect, start: f32, state: &EditorState, app: &App) -> Option<Self> {
        let owner = state.inspected_entity()?;
        let preview = Rc::new(RefCell::new(TransactionLog::default()));
        if let Some((id, initial, step)) = standard::drag_initial(&app.world, owner, name) {
            return Some(Self { owner, id, initial, start, slider: step.is_none().then_some(rect), step: step.unwrap_or_default(), preview });
        }
        let (id, slider) = match name {
            "Slider_CanvasScrollNorm0" => (NORM[0], Some(rect)),
            "Slider_CanvasScrollNorm1" => (NORM[1], Some(rect)),
            _ => (PADDING.into_iter().chain(SOFTNESS).chain(NORM).chain(["Input_ScrollSensitivity", "Input_ScrollDragThreshold", "Input_FieldCharLimit"]).find(|&id| id == name)?, None),
        };
        if !axis_editable(state, &app.world, owner, id) { return None; }
        let initial = number(&value(&app.world, owner, id)?)?;
        Some(Self { owner, id, initial, start, slider, step: step(id)?, preview })
    }

    fn draft(&self, world: &World, x: f32) -> Option<String> {
        if let Some(rect) = self.slider {
            let fraction = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
            let value = if standard::is_field(self.id) { standard::drag_value(world, self.owner, fraction)? } else { fraction };
            return Some(value.to_string());
        }
        let delta = x - self.start;
        (delta.abs() >= 3.0).then(|| {
            if !standard::is_field(self.id) { return (self.initial + (delta / 3.0).trunc() * self.step).to_string(); }
            let value = f64::from(self.initial) + f64::from((delta / 3.0).trunc()) * f64::from(self.step);
            (value.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32).to_string()
        })
    }

    pub fn update(&self, x: f32, _state: &EditorState, app: &mut App) {
        let mut log = self.preview.borrow_mut();
        let _ = log.undo(&mut app.world);
        let Some(draft) = self.draft(&app.world, x) else { return; };
        if let Some((label, ops)) = standard::field_ops(&app.world, self.owner, self.id, &draft) && !ops.is_empty() {
            let _ = log.apply(&mut app.world, TransactionBatch { label: label.into(), ops });
        } else if let Some((label, edit, movement)) = field_change(&app.world, self.owner, self.id, &draft) {
            let ops = edit_ops(app, self.owner, edit, movement);
            let _ = log.apply(&mut app.world, TransactionBatch { label: label.into(), ops });
        }
    }

    pub fn finish(self, x: f32, state: &mut EditorState, app: &mut App, save: bool) {
        let _ = self.preview.borrow_mut().undo(&mut app.world);
        if !save { return; }
        if let Some(draft) = self.draft(&app.world, x) { edit_field(state, app, self.owner, self.id, &draft); }
        else { start_field(state, app, self.owner, self.id); }
    }
}
