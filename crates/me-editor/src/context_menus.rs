//! All 6 Unity-aligned right-click / kebab (`⋮`) context menus with real cascading submenus:
//! 1. `HierContext`: Cut/Copy/Paste/Paste As Child, Rename/Dup/Del, Select Children, Unparent,
//!    Create Empty / Empty Parent / Empty Child, `3D Object ▸`, `Light ▸`, `Audio ▸`, `Animation ▸`, `Camera`, `Save As Prefab...`
//! 2. `ProjectContext`: `Create ▸`, Show in Explorer, Open/Import, Delete, Rename (F2),
//!    Copy Path, Duplicate, Reimport, Refresh, Find References In Scene, Properties
//! 3. `CompContext`: Reset, Copy Component, Paste Component Values, Remove Component, Expand/Collapse All
//! 4. `SceneContext`: Hit selection header, Frame Selected, Move/Align to View, `Create Here ▸`, `Shading ▸`, Reset Camera
//! 5. `DockTabContext`: Maximize (`Shift+Space`), Float Window, Close Tab, `Add Tab ▸` (10 panels), Lock, Save/Reset Layout
//! 6. `ConsoleContext`: Copy Message, Copy With Timestamp, Copy Stack, Show Timestamp, Clear Console.

use crate::menu_engine::{item, item_ex, submenu, MenuEntry};
use crate::state::{CompKind, EditorState, OpenMenu};
use me_app::App;
use me_ecs::ParentEntity;
use me_render::{DebugViewMode, ExtractedScene};
use me_scene::SceneName;
use me_ui::icons::lucide as ic;

pub fn create_3d_object_entries(playing: bool) -> Vec<MenuEntry> {
    let mut entries = vec![
        item("CreateCubeBtn", Some(ic::BOX), "Cube", ""),
        item("CreateSphereBtn", Some(ic::CIRCLE), "Sphere", ""),
        item("CreateCapsuleBtn", Some(ic::SHAPES), "Capsule", ""),
        item("CreateCylinderBtn", Some(ic::DATABASE), "Cylinder", ""),
        item("CreatePlaneBtn", Some(ic::SQUARE), "Plane", ""),
        item("CreateQuadBtn", Some(ic::MAXIMIZE_2), "Quad", ""),
        item(crate::inspector_terrain_3d::CREATE_TERRAIN, Some(ic::GLOBE), "Terrain", ""),
        MenuEntry::Separator,
    ];
    entries.extend(crate::inspector_wave12_actions::creation_entries(playing));
    entries.extend(crate::inspector_wave13::creation_entries(playing));
    entries.push(MenuEntry::Separator);
    entries.extend(crate::inspector_components::physics_3d::creation_entries(playing));
    entries
}

pub fn create_light_entries(playing: bool) -> Vec<MenuEntry> {
    vec![
        item_ex("CreateDirLightBtn", Some(ic::SUN), "Directional Light", if playing { "Read-only while playing" } else { "" }, !playing, false),
        item("CreateLightBtn", Some(ic::LIGHTBULB), "Point Light", ""),
        item("CreateSpotLightBtn", Some(ic::SPARKLES), "Spot Light", ""),
        MenuEntry::Separator,
        item("Create_GlobalLight2D", Some(ic::GLOBE), "Global Light 2D", ""),
        item("Create_PointLight2D", Some(ic::LIGHTBULB), "Point Light 2D", ""),
    ]
}

pub fn create_audio_entries(enabled: bool) -> Vec<MenuEntry> {
    let detail = if enabled { "" } else { "Read-only while playing" };
    vec![
        item_ex("CreateAudioBtn", Some(ic::MUSIC), "Audio Source", detail, enabled, false),
        item_ex("CreateAudioListenerBtn", Some(ic::BELL), "Audio Listener", detail, enabled, false),
    ]
}

pub fn create_asset_entries(is_playing: bool) -> Vec<MenuEntry> {
    vec![
        item("AssetCreate_Folder", Some(ic::FOLDER), "Folder", ""),
        MenuEntry::Separator,
        item("AssetCreate_Script", Some(ic::FILE_CODE_2), "JS Script (.js)", ""),
        item_ex("AssetCreate_TsScript", Some(ic::FILE_CODE_2), "TS Script (.ts)", "", !is_playing, false),
        submenu("assets-create-rendering", Some(ic::IMAGE), "Rendering", vec![
            item_ex("AssetCreate_RenderTexture", Some(ic::IMAGE), "Render Texture", if is_playing { crate::render_texture_actions::PLAY_NOTICE } else { "" }, !is_playing, false),
            item_ex("AssetCreate_MaterialGraph", Some(ic::SPARKLES), "Material Graph (.wgsl)", "", !is_playing, false),
            item_ex("AssetCreate_MaterialSubGraph", Some(ic::SPARKLES), "Material SubGraph (.mgraph.ron)", "", !is_playing, false),
        ]),
        item("AssetCreate_Material", Some(ic::CIRCLE), "Material (.mat.ron)", ""),
        crate::asset_db::creation::data_asset::menu_entry(is_playing),
        submenu("assets-create-localization", Some(ic::GLOBE), "Localization", vec![item_ex("Menu_CreateStringTable", Some(ic::GLOBE), "String Table", "", !is_playing, false)]),
        item("AssetCreate_Shader", Some(ic::SPARKLES), "Surface Preview Shader (.wgsl)", ""),
        MenuEntry::Separator,
        item("AssetCreate_Scene", Some(ic::FLAME), "Scene (.mscene.ron)", ""),
        item("AssetCreate_Scene2D", Some(ic::FLAME), "2D Scene (.mscene.ron)", ""),
        submenu("assets-create-2d", Some(ic::IMAGE), "2D", vec![
            item("AssetCreate_SpriteAtlas", Some(ic::LAYOUT_GRID), "Sprite Atlas", ""),
            item_ex("ProjCreate_SpriteRig2D", Some(ic::SHAPES), "Sprite Rig 2D", "", !is_playing, false),
            item_ex("AssetCreate_RuleTile", Some(ic::LAYOUT_GRID), "Rule Tile", "", !is_playing, false),
            item_ex("AssetCreate_RuleTileVariant", Some(ic::LAYOUT_GRID), "Rule Tile Variant", "", !is_playing, false),
            item_ex("AssetCreate_AnimatedTile", Some(ic::LAYOUT_GRID), "Animated Tile", if is_playing { crate::inspector_panel::tile_inspector_actions::PLAY_NOTICE } else { "" }, !is_playing, false),
            crate::asset_db::creation::physics_material_2d::menu_entry(is_playing),
        ]),
        item("AssetCreate_Prefab", Some(ic::PACKAGE), "Prefab (.prefab.ron)", ""),
        item("AssetCreate_PhysMat", Some(ic::SHAPES), "Physics Material (.physmat.ron)", ""),
        item("AssetCreate_Timeline", Some(ic::HISTORY), "Timeline (.timeline.ron)", ""),
        submenu("assets-create-animation", Some(ic::HISTORY), "Animation", vec![
            item_ex("ProjCreate_Anim2dClip", Some(ic::HISTORY), "Animation 2D Clip", if is_playing { "Read-only while playing" } else { "" }, !is_playing, false),
            item_ex("AssetCreate_MultiTimeline", Some(ic::HISTORY), "Multi-Track Timeline (.mtimeline.ron)", if is_playing { "Read-only while playing" } else { "" }, !is_playing, false),
        ]),
        submenu("assets-create-ai", Some(ic::SPARKLES), "AI", vec![
            item_ex("AssetCreate_BehaviorTree", Some(ic::GIT_BRANCH), "Behavior Tree (.mbt.ron)", if is_playing { "Read-only while playing" } else { "" }, !is_playing, false),
        ]),
    ]
}

pub fn shading_mode_entries(debug: DebugViewMode) -> Vec<MenuEntry> {
    vec![
        item_ex("ViewMode_Lit", None, "Shaded (Lit)", "1", true, debug == DebugViewMode::Lit),
        item_ex("ViewMode_ShadedWire", None, "Shaded Wireframe", "7", true, debug == DebugViewMode::ShadedWireframe),
        item_ex("ViewMode_Wireframe", None, "Wireframe", "4", true, debug == DebugViewMode::Wireframe),
        MenuEntry::Separator,
        item_ex("ViewMode_Normal", None, "Normals", "2", true, debug == DebugViewMode::Normal),
        item_ex("ViewMode_Albedo", None, "Albedo", "3", true, debug == DebugViewMode::Albedo),
        item_ex("ViewMode_Depth", None, "Depth (10 units = mid-gray)", "5", true, debug == DebugViewMode::Depth),
        item_ex("ViewMode_Overdraw", None, "Overdraw", "6", true, debug == DebugViewMode::Overdraw),
    ]
}

/// Keep the same authoring commands in GameObject, Hierarchy + and the
/// single-selection context menu. Branch IDs belong to their popup host.
pub(crate) fn object_creation_entries(state: &EditorState, child_locked: bool, host: OpenMenu) -> Vec<MenuEntry> {
    let (object, light, audio, animation) = match host {
        OpenMenu::GameObject => ("go-3d", "go-light", "go-audio", "go-anim"),
        OpenMenu::Create => ("create-3d", "create-light", "create-audio", "create-anim"),
        OpenMenu::HierContext => ("3d-object", "light", "audio", "anim"),
        _ => unreachable!("not a GameObject creation menu"),
    };
    let can_parent = state.selected.is_some() && !state.multi_selected() && !state.is_playing && !child_locked;
    let mut entries = vec![
        item("CreateEmptyBtn", Some(ic::BOX), "Create Empty", "Ctrl+Shift+N"),
        item_ex("CreateParentBtn", Some(ic::FOLDER_PLUS), "Create Empty Parent", "", can_parent, false),
        item_ex("CreateChildBtn", Some(ic::PLUS), "Create Empty Child", "Alt+Shift+N", can_parent, false),
    ];
    if host != OpenMenu::HierContext {
        entries.push(MenuEntry::Separator);
    }
    entries.extend([
        submenu(object, Some(ic::HEXAGON), "3D Object", create_3d_object_entries(state.is_playing)),
        crate::canvas_menus::sprite_menu(state.is_playing),
        crate::canvas_menus::effects_menu(state.is_playing),
        crate::canvas_menus::ui_menu(state.is_playing),
        submenu(light, Some(ic::SUN), "Light", create_light_entries(state.is_playing)),
        submenu(audio, Some(ic::MUSIC), "Audio", create_audio_entries(!state.is_playing)),
        submenu(animation, Some(ic::ACTIVITY), "Animation", vec![
            item_ex("CreateTimelineDirectorBtn", Some(ic::HISTORY), "Timeline Director", if state.is_playing { "Read-only while playing" } else { "" }, !state.is_playing, false),
        ]),
        crate::canvas_menus::camera_menu(state.is_playing),
    ]);
    entries
}

pub fn build_hierarchy_context_menu(app: &App, state: &EditorState) -> Vec<MenuEntry> {
    if state.multi_selected() {
        return vec![
            item_ex("HierSelectionCount", None, format!("{} GameObjects selected", state.selected_entities().len()), "", false, false),
            item("HierKeepPrimary", Some(ic::MOUSE_POINTER_2), "Select Primary Only", ""),
            item("HierClearSelection", None, "Clear Selection", "Esc"),
        ];
    }
    let has_sel = state.selected.is_some();
    let can_copy = has_sel && !state.is_playing;
    let has_clip = state.copied_entity.is_some() && !state.is_playing;
    let hidden = state.selected.is_some_and(|e| state.hidden_entities.contains(&e.to_bits()));
    let locked = state.selected.is_some_and(|e| state.locked_entities.contains(&e.to_bits()));
    let has_parent = !state.is_playing && state.selected_entities().iter().any(|&e| app.world.get::<ParentEntity>(e).is_some());
    let has_child = crate::panels::hierarchy_search::first_child(app, state).is_some();

    use crate::inspector_panel::prefab::prefab_ops;
    let child_locked = state.selected.is_some_and(|entity| prefab_ops::child_locked(app, entity));
    let mut entries = vec![
        item_ex("HierCutBtn", Some(ic::SCISSORS), "Cut", "Ctrl+X", can_copy && !child_locked, false),
        item_ex("HierCopyBtn", Some(ic::COPY), "Copy", "Ctrl+C", can_copy, false),
        item_ex("HierPasteBtn", Some(ic::CLIPBOARD), "Paste", "Ctrl+V", has_clip, false),
        item_ex("HierPasteChildBtn", Some(ic::CORNER_DOWN_RIGHT), "Paste As Child", "Ctrl+Shift+V", has_clip && has_sel && !child_locked, false),
        MenuEntry::Separator,
        item_ex("HierRenameBtn", Some(ic::PENCIL), "Rename", "F2", has_sel, false),
        item_ex("HierDupBtn", Some(ic::COPY_PLUS), "Duplicate", "Ctrl+D", can_copy && !child_locked, false),
        item_ex("HierDelBtn", Some(ic::TRASH_2), "Delete", "Del", has_sel && !child_locked, false),
        MenuEntry::Separator,
        item_ex("HierToggleVisibility", Some(ic::EYE), if hidden { "Show in Scene" } else { "Hide in Scene" }, "", has_sel, false),
        item_ex("HierTogglePicking", Some(ic::LOCK), if locked { "Unlock Picking" } else { "Lock Picking" }, "", has_sel, false),
        item_ex("ToggleActiveBtn", Some(ic::EYE), "Toggle Active", "Alt+Shift+A", has_sel && !state.is_playing, false),
        item_ex("InspFocusBtn", Some(ic::CROSSHAIR), "Focus Selected", "F", has_sel, false),
        item_ex("HierCopyPathBtn", Some(ic::LINK), "Copy Hierarchy Path", "", has_sel, false),
        item_ex("HierSelectChildrenBtn", Some(ic::LIST_TREE), "Select Child", "", has_child, false),
        item_ex("UnparentBtn", Some(ic::ARROW_LEFT), "Unparent", "", has_parent && !child_locked, false),
        item_ex("HierMoveUpBtn", None, "Move Up", "Alt+Up", has_sel && !state.is_playing && !child_locked, false),
        item_ex("HierMoveDownBtn", None, "Move Down", "Alt+Down", has_sel && !state.is_playing && !child_locked, false),
        MenuEntry::Separator,
    ];
    entries.extend(object_creation_entries(state, child_locked, OpenMenu::HierContext));
    entries.extend([
        MenuEntry::Separator,
        item_ex("SavePrefabBtn", Some(ic::PACKAGE), "Save As Prefab...", "", has_sel && !state.is_playing && !child_locked, false),
        item_ex("Win_Inspector", Some(ic::SETTINGS), "Properties...", "", has_sel, false),
    ]);
    if let Some(node) = state.selected.and_then(|entity| app.world.get::<me_scene::PrefabInstanceNode>(entity)) {
        let locate = !matches!(node.source_state, me_scene::PrefabSourceState::MissingAsset | me_scene::PrefabSourceState::UnsupportedVersion { .. });
        let children = vec![
            item_ex("HierPrefabSelectAsset", Some(ic::PACKAGE), "Select Prefab Asset", "", locate, false),
            item_ex("HierPrefabRevertAll", Some(ic::ROTATE_CCW), "Revert All", "", prefab_ops::can_revert_instance(state, app, node), false),
            item_ex("HierPrefabUnpack", None, "Unpack Prefab", "", prefab_ops::can_unpack(state, app, node), false),
        ];
        entries.insert(0, MenuEntry::Separator);
        if child_locked {
            entries.insert(0, item_ex("HierPrefabTopologyNotice", None, "Child structure locked by Prefab", "", false, false));
        }
        entries.insert(0, submenu("prefab", Some(ic::PACKAGE), "Prefab", children));
    }
    entries
}

pub fn build_project_context_menu(state: &EditorState) -> Vec<MenuEntry> {
    let single = !crate::project_panel::selection::is_multi(state) && !crate::project_panel::selection::has_foreign_target(state);
    let has_asset = state.selected_asset.is_some();
    let whole_asset = single && has_asset && state.project_sprite_slice == 0;
    let is_file = state.selected_asset.as_ref().is_some_and(|p| p.is_file());
    let mut entries = vec![
        submenu("create", Some(ic::PLUS), "Create", create_asset_entries(state.is_playing)),
        MenuEntry::Separator,
        item_ex("AssetRevealBtn", Some(ic::FOLDER_OPEN), "Show in Explorer", "", single, false),
        item_ex("AssetOpenSelectedBtn", Some(ic::IMPORT), if state.selected_asset.as_deref().is_some_and(crate::asset_db::typed_material::is_asset) { "Inspect Material" } else { "Open / Import to Scene" }, "", whole_asset, false),
        item_ex("AssetPlaceSpriteBtn", Some(ic::IMAGE), "Place Sprite in Scene", "", single && state.selected_asset.as_deref().is_some_and(crate::canvas_ops::image_asset), false),
        crate::asset_db::trash::delete_entry(state),
        crate::asset_db::trash::restore_entry(state),
        state.rename_menu_entry(),
        item("AssetCopyPathBtn", Some(ic::LINK), if single { "Copy Asset Path" } else { "Copy Selected Paths" }, "Ctrl+Alt+C"),
        item_ex("AssetAttachToChatBtn", Some(ic::SPARKLES), "Attach to AI Chat", "",
            single && whole_asset && is_file && state.selected_asset.as_deref().is_some_and(crate::asset_db::file_actions::is_text), false),
        item_ex("AssetDupBtn", Some(ic::COPY), "Duplicate", "Ctrl+D", single && whole_asset && is_file && state.selected_asset.as_deref().is_some_and(|p| p.is_file()), false),
        MenuEntry::Separator,
        state.reimport_menu_entry(whole_asset),
        crate::asset_db::transfer::menu(state),
        item("AssetRefreshBtn", Some(ic::REFRESH_CW), "Refresh Database", "Ctrl+R"),
        MenuEntry::Separator,
        item_ex("AssetFindRefsBtn", Some(ic::SEARCH), "Find References In Scene", "", single && is_file, false),
        item_ex("AssetFindProjectRefsBtn", Some(ic::SEARCH), "Find References In Project", "", single && has_asset, false),
        item_ex("AssetFindUnresolvedBtn", Some(ic::TRIANGLE_ALERT), "Find Unresolved Scene References", "", single, false),
        item_ex("Win_Inspector", Some(ic::SETTINGS), "Properties...", "Alt+P", single && has_asset, false),
    ];
    if let Some(entry) = crate::tile_palette::project_entry(state) {
        entries.insert(5, entry);
        entries.insert(6, item_ex("AssetCreateAnimTileBtn", None, "Create Animated Tile…", if state.is_playing { crate::inspector_panel::tile_inspector_actions::PLAY_NOTICE } else { "" }, !state.is_playing, false));
        entries.insert(7, item_ex("AssetCreateRuleTileBtn", None, "Create Rule Tile…", "", !state.is_playing, false));
    }
    if let Some(path) = state.selected_asset.as_deref().filter(|path| crate::asset_db::is_prefab_asset(path)) {
        entries.insert(4, item_ex("EditPrefabSourceBtn", Some(ic::PACKAGE), "Edit Prefab Source", "", whole_asset && crate::scene_document::prefab::selected(state), false));
        entries.insert(1, state.prefab_variant_creation_entry(path));
    }
    if let Some(entry) = crate::project_panel::favorites::context_entry(state) { entries.insert(1, entry); }
    entries
}

pub fn build_component_context_menu(state: &EditorState, app: &me_app::App) -> Vec<MenuEntry> {
    let kind = state.context_comp.unwrap_or(CompKind::Transform);
    use crate::inspector_actions::{components, multi_components};
    let targets = state.inspected_entities();
    let skin = targets.iter().copied().find(|&e| app.world.get::<me_render::SkinnedMesh3D>(e).is_some());
    if targets.len() == 1 && kind == CompKind::MeshFilter && let Some(e) = skin {
        return crate::skinning_3d::model_actions(state, e, "SkinFilter_Rebind");
    }
    let owner = components::current_owner(state, app);
    let owner_current = owner.is_some();
    let multiple = targets.len() > 1;
    let bound = kind == CompKind::MeshFilter && skin.is_some();
    let mut blocked = components::menu_blocked(state, app);
    if multiple && blocked.is_empty() { blocked = multi_components::replace_reason(state, app, kind); }
    let editable = if multiple {
        blocked.is_empty() && !bound && multi_components::supports(kind) && targets.iter().all(|&e| multi_components::editable(state, e, kind))
    } else {
        owner.is_some_and(|owner| blocked.is_empty() && !bound && match kind {
            CompKind::MeshFilter => app.world.get::<me_render::SkinnedMesh3D>(owner).is_none(),
            CompKind::NavSurface3D | CompKind::NavAgent3D | CompKind::NavObstacle3D => crate::nav_actions::surface_editable(state, app, owner),
            CompKind::NavLink3D => crate::nav_actions::link::editable(state, app, owner),
            _ => true,
        })
    };
    let reason = if !blocked.is_empty() { blocked }
        else if bound { "Required by Skinned Mesh 3D" }
        else if !editable { "Component is read-only" }
        else if matches!(kind, CompKind::NavSurface3D | CompKind::NavAgent3D | CompKind::NavObstacle3D) { state.inspected_entity().map_or("Select an object", |owner| crate::nav_actions::surface_remove_reason(state, app, owner)) }
        else if kind == CompKind::NavLink3D && state.inspected_entity().is_some_and(|owner| crate::inspector_panel::prefab::prefab_ops::child_locked(app, owner)) { "Prefab component is locked" }
        else if multiple || !components::handles(kind) { multi_components::remove_reason(state, app, kind) }
        else { owner.map_or("", |owner| components::remove_reason(state, app, owner, kind)) };
    let can_remove = reason.is_empty() && !matches!(kind, CompKind::Transform | CompKind::Material);
    let can_reset = editable && (kind != CompKind::AudioListener || targets.iter().any(|&entity| app.world.get::<me_audio::AudioListener>(entity).is_some_and(|listener| !listener.enabled)));
    let can_copy = owner_current && targets.len() == 1 && multi_components::supports(kind);
    let can_paste = editable && if components::handles(kind) { components::can_paste(state, kind) }
        else if !multiple && kind == CompKind::AudioSource { state.audio.copied_source.is_some() }
        else { state.copied_multi_component.as_ref().is_some_and(|(source, _)| *source == kind) };
    let paste_new = if owner_current && let Some(source) = components::paste_as_new::batch_kind(state, app) {
        item_ex("CompCtx_PasteNew", Some(ic::CLIPBOARD), format!("Paste {} As New", source.label()), "", true, false)
    } else { components::paste_as_new::entry(state, app) };
    let remove = match kind {
        CompKind::RigidBody2D => "P2RemoveBody",
        CompKind::Collider2D => "P2RemoveCollider",
        CompKind::CanvasGroup if targets.len() == 1 => "Remove2D_CanvasGroup",
        _ => "CompCtx_Remove",
    };
    use crate::inspector_canvas_control_actions::menu as canvas_menu;
    let (reset, remove) = match (kind, targets) {
        (CompKind::CanvasControl(control), [_]) => (
            canvas_menu::action_id(state, control, canvas_menu::Action::Reset),
            canvas_menu::action_id(state, control, canvas_menu::Action::Remove),
        ),
        _ => ("CompCtx_Reset".into(), remove.into()),
    };
    let remove_label = if matches!(kind, CompKind::MeshFilter | CompKind::MeshRenderer) { "Remove Mesh Filter + Mesh Renderer" } else { "Remove Component" };
    let mut entries = vec![
        item_ex(reset, Some(ic::ROTATE_CCW), format!("Reset {}", kind.label()), if editable { "" } else { reason }, can_reset, false),
        MenuEntry::Separator,
        item_ex("CompCtx_Copy", Some(ic::COPY), "Copy Component", "", can_copy, false),
        item_ex("CompCtx_Paste", Some(ic::CLIPBOARD), "Paste Component Values", "", can_paste, false),
        paste_new,
        MenuEntry::Separator,
        item_ex(remove, Some(ic::TRASH_2), remove_label, reason, can_remove, false),
        MenuEntry::Separator,
    ];
    components::order::append(&mut entries, state, app);
    crate::inspector_pro::actions::append_component_extras(&mut entries, state, app, kind, editable);
    entries.extend(crate::inspector_actions::folds::entries(state, app));
    if let CompKind::CanvasControl(control) = kind && let &[owner] = targets
        && let Some(moves) = canvas_menu::context_move_entries(state, app, owner, control) {
        entries.splice(1..1, moves);
    }
    if kind == CompKind::Transform {
        let locked = targets.iter().any(|&e| crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, e, "transform.translation"));
        entries.splice(1..1, [
            item_ex("CompCtx_ResetPosition", None, "Reset Position", if locked { "Nested placement is locked" } else { "" }, editable && !locked, false),
            item_ex("CompCtx_ResetRotation", None, "Reset Rotation", "", editable, false),
            item_ex("CompCtx_ResetScale", None, "Reset Scale", "", editable, false),
        ]);
    }
    if kind == CompKind::Camera && let &[entity] = targets && app.world.get::<me_scene::CameraTargetTexture>(entity).is_some() {
        entries.insert(1, item_ex(crate::render_texture_actions::CAMERA_MENU_MAIN_DISPLAY, None, "Switch to Main Display", "", crate::render_texture_actions::edit_allowed(state, entity), false));
    }
    entries
}

pub fn build_scene_context_menu(app: &App, state: &EditorState) -> Vec<MenuEntry> {
    let has_sel = state.selected.is_some();
    let can_move = state.can_move_selected_in_view(app);
    let hit = state.scene_hit_target(app, false);
    let can_edit_hit = state.scene_hit_target(app, true).is_some();
    let has_point = state.scene_context_position().is_some();
    let debug = app.world.resource::<ExtractedScene>().debug_mode;
    let hit_label = match hit {
        Some(e) => {
            let n = app.world.get::<SceneName>(e).map(|s| s.0.as_str()).unwrap_or("Entity");
            format!("Hit: {n}")
        }
        None => "Scene Viewport".into(),
    };
    vec![
        item_ex("SceneCtx_SelectHit", Some(ic::MOUSE_POINTER_2), hit_label, "", hit.is_some(), false),
        MenuEntry::Separator,
        item_ex("InspFocusBtn", Some(ic::CROSSHAIR), "Frame Selected", "F", has_sel, false),
        item_ex("SceneCtx_MoveHere", Some(ic::LOCATE_FIXED), "Move Selected Here", "", can_move && !state.multi_selected() && has_point, false),
        item_ex("MoveToViewBtn", None, "Move Selected To View", "Ctrl+Alt+F", can_move, false),
        item_ex("AlignWithViewBtn", Some(ic::COMPASS), "Align Selected With View", "Ctrl+Shift+F", can_move, false),
        MenuEntry::Separator,
        submenu("scene-create", Some(ic::PLUS), "Create Object Here", crate::canvas_menus::scene_create_entries(state.is_playing, state.scene_is_2d)),
        submenu("scene-shading", Some(ic::SUN), "Shading Mode", shading_mode_entries(debug)),
        MenuEntry::Separator,
        item_ex("SceneCtx_DuplicateHit", Some(ic::COPY), "Duplicate", "Ctrl+D", can_edit_hit, false),
        item_ex("SceneCtx_DeleteHit", Some(ic::TRASH_2), "Delete", "Del", can_edit_hit, false),
        item("SceneCtx_ResetCam", Some(ic::ROTATE_CCW), "Reset Scene Camera", ""),
    ]
}

pub fn build_dock_tab_context_menu(state: &EditorState) -> Vec<MenuEntry> {
    let target = state.context_dock_target.as_ref().filter(|_| state.dock.maximized.is_none());
    let can_float = target.is_some_and(|(path, index)| state.dock.can_detach_tab(path, *index));
    let can_close = target.is_some_and(|(path, index)| state.dock.can_close_tab(path, *index));
    let add_tabs = vec![
        item("DockAdd_scene_view", Some(ic::GLOBE), "Scene", ""),
        item("DockAdd_game_view", Some(ic::GAMEPAD_2), "Game", ""),
        item("DockAdd_hierarchy", Some(ic::LIST), "Hierarchy", ""),
        item("DockAdd_project", Some(ic::FOLDER), "Project", ""),
        item("DockAdd_console", Some(ic::TERMINAL), "Console", ""),
        item("DockAdd_inspector", Some(ic::SETTINGS), "Inspector", ""),
        item("DockAdd_lighting", Some(ic::SUN), "Lighting", ""),
        item("DockAdd_profiler", Some(ic::ACTIVITY), "Profiler", ""),
        item("DockAdd_audio_mixer", Some(ic::MUSIC), "Audio Mixer", ""),
        item("DockAdd_timeline", Some(ic::HISTORY), "Timeline", ""),
        item("DockAdd_animator", Some(ic::GIT_BRANCH), "Animator", ""),
        item("DockAdd_code_editor", Some(ic::FILE_CODE_2), "Code Editor", ""),
        item("DockAdd_copilot", Some(ic::SPARKLES), "AI Chat", ""),
    ];
    let mut entries = vec![
        item_ex("DockCtx_Maximize", Some(ic::MAXIMIZE_2), "Maximize Tab", "Shift+Space", true, state.dock.maximized.is_some()),
        item_ex("DockCtx_Float", Some(ic::APP_WINDOW), "Float Window", "", can_float, false),
        item_ex("DockCtx_Close", Some(ic::X), "Close Tab", "Ctrl+W", can_close, false),
        MenuEntry::Separator,
        submenu("add-tab", Some(ic::PLUS), "Add Tab", add_tabs),
        item_ex("InspLockBtn", Some(ic::LOCK), if state.inspector_locked { "Unlock Inspector" } else { "Lock Inspector" },
            crate::inspector_panel::asset_lock::disabled_reason(state).unwrap_or(""),
            crate::inspector_panel::asset_lock::disabled_reason(state).is_none(), state.inspector_locked),
        MenuEntry::Separator,
        item("LoadCustomLayoutBtn", Some(ic::FOLDER_OPEN), "Load Saved Layout", ""),
        item("SaveCustomLayoutBtn", Some(ic::SAVE), "Save Layout", ""),
        item("LayoutProfilesBtn", Some(ic::COLUMNS_2), "Manage Layouts...", ""),
        item("Layout_Default", Some(ic::ROTATE_CCW), "Reset Factory Layout", ""),
    ];
    if state.native_docks.enabled()
        && let Some((path, index)) = target
        && state.dock.get_tab(path, *index).is_some()
        && let Some(wid) = path.strip_prefix('f').and_then(|p| p.split_once('_')?.0.parse::<u64>().ok())
    {
        let redock = item(format!("FloatRedock_{wid}"), Some(ic::APP_WINDOW), "Dock Window to Main", "");
        if path == &format!("f{wid}_r") && matches!(state.dock.node_ref(path), Some(me_ui::DockNode::Tabs { tabs, .. }) if tabs.len() == 1) {
            entries[1] = redock;
        } else {
            entries.insert(2, redock);
        }
    }
    entries
}

pub fn build_console_context_menu(state: &EditorState) -> Vec<MenuEntry> {
    use crate::console_panel::auto_clear;
    let visible = crate::console_panel::detail_entry(state);
    let unlocked = state.code.debugger.paused.is_none();
    vec![
        item_ex("ConsoleCopyMsgBtn", Some(ic::COPY), "Copy Message", "Ctrl+C", visible.is_some(), false),
        item_ex("ConsoleCopyFullBtn", Some(ic::CLIPBOARD), "Copy With Timestamp", "", visible.is_some(), false),
        item_ex("ConsoleCopyStackBtn", Some(ic::COPY), "Copy Stack", "", visible.is_some_and(|entry| entry.origin.is_some()), false),
        MenuEntry::Separator,
        item_ex("ConsoleTimestampBtn", None, "Show Timestamp", "", true, state.console_show_timestamp),
        item_ex("ConsoleClearBtn", Some(ic::TRASH_2), "Clear Console", "", !state.console_logs.is_empty() && unlocked, false),
        MenuEntry::Separator,
        item_ex(auto_clear::PLAY, None, "Clear on Play", "", unlocked, state.console_auto_clear.play),
        item_ex(auto_clear::BUILD, None, "Clear on Build", "", unlocked, state.console_auto_clear.build),
        item_ex(auto_clear::RELOAD, None, auto_clear::RELOAD_LABEL, auto_clear::RELOAD_SCOPE, unlocked, state.console_auto_clear.reload),
    ]
}

pub fn build_animator_context_menu(state: &EditorState) -> Vec<MenuEntry> {
    let has_state = matches!(state.tools.anim_selected, crate::tool_state::AnimatorSelection::State(_));
    let mut entries = vec![
        item("AnimAddStateBtn", Some(ic::PLUS), "Create Empty State", ""),
        item_ex("AnimBeginTransBtn", Some(ic::ARROW_RIGHT), "Make Transition", "", has_state, false),
        item_ex("AnimSetDefaultBtn", Some(ic::STAR), "Set as Layer Default State", "", has_state, false),
        MenuEntry::Separator,
        item_ex("AnimDelStateBtn", Some(ic::TRASH_2), "Delete State", "Del", has_state, false),
        item("AnimResetViewBtn", Some(ic::CROSSHAIR), "Frame / Reset Graph Pan", ""),
    ];
    if state.animator2d.active.is_some() && !state.is_playing && state.animator2d.graph.group.is_none() {
        entries.insert(0, item("AnimSSMCreate", Some(ic::PLUS), "创建子状态机", ""));
    }
    entries
}
