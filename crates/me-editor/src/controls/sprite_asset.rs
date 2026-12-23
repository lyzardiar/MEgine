use crate::controls_ctx::{find_named_rect, region_at};
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_base::Vec3;
use me_ecs::Entity;
use me_ui::UiTree;
use std::path::Path;

pub(super) fn completed_drag(state: &mut EditorState, moved: bool, start: [f32; 2], cursor: [f32; 2]) -> bool {
    let completed = moved || (cursor[0] - start[0]).hypot(cursor[1] - start[1]) >= 5.0;
    if completed { state.last_click = None; }
    completed
}

pub(super) fn drop_prefab(tree: &UiTree, state: &mut EditorState, app: &mut App, cursor: [f32; 2], hit: &str, path: &Path) -> bool {
    if hit != "scene_view" || state.is_playing || !path.to_string_lossy().ends_with(".prefab.ron") { return false; }
    let Some(rect) = find_named_rect(tree, "scene_view") else { return false; };
    let point = if state.scene_is_2d { crate::rect_tool::world_at(state, cursor, rect) } else { state.cam_target };
    if let Err(error) = state.open_prefab_asset(path, app, point) { state.log("ERR", format!("Instantiate Prefab failed: {error}")); }
    true
}

pub(crate) type Owners = (Vec<Entity>, u64);

fn sprite_slot(id: &str) -> bool { crate::inspector_canvas_sprite_swap::is_slot(id) || id.starts_with("Pick_DropdownOptSprite_") }

pub(super) fn owners(state: &EditorState, tree: &UiTree, path: &Path) -> Option<Owners> {
    let sprite = crate::canvas_ops::image_asset(path) && tree.iter().any(|(_, node)| matches!(node.name.as_str(), "SpriteAssetPickBtn" | "UiImgSpritePickBtn") || sprite_slot(&node.name));
    let font = crate::font_importer::recognizes(path) && tree.iter().any(|(_, node)| node.name == "UiTextFontPickBtn");
    let raw = (crate::canvas_ops::image_asset(path) || path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("tga") || ext.eq_ignore_ascii_case("bmp")))
        && tree.iter().any(|(_, node)| node.name == crate::inspector_raw_image::PICK);
    (sprite || font || raw).then(|| (state.inspected_entities().to_vec(), state.asset_index_revision))
}

pub(super) fn drop_sprite(tree: &UiTree, state: &mut EditorState, app: &mut App, [x, y]: [f32; 2], hit: &str, path: &Path, key: Option<me_asset::SpriteKey>, owners: Option<Owners>) {
    let place = |state: &mut EditorState, app: &mut App, position, parent| {
        if let Some(key) = key {
            state.create_canvas_object(app, "Sprite", Some((key.guid, state.rel_path(path), key.slice_id)), Some(position), parent);
        } else {
            state.place_sprite_slice(app, path, Some(position), parent, 0);
        }
    };
    if hit == "scene_view" && state.scene_is_2d && let Some(rect) = find_named_rect(tree, "scene_view") {
        let point = crate::rect_tool::world_at(state, [x, y], rect);
        place(state, app, point, None);
    } else if region_at(tree, x, y, &["HierarchyBody", "HierarchySection"]).is_some() {
        let parent = hit.strip_prefix("EntityRow_").and_then(|bits| bits.parse().ok()).map(Entity::from_bits);
        place(state, app, Vec3::ZERO, parent);
    } else if region_at(tree, x, y, &[crate::sprite_importer::normal_map::PICK]).is_some() {
        crate::sprite_importer::normal_map::drop_texture(state, path);
    } else if hit == "Slot_RigSourceSprite" {
        if let Some(guid) = key.map(|key| key.guid).or_else(|| crate::canvas_preview::asset_meta(path).filter(|m| m.importer == me_asset::ImporterKind::Sprite).map(|m| m.guid)) {
            crate::inspector_skin2d::bind_source(state, guid, key.map_or(0, |key| key.slice_id));
        }
    } else if let Some(picker) = region_at(tree, x, y, &["SpriteAssetPickBtn", "UiImgSpritePickBtn"]).or_else(|| sprite_slot(hit).then(|| hit.to_owned())) {
        if !owners.is_some_and(|(set, revision)| state.inspected_entities() == set && revision == state.asset_index_revision) || !path.is_file() {
            state.status_message = "Drop cancelled: selection or Project contents changed".into();
            return;
        }
        let slice = key.map_or(0, |k| k.slice_id);
        if picker.starts_with("Pick_DropdownOptSprite_") {
            crate::inspector_standard_control_actions::drop_sprite(state, app, &picker, path, key);
        } else if crate::inspector_canvas_sprite_swap::is_slot(&picker) {
            crate::inspector_canvas_sprite_swap::drop_sprite(state, app, &picker, path, slice);
        } else {
            crate::inspector_2d_actions::bind_asset(state, app, &picker, path, slice);
        }
    } else { crate::inspector_particle_2d::flipbook_actions::drop_sprite(state, app, hit, path, key); }
}

pub(super) fn drop_rig(tree: &UiTree, state: &mut EditorState, app: &mut App, [x, y]: [f32; 2], hit: &str, path: &Path) -> bool {
    let target = hit.strip_prefix("EntityRow_").and_then(|bits| bits.parse().ok()).map(Entity::from_bits).or_else(|| {
        region_at(tree, x, y, &["InspectorBody"]).is_some().then(|| state.inspected_entity()).flatten()
    });
    if !target.is_some_and(|entity| crate::inspector_skin2d::drop_rig(state, app, entity, path)) { return false; }
    state.skin2d.inspect_asset = false;
    state.focus_panel = if hit.starts_with("EntityRow_") { FocusPanel::Hierarchy } else { FocusPanel::Inspector };
    true
}
