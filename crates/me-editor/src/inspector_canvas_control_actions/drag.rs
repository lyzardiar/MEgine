use super::*;
use me_scene::transaction::TransactionLog;
use me_ui::UiRect;
use std::{cell::RefCell, rc::Rc};

#[derive(Clone)]
pub(crate) struct FieldDrag {
    owner: Entity,
    id: &'static str,
    initial: f32,
    start: f32,
    slider: Option<UiRect>,
    preview: Rc<RefCell<TransactionLog>>,
}

impl std::fmt::Debug for FieldDrag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("CanvasFieldDrag").field("id", &self.id).finish() }
}

impl FieldDrag {
    pub fn begin(name: &str, rect: UiRect, start: f32, state: &EditorState, app: &App) -> Option<Self> {
        let (id, slider) = match name {
            "Slider_CanvasScrollNorm0" => (NORM[0], Some(rect)),
            "Slider_CanvasScrollNorm1" => (NORM[1], Some(rect)),
            _ => (PADDING.into_iter().chain(SOFTNESS).chain(NORM).chain(["Input_ScrollSensitivity", "Input_ScrollDragThreshold", "Input_FieldCharLimit"]).find(|&id| id == name)?, None),
        };
        let owner = state.inspected_entity()?;
        if !axis_editable(state, &app.world, owner, id) { return None; }
        let initial = number(&value(&app.world, owner, id)?)?;
        Some(Self { owner, id, initial, start, slider, preview: Rc::new(RefCell::new(TransactionLog::default())) })
    }

    fn draft(&self, x: f32) -> Option<String> {
        if let Some(rect) = self.slider { return Some(((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0).to_string()); }
        let delta = x - self.start;
        (delta.abs() >= 3.0).then(|| (self.initial + (delta / 3.0).trunc() * step(self.id).unwrap()).to_string())
    }

    pub fn update(&self, x: f32, _state: &EditorState, app: &mut App) {
        let mut log = self.preview.borrow_mut();
        let _ = log.undo(&mut app.world);
        let Some(draft) = self.draft(x) else { return; };
        if let Some((label, edit, movement)) = field_change(&app.world, self.owner, self.id, &draft) {
            let ops = edit_ops(app, self.owner, edit, movement);
            let _ = log.apply(&mut app.world, TransactionBatch { label: label.into(), ops });
        }
    }

    pub fn finish(self, x: f32, state: &mut EditorState, app: &mut App, save: bool) {
        let _ = self.preview.borrow_mut().undo(&mut app.world);
        if !save { return; }
        if let Some(draft) = self.draft(x) { edit_field(state, app, self.owner, self.id, &draft); }
        else { start_field(state, app, self.owner, self.id); }
    }
}
