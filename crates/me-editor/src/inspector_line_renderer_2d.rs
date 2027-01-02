//! Single-selection authoring of committed world-space Line Renderer 2D data.

use crate::{inspector_graphic_effects::InspectorDraftText as Text, state::{ColorTarget, EditorState, FocusPanel, OpenMenu}};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::LineRenderer2D;
use me_scene::transaction::{SceneOp, TransactionBatch};
use winit::keyboard::KeyCode;

#[path = "inspector_line_renderer_2d/scene.rs"]
pub(crate) mod scene;
#[path = "inspector_line_renderer_2d/ui.rs"]
mod ui;
#[cfg(any(test, feature = "qa-harness"))]
#[path = "inspector_line_renderer_2d/replay.rs"]
mod replay;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use replay::run_line_renderer_2d_authoring;
pub(crate) use ui::{build, color_footer};

pub(crate) const ADD: &str = "InspAddLineRenderer2D";
pub(crate) const COLOR: &str = "Line2DColor";
pub(crate) const MENU: &str = "Line2DMenu";
pub(crate) const LAYER: &str = "Line2DLayer";
const TITLE: &str = "Line Renderer 2D";
const ENABLE: &str = "Line2DEnabled";
const FOLD: &str = "Line2DFold";
const CLOSED: &str = "Line2DClosed";
const EDIT: &str = "Line2DEditPoints";
const INSERT: &str = "Line2DInsert";
const DELETE: &str = "Line2DDelete";
const REMOVE: &str = "Line2DRemove";
const APPLY_COLOR: &str = "Line2DApplyColor";
const CANCEL_COLOR: &str = "Line2DCancelColor";
const LAYER_PREFIX: &str = "Line2DLayer_";
const ROW_PREFIX: &str = "Line2DPoint_";
const MAX_POINTS: usize = LineRenderer2D::MAX_POINTS;

#[cfg(test)]
#[path = "inspector_line_renderer_2d/remove_menu.rs"]
mod remove_menu;

#[derive(Clone, Copy, PartialEq)]
enum Field { Width, Order, Point(usize, usize) }

impl Field {
    fn from_id(id: &str) -> Option<Self> {
        match id {
            "Line2DWidth" => Some(Self::Width),
            "Line2DOrder" => Some(Self::Order),
            _ => {
                let (row, axis) = id.strip_prefix(ROW_PREFIX)?.split_once('_')?;
                Some(Self::Point(row.parse().ok()?, match axis { "X" => 0, "Y" => 1, _ => return None }))
            }
        }
    }

    fn read(self, value: &LineRenderer2D) -> Option<String> {
        match self {
            Self::Width => Some(value.width.to_string()),
            Self::Order => Some(value.order_in_layer.to_string()),
            Self::Point(row, axis) => Some(value.points.get(row)?[axis].to_string()),
        }
    }

    fn write(self, value: &mut LineRenderer2D, text: &str) -> Option<()> {
        let text = text.trim();
        match self {
            Self::Width => value.width = text.parse().ok()?,
            Self::Order => value.order_in_layer = text.parse().ok()?,
            Self::Point(row, axis) => value.points.get_mut(row)?[axis] = text.parse().ok()?,
        }
        Some(())
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Width => "Enter a finite width from 0 to 10000.",
            Self::Order => "Enter a 32-bit signed integer.",
            Self::Point(..) => "Enter a finite coordinate from −100000 to 100000.",
        }
    }
}

struct Draft { field: Field, text: Text }

#[derive(Default)]
pub(crate) struct Inspector {
    owner: Option<Entity>,
    pub(crate) collapsed_for: Option<Entity>,
    edit_points: bool,
    selected: Option<usize>,
    draft: Option<Draft>,
    error: Option<Field>,
    point_error: bool,
    color: Option<[f32; 4]>,
    scene: scene::Interaction,
}

fn owner(state: &EditorState, app: &App) -> Option<Entity> {
    let entity = state.inspected_entity()?;
    (!state.is_playing && !state.is_paused
        && !state.locked_entities.contains(&entity.to_bits()) && app.world.get::<LocalTransform>(entity).is_some()).then_some(entity)
}

fn selection(state: &EditorState, entity: Entity, len: usize) -> Option<usize> {
    (state.line_renderer_2d.owner == Some(entity) && len > 0)
        .then(|| state.line_renderer_2d.selected.map(|i| i.min(len - 1))).flatten()
}

fn sync_owner(state: &mut EditorState, entity: Entity) {
    let tool = &mut state.line_renderer_2d;
    if tool.owner != Some(entity) {
        let collapsed_for = tool.collapsed_for.filter(|&owner| owner == entity);
        *tool = Inspector { owner: Some(entity), collapsed_for, ..Default::default() };
    }
}

pub(crate) fn reset(state: &mut EditorState) {
    let pending_release = state.line_renderer_2d.scene.pending_release;
    state.line_renderer_2d = Inspector::default();
    state.line_renderer_2d.scene.pending_release = pending_release;
    if state.color_target == Some(ColorTarget::LineRenderer2D) { state.close_menus(); }
}

fn commit(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, value: Option<LineRenderer2D>) -> bool {
    if owner(state, app) != Some(entity) || value.as_ref().is_some_and(|value| value.validate().is_err()) { return false; }
    if app.world.get::<LineRenderer2D>(entity) == value.as_ref() { return false; }
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetLineRenderer2D {
        entity_bits: entity.to_bits(), value: value.map(Box::new),
    }] }).is_some()
}

fn remove_point(state: &mut EditorState, app: &mut App, entity: Entity, mut value: LineRenderer2D) -> bool {
    let Some(index) = selection(state, entity, value.points.len()) else { return false; };
    value.points.remove(index);
    let selected = (!value.points.is_empty()).then(|| index.min(value.points.len() - 1));
    if commit(state, app, entity, "Delete Line Point", Some(value)) { state.line_renderer_2d.selected = selected; }
    true
}

fn insert_point(state: &mut EditorState, app: &mut App, entity: Entity, mut value: LineRenderer2D, index: usize, point: [f32; 2]) {
    if value.points.len() == MAX_POINTS { return; }
    value.points.insert(index, point);
    state.line_renderer_2d.point_error = value.validate().is_err();
    if commit(state, app, entity, "Insert Line Point", Some(value)) { state.line_renderer_2d.selected = Some(index); }
}

pub(crate) fn add_entry(state: &EditorState, app: &App) -> crate::menu_engine::MenuEntry {
    let enabled = owner(state, app).is_some_and(|entity| app.world.get::<LineRenderer2D>(entity).is_none());
    crate::menu_engine::item_ex(ADD, None, TITLE, "", enabled, false)
}

pub(crate) fn popup_entries(state: &EditorState, app: &App, id: &str) -> Vec<crate::menu_engine::MenuEntry> {
    if id == MENU { return vec![crate::menu_engine::item(REMOVE, None, "Remove Component", "")]; }
    let value = state.inspected_entity().and_then(|entity| app.world.get::<LineRenderer2D>(entity));
    crate::inspector_2d_actions::world_sorting_layer_entries(LAYER_PREFIX, value.map(|line| line.sorting_layer.as_str()))
}

pub(crate) fn finish_text(state: &mut EditorState, app: &mut App) -> bool {
    let Some(draft) = state.line_renderer_2d.draft.take() else { return false; };
    if let Some(entity) = owner(state, app).filter(|entity| state.line_renderer_2d.owner == Some(*entity))
        && let Some(mut value) = app.world.get::<LineRenderer2D>(entity).cloned()
    {
        let valid = draft.field.write(&mut value, &draft.text.value).is_some() && value.validate().is_ok();
        state.line_renderer_2d.error = (!valid).then_some(draft.field);
        if valid { commit(state, app, entity, "Edit Line Renderer 2D", Some(value)); }
    }
    true
}

pub(crate) fn insert_text(state: &mut EditorState, text: &str) -> bool {
    let Some(draft) = &mut state.line_renderer_2d.draft else { return false; };
    if state.focus_panel != FocusPanel::Inspector { return false; }
    draft.text.insert(text);
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: KeyCode, ctrl: bool, shift: bool, alt: bool, repeat: bool) -> bool {
    if state.focus_panel == FocusPanel::Inspector && let Some(draft) = &mut state.line_renderer_2d.draft {
        match code {
            KeyCode::Escape => { state.line_renderer_2d.draft = None; }
            KeyCode::Enter | KeyCode::NumpadEnter if !repeat => { finish_text(state, app); }
            KeyCode::Tab => { finish_text(state, app); return false; }
            _ => return draft.text.key(code, ctrl, shift),
        }
        return true;
    }
    if state.color_target == Some(ColorTarget::LineRenderer2D) && code == KeyCode::Escape { state.close_menus(); return true; }
    if ctrl || alt || state.focus_panel != FocusPanel::Scene || state.open_menu != OpenMenu::None
        || state.focused_input != crate::state::FocusedInput::None { return false; }
    if code == KeyCode::Escape && !repeat && scene::cancel(state) { return true; }
    if code != KeyCode::Delete { return false; }
    let Some((entity, value, _)) = scene::target(state, app) else { return false; };
    if !repeat && !scene::cancel(state) { remove_point(state, app, entity, value.clone()); }
    true
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let field = Field::from_id(id);
    let row = id.strip_prefix(ROW_PREFIX).and_then(|row| row.parse::<usize>().ok());
    let layer = id.strip_prefix(LAYER_PREFIX).and_then(|i| i.parse::<usize>().ok()).and_then(|i| crate::canvas_ops::SORTING_LAYERS.get(i));
    if field.is_none() && row.is_none() && layer.is_none() && !matches!(id, ADD | FOLD | ENABLE | CLOSED | MENU | REMOVE | LAYER | COLOR | EDIT | INSERT | DELETE | APPLY_COLOR | CANCEL_COLOR) { return false; }
    let Some(entity) = owner(state, app) else { return true; };
    sync_owner(state, entity);
    finish_text(state, app);
    state.focus_panel = FocusPanel::Inspector;
    scene::cancel(state);
    if id == ADD {
        state.close_menus();
        if app.world.get::<LineRenderer2D>(entity).is_none() { commit(state, app, entity, "Add Line Renderer 2D", Some(LineRenderer2D::default())); }
        return true;
    }
    let Some(mut value) = app.world.get::<LineRenderer2D>(entity).cloned() else { return true; };
    let color = state.line_renderer_2d.color.take();
    state.close_menus();
    state.canvas_controls.focus = Some(id.into());
    match id {
        FOLD => {
            let tool = &mut state.line_renderer_2d;
            tool.collapsed_for = (tool.collapsed_for != Some(entity)).then_some(entity);
        }
        EDIT => {
            if scene::editable(state, app, entity) { state.line_renderer_2d.edit_points ^= true; }
        }
        MENU => crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CanvasPicker, MENU),
        LAYER => { state.canvas_picker = Some(id.into()); state.open_menu = OpenMenu::CanvasPicker; }
        COLOR => {
            state.line_renderer_2d.color = Some(display_color(value.color));
            state.color_target = Some(ColorTarget::LineRenderer2D);
            state.open_menu = OpenMenu::ColorPicker;
        }
        APPLY_COLOR => if let Some([r, g, b, a]) = color.filter(|color| *color != display_color(value.color)) {
            let [r, g, b] = [r, g, b].map(crate::timeline_2d_actions::linear);
            value.color = [r, g, b, a];
            commit(state, app, entity, "Edit Line Color", Some(value));
        },
        CANCEL_COLOR => {}
        REMOVE => {
            if commit(state, app, entity, "Remove Line Renderer 2D", None) { reset(state); }
        }
        INSERT => {
            let anchor = selection(state, entity, value.points.len()).or_else(|| value.points.len().checked_sub(1));
            let point = anchor.map_or([0.0; 2], |i| {
                let [x, y] = value.points[i];
                let next = value.points.get(i + 1).or_else(|| (value.closed && value.points.len() > 1).then(|| &value.points[0]));
                next.map_or([x + 1.0, y], |&[a, b]| [(x + a) * 0.5, (y + b) * 0.5])
            });
            insert_point(state, app, entity, value, anchor.map_or(0, |i| i + 1), point);
        }
        DELETE => { remove_point(state, app, entity, value); }
        _ => {
            if let Some(index) = row.filter(|&i| i < value.points.len()) { state.line_renderer_2d.selected = Some(index); }
            if let Some(field) = field && let Some(text) = field.read(&value) {
                if let Field::Point(i, _) = field { state.line_renderer_2d.selected = Some(i); }
                state.line_renderer_2d.error = None;
                state.line_renderer_2d.draft = Some(Draft { field, text: Text::new(text) });
            } else if id == ENABLE || id == CLOSED || layer.is_some() {
                match id {
                    ENABLE => value.enabled ^= true,
                    CLOSED => value.closed ^= true,
                    _ => value.sorting_layer = layer.unwrap().to_string(),
                }
                commit(state, app, entity, "Edit Line Renderer 2D", Some(value));
            }
        }
    }
    true
}

fn display_color([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    let [r, g, b] = [r, g, b].map(crate::timeline_2d_actions::display);
    [r, g, b, a]
}

pub(crate) fn color_changed(state: &EditorState, app: &App) -> bool {
    let tool = &state.line_renderer_2d;
    tool.color.zip(tool.owner).is_some_and(|(color, entity)| {
        app.world.get::<LineRenderer2D>(entity).is_none_or(|value| color != display_color(value.color))
    })
}

pub(crate) fn color(state: &EditorState) -> [f32; 4] { state.line_renderer_2d.color.unwrap_or([1.0; 4]) }

pub(crate) fn stage_color(state: &mut EditorState, rgba: [f32; 4]) {
    if let Some(color) = &mut state.line_renderer_2d.color { *color = rgba; }
}

pub(crate) fn keep_color_menu(state: &EditorState, id: &str) -> bool {
    state.color_target == Some(ColorTarget::LineRenderer2D) && (matches!(id, APPLY_COLOR | CANCEL_COLOR) || id.starts_with("ColorSwatch_"))
}
