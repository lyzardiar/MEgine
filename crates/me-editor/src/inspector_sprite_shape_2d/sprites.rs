use super::actions;
use crate::{inspector_inline_sprite_assets as assets, menu_engine::{MenuEntry, item}, state::{EditorState, OpenMenu}};
use me_app::App;
use me_asset::{ImporterKind, SpriteImportSettings, SpriteKey, SpriteMode};
use me_ecs::{Entity, Resource, World};
use me_render::{SceneRenderer, SpriteShape2D, sprite_assets::{SpriteReference, SpriteSampling}};
use me_scene::InlineSpriteRef;
use std::{collections::HashMap, path::Path};
use winit::keyboard::KeyCode;

pub(crate) const SEARCH: &str = "ShapeSpritePickerSearch";
pub(crate) const DROP_IDS: [&str; 2] = ["DropSpriteToShapeFill", "DropSpriteToShapeEdge"];
const PAGE: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot { Fill, Edge }

pub(super) struct Ids {
    pub section: &'static str, pub tools: &'static str, pub drop: &'static str, pub enabled: &'static str,
    pub pick: &'static str, pub color: &'static str, pub locate: &'static str, pub clear: &'static str, pub rebind: &'static str,
    pub broken: &'static str, pub empty: &'static str,
}

impl Slot {
    const ALL: [Self; 2] = [Self::Fill, Self::Edge];

    pub(super) fn ids(self) -> Ids {
        match self {
            Self::Fill => Ids { section: "ShapeFillSection", tools: "ShapeFillTools", drop: DROP_IDS[0], enabled: "Chk_ShapeFillEnabled",
                pick: "ShapeFillSpritePickBtn", color: "OpenColor_ShapeFill", locate: "ShapeFillLocateBtn", clear: "ShapeFillClearBtn",
                rebind: "ShapeFillRebindBtn", broken: "ShapeBrokenSpriteCard::Fill", empty: "None (Solid Color)" },
            Self::Edge => Ids { section: "ShapeEdgeSection", tools: "ShapeEdgeTools", drop: DROP_IDS[1], enabled: "Chk_ShapeEdgeEnabled",
                pick: "ShapeEdgeSpritePickBtn", color: "OpenColor_ShapeEdge", locate: "ShapeEdgeLocateBtn", clear: "ShapeEdgeClearBtn",
                rebind: "ShapeEdgeRebindBtn", broken: "ShapeBrokenSpriteCard::Edge", empty: "None (No Edge Strip)" },
        }
    }

    pub(super) fn get(self, shape: &SpriteShape2D) -> InlineSpriteRef {
        let (guid, path, slice_id) = match self {
            Self::Fill => (shape.fill_sprite_guid, &shape.fill_sprite_path, shape.fill_sprite_slice_id),
            Self::Edge => (shape.edge_sprite_guid, &shape.edge_sprite_path, shape.edge_sprite_slice_id),
        };
        InlineSpriteRef { guid, path: path.clone(), slice_id }
    }

    fn set(self, shape: &mut SpriteShape2D, reference: InlineSpriteRef) {
        match self {
            Self::Fill => (shape.fill_sprite_guid, shape.fill_sprite_path, shape.fill_sprite_slice_id) = (reference.guid, reference.path, reference.slice_id),
            Self::Edge => (shape.edge_sprite_guid, shape.edge_sprite_path, shape.edge_sprite_slice_id) = (reference.guid, reference.path, reference.slice_id),
        }
    }

    pub(crate) fn for_picker(id: &str) -> Option<Self> { Self::ALL.into_iter().find(|slot| slot.ids().pick == id) }

    pub(super) fn owns(id: &str) -> bool {
        id == SEARCH || Self::ALL.into_iter().any(|slot| { let ids = slot.ids(); [ids.locate, ids.clear, ids.rebind].contains(&id) })
    }
}

#[derive(Resource, Default)]
struct Samples(HashMap<SpriteReference, Result<&'static str, String>>);

pub(crate) fn sync(world: &mut World, renderer: &SceneRenderer) {
    let mut query = world.query::<&SpriteShape2D>();
    let samples = query.iter(world).flat_map(SpriteShape2D::sprite_references).map(|(_, reference)| {
        let result = if let Some(error) = renderer.sprite_shape_asset_error(&reference) { Err(error.to_owned()) }
            else { Ok(match renderer.sprite_shape_asset_sampling(&reference) {
                Some(SpriteSampling::Atlas(_)) => "Atlas",
                Some(SpriteSampling::SourceFallback { .. }) => "SourceFallback",
                _ => "",
            }) };
        (reference, result)
    }).collect();
    world.insert_resource(Samples(samples));
}

pub(super) struct Feedback { pub label: String, pub badge: &'static str, pub error: Option<String> }

pub(super) fn feedback(app: &App, state: &EditorState, slot: Slot, reference: &InlineSpriteRef) -> Feedback {
    if *reference == InlineSpriteRef::default() { return Feedback { label: slot.ids().empty.into(), badge: "", error: None }; }
    let rendered = app.world.get_resource::<Samples>().and_then(|samples| samples.0.get(&reference.into()));
    let live;
    let result = if let Some(rendered) = rendered { rendered } else {
        live = assets::resolve_choice(state, reference).map(|_| "");
        &live
    };
    let filename = Path::new(&reference.path).file_name().and_then(|v| v.to_str()).filter(|v| !v.is_empty()).unwrap_or("Sprite");
    match result {
        Err(error) => {
            let label = if reference.slice_id != 0 && error.to_ascii_lowercase().contains("slice") {
                format!("✕ Missing Slice #{}", reference.slice_id)
            } else { format!("✕ Missing ({filename})") };
            Feedback { label, badge: "", error: Some(format!("{error}\n{filename} #{}", reference.slice_id)) }
        }
        Ok(status) => {
            let label = if reference.slice_id == 0 { filename.to_owned() } else {
                let name = state.project_sprite_sources.values().find(|source| Some(source.guid) == reference.guid)
                    .and_then(|source| source.slices.iter().find(|slice| slice.id == reference.slice_id)).map_or("", |slice| slice.name.as_str());
                format!("{filename} / {name} #{}", reference.slice_id)
            };
            Feedback { label, badge: status, error: None }
        }
    }
}

pub(crate) fn badge(app: &App, state: &EditorState, owner: Entity) -> Option<(&'static str, [u32; 3])> {
    let shape = app.world.get::<SpriteShape2D>(owner)?;
    let invalid = actions::diagnose(app, owner, shape).is_err() || Slot::ALL.into_iter().any(|slot| feedback(app, state, slot, &slot.get(shape)).error.is_some());
    Some(if invalid { ("!Shape", [0x3E1B20FF, 0xF04D58FF, 0xF04D58FF]) } else { ("Shape", [0x19332FFF, 0x4FC1A6FF, 0x4FC1A6FF]) })
}

pub(super) fn page(state: &EditorState, entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let page = state.canvas_picker_page.min(entries.len().saturating_sub(1) / PAGE);
    let next = entries.len() > (page + 1) * PAGE;
    let mut page_items: Vec<_> = entries.into_iter().skip(page * PAGE).take(PAGE).collect();
    if page > 0 { page_items.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if next { page_items.push(item("CanvasPickerNext", None, "Next", "")); }
    page_items
}

pub(super) fn entries(state: &EditorState, slot: Slot) -> Vec<MenuEntry> {
    let ui = &state.canvas_controls.sprite_shape;
    let query = ui.query.trim().to_lowercase();
    let search = if query.is_empty() { "Search Sprites…".into() } else { ui.query.clone() };
    let items = ui.choices.iter().enumerate().filter(|(_, choice)| choice.name.to_lowercase().contains(&query))
        .map(|(index, choice)| item(format!("ShapePick_{index}"), None, &choice.name, "")).collect();
    let mut entries = vec![item(SEARCH, Some(me_ui::icons::lucide::SEARCH), search, ""), item("ShapePick_none", None, slot.ids().empty, "")];
    entries.extend(page(state, items));
    entries
}

fn picker_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().and_then(Slot::for_picker).is_some()
}

pub(crate) fn picker_text(state: &mut EditorState, text: &str) -> bool {
    if !picker_open(state) { return false; }
    state.canvas_controls.sprite_shape.query.extend(text.chars().filter(|ch| !ch.is_control()));
    state.canvas_picker_page = 0;
    true
}

pub(crate) fn picker_key(state: &mut EditorState, code: Option<KeyCode>, input: Option<&str>, ctrl: bool, alt: bool) -> bool {
    if !picker_open(state) { return false; }
    match code {
        Some(KeyCode::Tab | KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Enter) => return false,
        Some(KeyCode::Escape) => state.close_menus(),
        Some(KeyCode::Backspace) if !ctrl && !alt => { state.canvas_controls.sprite_shape.query.pop(); state.canvas_picker_page = 0; }
        Some(KeyCode::KeyA) if ctrl => { state.canvas_controls.sprite_shape.query.clear(); state.canvas_picker_page = 0; }
        _ if !ctrl && !alt => { if let Some(text) = input { picker_text(state, text); } }
        _ => return false,
    }
    true
}

fn bind(state: &mut EditorState, app: &mut App, owner: Entity, slot: Slot, reference: InlineSpriteRef) {
    let label = match (slot, reference == InlineSpriteRef::default()) {
        (Slot::Fill, true) => "Clear Sprite Shape Fill", (Slot::Edge, true) => "Clear Sprite Shape Edge",
        (Slot::Fill, false) => "Bind Sprite Shape Fill", (Slot::Edge, false) => "Bind Sprite Shape Edge",
    };
    actions::edit(state, app, owner, label, |shape| slot.set(shape, reference));
}

pub(super) fn pick(state: &mut EditorState, app: &mut App, owner: Entity, slot: Slot, key: &str) {
    if key == "none" { bind(state, app, owner, slot, InlineSpriteRef::default()); return; }
    let Some(choice) = key.parse::<usize>().ok().and_then(|i| state.canvas_controls.sprite_shape.choices.get(i)) else { return; };
    match assets::resolve_choice(state, &choice.reference) {
        Ok(reference) => bind(state, app, owner, slot, reference),
        Err(error) => state.status_message = error,
    }
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App, owner: Entity, shape: &SpriteShape2D) -> bool {
    if id == SEARCH { return true; }
    for slot in Slot::ALL {
        let ids = slot.ids();
        if id == ids.locate {
            if slot.get(shape) != InlineSpriteRef::default() && let Err(error) = assets::locate(state, &slot.get(shape)) { state.status_message = error; }
            return true;
        }
        if id == ids.clear { bind(state, app, owner, slot, InlineSpriteRef::default()); return true; }
        if id == ids.rebind { actions::open_picker(state, owner, ids.pick); return true; }
    }
    false
}

fn hit_slot(tree: &me_ui::UiTree, [x, y]: [f32; 2]) -> Option<Slot> {
    let hit = crate::controls_ctx::region_at(tree, x, y, &DROP_IDS)?;
    Slot::ALL.into_iter().find(|slot| slot.ids().drop == hit)
}

pub(crate) fn preserve(tree: &me_ui::UiTree) -> bool {
    DROP_IDS.iter().any(|id| crate::workspace::find_rect(tree, id).is_some())
}

fn drop_candidate(state: &EditorState, path: &Path, key: Option<SpriteKey>) -> bool {
    if !path.is_file() || !crate::canvas_ops::image_asset(path) { return false; }
    let meta = crate::canvas_preview::asset_meta(path);
    if let Some(key) = key { return state.project_slice_is_current(path, key) && meta.is_some_and(|meta| meta.guid == key.guid && meta.importer == ImporterKind::Sprite); }
    meta.is_none_or(|meta| meta.importer == ImporterKind::Sprite && meta.sprite.mode == SpriteMode::Single)
}

pub(crate) fn refresh_drop(state: &EditorState, tree: Option<&me_ui::UiTree>, point: [f32; 2], path: Option<&Path>, key: Option<SpriteKey>) {
    let value = path.and_then(|path| {
        let slot = hit_slot(tree?, point)?;
        let allowed = state.inspected_entity().is_some_and(|owner| actions::editable(state, owner)) && drop_candidate(state, path, key);
        Some((slot, allowed))
    });
    state.canvas_controls.sprite_shape.drop.set(value);
}

pub(crate) fn drop_asset(state: &mut EditorState, app: &mut App, tree: &me_ui::UiTree, point: [f32; 2], path: &Path, key: Option<SpriteKey>) -> bool {
    let Some(slot) = hit_slot(tree, point) else { return false; };
    let Some(owner) = state.inspected_entity().filter(|&owner| actions::editable(state, owner) && app.world.get::<SpriteShape2D>(owner).is_some()) else { return true; };
    if !drop_candidate(state, path, key) { state.status_message = "Drop a Sprite or Sprite slice".into(); return true; }
    if key.is_none() && crate::canvas_preview::asset_meta(path).is_none() {
        let Ok((width, height)) = image::image_dimensions(path) else { return true; };
        if SpriteImportSettings::default().region([width, height], 0).is_err() { return true; }
        if crate::inspector_2d_actions::load_sprite_reference(state, path, 0).is_none() { return true; }
    }
    let reference = InlineSpriteRef { guid: key.map(|key| key.guid), path: state.rel_path(path), slice_id: key.map_or(0, |key| key.slice_id) };
    match assets::resolve_choice(state, &reference) {
        Ok(reference) => bind(state, app, owner, slot, reference),
        Err(error) => state.status_message = error,
    }
    true
}
