use crate::inspector_graphic_effects::InspectorDraftText as Text;
use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::state::{ColorTarget, EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::TrailRenderer2D;
use me_scene::transaction::{SceneOp, TrailEdit, TransactionBatch};
use me_ui::UiTree;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

#[path = "inspector_trail_2d/ui.rs"]
mod ui;

pub(crate) use ui::{build, color_channel, color_footer};

pub(crate) const SEARCH: &str = "AddComponentSearch";
pub(crate) const ADD: &str = "InspAddTrail2D";
const TITLE: &str = "Trail Renderer 2D";
const FOLD: &str = "Fold_Trail2D";
const ENABLE: &str = "Trail2DEnabled";
pub(crate) const MENU: &str = "Menu_Trail2D";
pub(crate) const LAYER: &str = "Trail2DLayer";
const REMOVE: &str = "RemoveTrail2D";
const APPLY_COLOR: &str = "Trail2DColorApply";
const CANCEL_COLOR: &str = "Trail2DColorCancel";
const COLOR_ERROR: &str = "RGBA 各分量须为 0–1 的有限数值。";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Field { Distance, Lifetime, Teleport, Samples, HeadWidth, TailWidth, HeadColor, TailColor, Layer, Order }

const FIELDS: [Field; 10] = [Field::Distance, Field::Lifetime, Field::Teleport, Field::Samples, Field::HeadWidth, Field::TailWidth, Field::HeadColor, Field::TailColor, Field::Layer, Field::Order];

impl Field {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Distance => "Trail2DMinSampleDistance", Self::Lifetime => "Trail2DLifetime", Self::Teleport => "Trail2DTeleportDistance",
            Self::Samples => "Trail2DMaxSamples", Self::HeadWidth => "Trail2DHeadWidth", Self::TailWidth => "Trail2DTailWidth",
            Self::HeadColor => "Trail2DHeadColor", Self::TailColor => "Trail2DTailColor", Self::Layer => LAYER, Self::Order => "Trail2DOrderInLayer",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Distance => "Min Sample Distance", Self::Lifetime => "Lifetime", Self::Teleport => "Teleport Distance", Self::Samples => "Max Samples",
            Self::HeadWidth => "Head Width", Self::TailWidth => "Tail Width", Self::HeadColor => "Head Color", Self::TailColor => "Tail Color",
            Self::Layer => "Sorting Layer", Self::Order => "Order in Layer",
        }
    }

    fn float(self, value: &TrailRenderer2D) -> Option<f32> {
        match self {
            Self::Distance => Some(value.min_sample_distance), Self::Lifetime => Some(value.lifetime_seconds), Self::Teleport => Some(value.teleport_distance),
            Self::HeadWidth => Some(value.head_width), Self::TailWidth => Some(value.tail_width), _ => None,
        }
    }

    fn read_color(self, value: &TrailRenderer2D) -> [f32; 4] {
        if self == Self::HeadColor { value.head_color } else { value.tail_color }
    }

    fn error(self, value: &TrailRenderer2D) -> String {
        match self {
            Self::Distance => "请输入 0.0001–1000000 的有限数值。".into(),
            Self::Lifetime => "请输入 0.0001–600 秒的有限数值。".into(),
            Self::Teleport => format!("请输入 0 或 {}–1000000 的有限数值。", value.min_sample_distance),
            Self::Samples => "请输入 2–4096 的整数。".into(),
            Self::HeadWidth | Self::TailWidth => "请输入 0–1000000 的有限数值。".into(),
            Self::Order => "请输入 −2147483648 至 2147483647 的整数。".into(),
            Self::HeadColor | Self::TailColor => COLOR_ERROR.into(),
            Self::Layer => "请选择世界 2D 排序层。".into(),
        }
    }

    fn parse(self, text: &str, value: &mut TrailRenderer2D) -> Result<(), String> {
        let text = text.trim();
        let error = self.error(value);
        match self {
            Self::Samples => value.max_samples = text.parse().map_err(|_| error.clone())?,
            Self::Order => value.order_in_layer = text.parse().map_err(|_| error.clone())?,
            _ => {
                let number = text.parse().map_err(|_| error.clone())?;
                match self {
                    Self::Distance => value.min_sample_distance = number,
                    Self::Lifetime => value.lifetime_seconds = number,
                    Self::Teleport => value.teleport_distance = number,
                    Self::HeadWidth => value.head_width = number,
                    Self::TailWidth => value.tail_width = number,
                    _ => return Err(error),
                }
            }
        }
        validation(self, value)
    }
}

fn validation(field: Field, value: &TrailRenderer2D) -> Result<(), String> {
    value.validate().map_err(|invalid| {
        if field == Field::Distance && invalid == "teleport_distance" {
            format!("最小采样间距不能大于瞬移距离 {}，除非关闭自动断段。", value.teleport_distance)
        } else { field.error(value) }
    })
}

struct Drag { x: f32, start: f32, moved: bool }

enum Draft {
    Number { text: Text, drag: Option<Drag> },
    Color { rgba: [f32; 4], channel: Option<(usize, Text)> },
}

struct Edit { entity: Entity, playing: bool, field: Field, draft: Draft }

#[derive(Default)]
pub(crate) struct Inspector {
    collapsed: bool,
    edit: Option<Edit>,
    errors: std::collections::HashMap<Field, String>,
    owner: Option<(Entity, bool)>,
    search: Option<Text>,
    popup_row: Option<usize>,
}

fn owner(state: &EditorState, app: &App) -> Option<Entity> {
    state.inspected_entity().filter(|entity| !state.locked_entities.contains(&entity.to_bits()) && app.world.get::<LocalTransform>(*entity).is_some())
}

fn sync_owner(state: &mut EditorState) {
    let owner = state.inspected_entity().map(|entity| (entity, state.is_playing));
    if state.trail_inspector.owner != owner {
        cancel(state);
        state.trail_inspector.errors.clear();
        state.trail_inspector.owner = owner;
    }
}

fn apply(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, edit: TrailEdit) {
    if state.is_playing {
        if let Err(error) = edit.apply_runtime(&mut app.world, entity) { state.status_message = error.to_string(); }
    } else {
        state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::EditTrail2D { entity_bits: entity.to_bits(), edit }] });
    }
}

fn replace(state: &mut EditorState, app: &mut App, entity: Entity, value: TrailRenderer2D) {
    apply(state, app, entity, "Edit Trail Renderer 2D", TrailEdit::Replace(Box::new(value)));
}

pub(crate) fn add_entry(state: &EditorState, app: &App) -> MenuEntry {
    let entity = owner(state, app);
    let reason = match entity {
        None => "Select an editable GameObject",
        Some(entity) if app.world.get::<TrailRenderer2D>(entity).is_some() => "Already added",
        _ => "",
    };
    item_ex(ADD, None, TITLE, reason, reason.is_empty(), false)
}

pub(crate) fn reset_search(state: &mut EditorState) {
    state.trail_inspector.search = Some(Text::new(""));
    focus(state, SEARCH);
}

pub(crate) fn search_label(state: &EditorState) -> &str {
    state.trail_inspector.search.as_ref().map_or("", |text| text.value.as_str())
}

pub(crate) fn search_entries(state: &EditorState, entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    fn collect(entries: Vec<MenuEntry>, query: &[&str], result: &mut Vec<MenuEntry>) {
        for entry in entries {
            match entry {
                MenuEntry::Item { ref id, ref label, .. } if query.iter().all(|word| label.to_lowercase().contains(word))
                    || id == crate::physics_2d::platform_effector::ADD && query.iter().all(|word| crate::physics_2d::platform_effector::ALIAS.contains(word)) => result.push(entry),
                MenuEntry::Submenu { children, .. } => collect(children, query, result),
                _ => {}
            }
        }
    }
    let query = search_label(state).to_lowercase();
    let words = query.split_whitespace().collect::<Vec<_>>();
    if words.is_empty() { return entries; }
    let mut results = Vec::new();
    collect(entries, &words, &mut results);
    if results.is_empty() { results.push(item_ex("AddComponentNoResults", None, "No matching components", "", false, false)); }
    results
}

fn focus(state: &mut EditorState, id: &str) {
    state.focus_panel = FocusPanel::Inspector;
    state.canvas_controls.focus = Some(id.into());
}

pub(crate) fn tab_control(state: &EditorState, id: &str) -> bool {
    state.inspected_entity().is_some_and(|entity| !state.locked_entities.contains(&entity.to_bits()))
        && (matches!(id, FOLD | ENABLE | MENU) || FIELDS.iter().any(|field| field.id() == id))
}

fn begin(state: &mut EditorState, app: &App, field: Field, x: Option<f32>) {
    sync_owner(state);
    let Some(entity) = owner(state, app) else { return; };
    let Some(value) = app.world.get::<TrailRenderer2D>(entity) else { return; };
    let draft = match field {
        Field::HeadColor | Field::TailColor => Draft::Color { rgba: field.read_color(value), channel: None },
        Field::Layer => return,
        _ => {
            let text = match field {
                Field::Samples => Text::new(value.max_samples),
                Field::Order => Text::new(value.order_in_layer),
                _ => Text::new(field.float(value).unwrap()),
            };
            let drag = x.zip(field.float(value)).map(|(x, start)| Drag { x, start, moved: false });
            Draft::Number { text, drag }
        }
    };
    state.trail_inspector.errors.remove(&field);
    state.trail_inspector.edit = Some(Edit { entity, playing: state.is_playing, field, draft });
    focus(state, field.id());
    if matches!(field, Field::HeadColor | Field::TailColor) {
        state.color_target = Some(ColorTarget::Trail(field));
        state.open_menu = OpenMenu::ColorPicker;
    }
}

fn edit_current(edit: &Edit, state: &EditorState) -> bool {
    state.inspected_entity() == Some(edit.entity) && state.is_playing == edit.playing
        && !state.locked_entities.contains(&edit.entity.to_bits())
}

pub(crate) fn cancel(state: &mut EditorState) -> bool {
    let Some(edit) = state.trail_inspector.edit.take() else { return false; };
    state.trail_inspector.errors.remove(&edit.field);
    state.ime_preedit.clear();
    if matches!(state.color_target, Some(ColorTarget::Trail(_))) {
        state.color_target = None;
        if state.open_menu == OpenMenu::ColorPicker { state.open_menu = OpenMenu::None; }
    }
    true
}

pub(crate) fn close_popup(state: &mut EditorState) {
    if matches!(state.color_target, Some(ColorTarget::Trail(_))) {
        let invalid = state.trail_inspector.edit.as_ref().and_then(|edit| match &edit.draft {
            Draft::Color { rgba, channel } if candidate_color(*rgba, channel.as_ref()).is_none() => Some(edit.field),
            _ => None,
        });
        cancel(state);
        if let Some(field) = invalid { state.trail_inspector.errors.insert(field, COLOR_ERROR.into()); }
    }
    if matches!(state.canvas_picker.as_deref(), Some(MENU | LAYER)) { state.canvas_picker = None; }
    state.trail_inspector.popup_row = None;
}

pub(crate) fn blur(state: &mut EditorState, app: &mut App) -> bool {
    let color = matches!(state.color_target, Some(ColorTarget::Trail(_)));
    if color { close_popup(state); } else if dragging(state) { cancel(state); } else { finish_text(state, app); }
    if matches!(state.canvas_picker.as_deref(), Some(MENU | LAYER)) || state.open_menu == OpenMenu::AddComponent { state.close_menus(); }
    color
}

pub(crate) fn dragging(state: &EditorState) -> bool {
    state.trail_inspector.edit.as_ref().is_some_and(|edit| matches!(edit.draft, Draft::Number { drag: Some(_), .. }))
}

fn finish(state: &mut EditorState, app: &mut App, keep_invalid: bool) -> bool {
    let Some(edit) = state.trail_inspector.edit.as_ref() else { return false; };
    if !edit_current(edit, state) {
        cancel(state);
        return true;
    }
    let (entity, field) = (edit.entity, edit.field);
    let Some(mut value) = app.world.get::<TrailRenderer2D>(entity).cloned() else { cancel(state); return true; };
    let result = match &edit.draft {
        Draft::Number { text, .. } => field.parse(&text.value, &mut value),
        Draft::Color { rgba, channel } => {
            if let Some(rgba) = candidate_color(*rgba, channel.as_ref()) {
                if field == Field::HeadColor { value.head_color = rgba; } else { value.tail_color = rgba; }
                validation(field, &value)
            } else { Err(field.error(&value)) }
        }
    };
    match result {
        Ok(()) => { cancel(state); replace(state, app, entity, value); }
        Err(message) => {
            if !keep_invalid { cancel(state); }
            state.trail_inspector.errors.insert(field, message);
        }
    }
    true
}

pub(crate) fn finish_text(state: &mut EditorState, app: &mut App) -> bool {
    state.trail_inspector.edit.as_ref().is_some_and(|edit| matches!(edit.draft, Draft::Number { .. })) && finish(state, app, false)
}

fn candidate_color(mut rgba: [f32; 4], channel: Option<&(usize, Text)>) -> Option<[f32; 4]> {
    if let Some((index, text)) = channel { rgba[*index] = text.value.trim().parse().ok()?; }
    rgba.iter().all(|value| (0.0..=1.0).contains(value)).then_some(rgba)
}

pub(crate) fn color(state: &EditorState, app: &App, field: Field) -> [f32; 4] {
    if let Some(edit) = &state.trail_inspector.edit && edit_current(edit, state) && edit.field == field
        && let Draft::Color { mut rgba, ref channel } = edit.draft {
        if let Some((index, text)) = channel && let Ok(value) = text.value.trim().parse::<f32>()
            && (0.0..=1.0).contains(&value) { rgba[*index] = value; }
        return rgba.map(|value| if (0.0..=1.0).contains(&value) { value } else { 0.0 });
    }
    state.inspected_entity().and_then(|entity| app.world.get::<TrailRenderer2D>(entity))
        .map_or([1.0; 4], |value| field.read_color(value).map(|channel| if (0.0..=1.0).contains(&channel) { channel } else { 0.0 }))
}

pub(crate) fn stage_color(state: &mut EditorState, rgba: [f32; 4]) {
    if let Some(Edit { field, draft: Draft::Color { rgba: value, channel }, .. }) = &mut state.trail_inspector.edit {
        *value = rgba;
        *channel = None;
        state.trail_inspector.errors.remove(field);
    }
}

fn channel_id(channel: usize) -> &'static str {
    ["Trail2DColorR", "Trail2DColorG", "Trail2DColorB", "Trail2DColorA"][channel]
}

fn begin_channel(state: &mut EditorState, index: usize) {
    let Some(Edit { field, draft: Draft::Color { rgba, channel }, .. }) = &mut state.trail_inspector.edit else { return; };
    if let Some((previous, text)) = channel {
        if *previous == index { return; }
        match text.value.trim().parse::<f32>() {
            Ok(value) if (0.0..=1.0).contains(&value) => rgba[*previous] = value,
            _ => {
                state.trail_inspector.errors.insert(*field, COLOR_ERROR.into());
                return;
            }
        }
    }
    *channel = Some((index, Text::new(rgba[index])));
    state.trail_inspector.errors.remove(field);
}

pub(crate) fn popup_entries(state: &EditorState, app: &App, id: &str) -> Vec<MenuEntry> {
    if id == MENU { return vec![item(REMOVE, None, "Remove Component", "")]; }
    let current = state.inspected_entity().and_then(|entity| app.world.get::<TrailRenderer2D>(entity));
    crate::inspector_2d_actions::world_sorting_layer_entries("Trail2DLayer_", current.map(|value| value.sorting_layer.as_str()))
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if id == APPLY_COLOR || id == CANCEL_COLOR {
        if !matches!(state.color_target, Some(ColorTarget::Trail(_))) { return false; }
        if id == APPLY_COLOR { finish(state, app, true); } else { cancel(state); }
        return true;
    }
    if let Some(index) = (0..4).find(|&index| channel_id(index) == id) {
        begin_channel(state, index);
        return true;
    }
    let field = FIELDS.into_iter().find(|field| field.id() == id);
    let layer = id.strip_prefix("Trail2DLayer_").and_then(|index| index.parse::<usize>().ok()).and_then(|index| crate::canvas_ops::SORTING_LAYERS.get(index));
    if field.is_none() && layer.is_none() && !matches!(id, ADD | FOLD | ENABLE | MENU | REMOVE) { return false; }
    sync_owner(state);
    let Some(entity) = owner(state, app) else { return true; };
    if id == ADD {
        state.close_menus();
        if app.world.get::<TrailRenderer2D>(entity).is_none() {
            apply(state, app, entity, "Add Trail Renderer 2D", TrailEdit::Attach);
            state.trail_inspector.collapsed = false;
            state.trail_inspector.errors.clear();
            focus(state, FOLD);
        }
        return true;
    }
    finish_text(state, app);
    let Some(mut value) = app.world.get::<TrailRenderer2D>(entity).cloned() else { return true; };
    if id == REMOVE {
        state.close_menus();
        apply(state, app, entity, "Remove Trail Renderer 2D", TrailEdit::Remove);
        state.trail_inspector.errors.clear();
        state.canvas_controls.focus = None;
        return true;
    }
    state.close_menus();
    focus(state, id);
    match id {
        FOLD => state.trail_inspector.collapsed ^= true,
        ENABLE => { value.enabled = !value.enabled; replace(state, app, entity, value); }
        MENU | LAYER => {
            state.canvas_picker = Some(id.into());
            state.open_menu = OpenMenu::CanvasPicker;
            state.trail_inspector.popup_row = Some(if id == MENU { 0 } else {
                crate::canvas_ops::SORTING_LAYERS.iter().position(|layer| *layer == value.sorting_layer).unwrap_or(0)
            });
        }
        _ => {
            if let Some(layer) = layer {
                value.sorting_layer = (*layer).into();
                replace(state, app, entity, value);
                focus(state, LAYER);
            } else if let Some(field) = field { begin(state, app, field, None); }
        }
    }
    true
}

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    if state.active_modal != crate::state::ActiveModal::None { return false; }
    sync_owner(state);
    if button != MouseButton::Left {
        if dragging(state) { return true; }
        if event.is_pressed() { finish_text(state, app); }
        return false;
    }
    if !event.is_pressed() {
        if let Some(Edit { draft: Draft::Number { drag, .. }, .. }) = &mut state.trail_inspector.edit
            && let Some(drag) = drag.take() {
            if drag.moved { finish(state, app, false); }
            return true;
        }
        return false;
    }
    let name = crate::controls_ctx::hover_name(tree, point[0], point[1]);
    if state.open_menu == OpenMenu::AddComponent && name == SEARCH { return true; }
    if name == ADD { return command(&name, state, app); }
    if matches!(state.color_target, Some(ColorTarget::Trail(_))) {
        if name.starts_with("ColorSwatch_") { return crate::control_actions::handle_unity_command(&name, state, app, None); }
        if command_color_control(&name, state, app) { return true; }
        if name.starts_with("Slider_Color") || crate::controls_ctx::region_at(tree, point[0], point[1], &["ColorPickerPopover"]).is_some() {
            return !name.starts_with("Slider_Color");
        }
        close_popup(state);
    }
    let number = FIELDS.into_iter().find(|field| field.id() == name && !matches!(field, Field::Layer | Field::HeadColor | Field::TailColor));
    if let Some(field) = number {
        if owner(state, app).is_none() { return true; }
        if let Some(Edit { field: current, draft: Draft::Number { drag, .. }, entity, .. }) = &mut state.trail_inspector.edit
            && *current == field {
            *drag = app.world.get::<TrailRenderer2D>(*entity).and_then(|value| field.float(value)).map(|start| Drag { x: point[0], start, moved: false });
            return true;
        }
        crate::keyboard::finish_text_focus(state, app);
        state.close_menus();
        begin(state, app, field, Some(point[0]));
        return true;
    }
    finish_text(state, app);
    false
}

fn command_color_control(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    (matches!(name, APPLY_COLOR | CANCEL_COLOR) || (0..4).any(|index| channel_id(index) == name)) && command(name, state, app)
}

pub(crate) fn motion(state: &mut EditorState, x: f32) -> bool {
    let Some(Edit { field, draft: Draft::Number { text, drag: Some(drag) }, .. }) = &mut state.trail_inspector.edit else { return false; };
    let delta = x - drag.x;
    if drag.moved || delta.abs() >= 3.0 {
        drag.moved = true;
        let step = (drag.start.abs() * 0.01).max(0.001);
        *text = Text::new(drag.start + delta * step);
        state.trail_inspector.errors.remove(field);
    }
    true
}

pub(crate) fn insert_keyboard_text(state: &mut EditorState, app: &App, value: &str) -> bool {
    if insert_text(state, value) { return true; }
    if state.open_menu != OpenMenu::None || state.focus_panel != FocusPanel::Inspector
        || state.focused_input != crate::state::FocusedInput::None { return false; }
    let Some(id) = state.canvas_controls.focus.as_deref() else { return false; };
    let Some(field) = FIELDS.into_iter().find(|field| field.id() == id && !matches!(field, Field::HeadColor | Field::TailColor | Field::Layer)) else { return false; };
    begin(state, app, field, None);
    insert_text(state, value)
}

pub(crate) fn insert_text(state: &mut EditorState, value: &str) -> bool {
    if state.open_menu == OpenMenu::AddComponent && let Some(search) = &mut state.trail_inspector.search {
        search.insert(value);
        state.submenu_id = None;
        state.nested_submenu_id = None;
        return true;
    }
    let Some(Edit { field, draft, .. }) = &mut state.trail_inspector.edit else { return false; };
    match draft {
        Draft::Number { text, drag: None } | Draft::Color { channel: Some((_, text)), .. } => {
            text.insert(value);
            state.trail_inspector.errors.remove(field);
            true
        }
        Draft::Number { drag: Some(_), .. } => true,
        _ => false,
    }
}

pub(crate) fn popup_focused(state: &EditorState, id: &str) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && match state.canvas_picker.as_deref() {
        Some(MENU) => id == REMOVE,
        Some(LAYER) => state.trail_inspector.popup_row.is_some_and(|row| id == format!("Trail2DLayer_{row}")),
        _ => false,
    }
}

pub(crate) fn key(code: KeyCode, ctrl: bool, shift: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    sync_owner(state);
    if state.open_menu == OpenMenu::AddComponent && let Some(search) = &mut state.trail_inspector.search {
        if !ctrl && !alt && code == KeyCode::Escape { state.close_menus(); return true; }
        if !ctrl && !alt && code == KeyCode::Enter {
            if search.value.trim().is_empty() { return true; }
            let mut results = crate::menus::add_component_entries(state, app).into_iter().filter_map(|entry| match entry {
                MenuEntry::Item { id, enabled: true, .. } if id != SEARCH => Some(id),
                _ => None,
            });
            if let Some(id) = results.next() && results.next().is_none() {
                state.close_menus();
                crate::control_actions::handle_unity_command(&id, state, app, None);
            }
            return true;
        }
        return search.key(code, ctrl, shift);
    }
    if !ctrl && !alt && state.open_menu == OpenMenu::CanvasPicker
        && let Some(picker @ (MENU | LAYER)) = state.canvas_picker.as_deref() {
        match code {
            KeyCode::Escape => { state.close_menus(); return true; }
            KeyCode::Enter | KeyCode::Space => {
                let id = if picker == MENU { REMOVE.into() } else { format!("Trail2DLayer_{}", state.trail_inspector.popup_row.unwrap_or(0)) };
                return command(&id, state, app);
            }
            KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Tab => {
                if picker == LAYER {
                    let count = crate::canvas_ops::SORTING_LAYERS.len();
                    let reverse = code == KeyCode::ArrowUp || (code == KeyCode::Tab && shift);
                    let row = state.trail_inspector.popup_row.unwrap_or(0);
                    state.trail_inspector.popup_row = Some((row + if reverse { count - 1 } else { 1 }) % count);
                }
                return true;
            }
            _ => {}
        }
    }
    if state.trail_inspector.edit.is_some() {
        if !ctrl && !alt {
            match code {
                KeyCode::Escape => return cancel(state),
                KeyCode::Enter => return finish(state, app, true),
                KeyCode::Tab => {
                    if finish_text(state, app) { return crate::inspector_2d_actions::tab_field(state, app, shift); }
                    let index = state.trail_inspector.edit.as_ref().and_then(|edit| match &edit.draft {
                        Draft::Color { channel, .. } => channel.as_ref().map(|(index, _)| *index),
                        _ => None,
                    });
                    begin_channel(state, index.map_or(if shift { 3 } else { 0 }, |index| (index + if shift { 3 } else { 1 }) % 4));
                    return true;
                }
                _ => {}
            }
        }
        if let Some(Edit { field, draft, .. }) = &mut state.trail_inspector.edit {
            let text = match draft {
                Draft::Number { text, drag: None } | Draft::Color { channel: Some((_, text)), .. } => text,
                Draft::Number { drag: Some(_), .. } => return true,
                _ => return false,
            };
            if !alt && text.key(code, ctrl, shift) {
                state.trail_inspector.errors.remove(field);
                return true;
            }
        }
    }
    if state.focus_panel == FocusPanel::Inspector && state.open_menu == OpenMenu::None && !ctrl && !alt
        && let Some(id) = state.canvas_controls.focus.clone().filter(|id| tab_control(state, id)) {
        if code == KeyCode::Tab { return crate::inspector_2d_actions::tab_field(state, app, shift); }
        if matches!(code, KeyCode::Enter | KeyCode::Space) { return command(&id, state, app); }
    }
    false
}
