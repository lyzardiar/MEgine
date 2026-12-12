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

pub(super) fn drop_prefab(tree: &UiTree, state: &mut EditorState, app: &mut App, cursor: [f32; 2], hit: &str, path: &Path, renderer: Option<&me_render::SceneRenderer>) -> bool {
    if hit != "scene_view" || state.is_playing || !path.to_string_lossy().ends_with(".prefab.ron") { return false; }
    let Some(rect) = find_named_rect(tree, "scene_view") else { return false; };
    let result = if state.scene_is_2d {
        state.open_prefab_asset(path, app, crate::rect_tool::world_at(state, cursor, rect))
    } else if let Some(point) = crate::scene_camera::placement_point(app, state, cursor, rect, renderer) {
        state.place_prefab_asset(path, app, point)
    } else { Err("No valid Scene placement point".into()) };
    if let Err(error) = result { state.log("ERR", format!("Instantiate Prefab failed: {error}")); }
    true
}

pub(super) fn drop_sprite(tree: &UiTree, state: &mut EditorState, app: &mut App, [x, y]: [f32; 2], hit: &str, path: &Path, key: Option<me_asset::SpriteKey>) {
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
    } else if let Some(picker) = region_at(tree, x, y, &["SpriteAssetPickBtn", "UiImgSpritePickBtn"]) {
        if let Some(key) = key {
            if let Some(entity) = state.inspected_entity() {
                crate::inspector_2d_actions::edit_asset_reference(state, app, entity, &picker, (Some(key.guid), state.rel_path(path), key.slice_id));
            }
        } else {
            crate::inspector_2d_actions::bind_asset(state, app, &picker, path, 0);
        }
    } else if !crate::inspector_particle_2d::flipbook_actions::drop_sprite(state, app, hit, path, key) {
        crate::inspector_standard_control_actions::drop_sprite(state, app, hit, path, key);
    }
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
