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

pub(super) fn attach_chat_script(state: &mut EditorState, path: &Path, folder: bool, source: Option<&crate::asset_db::relocation::MoveSource>) {
    state.agent.ui.status = if folder || !me_asset::is_script_asset(path) || !path.starts_with(&state.assets_root) {
        "Drag a script from this Project into Chat.".into()
    } else if !source.is_some_and(|source| source.current(state, path)) {
        "The Project script changed or is unavailable. Drag it again.".into()
    } else {
        crate::code_editor::assistant::attach_file(state, path);
        return;
    };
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

pub(crate) type Owners = (Vec<Entity>, u64);

fn sprite_slot(id: &str) -> bool { crate::inspector_canvas_sprite_swap::is_slot(id) || id.starts_with("Pick_DropdownOptSprite_") }

pub(super) fn owners(state: &EditorState, tree: &UiTree, path: &Path) -> Option<Owners> {
    let sprite = crate::canvas_ops::image_asset(path) && tree.iter().any(|(_, node)| matches!(node.name.as_str(), "SpriteAssetPickBtn" | "UiImgSpritePickBtn") || sprite_slot(&node.name));
    let font = crate::font_importer::recognizes(path) && tree.iter().any(|(_, node)| node.name == "UiTextFontPickBtn");
    let raw = (crate::canvas_ops::image_asset(path) || path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("tga") || ext.eq_ignore_ascii_case("bmp")))
        && tree.iter().any(|(_, node)| node.name == crate::inspector_raw_image::PICK);
    let script = crate::inspector_panel::script_assets::asset_drop_owner(tree, state).is_some();
    let particle_mesh = crate::inspector_skinned_3d::is_model(path)
        && tree.iter().any(|(_, node)| node.name == crate::inspector_particle_3d::advanced::MESH);
    (sprite || font || raw || script || particle_mesh).then(|| (state.inspected_entities().to_vec(), state.asset_index_revision))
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

#[allow(clippy::too_many_arguments)]
pub(super) fn press_project_item(
    name: &str,
    dbl: bool,
    cursor_px: [f32; 2],
    ctrl: bool,
    shift: bool,
    pressed_left: bool,
    tree: &UiTree,
    state: &mut EditorState,
    app: &mut App,
    active_drag: &mut Option<super::ActiveDrag>,
) -> bool {
    if pressed_left
        && (name.starts_with("ProjItem_") || name.starts_with("ProjSlice_"))
        && crate::project_panel::hit::current(tree, cursor_px, name, state)
    {
        let cursor = state.project_slice_at(name)
            .map(|(path, key)| crate::project_panel::rows::Cursor::Slice { path: path.to_owned(), key })
            .or_else(|| crate::canvas_ops::project_drag_asset(state, name).map(|asset| crate::project_panel::rows::Cursor::Asset(asset.path)));
        if let Some(cursor) = cursor {
            if ctrl || shift {
                crate::project_panel::selection::modified_click(state, cursor, ctrl, shift);
                crate::project_panel::selection::preview_single(state, app);
                return true;
            }
            crate::project_panel::selection::clear(state);
        }
    }
    if let Some(index) = name.strip_prefix("ProjSliceFold_").and_then(|index| index.parse::<usize>().ok())
        && let Some(entry) = state.asset_index.get(index)
        && let Some(source) = state.project_sprite_sources.get(&entry.path)
    {
        let guid = source.guid;
        if !state.expanded_project_sprites.remove(&guid) { state.expanded_project_sprites.insert(guid); }
        return true;
    }
    if let Some((path, key)) = state.project_slice_at(name) {
        if state.project_slice_is_current(path, key) {
            let inspector = owners(state, tree, path);
            *active_drag = Some(super::ActiveDrag::SpriteAsset { source: None, path: path.to_owned(), key: Some(key), folder: false, deferred_click: None, inspector, start: cursor_px, moved: false });
        }
        return true;
    }
    let preserve_atlas = name.starts_with("Proj") && find_named_rect(tree, "SpriteAtlasMembers").is_some();
    if preserve_atlas && name == "ProjDir_Root" {
        *active_drag = Some(super::ActiveDrag::SpriteAsset { source: None, path: state.assets_root.clone(), key: None, folder: true, deferred_click: Some(dbl), inspector: None, start: cursor_px, moved: false });
        return true;
    }
    let project_row = name.starts_with("ProjItem_") || name.starts_with("ProjDir_");
    if let Some(asset) = crate::canvas_ops::project_drag_asset(state, name) && (!asset.is_dir || preserve_atlas || project_row) {
        let key = if preserve_atlas && !asset.is_dir && crate::canvas_ops::image_asset(&asset.path) {
            crate::canvas_preview::asset_meta(&asset.path).map(|meta| me_asset::SpriteKey { guid: meta.guid, slice_id: 0 })
        } else { None };
        let source = crate::asset_db::relocation::MoveSource::capture(state, &asset.path).ok().map(std::sync::Arc::new);
        if !asset.is_dir && crate::state::audio::is_audio(&asset.path) {
            let pointer = crate::state::audio::input::AssetPointer::new(state, asset.path, cursor_px, dbl);
            *active_drag = Some(super::ActiveDrag::AudioAsset { source, pointer });
            return true;
        }
        let material_slot = crate::physics_2d::material::has_slot(tree);
        state.physics_ui.material_drag_owner = state.inspected_entity().filter(|_| material_slot);
        let defer = asset.is_dir || super::material_drop::begin(state, tree, &asset) || material_slot || crate::asset_db::typed_material::is_asset(&asset.path) && crate::asset_db::typed_material::has_drop_slot(tree)
            || crate::render_texture_actions::target_available(tree) || crate::inspector_panel::tile_inspector_actions::input::preserve_inspector_for_drag(state, &asset.path)
            || asset.name.to_ascii_lowercase().ends_with(".physmat.ron") && find_named_rect(tree, crate::inspector_components::physics_3d::material::PICK).is_some()
            || crate::asset_db::is_prefab_asset(&asset.path) && find_named_rect(tree, crate::inspector_virtual_list_actions::TEMPLATE).is_some()
            || preserve_atlas || crate::inspector_2d::inspector_sprite_shape_2d::sprites::preserve(tree) || crate::inspector_skinned_3d::is_model(&asset.path) || name.starts_with("Proj") && crate::canvas_ops::image_asset(&asset.path) && find_named_rect(tree, crate::inspector_particle_2d::flipbook_actions::DROP).is_some();
        let inspector = owners(state, tree, &asset.path);
        let defer = defer || inspector.is_some();
        *active_drag = Some(super::ActiveDrag::SpriteAsset { source, path: asset.path, key, folder: asset.is_dir, deferred_click: defer.then_some(dbl), inspector, start: cursor_px, moved: false });
        if defer { return true; }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finish_drag(
    source: Option<std::sync::Arc<crate::asset_db::relocation::MoveSource>>,
    path: std::path::PathBuf,
    key: Option<me_asset::SpriteKey>,
    folder: bool,
    deferred_click: Option<bool>,
    inspector: Option<Owners>,
    start: [f32; 2],
    moved: bool,
    cursor_px: [f32; 2],
    tree: &UiTree,
    state: &mut EditorState,
    app: &mut App,
    mut renderer: Option<&mut me_render::SceneRenderer>,
) {
    let material_owner = state.physics_ui.material_drag_owner.take();
    state.physics_ui.material_hover = None;
    let asset_drag = state.material_drag.take();
    crate::inspector_particle_2d::flipbook_actions::cancel_drag(state);
    state.render_texture.hover = None;
    crate::inspector_2d::inspector_sprite_shape_2d::sprites::refresh_drop(state, None, cursor_px, None, None);
    crate::inspector_panel::tile_inspector_actions::input::drag_hover(state, None, cursor_px, None);
    let [x, y] = cursor_px;
    let hit = crate::controls_ctx::hover_name(tree, x, y);
    if completed_drag(state, moved, start, cursor_px) {
        if key.is_none_or(|key| key.slice_id == 0)
            && crate::asset_db::relocation::drop_in_project(tree, state, app, cursor_px, &hit, &path, folder, source.as_deref())
        {
            return;
        }
        if crate::inspector_particle_3d::advanced::drop_mesh(state, app, &hit, &path, inspector.as_ref(), source.as_deref()) { return; }
        if let Some(drag) = asset_drag && super::material_drop::drop_asset(drag, state, app, renderer.as_deref_mut(), tree, cursor_px, &hit, &path) { return; }
        if crate::physics_2d::material::finish_drop(state, app, &hit, &path, material_owner) { return; }
        if crate::asset_db::typed_material::drop_asset(state, app, &hit, &path) { return; }
        if crate::inspector_components::physics_3d::material::drop_asset(state, app, &hit, &path) { return; }
        if crate::inspector_2d::inspector_sprite_shape_2d::sprites::drop_asset(state, app, tree, cursor_px, &path, key) || crate::inspector_raw_image::drop_project(state, app, &hit, &path, inspector.as_ref(), source.as_deref(), key) || crate::render_texture_actions::drop_asset(state, app, tree, cursor_px, &path) || !folder && crate::localization_settings_ui::drop_table(tree, state, app, cursor_px, &path) { return; }
        if !folder && (crate::inspector_virtual_list_actions::drop_prefab(state, app, &hit, &path) || drop_prefab(tree, state, app, cursor_px, &hit, &path, renderer.as_deref())) { return; }
        if !folder && !key.is_some_and(|key| key.slice_id != 0 && !state.project_slice_is_current(&path, key))
            && crate::inspector_panel::tile_inspector_actions::input::drop_asset(state, tree, cursor_px, &path, key) { return; }
        if crate::inspector_font_ui::drop_asset(state, app, &hit, &path, inspector.as_ref()) || drop_rig(tree, state, app, cursor_px, &hit, &path) { return; }
        let script_owner = inspector.as_ref().filter(|(owners, revision)| *revision == state.asset_index_revision && owners.as_slice() == state.inspected_entities())
            .and_then(|_| state.inspected_entity());
        if region_at(tree, x, y, &["SpriteAtlasMembers"]).is_some() {
            if let Some(key) = key {
                crate::sprite_atlas_ui::add_entry(state, me_asset::SpriteAtlasEntry::Sprite { guid: key.guid, path: state.rel_path(&path), slice_id: key.slice_id });
            } else {
                crate::sprite_atlas_ui::add(state, &path, (!folder).then_some(0));
            }
        } else if !folder && !key.is_some_and(|key| key.slice_id != 0 && !state.project_slice_is_current(&path, key))
            && !crate::inspector_panel::script_assets::drop_asset(tree, state, app, cursor_px, &path, script_owner)
            && !crate::timeline_2d_actions::drop_motion(state, app, &hit, &path)
            && !crate::skinning_3d::drop_gltf_model(tree, state, app, renderer.as_deref_mut(), cursor_px, &hit, &path) && crate::canvas_ops::image_asset(&path) {
            drop_sprite(tree, state, app, cursor_px, &hit, &path, key.filter(|key| key.slice_id != 0), inspector);
        }
    } else if let Some(dbl) = deferred_click {
        let same = if hit == "ProjDir_Root" { path == state.assets_root }
            else { crate::canvas_ops::project_drag_asset(state, &hit).is_some_and(|asset| asset.path == path && asset.is_dir == folder) };
        if same && crate::project_panel::hit::current(tree, cursor_px, &hit, state) {
            crate::control_actions::route_dynamic_click(&hit, dbl, state, app, renderer);
            crate::inspector_particle_2d::flipbook_actions::keep_fill_target(state, tree, &path, dbl);
        }
    } else if let Some(key) = key && state.project_slice_is_current(&path, key)
        && crate::project_panel::hit::current(tree, cursor_px, &hit, state)
        && state.project_slice_at(&hit) == Some((path.as_path(), key))
    {
        crate::sprite_draft_leave::select_slice(state, path, key.slice_id);
    }
}
