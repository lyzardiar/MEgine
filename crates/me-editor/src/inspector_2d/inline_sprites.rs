//! Authoring commands and transaction boundaries for Canvas inline Sprite bindings.

use crate::canvas_ops::edit_components;
use crate::inspector_inline_sprite_assets as assets;
use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::Entity;
use me_scene::{InlineSpriteBinding, InlineSpriteBindingError, InlineSpriteRef, MAX_INLINE_SPRITE_BINDINGS, UiText, transaction::CanvasComponentEdit};

mod form;
pub(crate) use form::{apply_source_read_only, build};
#[cfg(test)]
mod tests;

const TOGGLE: &str = "InlineSpriteToggle";
const INSERT: &str = "InlineSpriteInsert";
const LOCATE: &str = "InlineSpriteLocate_";
const REBIND: &str = "InlineSpriteRebind_";
const CLEAR: &str = "InlineSpriteClear_";
const PICK: &str = "InlineSpritePick_";
const PAGE_SIZE: usize = 8;

#[derive(Default)]
pub(crate) struct AuthorState {
    picker: Option<Picker>,
    picker_generation: u64,
    draft: Option<DraftTarget>,
    notice: Option<(Entity, String)>,
}

impl AuthorState {
    pub(crate) fn close_picker(&mut self) { self.picker = None; }
}

struct RowTarget { index: usize, key: String }

impl RowTarget {
    fn new(index: usize, binding: &InlineSpriteBinding) -> Self { Self { index, key: binding.key.clone() } }

    fn matches(&self, text: &UiText) -> bool {
        text.inline_sprite_bindings.get(self.index).is_some_and(|binding| binding.key == self.key)
    }
}

struct DraftTarget { owner: Entity, row: RowTarget, field: Field }

struct Picker { owner: Entity, row: Option<RowTarget>, choices: Vec<assets::SpriteChoice> }

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field { Width, Height, Alt }

impl Field {
    const ALL: [Self; 3] = [Self::Width, Self::Height, Self::Alt];

    fn prefix(self) -> &'static str {
        match self { Self::Width => "InlineSpriteWidth_", Self::Height => "InlineSpriteHeight_", Self::Alt => "InlineSpriteAlt_" }
    }

    fn parse(id: &str) -> Option<(Self, usize)> {
        Self::ALL.into_iter().find_map(|field| Some((field, id.strip_prefix(field.prefix())?.parse().ok()?)))
    }

    fn value(self, binding: &InlineSpriteBinding) -> String {
        match self { Self::Width => binding.width_em.to_string(), Self::Height => binding.height_em.to_string(), Self::Alt => binding.alt.clone() }
    }

    fn edit(self, text: &UiText, index: usize, draft: &str) -> Result<UiText, String> {
        let mut next = text.clone();
        let binding = &mut next.inline_sprite_bindings[index];
        let number = || draft.trim().parse::<f32>().map_err(|_| "Enter a size from 0.25 to 4 em.".to_owned());
        match self {
            Self::Width => binding.width_em = number()?,
            Self::Height => binding.height_em = number()?,
            Self::Alt => {
                if draft.contains(['\u{001c}', '\u{001d}', '\u{001e}']) { return Err(InlineSpriteBindingError::InvalidAlt { index }.to_string()); }
                binding.alt = draft.to_owned();
            }
        }
        next.validate_inline_sprite_bindings().map_err(|error| error.to_string())?;
        Ok(next)
    }
}

fn editable(state: &EditorState, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && !state.locked_entities.contains(&entity.to_bits())
}

pub(crate) fn source_read_only(state: &EditorState, text: &UiText) -> bool {
    (state.is_playing || state.is_paused) && (text.inline_sprites_enabled || !text.inline_sprite_bindings.is_empty())
}

fn can_insert(text: &UiText) -> bool {
    text.inline_sprites_enabled && text.inline_sprite_bindings.len() < MAX_INLINE_SPRITE_BINDINGS
}

fn active_picker(state: &EditorState) -> Option<&Picker> {
    if state.open_menu != OpenMenu::CanvasPicker { return None; }
    let picker = state.inline_sprite_inspector.picker.as_ref()?;
    let anchor = state.canvas_picker.as_deref()?;
    let matches = match &picker.row {
        None => anchor == INSERT,
        Some(row) => anchor.strip_prefix(REBIND).and_then(|index| index.parse::<usize>().ok()) == Some(row.index),
    };
    (matches && state.inspected_entity() == Some(picker.owner) && editable(state, picker.owner)).then_some(picker)
}

impl Picker {
    fn accepts(&self, text: &UiText) -> bool {
        self.row.as_ref().map_or_else(|| can_insert(text), |row| row.matches(text))
    }
}

pub(crate) fn keep_picker(state: &EditorState, name: &str) -> bool {
    active_picker(state).is_some() && (name.starts_with(PICK) || matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious"))
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<MenuEntry>> {
    if anchor != INSERT && !anchor.starts_with(REBIND) { return None; }
    let Some(picker) = active_picker(state).filter(|picker| app.world.get::<UiText>(picker.owner).is_some_and(|text| picker.accepts(text))) else { return Some(Vec::new()); };
    let generation = state.inline_sprite_inspector.picker_generation;
    let page = state.canvas_picker_page.min(picker.choices.len().saturating_sub(1) / PAGE_SIZE);
    let mut entries: Vec<_> = picker.choices.iter().enumerate().skip(page * PAGE_SIZE).take(PAGE_SIZE).map(|(index, choice)| {
        item(format!("{PICK}{generation}_{index}"), None, form::picker_label(&choice.name), "")
    }).collect();
    if entries.is_empty() { entries.push(item_ex("InlineSpriteNoChoices", None, "No imported Sprite slices", "", false, false)); }
    if (page + 1) * PAGE_SIZE < picker.choices.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    Some(entries)
}

fn open_picker(state: &mut EditorState, owner: Entity, name: &str, row: Option<RowTarget>) {
    state.inline_sprite_inspector.picker = Some(Picker { owner, row, choices: assets::entries(state) });
    state.inline_sprite_inspector.picker_generation = state.inline_sprite_inspector.picker_generation.wrapping_add(1);
    state.canvas_picker = Some(name.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
}

fn choose(state: &mut EditorState, app: &mut App, selection: &str) {
    let Some(picker) = active_picker(state) else { return };
    if crate::inspector_2d_actions::object_locked(state, &app.world, picker.owner) { state.close_menus(); return; }
    let Some((generation, index)) = selection.split_once('_') else { return };
    if generation.parse::<u64>().ok() != Some(state.inline_sprite_inspector.picker_generation) { return; }
    let Some(choice) = index.parse::<usize>().ok().and_then(|index| picker.choices.get(index)) else { return };
    let owner = picker.owner;
    let choice = choice.reference.clone();
    let picker = state.inline_sprite_inspector.picker.take().unwrap();
    state.close_menus();
    let Some(before) = app.world.get::<UiText>(owner).filter(|text| picker.accepts(text)) else { return };
    let reference = match assets::resolve_choice(state, &choice) {
        Ok(reference) => reference,
        Err(error) => { notice(state, owner, error); return; }
    };
    let mut next = before.clone();
    let label = if let Some(row) = picker.row {
        next.inline_sprite_bindings[row.index].sprite = reference;
        "Rebind Inline Sprite"
    } else {
        insert(&mut next, reference);
        "Insert Inline Sprite"
    };
    commit(state, app, owner, label, next);
}

fn insert(text: &mut UiText, sprite: InlineSpriteRef) {
    let source = text.text.to_ascii_lowercase();
    let (key, marker) = (1..).map(|i| (format!("sprite_{i}"), format!("<sprite=sprite_{i}>")))
        .find(|(key, marker)| !source.contains(marker) && !text.inline_sprite_bindings.iter().any(|binding| binding.key == *key)).unwrap();
    // Complete a trailing escape so the new '<' still opens a marker.
    if text.text.bytes().rev().take_while(|&byte| byte == b'\\').count() % 2 != 0 { text.text.push('\\'); }
    text.text.push_str(&marker);
    text.inline_sprite_bindings.push(InlineSpriteBinding { key, sprite, ..Default::default() });
}

fn notice(state: &mut EditorState, entity: Entity, message: String) {
    state.inline_sprite_inspector.notice = Some((entity, message));
}

fn commit(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, next: UiText) {
    if crate::inspector_2d_actions::object_locked(state, &app.world, entity) || app.world.get::<UiText>(entity) == Some(&next) { return; }
    if let Err(error) = next.validate_inline_sprite_bindings() { notice(state, entity, error.to_string()); return; }
    edit_components(state, app, entity, label, [CanvasComponentEdit::Text(Some(next))]);
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(selection) = name.strip_prefix(PICK) { choose(state, app, selection); return true; }
    let field = name.strip_prefix("CanvasEdit_").and_then(Field::parse);
    let row_action = [LOCATE, REBIND, CLEAR].into_iter().find_map(|action| Some((action, name.strip_prefix(action)?.parse::<usize>().ok()?)));
    if !matches!(name, TOGGLE | INSERT) && field.is_none() && row_action.is_none() { return false; }
    let Some(owner) = state.inspected_entity().filter(|&entity| editable(state, entity)) else { return true };
    if !row_action.is_some_and(|(action, _)| action == LOCATE) && crate::inspector_2d_actions::object_locked(state, &app.world, owner) { return true; }
    let Some(before) = app.world.get::<UiText>(owner) else { return true };
    state.inline_sprite_inspector.notice = None;
    if let Some((field, index)) = field {
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == name.strip_prefix("CanvasEdit_") { return true; }
        let Some(binding) = before.inline_sprite_bindings.get(index) else { return true };
        state.inline_sprite_inspector.draft = Some(DraftTarget { owner, row: RowTarget::new(index, binding), field });
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = FocusPanel::Inspector;
        state.numeric_field = name.strip_prefix("CanvasEdit_").map(str::to_owned);
        state.numeric_draft = field.value(binding);
        state.canvas_replace_draft = field != Field::Alt;
    } else if let Some((action, index)) = row_action {
        let Some(binding) = before.inline_sprite_bindings.get(index) else { return true };
        match action {
            REBIND => open_picker(state, owner, name, Some(RowTarget::new(index, binding))),
            LOCATE if binding.sprite != InlineSpriteRef::default() => {
                if let Err(error) = assets::locate(state, &binding.sprite) { notice(state, owner, error); }
            }
            CLEAR => {
                let mut next = before.clone();
                next.inline_sprite_bindings[index].sprite = InlineSpriteRef::default();
                commit(state, app, owner, "Clear Inline Sprite", next);
            }
            _ => {}
        }
    } else if name == TOGGLE {
        let mut next = before.clone();
        next.inline_sprites_enabled = !next.inline_sprites_enabled;
        commit(state, app, owner, "Toggle Inline Sprites", next);
    } else if can_insert(before) {
        open_picker(state, owner, name, None);
    }
    true
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    let Some((field, index)) = Field::parse(id) else { return false };
    let Some(draft) = state.inline_sprite_inspector.draft.take().filter(|draft| draft.field == field && draft.row.index == index
        && state.inspected_entity() == Some(draft.owner) && editable(state, draft.owner) && !crate::inspector_2d_actions::object_locked(state, &app.world, draft.owner)) else { return true };
    let Some(before) = app.world.get::<UiText>(draft.owner).filter(|text| draft.row.matches(text)) else { return true };
    match field.edit(before, index, &state.numeric_draft) {
        Ok(next) => commit(state, app, draft.owner, "Edit Inline Sprite Binding", next),
        Err(error) => notice(state, draft.owner, error),
    }
    true
}
