//! Canvas graphic effect authoring and isolated preview values.

mod input;
mod ui;
pub(crate) mod guide;
pub(crate) use input::{Text as InspectorDraftText, cancel, color, color_command, dragging, finish_text, insert_text, key, pointer_button, pointer_move, stage_color};
pub(crate) use ui::{build, hex, is_control, picker_channel, picker_footer, tab_control};

use crate::{canvas_ops::{canvas_ancestor, edit_components}, menu_engine::{MenuEntry, item_ex}, state::{CompKind, EditorState, FocusPanel, OpenMenu}};
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{CanvasComponentEdit as Edit, UiImage, UiOutline, UiShadow, UiText};
use me_ui::icons::lucide as ic;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind { Shadow, Outline }

impl Kind {
    const ALL: [Self; 2] = [Self::Shadow, Self::Outline];

    pub(crate) const fn title(self) -> &'static str { match self { Self::Shadow => "Shadow", Self::Outline => "Outline" } }
    pub(crate) const fn fold(self) -> &'static str { match self { Self::Shadow => "Fold_UiShadow", Self::Outline => "Fold_UiOutline" } }
    pub(crate) const fn menu(self) -> &'static str { match self { Self::Shadow => "CompMenu_UiShadow", Self::Outline => "CompMenu_UiOutline" } }
    pub(crate) const fn color(self) -> &'static str { match self { Self::Shadow => "OpenColor_UiShadow", Self::Outline => "OpenColor_UiOutline" } }
    pub(crate) const fn enabled(self) -> &'static str { match self { Self::Shadow => "UiShadowEnabled", Self::Outline => "UiOutlineEnabled" } }
    pub(crate) const fn component(self) -> &'static str { match self { Self::Shadow => "ui_shadow", Self::Outline => "ui_outline" } }
    const fn add(self) -> &'static str { match self { Self::Shadow => "Add2D_Shadow", Self::Outline => "Add2D_Outline" } }
    fn default_value(self) -> Effect { match self { Self::Shadow => Effect::Shadow(UiShadow::default()), Self::Outline => Effect::Outline(UiOutline::default()) } }

    fn read(self, world: &World, entity: Entity) -> Option<Effect> {
        match self { Self::Shadow => world.get::<UiShadow>(entity).copied().map(Effect::Shadow), Self::Outline => world.get::<UiOutline>(entity).copied().map(Effect::Outline) }
    }

    fn edit(self, value: Option<Effect>) -> Edit {
        match (self, value) {
            (Self::Shadow, Some(Effect::Shadow(value))) => Edit::Shadow(Some(value)),
            (Self::Outline, Some(Effect::Outline(value))) => Edit::Outline(Some(value)),
            (Self::Shadow, _) => Edit::Shadow(None),
            (Self::Outline, _) => Edit::Outline(None),
        }
    }
}

#[derive(Clone, Copy)]
enum Effect { Shadow(UiShadow), Outline(UiOutline) }

impl Effect {
    fn kind(self) -> Kind { match self { Self::Shadow(_) => Kind::Shadow, Self::Outline(_) => Kind::Outline } }
    fn enabled(self) -> bool { match self { Self::Shadow(value) => value.enabled, Self::Outline(value) => value.enabled } }
    fn color(self) -> [f32; 4] { match self { Self::Shadow(value) => value.color, Self::Outline(value) => value.color } }
    fn geometry(self) -> [f32; 2] { match self { Self::Shadow(value) => value.offset, Self::Outline(value) => [value.width, 0.0] } }

    fn same(self, other: Self) -> bool {
        match (self, other) {
            (Self::Shadow(a), Self::Shadow(b)) => a == b,
            (Self::Outline(a), Self::Outline(b)) => a == b,
            _ => false,
        }
    }

    fn valid(self) -> bool { match self { Self::Shadow(value) => value.is_valid(), Self::Outline(value) => value.is_valid() } }

    fn with_color(self, color: [f32; 4]) -> Self {
        match self { Self::Shadow(value) => Self::Shadow(UiShadow { color, ..value }), Self::Outline(value) => Self::Outline(UiOutline { color, ..value }) }
    }

    fn with_enabled(self, enabled: bool) -> Self {
        match self { Self::Shadow(value) => Self::Shadow(UiShadow { enabled, ..value }), Self::Outline(value) => Self::Outline(UiOutline { enabled, ..value }) }
    }

    fn put(self, world: &mut World, entity: Entity) {
        match self {
            Self::Shadow(value) => { if let Some(mut live) = world.get_mut::<UiShadow>(entity) { *live = value; } }
            Self::Outline(value) => { if let Some(mut live) = world.get_mut::<UiOutline>(entity) { *live = value; } }
        }
    }
}

fn zero_normalized(value: f32) -> f32 { if value == 0.0 { 0.0 } else { value } }
fn channel_valid(value: f32) -> bool { (0.0..=1.0).contains(&value) }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Field { X, Y, Width }

impl Field {
    const ALL: [Self; 3] = [Self::X, Self::Y, Self::Width];
    fn fields(kind: Kind) -> &'static [Self] { match kind { Kind::Shadow => &Self::ALL[..2], Kind::Outline => &Self::ALL[2..] } }
    fn kind(self) -> Kind { match self { Self::X | Self::Y => Kind::Shadow, Self::Width => Kind::Outline } }
    fn id(self) -> &'static str { match self { Self::X => "CgeOffsetX", Self::Y => "CgeOffsetY", Self::Width => "CgeWidth" } }
    fn title(self) -> &'static str { match self { Self::X => "Offset X", Self::Y => "Offset Y", Self::Width => "Width" } }
    fn range(self) -> (f32, f32) { match self { Self::X | Self::Y => (-32.0, 32.0), Self::Width => (0.0, 16.0) } }
    fn error(self) -> &'static str {
        match self {
            Self::X => "Enter a finite Offset X from −32 to 32.",
            Self::Y => "Enter a finite Offset Y from −32 to 32.",
            Self::Width => "Enter a finite Width from 0 to 16.",
        }
    }
    fn valid(self, value: f32) -> bool { let (lo, hi) = self.range(); (lo..=hi).contains(&value) }
    fn get(self, value: Effect) -> f32 { value.geometry()[usize::from(self == Self::Y)] }
    fn put(self, value: Effect, number: f32) -> Effect {
        match value {
            Effect::Shadow(mut value) => { value.offset[usize::from(self == Self::Y)] = zero_normalized(number); Effect::Shadow(value) }
            Effect::Outline(mut value) => { value.width = zero_normalized(number); Effect::Outline(value) }
        }
    }
}

#[derive(Default)]
pub(crate) struct Editor {
    pub(crate) collapsed: [bool; 2],
    draft: Option<input::Draft>,
}

fn host_reason(world: &World, entity: Option<Entity>) -> Option<&'static str> {
    let Some(entity) = entity else { return Some("Requires a Canvas Image or Text"); };
    let image = world.get::<UiImage>(entity).is_some();
    let text = world.get::<UiText>(entity).is_some();
    if image && text { return Some("Choose one graphic on this node"); }
    if (!image && !text) || canvas_ancestor(world, entity).is_none() { return Some("Requires a Canvas Image or Text"); }
    None
}

fn editable(state: &EditorState, owner: Entity) -> bool { !state.is_playing && !state.locked_entities.contains(&owner.to_bits()) }

fn add_reason(kind: Kind, world: &World, entity: Option<Entity>) -> Option<&'static str> {
    if entity.is_some_and(|entity| kind.read(world, entity).is_some()) { return Some("Already added"); }
    host_reason(world, entity)
}

pub(crate) fn entries(state: &EditorState, app: &App, entity: Option<Entity>) -> impl Iterator<Item = MenuEntry> {
    Kind::ALL.into_iter().map(move |kind| {
        let reason = add_reason(kind, &app.world, entity).or_else(|| state.is_playing.then_some("Read-only while playing"));
        item_ex(kind.add(), Some(ic::IMAGE), kind.title(), reason.unwrap_or_default(), reason.is_none() && entity.is_some_and(|entity| editable(state, entity)), false)
    })
}

fn commit(state: &mut EditorState, app: &mut App, entity: Entity, kind: Kind, value: Option<Effect>, label: &str) {
    if !editable(state, entity) { return; }
    match (kind.read(&app.world, entity), value) {
        (None, None) => return,
        (Some(before), Some(after)) if before.same(after) => return,
        _ => {}
    }
    edit_components(state, app, entity, label, [kind.edit(value)]);
}

pub(crate) fn color_changed(state: &EditorState) -> bool {
    state.graphic_effects.draft.as_ref().is_some_and(|draft| matches!(draft.mode, input::Mode::Color { .. })
        && (draft.invalid() || !draft.value.same(draft.before)))
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if color_command(id, state, app) { return true; }
    let Some(kind) = Kind::ALL.into_iter().find(|kind| [kind.add(), kind.enabled(), kind.fold(), kind.color()].contains(&id)) else {
        if let Some(field) = Field::ALL.into_iter().find(|field| field.id() == id) {
            input::begin_number(state, app, field, None);
            return true;
        }
        return false;
    };
    if id == kind.fold() {
        cancel(state);
        state.graphic_effects.collapsed[kind as usize] ^= true;
        state.canvas_controls.focus = Some(id.into());
        return true;
    }
    if id == kind.add() {
        let owner = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
        if let Some(owner) = owner && add_reason(kind, &app.world, Some(owner)).is_none() {
            commit(state, app, owner, kind, Some(kind.default_value()), "Add Canvas Graphic Effect");
        }
    } else if id == kind.color() {
        input::open_color(state, app, kind);
    } else if let Some(owner) = state.inspected_entity() && let Some(value) = kind.read(&app.world, owner) {
        commit(state, app, owner, kind, Some(value.with_enabled(!value.enabled())), "Toggle Canvas Graphic Effect");
    }
    true
}

pub(crate) fn context(id: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    let Some(CompKind::GraphicEffect(kind)) = state.context_comp else { return false; };
    let value = match id {
        "CompCtx_Reset" => Some(kind.default_value()),
        "CompCtx_Remove" => None,
        "CompCtx_Copy" | "CompCtx_Paste" => return true,
        _ => return false,
    };
    cancel(state);
    if kind.read(&app.world, entity).is_some() { commit(state, app, entity, kind, value, if value.is_some() { "Reset Canvas Graphic Effect" } else { "Remove Canvas Graphic Effect" }); }
    true
}

fn effective(state: &EditorState, world: &World, owner: Entity, kind: Kind) -> Option<Effect> {
    state.graphic_effects.draft.as_ref().filter(|draft| draft.entity == owner && draft.before.kind() == kind && draft.current(state, world))
        .map(|draft| draft.value).or_else(|| kind.read(world, owner))
}

pub(crate) struct PreviewRestore { owner: Entity, before: Effect }

impl PreviewRestore {
    pub(crate) fn restore(self, world: &mut World) { self.before.put(world, self.owner); }
}

pub(crate) fn apply_preview(state: &EditorState, world: &mut World) -> Option<PreviewRestore> {
    let draft = state.graphic_effects.draft.as_ref().filter(|draft| draft.current(state, world) && !draft.value.same(draft.before))?;
    draft.value.put(world, draft.entity);
    Some(PreviewRestore { owner: draft.entity, before: draft.before })
}

#[cfg(test)]
mod tests;
