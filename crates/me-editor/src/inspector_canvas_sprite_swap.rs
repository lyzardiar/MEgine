//! Canvas Sprite Swap authoring and Inspector-local preview selections.

use crate::canvas_ops::edit_components;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::{Entity, World};
use me_render::sprite_assets::SpriteReference;
use me_scene::{CanvasBindingSlot, CanvasComponentEdit as Edit, CanvasSpriteSlots, SelectableTransition as Mode, UiButton, UiToggle};
use me_ui::SelectableVisualState as Visual;
use winit::keyboard::KeyCode;

mod panel;
pub(crate) use panel::{build, target_issue, thumbnail, reference_tip};

pub(crate) const STATES: [(Visual, &str); 5] = [(Visual::Normal, "Normal"), (Visual::Hovered, "Hovered"), (Visual::Focused, "Focused"), (Visual::Pressed, "Pressed"), (Visual::Disabled, "Disabled")];
const MODES: [&str; 2] = ["Color Tint", "Sprite Swap"];
const PREFIX: &str = "Swap";
pub(crate) const BUTTON_VIEW_ID: u32 = 8;
pub(crate) const TOGGLE_VIEW_ID: u32 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Control { Button, Toggle }

impl Control {
    pub(crate) const fn key(self) -> &'static str { match self { Self::Button => "Button", Self::Toggle => "Toggle" } }
    pub(crate) const fn view_id(self) -> u32 { match self { Self::Button => BUTTON_VIEW_ID, Self::Toggle => TOGGLE_VIEW_ID } }
    pub(crate) const fn bank_key(self, bank: usize) -> &'static str {
        match self { Self::Button => "ui_button.sprites", Self::Toggle if bank == 0 => "ui_toggle.sprites", Self::Toggle => "ui_toggle.on_sprites" }
    }
    pub(crate) fn bank_header(self, bank: usize) -> String { format!("{PREFIX}{}Slots{bank}", self.key()) }

    pub(crate) fn read(self, world: &World, e: Entity) -> Option<(Mode, &CanvasSpriteSlots, Option<&CanvasSpriteSlots>)> {
        match self {
            Self::Button => world.get::<UiButton>(e).map(|v| (v.transition, &v.sprites, None)),
            Self::Toggle => world.get::<UiToggle>(e).map(|v| (v.transition, &v.sprites, Some(&v.on_sprites))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field { Mode, Slot(usize), Clear(usize), State, Off, On }

pub(crate) fn id(kind: Control, field: Field) -> String {
    let suffix = match field {
        Field::Mode => "Mode".into(), Field::State => "State".into(), Field::Off => "Off".into(), Field::On => "On".into(),
        Field::Slot(i) => format!("Slot{i}"), Field::Clear(i) => format!("Clear{i}"),
    };
    format!("{PREFIX}{}{suffix}", kind.key())
}

fn field(id: &str) -> Option<(Control, Field)> {
    let key = id.strip_prefix(PREFIX)?;
    let (kind, suffix) = if let Some(suffix) = key.strip_prefix("Button") { (Control::Button, suffix) } else { (Control::Toggle, key.strip_prefix("Toggle")?) };
    let field = match suffix {
        "Mode" => Field::Mode, "State" => Field::State,
        "Off" if kind == Control::Toggle => Field::Off, "On" if kind == Control::Toggle => Field::On,
        _ => {
            let limit = if kind == Control::Button { 5 } else { 10 };
            let index = |s: &str| s.parse::<usize>().ok().filter(|i| *i < limit);
            if let Some(i) = suffix.strip_prefix("Slot") { Field::Slot(index(i)?) }
            else { Field::Clear(index(suffix.strip_prefix("Clear")?)?) }
        }
    };
    Some((kind, field))
}

pub(crate) fn slots(value: &CanvasSpriteSlots) -> [&Option<me_scene::CanvasSpriteRef>; 5] {
    [&value.normal, &value.hovered, &value.focused, &value.pressed, &value.disabled]
}

pub(crate) fn tab_control(id: &str) -> bool { field(id).is_some() }

#[derive(Default)]
pub(crate) struct Inspector {
    owner: Option<Entity>,
    previews: [Option<(bool, usize)>; 2],
    picker_targets: Option<Box<[Entity]>>,
    pub(crate) authored: [Option<(SpriteReference, Option<me_render::sprite_assets::LoadedSprite>)>; 2],
}

impl Inspector {
    pub(crate) fn inspect(&mut self, owner: Option<Entity>) {
        if self.owner == owner { return; }
        *self = Self { owner, ..Self::default() };
    }
}

pub(crate) fn sync_preview(state: &mut EditorState, app: &App) {
    let owner = state.active_inspected_entity();
    state.canvas_swap.inspect(owner);
    if let Some(toggle) = owner.and_then(|owner| app.world.get::<UiToggle>(owner)).filter(|toggle| toggle.transition == Mode::SpriteSwap) {
        state.canvas_swap.previews[Control::Toggle as usize].get_or_insert((toggle.is_on, 0));
    }
}

fn preview(state: &EditorState, world: &World, e: Entity, kind: Control) -> (bool, usize) {
    let cache = &state.canvas_swap;
    (cache.owner == Some(e)).then_some(cache.previews[kind as usize]).flatten()
        .unwrap_or_else(|| (kind == Control::Toggle && world.get::<UiToggle>(e).is_some_and(|toggle| toggle.is_on), 0))
}

pub(crate) fn authored_reference(state: &EditorState, app: &App, kind: Control) -> Option<SpriteReference> {
    let e = state.inspected_entity()?;
    let world = &app.world;
    if kind.read(world, e)?.0 != Mode::SpriteSwap { return None; }
    let reference = panel::swap(world, e, kind, true)?.authored_reference();
    (!reference.is_empty()).then_some(reference)
}

fn active_picker(state: &EditorState) -> Option<&str> {
    state.canvas_picker.as_deref().filter(|id| state.open_menu == OpenMenu::CanvasPicker && tab_control(id))
}

pub(crate) fn keep_picker(state: &EditorState, name: &str) -> bool {
    active_picker(state).is_some_and(|id| name == id || choice(name).is_some_and(|(picker, _)| picker == id) || matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious"))
}

pub(crate) fn close_picker(state: &mut EditorState) {
    if let Some(id) = active_picker(state).map(str::to_owned) {
        state.canvas_controls.focus = Some(id);
        state.canvas_picker = None;
    }
    state.canvas_swap.picker_targets = None;
}

fn choice(name: &str) -> Option<(&str, &str)> {
    name.strip_prefix("CanvasPick_")?.rsplit_once('_').filter(|(id, _)| tab_control(id))
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    let (kind, field) = field(picker)?;
    let Some(e) = state.active_inspected_entity().filter(|_| state.canvas_swap.picker_targets.as_deref() == Some(state.inspected_entities())) else { return Some(Vec::new()); };
    let Some((mode, _, _)) = kind.read(&app.world, e) else { return Some(Vec::new()); };
    let entries = |index: usize, label: &str, selected| item_ex(format!("CanvasPick_{picker}_{index}"), None, label, "", true, selected);
    Some(match field {
        Field::Mode => {
            let same = state.inspected_entities().iter().all(|&owner| kind.read(&app.world, owner).is_some_and(|v| v.0 == mode));
            MODES.iter().enumerate().map(|(index, label)| entries(index, label, same && index == mode as usize)).collect()
        }
        Field::State => {
            let (_, current) = preview(state, &app.world, e, kind);
            STATES.iter().enumerate().map(|(index, (_, label))| entries(index, label, index == current)).collect()
        }
        Field::Slot(_) => crate::inspector_2d_actions::sprite_picker_entries_with_empty(state, picker, "None (Empty)"),
        _ => Vec::new(),
    })
}

pub(crate) fn is_slot(id: &str) -> bool { matches!(field(id), Some((_, Field::Slot(_)))) }

fn writable(state: &EditorState, app: &App, kind: Control, field: Field) -> bool {
    !state.is_playing && !state.is_paused && !state.inspected_entities().is_empty()
        && state.inspected_entities().iter().all(|&owner| !crate::inspector_2d_actions::object_locked(state, &app.world, owner) && kind.read(&app.world, owner).is_some_and(|v| field == Field::Mode || v.0 == Mode::SpriteSwap))
}

pub(crate) fn drop_sprite(state: &mut EditorState, app: &mut App, id: &str, path: &std::path::Path, slice: u32) {
    let Some((kind, Field::Slot(i))) = field(id) else { return };
    let Some(e) = state.active_inspected_entity() else { return };
    if writable(state, app, kind, Field::Slot(i)) && let Some(reference) = crate::inspector_2d_actions::load_sprite_reference(state, path, slice) {
        edit(state, app, e, kind, Change::Slot(i, Some(reference)));
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App, e: Entity) -> bool {
    let (picker, value) = choice(name).map_or((name, None), |(picker, value)| (picker, Some(value)));
    let Some((kind, field)) = field(picker) else { return false; };
    let Some((mode, _, _)) = kind.read(&app.world, e) else { return true; };
    if field != Field::Mode && mode != Mode::SpriteSwap { return true; }
    if value.is_some() && (active_picker(state) != Some(picker) || state.canvas_swap.picker_targets.as_deref() != Some(state.inspected_entities())) { return true; }
    let edits = matches!(field, Field::Mode | Field::Slot(_) | Field::Clear(_));
    if edits && !writable(state, app, kind, field) { return true; }
    let focus = if let Field::Clear(i) = field { id(kind, Field::Slot(i)) } else { picker.into() };
    state.canvas_controls.focus = Some(focus);
    state.focus_panel = FocusPanel::Inspector;
    match (field, value) {
        (Field::Mode | Field::State | Field::Slot(_), None) if active_picker(state) == Some(picker) => state.close_menus(),
        (Field::Mode | Field::State | Field::Slot(_), None) => {
            state.canvas_swap.picker_targets = Some(state.inspected_entities().into());
            state.canvas_picker = Some(picker.into());
            state.canvas_picker_page = 0;
            state.open_menu = OpenMenu::CanvasPicker;
            state.hovered = match field {
                Field::Mode => format!("CanvasPick_{picker}_{}", mode as usize),
                Field::State => format!("CanvasPick_{picker}_{}", preview(state, &app.world, e, kind).1),
                _ => format!("CanvasPick_{picker}_none"),
            };
        }
        (Field::Mode, Some(value)) => {
            state.close_menus();
            let next = match value { "0" => Mode::ColorTint, "1" => Mode::SpriteSwap, _ => return true };
            if next != mode || state.inspected_entities().len() > 1 { edit(state, app, e, kind, Change::Mode(next)); }
        }
        (Field::Slot(i), Some(value)) => {
            state.close_menus();
            if value == "none" { edit(state, app, e, kind, Change::Slot(i, None)); }
            else if let Some((path, slice_id)) = crate::inspector_2d_actions::sprite_choice(state, value)
                && let Some(reference) = crate::inspector_2d_actions::load_sprite_reference(state, &path, slice_id) {
                edit(state, app, e, kind, Change::Slot(i, Some(reference)));
            }
        }
        (Field::Clear(i), None) => edit(state, app, e, kind, Change::Slot(i, None)),
        (Field::State, Some(_)) | (Field::Off | Field::On, None) => {
            let (mut on, mut index) = preview(state, &app.world, e, kind);
            if field == Field::State {
                state.close_menus();
                let Some(next) = value.and_then(|value| value.parse::<usize>().ok()).filter(|i| *i < STATES.len()) else { return true; };
                index = next;
            } else { on = field == Field::On; }
            state.canvas_swap.inspect(Some(e));
            state.canvas_swap.previews[kind as usize] = Some((on, index));
        }
        _ => {}
    }
    true
}

enum Change { Mode(Mode), Slot(usize, Option<me_scene::CanvasSpriteRef>) }

fn edit(state: &mut EditorState, app: &mut App, e: Entity, kind: Control, change: Change) {
    let label = match &change { Change::Mode(_) => "Change Canvas Transition", Change::Slot(_, Some(_)) => "Set Canvas State Sprite", Change::Slot(_, None) => "Clear Canvas State Sprite" };
    let apply = |mode: &mut Mode, shared: &mut CanvasSpriteSlots, on: Option<&mut CanvasSpriteSlots>| match &change {
        Change::Mode(next) => { *mode = *next; true }
        Change::Slot(i, value) => {
            let target = if *i < 5 { shared } else { on.unwrap() };
            let slot = &mut *[&mut target.normal, &mut target.hovered, &mut target.focused, &mut target.pressed, &mut target.disabled][i % 5];
            if slot == value { return false; }
            slot.clone_from(value);
            true
        }
    };
    if state.inspected_entities().len() > 1 {
        use crate::{inspector_actions::multi_components::Value, state::CompKind};
        let component = match kind { Control::Button => CompKind::UiButton, Control::Toggle => CompKind::Standard(crate::inspector_standard_control_actions::Kind::Toggle) };
        return crate::inspector_actions::fields::edit_selection(state, app, component, |v| match v {
            Value::Button(b) => { apply(&mut b.transition, &mut b.sprites, None); }
            Value::Toggle(t) => { apply(&mut t.transition, &mut t.sprites, Some(&mut t.on_sprites)); }
            _ => {}
        });
    }
    let component = match kind {
        Control::Button => {
            let mut v = app.world.get::<UiButton>(e).unwrap().clone();
            if !apply(&mut v.transition, &mut v.sprites, None) { return; }
            Edit::Button(Some(v))
        }
        Control::Toggle => {
            let mut v = app.world.get::<UiToggle>(e).unwrap().clone();
            if !apply(&mut v.transition, &mut v.sprites, Some(&mut v.on_sprites)) { return; }
            Edit::Toggle(Some(v))
        }
    };
    edit_components(state, app, e, label, [component]);
}

pub(crate) fn key(key: KeyCode, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(picker) = active_picker(state).map(str::to_owned) {
        if state.canvas_swap.picker_targets.as_deref() != Some(state.inspected_entities()) || matches!(key, KeyCode::Escape | KeyCode::Tab) {
            state.close_menus();
            return key == KeyCode::Escape;
        }
        let entries = picker_entries(state, app, &picker).unwrap_or_default();
        let options: Vec<_> = entries.iter().filter_map(|entry| match entry { MenuEntry::Item { id, enabled: true, .. } => Some(id), _ => None }).collect();
        if options.is_empty() { return false; }
        let current = options.iter().position(|id| **id == state.hovered);
        let next = match key {
            KeyCode::ArrowDown => current.map_or(0, |i| (i + 1) % options.len()),
            KeyCode::ArrowUp => current.map_or(options.len() - 1, |i| (i + options.len() - 1) % options.len()),
            KeyCode::Home => 0, KeyCode::End => options.len() - 1,
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                let name = options[current.unwrap_or(0)].clone();
                if matches!(name.as_str(), "CanvasPickerNext" | "CanvasPickerPrevious") {
                    crate::inspector_2d_actions::handle_command(&name, state, app);
                    state.hovered = format!("CanvasPick_{picker}_none");
                } else if let Some(e) = state.active_inspected_entity() { command(&name, state, app, e); }
                return true;
            }
            _ => return false,
        };
        state.hovered = options[next].clone();
        return true;
    }
    if state.open_menu != OpenMenu::None || state.focus_panel != FocusPanel::Inspector || state.focused_input != FocusedInput::None || shift
        || !matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) { return false; }
    let Some(name) = state.canvas_controls.focus.clone() else { return false; };
    state.active_inspected_entity().is_some_and(|e| command(&name, state, app, e))
}
