//! Authoring for the Sliced and Tiled Image settings.

use super::*;

pub(crate) const CENTER: &str = "UiImgFillCenterToggle";
pub(crate) const FIELD: &str = "UiImgPixelsPerUnitMultiplier";
pub(crate) const NUMBER: &str = "CanvasEdit_UiImgPixelsPerUnitMultiplier";
pub(crate) const CENTER_KEY: &str = "ui_image.fill_center";
pub(crate) const MULTIPLIER_KEY: &str = "ui_image.pixels_per_unit_multiplier";
pub(crate) const MULTIPLIER_REVERT: &str = "RevertField_ui_image.pixels_per_unit_multiplier";

const CENTER_EDIT: &str = "Toggle UI Image Fill Center";
const MULTIPLIER_EDIT: &str = "Edit UI Image Pixels Per Unit Multiplier";

pub(crate) fn visible(image: &UiImage) -> bool {
    matches!(image.draw_mode, SpriteDrawMode::Sliced | SpriteDrawMode::Tiled) && !image.has_render_texture()
}

pub(crate) fn editable<'a>(state: &EditorState, app: &'a App, entity: Entity) -> Option<&'a UiImage> {
    if state.is_playing || state.inspected_entities() != [entity] || state.inspected_entity() != Some(entity) {
        return None;
    }
    super::editable(state, app, entity).filter(|image| visible(image))
}

pub(crate) fn parse(text: &str) -> Option<f32> {
    let value = text.trim().parse::<f64>().ok()?;
    (0.01..=100.0).contains(&value).then_some(value as f32)
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    match id {
        NUMBER | FIELD => input::begin_field(state, app, entity, FIELD),
        CENTER => {
            if let Some(mut image) = editable(state, app, entity).cloned() {
                focus(state, app, entity, CENTER);
                image.fill_center = !image.fill_center;
                edit_components(state, app, entity, CENTER_EDIT, [Edit::Image(Some(image))]);
            }
        }
        _ => return false,
    }
    true
}

pub(super) fn focus(state: &mut EditorState, app: &App, entity: Entity, control: &'static str) {
    state.focus_panel = FocusPanel::Inspector;
    if app.world.get::<me_scene::PrefabInstanceNode>(entity).is_some() {
        state.canvas_controls.focus = None;
        crate::inspector_panel::prefab::focus(state, control.to_owned());
    } else {
        state.canvas_controls.focus = Some(if control == NUMBER { FIELD } else { control }.to_owned());
    }
}

fn history_id(app: &App) -> Option<u64> {
    app.world.get_resource::<me_scene::TransactionLog>().and_then(me_scene::TransactionLog::last_undo_id)
}

#[derive(Clone, Copy)]
pub(super) struct Draft {
    owner: Entity,
    selected: Option<Entity>,
    inspector_locked: bool,
    history: Option<u64>,
    mode: SpriteDrawMode,
    pub(super) before: f32,
}

impl Draft {
    pub(super) fn begin(state: &EditorState, app: &App, owner: Entity) -> Option<Self> {
        let image = editable(state, app, owner)?;
        Some(Self {
            owner,
            selected: state.selected,
            inspector_locked: state.inspector_locked,
            history: history_id(app),
            mode: image.draw_mode,
            before: image.pixels_per_unit_multiplier,
        })
    }

    pub(super) fn current(self, state: &EditorState, app: &App) -> bool {
        state.selected == self.selected
            && state.inspector_locked == self.inspector_locked
            && history_id(app) == self.history
            && editable(state, app, self.owner).is_some_and(|image| {
                image.draw_mode == self.mode && image.pixels_per_unit_multiplier.to_bits() == self.before.to_bits()
            })
    }

    pub(super) fn commit(self, state: &mut EditorState, app: &mut App, value: f32) {
        if value.to_bits() == self.before.to_bits() { return; }
        let Some(mut image) = editable(state, app, self.owner).cloned() else { return; };
        image.pixels_per_unit_multiplier = value;
        edit_components(state, app, self.owner, MULTIPLIER_EDIT, [Edit::Image(Some(image))]);
    }
}

pub(crate) fn draft_is_current(state: &EditorState, app: &App) -> bool {
    state.focused_input == crate::state::FocusedInput::InspectorCanvas
        && state.numeric_field.as_deref() == Some(FIELD)
        && state.canvas_controls.image_fill.slicing_draft.is_some_and(|draft| draft.current(state, app))
}
