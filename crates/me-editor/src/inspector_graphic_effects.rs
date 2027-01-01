//! Canvas graphic effect authoring and isolated preview values.

mod input;
mod ui;
pub(crate) mod guide;
pub(crate) use input::{Text as InspectorDraftText, cancel, color, color_command, dragging, finish_text, insert_text, key, mixed_channels, pointer_button, pointer_move, stage_color};
pub(crate) use ui::{build, build_shared, hex, is_control, picker_channel, picker_footer, tab_control};

use crate::{canvas_ops::canvas_ancestor, inspector_actions::{multi_components::{self as components, Value}, transforms::MIXED}, menu_engine::{MenuEntry, item_ex}, state::{CompKind, EditorState, FocusPanel, OpenMenu}};
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{CanvasComponentEdit as Edit, UiImage, UiOutline, UiShadow, UiText};
use me_ui::icons::lucide as ic;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind { Shadow, Outline }

impl Kind {
    pub(crate) const ALL: [Self; 2] = [Self::Shadow, Self::Outline];

    pub(crate) const fn title(self) -> &'static str { match self { Self::Shadow => "Shadow", Self::Outline => "Outline" } }
    pub(crate) const fn fold(self) -> &'static str { match self { Self::Shadow => "Fold_UiShadow", Self::Outline => "Fold_UiOutline" } }
    pub(crate) const fn menu(self) -> &'static str { match self { Self::Shadow => "CompMenu_UiShadow", Self::Outline => "CompMenu_UiOutline" } }
    pub(crate) const fn color(self) -> &'static str { match self { Self::Shadow => "OpenColor_UiShadow", Self::Outline => "OpenColor_UiOutline" } }
    pub(crate) const fn enabled(self) -> &'static str { match self { Self::Shadow => "UiShadowEnabled", Self::Outline => "UiOutlineEnabled" } }
    pub(crate) const fn component(self) -> &'static str { match self { Self::Shadow => "ui_shadow", Self::Outline => "ui_outline" } }
    pub(crate) const fn add(self) -> &'static str { match self { Self::Shadow => "Add2D_Shadow", Self::Outline => "Add2D_Outline" } }
    pub(crate) fn default_value(self) -> Effect { match self { Self::Shadow => Effect::Shadow(UiShadow::default()), Self::Outline => Effect::Outline(UiOutline::default()) } }

    pub(crate) fn read(self, world: &World, entity: Entity) -> Option<Effect> {
        match self { Self::Shadow => world.get::<UiShadow>(entity).copied().map(Effect::Shadow), Self::Outline => world.get::<UiOutline>(entity).copied().map(Effect::Outline) }
    }

    pub(crate) fn edit(self, value: Option<Effect>) -> Edit {
        match (self, value) {
            (Self::Shadow, Some(Effect::Shadow(value))) => Edit::Shadow(Some(value)),
            (Self::Outline, Some(Effect::Outline(value))) => Edit::Outline(Some(value)),
            (Self::Shadow, _) => Edit::Shadow(None),
            (Self::Outline, _) => Edit::Outline(None),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Effect { Shadow(UiShadow), Outline(UiOutline) }

impl Effect {
    pub(crate) fn kind(self) -> Kind { match self { Self::Shadow(_) => Kind::Shadow, Self::Outline(_) => Kind::Outline } }
    fn enabled(self) -> bool { match self { Self::Shadow(value) => value.enabled, Self::Outline(value) => value.enabled } }
    fn color(self) -> [f32; 4] { match self { Self::Shadow(value) => value.color, Self::Outline(value) => value.color } }
    fn geometry(self) -> [f32; 3] { match self { Self::Shadow(value) => [value.offset[0], value.offset[1], value.softness], Self::Outline(value) => [value.width, 0.0, 0.0] } }

    fn valid(self) -> bool { match self { Self::Shadow(value) => value.is_valid(), Self::Outline(value) => value.is_valid() } }

    fn with_color(self, color: [f32; 4]) -> Self {
        match self { Self::Shadow(value) => Self::Shadow(UiShadow { color, ..value }), Self::Outline(value) => Self::Outline(UiOutline { color, ..value }) }
    }

    fn with_enabled(self, enabled: bool) -> Self {
        match self { Self::Shadow(value) => Self::Shadow(UiShadow { enabled, ..value }), Self::Outline(value) => Self::Outline(UiOutline { enabled, ..value }) }
    }

    pub(crate) fn put(self, world: &mut World, entity: Entity) {
        match self {
            Self::Shadow(value) => { if let Some(mut live) = world.get_mut::<UiShadow>(entity) { *live = value; } }
            Self::Outline(value) => { if let Some(mut live) = world.get_mut::<UiOutline>(entity) { *live = value; } }
        }
    }
}

fn zero_normalized(value: f32) -> f32 { if value == 0.0 { 0.0 } else { value } }
fn channel_valid(value: f32) -> bool { (0.0..=1.0).contains(&value) }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Field { X, Y, Softness, Width }

impl Field {
    const ALL: [Self; 4] = [Self::X, Self::Y, Self::Softness, Self::Width];
    fn fields(kind: Kind) -> &'static [Self] { match kind { Kind::Shadow => &Self::ALL[..3], Kind::Outline => &Self::ALL[3..] } }
    fn kind(self) -> Kind { match self { Self::X | Self::Y | Self::Softness => Kind::Shadow, Self::Width => Kind::Outline } }
    fn id(self) -> &'static str { match self { Self::X => "CgeOffsetX", Self::Y => "CgeOffsetY", Self::Softness => "CgeSoftness", Self::Width => "CgeWidth" } }
    fn title(self) -> &'static str { match self { Self::X => "Offset X", Self::Y => "Offset Y", Self::Softness => "Softness", Self::Width => "Width" } }
    fn range(self) -> (f32, f32) { match self { Self::X | Self::Y => (-32.0, 32.0), Self::Softness | Self::Width => (0.0, 16.0) } }
    fn error(self) -> &'static str {
        match self {
            Self::X => "Enter a finite Offset X from −32 to 32.",
            Self::Y => "Enter a finite Offset Y from −32 to 32.",
            Self::Softness => "Enter a finite Softness from 0 to 16.",
            Self::Width => "Enter a finite Width from 0 to 16.",
        }
    }
    fn valid(self, value: f32) -> bool { let (lo, hi) = self.range(); (lo..=hi).contains(&value) }
    fn get(self, value: Effect) -> f32 {
        let g = value.geometry();
        match self { Self::X | Self::Width => g[0], Self::Y => g[1], Self::Softness => g[2] }
    }
    fn put(self, value: Effect, number: f32) -> Effect {
        match (value, self) {
            (Effect::Shadow(mut value), Self::Softness) => { value.softness = zero_normalized(number); Effect::Shadow(value) }
            (Effect::Shadow(mut value), _) => { value.offset[usize::from(self == Self::Y)] = zero_normalized(number); Effect::Shadow(value) }
            (Effect::Outline(mut value), _) => { value.width = zero_normalized(number); Effect::Outline(value) }
        }
    }
}

#[derive(Default)]
pub(crate) struct Editor {
    pub(crate) collapsed: [bool; 2],
    draft: Option<input::Draft>,
}

pub(crate) fn host_reason(world: &World, entity: Option<Entity>) -> Option<&'static str> {
    let Some(entity) = entity else { return Some("Requires a Canvas Image or Text"); };
    let image = world.get::<UiImage>(entity).is_some();
    let text = world.get::<UiText>(entity).is_some();
    if image && text { return Some("Choose one graphic on this node"); }
    if (!image && !text) || canvas_ancestor(world, entity).is_none() { return Some("Requires a Canvas Image or Text"); }
    None
}

fn editable(state: &EditorState, owner: Entity) -> bool { !state.is_playing && !state.is_paused && !state.locked_entities.contains(&owner.to_bits()) }

fn add_reason(kind: Kind, world: &World, entity: Option<Entity>) -> Option<&'static str> {
    if entity.is_some_and(|entity| kind.read(world, entity).is_some()) { return Some("Already added"); }
    host_reason(world, entity)
}

pub(crate) fn entries(state: &EditorState, app: &App, entity: Option<Entity>) -> impl Iterator<Item = MenuEntry> {
    Kind::ALL.into_iter().map(move |kind| {
        let reason = add_reason(kind, &app.world, entity).or_else(|| (state.is_playing || state.is_paused).then_some("Read-only while playing"));
        item_ex(kind.add(), Some(ic::IMAGE), kind.title(), reason.unwrap_or_default(), reason.is_none() && entity.is_some_and(|entity| editable(state, entity)), false)
    })
}

struct Target { entity: Entity, before: Effect, value: Effect }

fn capture(state: &EditorState, app: &App, kind: Kind) -> Option<Vec<Target>> {
    let entities = state.inspected_entities();
    if entities.is_empty() { return None; }
    entities.iter().map(|&entity| {
        if !editable(state, entity) { return None; }
        let before = kind.read(&app.world, entity)?;
        Some(Target { entity, before, value: before })
    }).collect()
}

fn commit(state: &mut EditorState, app: &mut App, kind: Kind, targets: &[Target]) {
    let values = targets.iter().map(|t| (t.entity, Value::GraphicEffect(t.value))).collect();
    components::commit_values(state, app, CompKind::GraphicEffect(kind), values, "Edit");
}

pub(crate) fn color_changed(state: &EditorState) -> bool {
    state.graphic_effects.draft.as_ref().is_some_and(|draft| matches!(draft.mode, input::Mode::Color { .. })
        && (draft.invalid() || draft.targets.iter().any(|t| t.value != t.before)))
}

pub(crate) fn context(id: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    let Some(CompKind::GraphicEffect(_)) = state.context_comp else { return false; };
    components::context(id, state, app, entity)
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if color_command(id, state, app) { return true; }
    let Some(kind) = Kind::ALL.into_iter().find(|kind| [kind.enabled(), kind.fold(), kind.color()].contains(&id)) else {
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
    if id == kind.color() {
        input::open_color(state, app, kind);
    } else if let Some(mut targets) = capture(state, app, kind) {
        let enabled = !targets.iter().all(|t| t.before.enabled());
        for t in &mut targets { t.value = t.before.with_enabled(enabled); }
        commit(state, app, kind, &targets);
    }
    true
}

fn effective(state: &EditorState, world: &World, owner: Entity, kind: Kind) -> Option<Effect> {
    state.graphic_effects.draft.as_ref().filter(|d| d.kind == kind && d.current(state, world))
        .and_then(|d| d.targets.iter().find(|t| t.entity == owner).map(|t| t.value)).or_else(|| kind.read(world, owner))
}

pub(crate) struct PreviewRestore(Vec<(Entity, Effect)>);

impl PreviewRestore {
    pub(crate) fn restore(self, world: &mut World) {
        for (entity, before) in self.0 { before.put(world, entity); }
    }
}

pub(crate) fn apply_preview(state: &EditorState, world: &mut World) -> Option<PreviewRestore> {
    let draft = state.graphic_effects.draft.as_ref().filter(|d| d.current(state, world))?;
    let mut restore = Vec::new();
    for t in draft.targets.iter().filter(|t| t.before != t.value) {
        restore.push((t.entity, t.before));
        t.value.put(world, t.entity);
    }
    (!restore.is_empty()).then_some(PreviewRestore(restore))
}

#[cfg(test)]
mod tests;
