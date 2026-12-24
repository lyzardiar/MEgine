//! Aspect Ratio Fitter authoring. Pending picker and numeric input stay in the Editor.

use super::*;
use me_scene::{AspectRatioFitMode as Mode, AspectRatioFitter};
use me_ui::icons::lucide as ic;
use winit::keyboard::KeyCode;

pub(crate) const TITLE: &str = "Aspect Ratio Fitter";
pub(crate) const ADD: &str = "Add2D_AspectRatioFitter";
pub(crate) const FOLD: &str = "Fold_AspectRatioFitter";
pub(crate) const MENU: &str = "CompMenu_AspectRatioFitter";
pub(crate) const PICK: &str = "CanvasPick_AspectMode";
pub(crate) const RATIO: &str = "AspectRatio";
pub(crate) const FIELD: &str = "CanvasEdit_AspectRatio";
pub(crate) const RATIO_ERROR: &str = "Enter a finite ratio greater than 0.";
const OPTION: &str = "AspectModeOption_";
pub(super) const REMOVE: &str = "AspectFitterMenu_Remove";
const MODES: [(Mode, &str); 5] = [(Mode::None, "None"), (Mode::WidthControlsHeight, "Width Controls Height"),
    (Mode::HeightControlsWidth, "Height Controls Width"), (Mode::FitInParent, "Fit In Parent"), (Mode::EnvelopeParent, "Envelope Parent")];

pub(crate) fn mode_label(mode: Mode) -> &'static str { MODES.iter().find(|(value, _)| *value == mode).unwrap().1 }

pub(crate) fn editable(state: &EditorState, entity: Entity) -> bool { components::editable(state, entity, Kind::AspectRatioFitter) }

fn available(state: &EditorState, app: &App) -> bool {
    state.inspected_entities().iter().all(|&e| editable(state, e) && app.world.get::<AspectRatioFitter>(e).is_some())
}

fn common<T: PartialEq>(state: &EditorState, app: &App, read: impl Fn(&AspectRatioFitter) -> T) -> Option<T> {
    crate::inspector_actions::header::common(state, app, |app, e| app.world.get::<AspectRatioFitter>(e).map(&read)).flatten()
}

pub(crate) fn picked(state: &EditorState) -> bool { state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(PICK) }

pub(crate) fn mode_in_view(state: &EditorState) -> bool {
    let order = state.canvas_tab_order.borrow();
    let (view, fields) = &*order;
    fields.iter().find(|(name, _)| name == PICK).is_some_and(|(_, r)| {
        r.width > 0.0 && r.height > 0.0 && r.x >= view.x && r.y >= view.y && r.x + r.width <= view.x + view.width && r.y + r.height <= view.y + view.height
    })
}

pub(crate) fn keep_menu(state: &EditorState, name: &str) -> bool {
    picked(state) && (name == PICK || name.starts_with(OPTION))
}

pub(crate) fn close_picker(state: &mut EditorState) {
    if picked(state) { state.canvas_picker = None; }
    state.layout_inspector.aspect_picker_owner = None;
}

pub(crate) fn picker_entries(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    if state.layout_inspector.aspect_picker_owner.as_deref() != Some(state.inspected_entities()) { return Vec::new(); }
    let selected = common(state, app, |f| f.mode);
    let enabled = available(state, app) && state.inspected_entities().iter().all(|&e| !crate::inspector_2d_actions::object_locked(state, &app.world, e));
    MODES.iter().enumerate().map(|(i, (mode, label))| item_ex(format!("{OPTION}{i}"), None, *label, "", enabled, Some(*mode) == selected)).collect()
}

pub(crate) fn context_entries(state: &EditorState) -> Vec<MenuEntry> {
    vec![item_ex(REMOVE, Some(ic::TRASH_2), "Remove Component", "", state.inspected_entity().is_some_and(|e| editable(state, e)), false)]
}

fn put(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, value: Option<AspectRatioFitter>) {
    if crate::inspector_2d_actions::object_locked(state, &app.world, entity) { return; }
    edit_components(state, app, entity, label, [Edit::AspectRatioFitter(value)]);
}

pub(crate) fn handle(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if name == FOLD {
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    if name == ADD {
        if state.inspected_entities().len() != 1 || crate::inspector_2d_actions::object_locked(state, &app.world, entity) { return true; }
        if editable(state, entity) && app.world.get::<AspectRatioFitter>(entity).is_none() && app.world.get::<me_ecs::LocalTransform>(entity).is_some() {
            put(state, app, entity, "Add Aspect Ratio Fitter", Some(AspectRatioFitter::default()));
            state.canvas_fields_folded.remove(FOLD);
        }
        return true;
    }
    if !matches!(name, PICK | FIELD | MENU | REMOVE) && !name.starts_with(OPTION) { return false; }
    if !available(state, app) || state.inspected_entities().iter().any(|&e| crate::inspector_2d_actions::object_locked(state, &app.world, e)) {
        if picked(state) { state.close_menus(); }
        return true;
    }
    match name {
        MENU => {
            crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CompContext, MENU);
            state.context_comp = Some(Kind::AspectRatioFitter);
        }
        REMOVE => {
            state.context_comp = Some(Kind::AspectRatioFitter);
            components::context("CompCtx_Remove", state, app, entity);
        }
        PICK => {
            if !mode_in_view(state) { return true; }
            state.canvas_controls.focus = Some(PICK.into());
            state.focus_panel = FocusPanel::Inspector;
            if picked(state) { state.close_menus(); }
            else {
                state.canvas_picker = Some(PICK.into());
                state.open_menu = OpenMenu::CanvasPicker;
                state.layout_inspector.aspect_picker_owner = Some(state.inspected_entities().into());
                let mode = common(state, app, |f| f.mode);
                state.hovered = MODES.iter().position(|(m, _)| Some(*m) == mode).map_or_else(String::new, |i| format!("{OPTION}{i}"));
            }
        }
        FIELD => {
            if state.numeric_field.as_deref() != Some(RATIO) || state.focused_input != FocusedInput::InspectorCanvas {
                let ratio = common(state, app, |f| f.aspect_ratio).map_or_else(|| "—".into(), |v| v.to_string());
                focus_number(state, RATIO, ratio);
                state.layout_inspector.aspect_ratio_owner = Some(state.inspected_entities().into());
            }
            state.canvas_controls.focus = Some(FIELD.into());
        }
        _ if picked(state) && state.layout_inspector.aspect_picker_owner.as_deref() == Some(state.inspected_entities()) => {
            state.close_menus();
            state.canvas_controls.focus = Some(PICK.into());
            if let Some(&(mode, _)) = option_index(name).and_then(|i| MODES.get(i)) && common(state, app, |f| f.mode) != Some(mode) {
                apply(state, app, Kind::AspectRatioFitter, |world, e| Some(Value::AspectRatioFitter(AspectRatioFitter { mode, ..*world.get::<AspectRatioFitter>(e)? })));
            }
        }
        _ => {}
    }
    true
}

fn option_index(name: &str) -> Option<usize> { name.strip_prefix(OPTION)?.parse::<usize>().ok().filter(|&index| index < MODES.len()) }

pub(crate) fn key(key: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
    if picked(state) {
        let current = option_index(&state.hovered);
        let next = match key {
            KeyCode::Escape | KeyCode::Tab => { state.close_menus(); return true; }
            KeyCode::ArrowDown => current.map_or(0, |i| (i + 1) % MODES.len()),
            KeyCode::ArrowUp => current.map_or(MODES.len() - 1, |i| (i + MODES.len() - 1) % MODES.len()),
            KeyCode::Home => 0,
            KeyCode::End => MODES.len() - 1,
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                if let Some(i) = current && let Some(entity) = state.active_inspected_entity() { handle(&format!("{OPTION}{i}"), state, app, entity); }
                return true;
            }
            _ => return false,
        };
        state.hovered = format!("{OPTION}{next}");
        return true;
    }
    if key == KeyCode::Escape && cancel_ratio(state) { return true; }
    if key == KeyCode::NumpadEnter && finish_ratio(state, app) { return true; }
    state.open_menu == OpenMenu::None && state.focus_panel == FocusPanel::Inspector && state.focused_input == FocusedInput::None
        && state.canvas_controls.focus.as_deref() == Some(PICK) && matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space)
        && state.active_inspected_entity().is_some_and(|entity| handle(PICK, state, app, entity))
}

pub(crate) fn valid_ratio(draft: &str) -> Option<f32> { draft.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0) }

pub(crate) fn cancel_ratio(state: &mut EditorState) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas || state.numeric_field.as_deref() != Some(RATIO) { return false; }
    state.numeric_field = None;
    state.focused_input = FocusedInput::None;
    state.numeric_draft.clear();
    state.ime_preedit.clear();
    state.canvas_replace_draft = false;
    state.layout_inspector.aspect_ratio_owner = None;
    true
}

pub(crate) fn finish_ratio(state: &mut EditorState, app: &mut App) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas || state.numeric_field.as_deref() != Some(RATIO) { return false; }
    if state.layout_inspector.aspect_ratio_owner.as_deref() != Some(state.inspected_entities())
        || !available(state, app)
        || state.inspected_entities().iter().any(|&e| crate::inspector_2d_actions::object_locked(state, &app.world, e))
        || state.canvas_replace_draft && state.numeric_draft == "—" { return cancel_ratio(state); }
    let Some(aspect_ratio) = valid_ratio(&state.numeric_draft) else { return true; };
    cancel_ratio(state);
    apply(state, app, Kind::AspectRatioFitter, |world, e| Some(Value::AspectRatioFitter(AspectRatioFitter { aspect_ratio, ..*world.get::<AspectRatioFitter>(e)? })));
    true
}
