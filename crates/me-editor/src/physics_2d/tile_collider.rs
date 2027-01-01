//! Authoring controls for the tilemap collision provider.

use super::{Field, form::Form, popup};
use crate::canvas_ops::edit_components;
use crate::insp_widgets::component_header_checkable;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, tilemap::Tilemap};
use me_physics::{CompositeCollider2D, TileColliderGeometryMode, TilemapCollider2D};
use me_scene::CanvasComponentEdit as Edit;
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};

pub(crate) const ADD: &str = "P2AddTilemapCollider";
const ADD_SELECTED: &str = "P2AddSelectedTilemapCollider";
const FOLD: &str = "Fold_TilemapCollider2D";
const ENABLED: &str = "P2TileEnabled";
const RECTS: &str = "P2TileRects";
const OUTLINES: &str = "P2TileOutlines";
const TRIGGER: &str = "P2TileTrigger";
pub(super) const MASK: &str = "P2TileMask";
const REMOVE: &str = "P2RemoveTilemapCollider";
const TITLE: &str = "Tilemap Collider 2D";

pub(super) fn is_control(id: &str) -> bool {
    matches!(id, ADD | FOLD | ENABLED | TRIGGER | RECTS | OUTLINES | MASK | REMOVE)
}

fn read_only(state: &EditorState, entity: Entity) -> &'static str {
    if state.is_playing || state.is_paused { "Read-only while playing" }
    else if state.locked_entities.contains(&entity.to_bits()) { "GameObject is locked" }
    else if crate::inspector_panel::prefab::variant_asset::selected(state).is_some() { "Select a scene object" }
    else { "" }
}

pub(super) fn editable(state: &EditorState, entity: Entity) -> bool {
    read_only(state, entity).is_empty()
}

pub(crate) fn add_hint(state: &EditorState, app: &App, target: Option<Entity>) -> &'static str {
    let Some(entity) = target else { return "Select a Tilemap layer"; };
    let reason = read_only(state, entity);
    if !reason.is_empty() { return reason; }
    if app.world.get::<TilemapCollider2D>(entity).is_some() { return "Already added"; }
    if app.world.get::<CompositeCollider2D>(entity).is_some() { return super::composite::GROUP_CONFLICT; }
    if app.world.get::<Tilemap>(entity).is_none() { return "Requires a Tilemap layer"; }
    ""
}

pub(super) fn menu_entry(state: &EditorState, app: &App, target: Option<Entity>) -> MenuEntry {
    // The menu dispatcher may close the popover before invoking its item.
    let id = if state.open_menu == OpenMenu::Component { ADD_SELECTED } else { ADD };
    let hint = add_hint(state, app, target);
    item_ex(id, Some(ic::PACKAGE), TITLE, hint, hint.is_empty(), false)
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == FOLD {
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    if matches!(name, ADD | ADD_SELECTED) {
        let target = if name == ADD_SELECTED { state.selected } else { state.inspected_entity() };
        let hint = add_hint(state, app, target);
        state.close_menus();
        if let Some(entity) = target.filter(|_| hint.is_empty()) {
            edit_components(state, app, entity, "Add Tilemap Collider 2D", [Edit::TilemapCollider2D(Some(TilemapCollider2D::default()))]);
            state.canvas_fields_folded.remove(FOLD);
        }
        return true;
    }
    if !matches!(name, ENABLED | TRIGGER | RECTS | OUTLINES | REMOVE) { return false; }
    let Some(entity) = state.inspected_entity().filter(|&e| editable(state, e)) else { return true; };
    let Some(before) = app.world.get::<TilemapCollider2D>(entity).copied() else { return true; };
    let mut next = before;
    match name {
        REMOVE => {
            edit_components(state, app, entity, "Remove Tilemap Collider 2D", [Edit::TilemapCollider2D(None)]);
            return true;
        }
        ENABLED => next.enabled = !next.enabled,
        TRIGGER if before.enabled => next.is_sensor = !next.is_sensor,
        RECTS if before.enabled => next.geometry_mode = TileColliderGeometryMode::MergedRects,
        OUTLINES if before.enabled => next.geometry_mode = TileColliderGeometryMode::OutlinePolylines,
        _ => return true,
    }
    if next != before {
        edit_components(state, app, entity, "Edit Tilemap Collider 2D", [Edit::TilemapCollider2D(Some(next))]);
    }
    true
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity) {
    let Some(collider) = form.app.world.get::<TilemapCollider2D>(entity) else { return; };
    let open = !form.state.canvas_fields_folded.contains(FOLD);
    let allowed = editable(form.state, entity);
    let check = if allowed { ENABLED } else { "P2TileEnabled::readonly" };
    component_header_checkable(tree, form.state, parent, FOLD, check, collider.enabled, Some((ic::PACKAGE, super::SOLID)), TITLE, open, "CompMenu_TilemapCollider2D");
    if !open { return; }
    let body = form.section(tree, parent, "Fold_TilemapCollider2DBody");
    let enabled = allowed && collider.enabled;
    form.message(tree, body, "P2TileGeometry", "Geometry Mode", pk::TEXT);
    form.toggle(tree, body, RECTS, "Merged Rectangles", collider.geometry_mode == TileColliderGeometryMode::MergedRects, enabled);
    form.toggle(tree, body, OUTLINES, "Outline Polylines", collider.geometry_mode == TileColliderGeometryMode::OutlinePolylines, enabled);
    form.toggle(tree, body, TRIGGER, "Is Trigger", collider.is_sensor, enabled);
    form.picker(tree, body, MASK, "Collision Mask", &popup::mask_label(collider.collision_mask), enabled);
    form.number(tree, body, Field::TileOffset, "Offset");
    let surface = !form.state.canvas_fields_folded.contains("P2FoldTilemapSurface");
    crate::insp_widgets::group_header(tree, form.state, body, "P2FoldTilemapSurface", None, "Surface", surface, None);
    if surface {
        super::material::build(tree, form, body, entity, true);
        form.number(tree, body, Field::TileFriction, "Friction");
        form.number(tree, body, Field::TileRestitution, "Bounciness");
        form.message(tree, body, "P2TilemapDensityNote", "Density · 1.0 (Fixed tilemap chunks)", pk::MUTED);
    }
    if allowed {
        crate::inspector_2d::action(tree, form.state, body, REMOVE, "Remove Component");
    }
}
