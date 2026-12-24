//! Authoring and transient preview for the world Sprite Renderer tiling controls.

use super::*;
use crate::canvas_ops::edit_components;
use crate::state::FocusPanel;
use crate::workspace::find_rect;
use me_base::sprite_geometry::{SpriteTileMode, effective_adaptive_threshold};
use me_render::SpriteAdaptivePreview;
use me_scene::transaction::CanvasComponentEdit as Edit;
use std::cell::Cell;
use std::sync::Arc;
use winit::keyboard::KeyCode;

pub(crate) const DRAW: &str = "SpriteDrawModePickBtn";
pub(crate) const TILE: &str = "SpriteTileModePickBtn";
pub(crate) const TRACK: &str = "SpriteStretchTrack";
pub(crate) const VALUE: &str = "SpriteStretchValue";
pub(crate) const NATURAL: &str = "SpriteSizeNaturalBtn";
const FOLD: &str = "Fold_Sprite";
const X: &str = "SpriteSizeX";
const Y: &str = "SpriteSizeY";
const TAB_FIELDS: [&str; 7] = [DRAW, TILE, TRACK, VALUE, X, Y, NATURAL];
const HELP: &str = "Each axis starts tiling when its center reaches the source center size × (1 + Stretch Value).";

#[derive(Default)]
pub(crate) struct State {
    drag: Option<Drag>,
    text_owner: Option<Entity>,
    cursor: usize,
    error: Option<Entity>,
    picker_index: Option<usize>,
    reveal: Cell<Option<&'static str>>,
}

struct Drag {
    owner: Entity,
    before: f32,
    value: f32,
    rail: UiRect,
    lease: Arc<()>,
}

fn mode(sprite: &SpriteRenderer) -> SpriteDrawMode {
    if sprite.draw_mode == SpriteDrawMode::Filled { SpriteDrawMode::Simple } else { sprite.draw_mode }
}

fn adaptive(sprite: &SpriteRenderer) -> bool { sprite.draw_mode == SpriteDrawMode::Tiled && sprite.tile_mode == SpriteTileMode::Adaptive }

fn visible(state: &EditorState, app: &App, id: &str) -> bool {
    let Some(sprite) = state.active_inspected_entity().and_then(|entity| app.world.get::<SpriteRenderer>(entity)) else { return false; };
    if id == FOLD { return true; }
    if state.canvas_fields_folded.contains(FOLD) { return false; }
    if state.inspected_entities().len() > 1 {
        if matches!(id, TRACK | VALUE) || state.is_playing || state.is_paused { return false; }
        if !state.inspected_entities().iter().all(|&e| !crate::inspector_2d_actions::object_locked(state, &app.world, e) && app.world.get::<SpriteRenderer>(e).is_some_and(|s| match id {
            TILE => mode(s) == SpriteDrawMode::Tiled,
            NATURAL | X | Y => mode(s) != SpriteDrawMode::Simple,
            _ => true,
        })) { return false; }
    } else if state.inspected_entity().is_none_or(|entity| crate::inspector_2d_actions::object_locked(state, &app.world, entity)) {
        return false;
    }
    match id {
        DRAW => true,
        TILE => mode(sprite) == SpriteDrawMode::Tiled,
        TRACK | VALUE => adaptive(sprite),
        NATURAL | X | Y => mode(sprite) != SpriteDrawMode::Simple,
        _ => false,
    }
}

fn property(tree: &mut UiTree, parent: UiNodeId, id: &str, caption: &str, narrow: bool) -> UiNodeId {
    if !narrow { return prop_row(tree, parent, &format!("{id}Row"), caption); }
    let row = tree.spawn(format!("{id}Row"), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 3.0, flex_shrink: 0.0, ..Default::default() });
    let name = kit::text(tree, format!("{id}Row::lbl"), caption, 12.0, pk::TEXT, FontKind::Sans, None);
    tree.add_child(row, name);
    tree.add_child(parent, row);
    row
}

fn selector(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, caption: &str, text: &str, narrow: bool) {
    let row = property(tree, parent, id, caption, narrow);
    let control = picker_field(tree, state, id, None, text, picker(state) == Some(id));
    if narrow {
        let style = tree.get(control).unwrap().style;
        tree.set_style(control, UiStyle { width: None, flex_grow: 0.0, flex_shrink: 0.0, ..style });
    }
    tree.add_child(row, control);
}

fn display(value: f32) -> String { if value == 0.0 { "0".into() } else { value.to_string() } }

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, sprite: &SpriteRenderer) {
    let width = crate::sprite_authoring_ui::inner_width(tree, parent);
    let narrow = width < 280.0;
    selector(tree, state, parent, DRAW, "Draw Mode", &format!("{:?}", mode(sprite)), narrow);
    if mode(sprite) == SpriteDrawMode::Simple { return; }
    if mode(sprite) == SpriteDrawMode::Tiled {
        selector(tree, state, parent, TILE, "Tile Mode", &format!("{:?}", sprite.tile_mode), narrow);
        if adaptive(sprite) { stretch(tree, state, parent, entity, sprite, width, narrow); }
    }
    let [x, y] = sprite.size.map_or([String::new(), String::new()], |size| size.map(fmt_num));
    for (id, title, value) in [(X, "Size X (u)", &x), (Y, "Size Y (u)", &y)] {
        let row = property(tree, parent, id, title, narrow);
        field_in_row(tree, state, row, id, value, 24.0);
    }
    action(tree, state, parent, NATURAL, "Use Natural Size");
    if let Some(readout) = crate::scene_sprite_adaptive::readout(app, entity) {
        for (show, id, message) in [
            (readout.tile_limit, "SpriteTileLimitWarning", "Tile limit exceeded. Rendering as Sliced."),
            (readout.invalid_size, "SpriteInvalidSizeWarning", "Invalid size. Using natural size."),
            (readout.invalid_border, "SpriteInvalidBorderWarning", "Invalid border. Using zero borders."),
        ] {
            if show { crate::canvas_binding_ui::wrapped_label(tree, parent, id, message, pk::WARN, width); }
        }
    }
}

fn stretch(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, entity: Entity, sprite: &SpriteRenderer, width: f32, narrow: bool) {
    let value = preview(state, entity).unwrap_or_else(|| effective_adaptive_threshold(sprite.adaptive_threshold));
    let stack = property(tree, parent, "SpriteStretch", "Stretch Value", narrow);
    let (rail_parent, num_parent) = if narrow {
        let rail = kit::row(tree, "SpriteStretchTrackRow", 24.0, 0.0, [0.0, 0.0]);
        tree.add_child(stack, rail);
        (rail, stack)
    } else {
        let controls = tree.spawn("SpriteStretchControls", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(24.0), gap: 8.0, ..Default::default() });
        tree.add_child(stack, controls);
        (controls, controls)
    };
    let rail = tree.spawn(TRACK, WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle { direction: FlexDir::Row, width: Some(0.0), height: Some(24.0), flex_grow: 1.0, align_items: Some(Align::Center),
            border_width: 1.0, border_color: pk::CLEAR, corner_radius: 4.0, ..Default::default() });
    let line = tree.spawn("SpriteStretchTrack::line", WidgetKind::Panel, UiStyle { flex_grow: 1.0, height: Some(3.0), corner_radius: 1.5, fill_color: pk::INPUT_BORDER, hit_test_transparent: true, ..Default::default() });
    tree.add_child(rail, line);
    tree.add_child(rail_parent, rail);
    crate::insp_widgets::SLIDER_FRACTIONS.with(|items| items.borrow_mut().push((TRACK.into(), value)));
    let input = field_box(tree, VALUE, state.hovered == VALUE);
    let style = tree.get(input).unwrap().style;
    let error = state.sprite_adaptive.error == Some(entity);
    tree.set_style(input, UiStyle { width: Some(88.0), flex_grow: 0.0, flex_shrink: 0.0, border_color: if error { pk::ERR } else { style.border_color }, ..style });
    let node = if state.sprite_adaptive.text_owner == Some(entity) && editing(state) {
        tree.spawn("SpriteStretchValue::draft", WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: state.ime_preedit.clone() },
            UiStyle { flex_grow: 1.0, height: Some(24.0), text_color: pk::HI, font_size: 12.0, hit_test_transparent: true, ..Default::default() })
    } else {
        kit::text_grow(tree, "SpriteStretchValue::value", &display(value), 12.0, pk::HI, FontKind::Sans)
    };
    tree.add_child(input, node);
    tree.add_child(num_parent, input);
    if error { crate::canvas_binding_ui::wrapped_label(tree, parent, "SpriteStretchValueError", "Enter a finite value from 0 to 1.", pk::ERR, width); }
}

pub(crate) fn tooltip(id: &str) -> Option<&'static str> { matches!(id, TRACK | VALUE | "SpriteStretchRow").then_some(HELP) }

pub(crate) fn preview(state: &EditorState, entity: Entity) -> Option<f32> {
    state.sprite_adaptive.drag.as_ref().filter(|drag| drag.owner == entity && state.inspected_entity() == Some(entity)).map(|drag| drag.value)
}

fn write(state: &mut EditorState, app: &mut App, owner: Entity, value: f32) {
    if state.inspected_entity() != Some(owner) || !visible(state, app, VALUE) { return; }
    let Some(mut sprite) = app.world.get::<SpriteRenderer>(owner).cloned() else { return; };
    if effective_adaptive_threshold(sprite.adaptive_threshold) != value {
        sprite.adaptive_threshold = value;
        edit_components(state, app, owner, "Edit Sprite Stretch Value", [Edit::Sprite(Some(sprite))]);
    }
}

pub(crate) fn begin_track(name: &str, rect: UiRect, x: f32, state: &mut EditorState, app: &mut App) -> bool {
    if name != TRACK || !visible(state, app, TRACK) { return false; }
    let Some(owner) = state.inspected_entity() else { return false; };
    let Some(sprite) = app.world.get::<SpriteRenderer>(owner) else { return false; };
    let before = effective_adaptive_threshold(sprite.adaptive_threshold);
    state.close_menus();
    focus(state, TRACK);
    state.sprite_adaptive.error = None;
    state.sprite_adaptive.drag = Some(Drag { owner, before, value: before, rail: rect, lease: Arc::new(()) });
    motion(state, app, x);
    true
}

pub(crate) fn motion(state: &mut EditorState, app: &mut App, x: f32) -> bool {
    if state.sprite_adaptive.drag.is_none() { return false; }
    let owner = state.inspected_entity();
    let valid = visible(state, app, TRACK);
    let drag = state.sprite_adaptive.drag.as_mut().unwrap();
    if !valid || Some(drag.owner) != owner { cancel(state); return true; }
    if !x.is_finite() { return true; }
    drag.value = ((x - drag.rail.x) / drag.rail.width.max(1.0)).clamp(0.0, 1.0);
    app.world.insert_resource(SpriteAdaptivePreview(drag.owner, drag.value, Arc::downgrade(&drag.lease)));
    true
}

pub(crate) fn release(state: &mut EditorState, app: &mut App, x: f32) -> bool {
    if !motion(state, app, x) { return false; }
    if let Some(Drag { owner, before, value, .. }) = state.sprite_adaptive.drag.take() {
        app.world.remove_resource::<SpriteAdaptivePreview>();
        if before != value { write(state, app, owner, value); }
    }
    true
}

fn editing(state: &EditorState) -> bool {
    state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(VALUE)
}

fn begin_text(state: &mut EditorState, app: &App) {
    if editing(state) || !visible(state, app, VALUE) { return; }
    let Some(owner) = state.inspected_entity() else { return; };
    let Some(sprite) = app.world.get::<SpriteRenderer>(owner) else { return; };
    state.close_menus();
    focus(state, VALUE);
    state.numeric_draft = display(effective_adaptive_threshold(sprite.adaptive_threshold));
    state.numeric_field = Some(VALUE.into());
    state.focused_input = FocusedInput::InspectorCanvas;
    state.canvas_replace_draft = true;
    state.sprite_adaptive.cursor = state.numeric_draft.len();
    state.sprite_adaptive.text_owner = Some(owner);
}

fn clear_text(state: &mut EditorState) {
    state.sprite_adaptive.text_owner = None;
    if editing(state) {
        state.focused_input = FocusedInput::None;
        state.numeric_field = None;
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
    }
}

fn parse(text: &str) -> Option<f32> {
    let text = text.trim();
    let value = text.parse::<f64>().ok()?;
    if !(0.0..=1.0).contains(&value) { return None; }
    // Compare rounded boundary values with the original decimal mantissa.
    let mantissa = text.split(['e', 'E']).next()?;
    if value == 0.0 && text.starts_with('-') && mantissa.bytes().any(|byte| matches!(byte, b'1'..=b'9')) { return None; }
    if value == 1.0 {
        let unsigned = mantissa.trim_start_matches('+');
        let whole_len = unsigned.split('.').next()?.len() as i64;
        let significant: String = unsigned.chars().filter(char::is_ascii_digit).collect();
        let scaled = significant.trim_start_matches('0');
        let shift = text.split_once(['e', 'E']).map_or(Some(0), |(_, exponent)| exponent.parse::<i64>().ok())?;
        let position = whole_len.checked_add(shift)?.checked_sub((significant.len() - scaled.len()) as i64)?;
        if position > 1 || position == 1 && scaled.trim_end_matches('0') != "1" { return None; }
    }
    let value = text.parse::<f32>().ok()?;
    Some(if value == 0.0 { 0.0 } else { value })
}

pub(crate) fn finish_text(state: &mut EditorState, app: &mut App, keep_focus: bool) -> bool {
    if !editing(state) { return false; }
    let Some(owner) = state.sprite_adaptive.text_owner.filter(|&owner| Some(owner) == state.inspected_entity() && visible(state, app, VALUE)) else {
        clear_text(state);
        return true;
    };
    let value = parse(&state.numeric_draft);
    state.sprite_adaptive.error = value.is_none().then_some(owner);
    if let Some(value) = value { write(state, app, owner, value); }
    if keep_focus {
        if let Some(sprite) = app.world.get::<SpriteRenderer>(owner) {
            state.numeric_draft = display(effective_adaptive_threshold(sprite.adaptive_threshold));
            state.canvas_replace_draft = true;
            state.sprite_adaptive.cursor = state.numeric_draft.len();
            state.ime_preedit.clear();
        }
    } else { clear_text(state); }
    true
}

fn cursor(state: &EditorState) -> usize { state.numeric_draft.floor_char_boundary(state.sprite_adaptive.cursor.min(state.numeric_draft.len())) }

pub(crate) fn text(state: &mut EditorState, text: &str) -> bool {
    if !editing(state) { return false; }
    if std::mem::take(&mut state.canvas_replace_draft) { state.numeric_draft.clear(); }
    let at = cursor(state);
    state.numeric_draft.insert_str(at, text);
    state.sprite_adaptive.cursor = at + text.len();
    state.sprite_adaptive.error = None;
    true
}

fn edit_text_key(state: &mut EditorState, code: KeyCode, ctrl: bool) -> bool {
    if ctrl {
        if code == KeyCode::KeyA { state.canvas_replace_draft = true; return true; }
        return false;
    }
    let at = cursor(state);
    let left = state.numeric_draft[..at].char_indices().next_back().map_or(0, |(index, _)| index);
    let right = state.numeric_draft[at..].chars().next().map_or(at, |ch| at + ch.len_utf8());
    state.sprite_adaptive.cursor = match code {
        KeyCode::Backspace | KeyCode::Delete => {
            state.sprite_adaptive.error = None;
            if std::mem::take(&mut state.canvas_replace_draft) { state.numeric_draft.clear(); 0 }
            else if code == KeyCode::Backspace { state.numeric_draft.replace_range(left..at, ""); left }
            else { state.numeric_draft.replace_range(at..right, ""); at }
        }
        KeyCode::ArrowLeft => left,
        KeyCode::ArrowRight => right,
        KeyCode::Home => 0,
        KeyCode::End => state.numeric_draft.len(),
        _ => return false,
    };
    state.canvas_replace_draft = false;
    true
}

pub(crate) fn cancel(state: &mut EditorState) {
    clear_drafts(state);
    if picker(state).is_some() { state.close_menus(); }
}

fn clear_drafts(state: &mut EditorState) {
    state.sprite_adaptive.drag = None;
    state.sprite_adaptive.error = None;
    clear_text(state);
}

fn picker(state: &EditorState) -> Option<&str> {
    state.canvas_picker.as_deref().filter(|id| state.open_menu == OpenMenu::CanvasPicker && matches!(*id, DRAW | TILE))
}

pub(crate) fn popup_focused(state: &EditorState, id: &str) -> bool {
    picker(state).zip(state.sprite_adaptive.picker_index).is_some_and(|(picker, index)| id == format!("CanvasPick_{picker}_{index}"))
}

pub(crate) fn control(id: &str) -> bool { matches!(id, DRAW | TILE | TRACK | VALUE | NATURAL | FOLD) }

fn size_field(id: &str) -> bool { matches!(id, X | Y) }

pub(crate) fn same_field(state: &EditorState, id: &str) -> bool { id == VALUE && editing(state) }

fn focus(state: &mut EditorState, id: &str) {
    state.focus_panel = FocusPanel::Inspector;
    state.canvas_controls.focus = Some(id.into());
}

pub(crate) fn cancel_for_press(state: &mut EditorState, target: &str) {
    if matches!(target, FOLD | DRAW | TILE | "InspLockBtn" | "PlayButton")
        || target.starts_with("CanvasPick_SpriteTileModePickBtn_") || target.starts_with("CanvasPick_SpriteDrawModePickBtn_")
        || !state.inspector_locked && (matches!(target, "scene_view" | "HierSceneRoot") || target.starts_with("EntityRow_") || target.starts_with("AssetRow_") || target.starts_with("ProjSlice")) {
        clear_drafts(state);
    }
}

pub(crate) fn set_tab(state: &mut EditorState, app: &App, id: &str) {
    focus(state, id);
    if id == VALUE { begin_text(state, app); }
}

pub(crate) fn tab_neighbor(state: &EditorState, app: &App, reverse: bool) -> Option<&'static str> {
    if state.focus_panel != FocusPanel::Inspector || state.active_modal != crate::state::ActiveModal::None { return None; }
    let focus = match state.focused_input {
        FocusedInput::InspectorCanvas => state.numeric_field.as_deref(),
        FocusedInput::None => state.canvas_controls.focus.as_deref(),
        _ => None,
    }?;
    let index = TAB_FIELDS.iter().position(|&id| id == focus)?;
    // A picker or history step can change the fields before the next layout pass.
    if !visible(state, app, focus) { return None; }
    if reverse { TAB_FIELDS[..index].iter().rev().copied().find(|id| visible(state, app, id)) }
    else { TAB_FIELDS[index + 1..].iter().copied().find(|id| visible(state, app, id)) }
}

pub(crate) fn reveal_tab(state: &EditorState, id: &'static str) {
    state.sprite_adaptive.reveal.set(Some(id));
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == FOLD {
        if state.canvas_controls.focus.as_deref().is_some_and(control) || state.numeric_field.as_deref().is_some_and(|id| matches!(id, X | Y)) {
            focus(state, FOLD);
            state.sprite_adaptive.reveal.set(Some(FOLD));
        }
        cancel(state);
        return false; // Run the existing component fold action.
    }
    if name == VALUE { begin_text(state, app); return true; }
    if matches!(name, DRAW | TILE) {
        if !visible(state, app, name) { return true; }
        let Some(sprite) = state.active_inspected_entity().and_then(|owner| app.world.get::<SpriteRenderer>(owner)) else { return true; };
        let selected = if name == TILE { usize::from(sprite.tile_mode == SpriteTileMode::Adaptive) }
            else { match mode(sprite) { SpriteDrawMode::Simple | SpriteDrawMode::Filled => 0, SpriteDrawMode::Sliced => 1, SpriteDrawMode::Tiled => 2 } };
        cancel(state);
        focus(state, name);
        state.sprite_adaptive.picker_index = Some(selected);
        state.canvas_picker_page = 0;
        crate::inspector_actions::components::MenuOwner::bind_shared_picker(state, OpenMenu::CanvasPicker, if name == TILE { TILE } else { DRAW });
        return true;
    }
    let Some((id @ (DRAW | TILE), index)) = name.strip_prefix("CanvasPick_").and_then(|tail| tail.rsplit_once('_')) else { return false; };
    if picker(state) != Some(id) || !visible(state, app, id) { return true; }
    let Some(owner) = crate::inspector_actions::components::current_owner(state, app) else { return true; };
    let Some(mut sprite) = app.world.get::<SpriteRenderer>(owner).cloned() else { return true; };
    cancel(state);
    focus(state, id);
    let multiple = state.inspected_entities().len() > 1;
    let label = if id == DRAW {
        let value = match index { "0" => SpriteDrawMode::Simple, "1" => SpriteDrawMode::Sliced, "2" => SpriteDrawMode::Tiled, _ => return true };
        if !multiple && value == mode(&sprite) { return true; }
        sprite.draw_mode = value;
        "Edit Sprite Draw Mode"
    } else {
        let value = match index { "0" => SpriteTileMode::Continuous, "1" => SpriteTileMode::Adaptive, _ => return true };
        if !multiple && value == sprite.tile_mode { return true; }
        sprite.tile_mode = value;
        "Edit Sprite Tile Mode"
    };
    if multiple {
        crate::inspector_actions::fields::edit_selection(state, app, crate::state::CompKind::Sprite, |v| {
            if let crate::inspector_actions::multi_components::Value::Sprite(s) = v {
                if id == DRAW { s.draw_mode = sprite.draw_mode; } else { s.tile_mode = sprite.tile_mode; }
            }
        });
    } else { edit_components(state, app, owner, label, [Edit::Sprite(Some(sprite))]); }
    true
}

pub(crate) fn key(code: KeyCode, repeat: bool, ctrl: bool, shift: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    if code == KeyCode::Escape && state.sprite_adaptive.drag.is_some() {
        cancel(state);
        app.world.remove_resource::<SpriteAdaptivePreview>();
        return true;
    }
    if editing(state) {
        if code == KeyCode::Escape { cancel(state); return true; }
        if ctrl && matches!(code, KeyCode::KeyZ | KeyCode::KeyY | KeyCode::KeyP) { cancel(state); return false; }
        if !ctrl && !alt && matches!(code, KeyCode::Enter | KeyCode::NumpadEnter) {
            return repeat || finish_text(state, app, true);
        }
        if !alt && edit_text_key(state, code, ctrl) { return true; }
    }
    if ctrl || alt || shift && code == KeyCode::Space || state.active_modal != crate::state::ActiveModal::None || state.focus_panel != FocusPanel::Inspector { return false; }
    if code == KeyCode::Tab && (picker(state).is_some() || state.open_menu == OpenMenu::None) &&
        (state.canvas_controls.focus.as_deref().is_some_and(control) || state.numeric_field.as_deref().is_some_and(size_field)) {
        if picker(state).is_some() || state.sprite_adaptive.drag.is_some() { cancel(state); }
        return crate::inspector_2d_actions::tab_field(state, app, shift);
    }
    if let Some(id) = picker(state).map(str::to_owned) {
        let count = if id == DRAW { 3 } else { 2 };
        let index = state.sprite_adaptive.picker_index.unwrap_or(0);
        match code {
            KeyCode::ArrowDown => state.sprite_adaptive.picker_index = Some((index + 1) % count),
            KeyCode::ArrowUp => state.sprite_adaptive.picker_index = Some((index + count - 1) % count),
            KeyCode::Enter | KeyCode::NumpadEnter if !repeat => { command(&format!("CanvasPick_{id}_{index}"), state, app); }
            KeyCode::Escape => { cancel(state); focus(state, &id); }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {}
            _ => return false,
        }
        return true;
    }
    if state.open_menu != OpenMenu::None || state.focused_input != FocusedInput::None { return false; }
    match state.canvas_controls.focus.as_deref() {
        Some(TRACK) if state.sprite_adaptive.drag.is_none() && visible(state, app, TRACK) => {
            let Some(owner) = state.inspected_entity() else { return false; };
            let Some(sprite) = app.world.get::<SpriteRenderer>(owner) else { return false; };
            let value = effective_adaptive_threshold(sprite.adaptive_threshold);
            let value = match code {
                KeyCode::ArrowLeft | KeyCode::ArrowDown => (value - 0.01).max(0.0),
                KeyCode::ArrowRight | KeyCode::ArrowUp => (value + 0.01).min(1.0),
                KeyCode::Home => 0.0,
                KeyCode::End => 1.0,
                _ => return false,
            };
            if !repeat { write(state, app, owner, value); }
            true
        }
        Some(id @ (DRAW | TILE | VALUE | NATURAL | FOLD)) if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) => {
            let id = id.to_owned();
            if !repeat { crate::inspector_2d_actions::handle_command(&id, state, app); }
            true
        }
        _ => false,
    }
}

pub(crate) fn after_history(state: &mut EditorState, app: &App) {
    let Some(id) = state.numeric_field.as_deref().filter(|id| size_field(id)).or_else(|| state.canvas_controls.focus.as_deref().filter(|id| control(id))) else { return; };
    if visible(state, app, id) { return; }
    if size_field(id) {
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
    }
    let fallback = [TILE, DRAW, FOLD].into_iter().find(|id| visible(state, app, id));
    state.canvas_controls.focus = fallback.map(str::to_owned);
    state.sprite_adaptive.reveal.set(fallback);
}

#[cfg(test)]
mod tests {
    use super::{display, parse};

    #[test]
    fn stretch_text_uses_the_authored_range_before_rounding() {
        for invalid in ["", "abc", "NaN", "inf", "-0.01", "1.01", "1.00000001", "1.00000000000000001", "-1e-1000", "100000000000000001e-17"] {
            assert_eq!(parse(invalid), None, "{invalid}");
        }
        for (input, value) in [("-0", 0.0), ("0", 0.0), ("0.75", 0.75), ("1", 1.0), ("+100e-2", 1.0), ("0.99999999999999999", 1.0), ("0.01e2", 1.0)] {
            assert_eq!(parse(input), Some(value), "{input}");
        }
        assert_eq!(display(-0.0), "0");
        let threshold = f32::from_bits(0.5_f32.to_bits() + 1);
        assert_eq!(parse(&display(threshold)), Some(threshold));
    }
}

pub(crate) fn reveal(tree: &mut UiTree, state: &EditorState) -> bool {
    let Some(id) = state.sprite_adaptive.reveal.take() else { return false; };
    let id = match id { X => "CanvasEdit_SpriteSizeX", Y => "CanvasEdit_SpriteSizeY", _ => id };
    let Some((field, body)) = find_rect(tree, id).zip(find_rect(tree, "InspectorBody")) else { return false; };
    let delta = if field.y < body.y { field.y - body.y } else { (field.y + field.height - body.y - body.height).max(0.0) };
    if delta == 0.0 { return false; }
    let Some((content, node)) = tree.iter().find(|(_, node)| node.name == "InspectorContent") else { return false; };
    let style = node.style;
    let offset = (-style.absolute_pos.unwrap_or_default()[1] + delta).max(0.0);
    state.prefab_ui.reveal_scroll.set(None);
    state.script_ui.reveal_scroll.set(Some(offset));
    tree.set_style(content, UiStyle { absolute_pos: Some([0.0, -offset]), ..style });
    true
}
