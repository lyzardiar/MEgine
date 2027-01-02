//! Unity-aligned top menu bar popovers (with real cascading `Submenu`s), field pickers,
//! and delegation to `context_menus` for all 6 right-click / kebab menus.

pub(crate) mod creator_import;

use crate::asset_db::{DiskAssetEntryMaterialExt, MaterialMapUi};
use crate::color_picker::attach_color_picker;
use crate::external_project_ui::Shortcut;
use crate::context_menus::{
    build_component_context_menu, build_console_context_menu, build_dock_tab_context_menu,
    build_hierarchy_context_menu, build_project_context_menu, build_scene_context_menu,
    create_asset_entries, object_creation_entries, shading_mode_entries,
};
use crate::menu_engine::{item, item_ex, menu_popover, submenu, MenuEntry};
use crate::state::{
    AssetTypeFilter, ColorTarget, EditorLayout, EditorState, GameAspect, OpenMenu, UNITY_LAYERS,
    UNITY_TAGS,
};
use crate::workspace::{find_rect, TITLE_H};
use me_app::App;
use crate::state::audio;
use me_ecs::ParentEntity;
use me_physics::{BodyKind, RigidBody3D};
use me_render::{ExtractedScene, MeshRenderer, ShadowCastingMode};
use me_scene::TransactionLog;
use crate::inspector_actions::header;
use me_ui::icons::lucide as ic;
use me_ui::{UiNodeId, UiRect, UiTree};

const TAG_IDS: &[&str] = &["SetTag_0", "SetTag_1", "SetTag_2", "SetTag_3", "SetTag_4", "SetTag_5", "SetTag_6"];
const LAYER_IDS: &[&str] = &["SetLayer_0", "SetLayer_1", "SetLayer_2", "SetLayer_3", "SetLayer_4", "SetLayer_5", "SetLayer_6", "SetLayer_7"];

fn open_project(state: &EditorState) -> MenuEntry {
    use crate::external_project_ui::{OPEN_EXTERNAL, OPEN_NATIVE};
    let title = if state.external_projects.enabled() { "Open External Project…" } else { "Enable External Project Adapters…" };
    submenu("file-open-project", Some(ic::FOLDER_OPEN), "Open Project…", vec![
        item(OPEN_NATIVE, Some(ic::FOLDER_OPEN), "Open MEgine Project…", ""),
        item(OPEN_EXTERNAL, Some(ic::PACKAGE), title, ""),
    ])
}

fn preferences() -> MenuEntry { item(crate::external_project_ui::PREFERENCES, Some(ic::SETTINGS), "Preferences…", "") }

pub fn attach_active_popover(
    tree: &mut UiTree,
    root: UiNodeId,
    app: &mut App,
    state: &EditorState,
    win_w: f32,
    win_h: f32,
) {
    if let Some(host) = state.native_docks.popup_rect(state.ui_scale_factor) {
        crate::menu_engine::native::attach(tree, root, host, |tree| {
            attach_local_popover(tree, root, app, state, host.width, host.height);
        });
    } else {
        attach_local_popover(tree, root, app, state, win_w, win_h);
    }
}

fn attach_local_popover(
    tree: &mut UiTree,
    root: UiNodeId,
    app: &mut App,
    state: &EditorState,
    win_w: f32,
    win_h: f32,
) {
    if crate::physics_2d::material::picker::is_open(state) { return crate::physics_2d::material::picker::attach(tree, root, state, [win_w, win_h]); }
    if crate::render_texture_actions::is_open(state) { return crate::render_texture_actions::attach(tree, root, state, [win_w, win_h]); }
    if crate::localization_ui::attach_picker(tree, root, state, app, [win_w, win_h]) { return; }
    if crate::inspector_font_ui::picker::active(state) { return crate::inspector_font_ui::picker::attach(tree, root, state, app, win_w, win_h); }
    if crate::font_importer::attach(tree, root, state, win_w, win_h) { return; }
    if crate::inspector_camera_follow_2d::picker::is_open(state) { return crate::inspector_camera_follow_2d::picker::attach(tree, root, state, app, [win_w, win_h]); }
    if state.open_menu == OpenMenu::AudioClipPick { return audio::input::clip_popup(tree, root, state, app, [win_w, win_h]); }
    if state.open_menu == OpenMenu::ScriptDebugPopover { return crate::script_debug_ui::attach_popover(tree, root, state, win_w, win_h); }
    if matches!(state.open_menu, OpenMenu::ScriptAssetPick | OpenMenu::ScriptEntityPick | OpenMenu::ScriptSlotMenu) {
        crate::inspector_panel::script_input::attach_popup(tree, root, state, app, [win_w, win_h]);
        return;
    }
    use crate::inspector_panel::prefab;
    if prefab::prefab_ops::is_menu(state.open_menu) { return prefab::inspector_prefab_popup::attach(tree, root, app, state, [win_w, win_h]); }
    if crate::inspector_skin2d::swap::is_open(state) { return crate::inspector_skin2d::swap::attach(tree, root, state, app, [win_w, win_h]); }
    let has_sel = !state.multi_selected() && state.selected.is_some();
    let child_locked = state.selected.is_some_and(|entity| prefab::prefab_ops::child_locked(app, entity));
    let can_copy = has_sel && !state.is_playing;
    let has_clip = state.copied_entity.is_some() && !state.is_playing;
    let has_parent = !state.is_playing && state.selected_entities().iter().any(|&e| app.world.get::<ParentEntity>(e).is_some());
    let debug = app.world.resource::<ExtractedScene>().debug_mode;
    let mesh = crate::asset_db::material_inspector::preview(state).or_else(|| state.inspected_entity().and_then(|e| app.world.get::<MeshRenderer>(e)).copied());
    let tx_log = app.world.get_resource::<TransactionLog>();
    let history_label = |redo| {
        let action = if redo { "Redo" } else { "Undo" };
        if let Some((undo, forward)) = crate::asset_db::material_inspector::history(state)
            && (if redo { forward } else { undo })
            && !crate::asset_db::relocation::has_project_history(state, app, redo)
        {
            return (format!("{action} Material Edit"), !state.is_playing);
        }
        let label = tx_log.and_then(|log| if redo { log.last_redo_label() } else { log.last_undo_label() });
        (label.map_or_else(|| action.into(), |label| format!("{action} {label}")), !state.is_playing && label.is_some())
    };
    let (undo_lbl, can_undo) = history_label(false);
    let (redo_lbl, can_redo) = history_label(true);

    let mut search_focus = None;
    let (anchor, mut entries): (&str, Vec<MenuEntry>) = match state.open_menu {
        OpenMenu::PrefabOverrides | OpenMenu::PrefabRevertAll | OpenMenu::PrefabFieldContext | OpenMenu::PrefabComponentContext => return,
        OpenMenu::None | OpenMenu::ScriptDebugPopover | OpenMenu::ScriptAssetPick | OpenMenu::ScriptEntityPick | OpenMenu::ScriptSlotMenu => return,
        OpenMenu::CameraStack2D => return crate::inspector_camera_stack_2d::attach(tree, root, state, app, [win_w, win_h]),
        OpenMenu::ParticleCollisionLayers => return crate::inspector_particle_2d::collision::popup::attach(tree, root, state, app, [win_w, win_h]),
        OpenMenu::Physics3dLayers => return crate::inspector_components::physics_3d::attach(tree, root, state, app, [win_w, win_h]),
        OpenMenu::PhysicsLayers | OpenMenu::PhysicsAreaMenu | OpenMenu::PhysicsBodies | OpenMenu::Composite2DPicker => {
            crate::physics_2d::attach_popup(tree, root, state, app, [win_w, win_h]);
            return;
        }
        OpenMenu::AnchorPreset => {
            if let Some(anchor) = find_rect(tree, "RectAnchorPresetBtn") {
                let anchors = crate::inspector_2d::selection::shared_anchors(state, app);
                crate::inspector_2d::attach_anchor_presets(tree, root, state, anchors, anchor, [win_w, win_h]);
            }
            return;
        }
        OpenMenu::CanvasPicker if state.canvas_picker.as_deref() == Some(crate::inspector_camera_follow_2d::MENU) =>
            (crate::inspector_camera_follow_2d::MENU, crate::inspector_camera_follow_2d::picker::menu_entries(state, app)),
        OpenMenu::CanvasPicker if crate::rule_tile_variant::picker_open(state) => {
            (state.canvas_picker.as_deref().unwrap_or(""), crate::rule_tile_variant::visible_entries(state, [win_w, win_h]))
        }
        OpenMenu::CanvasPicker if matches!(state.canvas_picker.as_deref(), Some(crate::inspector_panel::trail::MENU | crate::inspector_panel::trail::LAYER)) => {
            let id = state.canvas_picker.as_deref().unwrap();
            (id, crate::inspector_panel::trail::popup_entries(state, app, id))
        }
        OpenMenu::CanvasPicker if matches!(state.canvas_picker.as_deref(), Some(crate::inspector_panel::line_renderer_2d::MENU | crate::inspector_panel::line_renderer_2d::LAYER)) => {
            let id = state.canvas_picker.as_deref().unwrap();
            (id, crate::inspector_panel::line_renderer_2d::popup_entries(state, app, id))
        }
        OpenMenu::CanvasPicker if state.canvas_picker.as_deref().is_some_and(|id| id.starts_with("Rig3d")) => {
            let Some((anchor, entries)) = crate::rig_3d::picker_entries(state, app, win_h) else { return };
            (anchor, entries)
        },
        OpenMenu::CanvasPicker => {
            if crate::inspector_2d::sprite_browser::active(state) {
                return crate::inspector_2d::sprite_browser::attach(tree, root, state, [win_w, win_h]);
            }
            let picker = state.canvas_picker.as_deref().unwrap_or("");
            if crate::inspector_raw_image::texture_picker::active(state) {
                crate::inspector_raw_image::texture_picker::size(state, [win_w, win_h]);
                if find_rect(tree, picker).is_none() { return; }
            }
            if crate::inspector_anim2d::blend::picker_open(state) { crate::inspector_anim2d::blend::size_picker(state, win_h); }
            if picker == crate::canvas_layout_actions::aspect::PICK && !crate::canvas_layout_actions::aspect::mode_in_view(state) { return; }
            if picker == crate::inspector_2d::text_overflow::PICK && !crate::inspector_2d::text_overflow::in_view(state) { return; }
            let anchor = if let Some(anchor) = crate::inspector_2d::inspector_ui_mask_actions::picker_anchor(state, picker) { anchor }
                else if picker == "RuleSpecificPicker" { state.rule_tile.condition_target.as_ref().map_or(picker, |(_, _, anchor)| anchor) }
                else if picker.starts_with("RigSourceMore_") { "Slot_RigSourceSprite" }
                else if picker.starts_with("Tl2dBoneMore_") { "Btn_Tl2dAddTrack" }
                else if picker.starts_with("Rule") { state.rule_tile.picker_anchor.as_deref().unwrap_or(picker) }
                else if matches!(picker, "SpriteAtlasAddSpriteBtn" | "SpriteAtlasAddFolderBtn") { "SpriteAtlasAddBtn" } else if picker.starts_with("TileFrameNewSourcePick_") { state.tile_asset_draft.picker_anchor.as_deref().unwrap_or(picker) } else { picker };
            let entries = crate::inspector_components::physics_3d::joint_menu_entries(state, app, picker)
                .or_else(|| crate::inspector_image_fill::gradient::picker_entries(state, app, picker))
                .unwrap_or_else(|| crate::inspector_2d_actions::picker_entries(state, app));
            (anchor, prefab::augment_component_entries(app, state, entries))
        },
        OpenMenu::Skin3dPicker => {
            let Some((anchor, entries)) = crate::skinning_3d::picker_entries(state, app, win_h) else { return };
            (anchor, entries)
        }
        OpenMenu::File if state.external_projects.active() => ("Menu_File", vec![open_project(state), item("ExternalExit", None, "Exit", "Alt+F4")]),
        OpenMenu::Edit if state.external_projects.active() => ("Menu_Edit", vec![preferences()]),
        OpenMenu::File => (
            "Menu_File",
            vec![
                item("ResetDefaultSceneBtn", Some(ic::FILE), "New Scene", "Ctrl+N"),
                item("New2DSceneBtn", Some(ic::FILE), "New 2D Scene", "Ctrl+Alt+N"),
                item_ex("OpenSceneBtn", Some(ic::FOLDER_OPEN), "Open Scene…", "Ctrl+O", crate::scene_document::open_recent::available(state), false),
                item_ex("OpenRecentBtn", None, "Open Recent…", "", crate::scene_document::open_recent::available(state), false),
                item("SaveSceneBtn", Some(ic::SAVE), if state.scene_document.prefab_document.is_some() { "Save Prefab Source" } else { "Save Scene" }, state.external_projects.preferences.shortcut_label(Shortcut::Save)),
                item_ex("SaveSceneAsBtn", Some(ic::SAVE), "Save Scene As…", "Ctrl+Shift+S", crate::scene_document::save_as::available(state), false),
                if state.scene_document.prefab_document.is_some() { item("ClosePrefabSourceBtn", None, "Return to Scene", "") }
                else { item_ex("ReloadSceneBtn", None, "Reload Scene", "", state.active_scene_path.is_some(), false) },
                open_project(state),
                item_ex(creator_import::ACTION, Some(ic::PACKAGE), "Import Creator Project / Assets…", "", creator_import::available(state), false),
                submenu(
                    "file-samples",
                    Some(ic::SPARKLES),
                    "Open Sample Scene",
                    vec![
                        item("LoadCanvas2DMvpBtn", Some(ic::LAYOUT_GRID), "Canvas 2D MVP", ""),
                        item("LoadPhysics2DMvpBtn", Some(ic::PACKAGE), "Physics 2D MVP", ""),
                        item("LoadPbrGalleryBtn", Some(ic::SHAPES), "PBR Showcase (Gallery)", ""),
                        item("LoadPbrCalibBtn", Some(ic::GRID_3X3), "PBR Showcase (Calibration)", ""),
                        MenuEntry::Separator,
                        item("LoadForestMorningBtn", Some(ic::GLOBE), "Pine Forest (Golden Morning)", ""),
                        item("LoadForestMistyBtn", Some(ic::FLAME), "Pine Forest (Misty Twilight)", ""),
                        MenuEntry::Separator,
                        item("LoadSunTempleBtn", Some(ic::SUN), "ORCA Sun Temple (Interior)", ""),
                        item("LoadSunTempleExtBtn", Some(ic::COMPASS), "ORCA Sun Temple (Exterior)", ""),
                        item("LoadBistroDayBtn", Some(ic::STAR), "ORCA Bistro (Daylight)", ""),
                        item("LoadBistroNightBtn", Some(ic::LIGHTBULB), "ORCA Bistro (Night)", ""),
                    ],
                ),
                MenuEntry::Separator,
                item("OpenBuildSettingsBtn", Some(ic::PACKAGE), "Build Settings...", "Ctrl+Shift+B"),
                MenuEntry::Separator,
                item("WinCloseBtn", None, "Exit", "Alt+F4"),
            ],
        ),
        OpenMenu::Edit => (
            "Menu_Edit",
            vec![
                item_ex("UndoButton", Some(ic::UNDO_2), undo_lbl, "Ctrl+Z", can_undo, false),
                item_ex("RedoButton", Some(ic::REDO_2), redo_lbl, "Ctrl+Y", can_redo, false),
                item("OpenUndoHistoryBtn", Some(ic::HISTORY), "Undo History...", ""),
                MenuEntry::Separator,
                item_ex("HierCutBtn", Some(ic::SCISSORS), "Cut", "Ctrl+X", can_copy && !child_locked, false),
                if crate::console_panel::focused(state) {
                    item_ex("ConsoleCopyMsgBtn", Some(ic::COPY), "Copy Message", "Ctrl+C", crate::console_panel::detail_entry(state).is_some(), false)
                } else { item_ex("HierCopyBtn", Some(ic::COPY), "Copy", "Ctrl+C", can_copy, false) },
                item_ex("HierPasteBtn", Some(ic::CLIPBOARD), "Paste", "Ctrl+V", has_clip, false),
                item_ex("HierDupBtn", Some(ic::COPY_PLUS), "Duplicate", "Ctrl+D", can_copy && !child_locked, false),
                item_ex("HierDelBtn", Some(ic::TRASH_2), "Delete", "Del", has_sel && !child_locked, false),
                MenuEntry::Separator,
                item("QuickSearchBtn", Some(ic::SEARCH), "Quick Search…", state.external_projects.preferences.shortcut_label(Shortcut::QuickSearch)),
                item_ex("InspFocusBtn", Some(ic::CROSSHAIR), "Frame Selected", "F", has_sel, false),
                MenuEntry::Separator,
                item_ex("PlayButton", Some(ic::PLAY), if state.is_playing { "Stop Play Mode" } else { "Play" }, state.external_projects.preferences.shortcut_label(Shortcut::Play), true, state.is_playing),
                item_ex("StopKeepPlayChangesBtn", Some(ic::CHECK), "Stop and Keep Changes", "", state.is_playing, false),
                item_ex("PauseButton", Some(ic::PAUSE), "Pause", state.external_projects.preferences.shortcut_label(Shortcut::Pause), true, state.is_paused),
                item("StepButton", Some(ic::ARROW_RIGHT), "Step Frame", state.external_projects.preferences.shortcut_label(Shortcut::Step)),
                MenuEntry::Separator,
                submenu("edit-script-debugger", Some(ic::TERMINAL), "Script Debugger", vec![
                    item("DbgOpenPopoverBtn", Some(ic::TERMINAL), "Session Settings", ""),
                    item("DbgToggleServiceBtn", Some(ic::CHECK), if state.code.debugger.port().is_some() { "Disable Server" } else { "Enable Server" }, ""),
                    item("DbgWriteLaunchJsonBtn", Some(ic::FILE_CODE_2), "Generate / Update launch.json", ""),
                ]),
                item("OpenProjectSettingsBtn", Some(ic::SETTINGS), "Project Settings...", ""),
                preferences(),
            ],
        ),
        OpenMenu::Assets => (
            "Menu_Assets",
            vec![
                submenu("assets-create", Some(ic::PLUS), "Create", create_asset_entries(state.is_playing)),
                MenuEntry::Separator,
                item("AssetRevealBtn", Some(ic::FOLDER_OPEN), "Show in Explorer", ""),
                item_ex("AssetOpenSelectedBtn", Some(ic::IMPORT), if state.selected_asset.as_deref().is_some_and(crate::asset_db::typed_material::is_asset) { "Inspect Material" } else { "Open / Import" }, "", state.selected_asset.is_some() && state.project_sprite_slice == 0, false),
                crate::asset_db::trash::delete_entry(state),
                crate::asset_db::trash::restore_entry(state),
                state.rename_menu_entry(),
                item("AssetCopyPathBtn", Some(ic::LINK), "Copy Path", "Ctrl+Alt+C"),
                MenuEntry::Separator,
                state.reimport_menu_entry(state.selected_asset.is_some() && state.project_sprite_slice == 0),
                crate::asset_db::transfer::menu(state),
                item("AssetRefreshBtn", Some(ic::REFRESH_CW), "Refresh", "Ctrl+R"),
                item_ex("AssetRefreshScriptSdkBtn", Some(ic::FILE_CODE_2), "Refresh TypeScript SDK", "", !state.is_playing, false),
                MenuEntry::Separator,
                item_ex("AssetFindRefsBtn", Some(ic::SEARCH), "Find References In Scene", "", state.selected_asset.as_deref().is_some_and(std::path::Path::is_file), false),
                item_ex("AssetFindProjectRefsBtn", Some(ic::SEARCH), "Find References In Project", "",
                    state.selected_asset.is_some() && !crate::project_panel::selection::has_foreign_target(state), false),
                item("AssetFindUnresolvedBtn", Some(ic::TRIANGLE_ALERT), "Find Unresolved Scene References", ""),
            ],
        ),
        OpenMenu::GameObject => {
            let mut entries = object_creation_entries(state, child_locked, OpenMenu::GameObject);
            entries.extend([
                MenuEntry::Separator,
                item_ex("AlignWithViewBtn", Some(ic::COMPASS), "Align With View", "Ctrl+Shift+F", state.can_move_selected_in_view(app), false),
                item_ex("MoveToViewBtn", Some(ic::LOCATE_FIXED), "Move To View", "Ctrl+Alt+F", state.can_move_selected_in_view(app), false),
                item_ex("ToggleActiveBtn", Some(ic::EYE), "Toggle Active State", "Alt+Shift+A", has_sel && !state.is_playing, false),
                item_ex("UnparentBtn", Some(ic::ARROW_LEFT), "Unparent", "", has_parent && !state.is_playing && !child_locked, false),
            ]);
            ("Menu_GameObject", entries)
        }
        OpenMenu::Component => (
            "Menu_Component",
            build_component_menu_tree(state, app, has_sel || state.multi_selected()),
        ),
        OpenMenu::Window => (
            "Menu_Window",
            vec![
                submenu(
                    "win-layouts",
                    Some(ic::COLUMNS_2),
                    "Layouts",
                    vec![
                        item_ex("Layout_Default", None, "Default", "", true, state.layout == EditorLayout::Default),
                        item_ex("Layout_TwoByThree", None, "2 by 3 (Dual Scene+Game)", "", true, state.layout == EditorLayout::TwoByThree),
                        item_ex("Layout_Tall", None, "Tall", "", true, state.layout == EditorLayout::Tall),
                        item_ex("Layout_Wide", None, "Wide", "", true, state.layout == EditorLayout::Wide),
                        item_ex("Layout_CodeChat", None, "Code + Chat", "", true, state.layout == EditorLayout::CodeChat),
                        MenuEntry::Separator,
                        item("LoadCustomLayoutBtn", Some(ic::FOLDER_OPEN), "Load Saved Layout", ""),
                        item("SaveCustomLayoutBtn", Some(ic::SAVE), "Save Layout", ""),
                        item("LayoutProfilesBtn", Some(ic::COLUMNS_2), "Manage Layouts...", ""),
                    ],
                ),
                submenu(
                    "win-panels",
                    Some(ic::LAYOUT_GRID),
                    "General",
                    vec![
                        item_ex("Win_Scene", Some(ic::GLOBE), "Scene", state.external_projects.preferences.shortcut_label(Shortcut::Scene), true, state.dock.is_tab_active("scene_view")),
                        item_ex("Win_Game", Some(ic::GAMEPAD_2), "Game", state.external_projects.preferences.shortcut_label(Shortcut::Game), true, state.dock.is_tab_active("game_view")),
                        item_ex("Win_Hierarchy", Some(ic::LIST), "Hierarchy", state.external_projects.preferences.shortcut_label(Shortcut::Hierarchy), true, state.dock.is_tab_active("hierarchy")),
                        item_ex("Win_Project", Some(ic::FOLDER), "Project", state.external_projects.preferences.shortcut_label(Shortcut::Project), true, state.dock.is_tab_active("project")),
                        item_ex("Win_TilePalette", Some(ic::LAYOUT_GRID), "Tile Palette", "", true, state.dock.is_tab_active(crate::tile_palette::ID)),
                        item_ex("Win_InputActions", Some(ic::GAMEPAD_2), "Input Actions", "", true, state.dock.is_tab_active(crate::state::input_actions_editor::ID)),
                        item_ex("Win_Inspector", Some(ic::SETTINGS), "Inspector", state.external_projects.preferences.shortcut_label(Shortcut::Inspector), true, state.dock.is_tab_active("inspector")),
                        item_ex("Win_Console", Some(ic::TERMINAL), "Console", state.external_projects.preferences.shortcut_label(Shortcut::Console), true, state.dock.is_tab_active("console")),
                        item_ex("Win_GitVcs", Some(ic::GIT_BRANCH), "Version Control (Git)", "", true, state.dock.is_tab_active(crate::git_vcs_ui::PANEL_ID)),
                        MenuEntry::Separator,
                        item_ex("ToggleActivityBarBtn", None, "Show Activity Strip", "", true, state.show_activity_bar),
                        item_ex("ToggleSidebarAssetsBtn", None, "Hierarchy Assets Split", "", true, state.show_sidebar_assets),
                    ],
                ),
                submenu(
                    "win-rendering",
                    Some(ic::SUN),
                    "Rendering",
                    vec![item_ex("Win_Lighting", Some(ic::SUN), "Lighting", "", true, state.dock.is_tab_active("lighting"))],
                ),
                submenu("win-ai", None, "AI", vec![item_ex("Win_Navigation", None, "Navigation", "", true, state.dock.is_tab_active("ai_navigation"))]),
                submenu("win-audio", Some(ic::MUSIC), "Audio", vec![item_ex("Win_AudioMixer", Some(ic::MUSIC), "Audio Mixer", "", true, state.dock.is_tab_active("audio_mixer"))]),
                submenu(
                    "win-analysis",
                    Some(ic::ACTIVITY),
                    "Analysis",
                    vec![item_ex("Win_Profiler", Some(ic::ACTIVITY), "Profiler", state.external_projects.preferences.shortcut_label(Shortcut::Profiler), true, state.dock.is_tab_active("profiler")),
                         item_ex("Win_FrameDebugger", Some(ic::LAYERS), "Frame Debugger", state.external_projects.preferences.shortcut_label(Shortcut::FrameDebugger), true, state.dock.is_tab_active("frame_debugger"))],
                ),
                submenu(
                    "win-sequencing",
                    Some(ic::HISTORY),
                    "Animation & Sequencing",
                    vec![
                        item_ex("Win_Timeline", Some(ic::HISTORY), "Timeline / Animation", state.external_projects.preferences.shortcut_label(Shortcut::Timeline), true, state.dock.is_tab_active("timeline")),
                        item_ex("Win_Animator", Some(ic::GIT_BRANCH), "Animator Controller", state.external_projects.preferences.shortcut_label(Shortcut::Animator), true, state.dock.is_tab_active("animator")),
                    ],
                ),
                item_ex("Win_Code", Some(ic::FILE_CODE_2), "Code Editor", "", true, state.dock.is_tab_active("code_editor")),
                item_ex("Win_Chat", Some(ic::SPARKLES), "AI Chat (Copilot)", "", true, state.dock.is_tab_active("copilot")),
                MenuEntry::Separator,
                item_ex("Win_MaximizeActivePanel", Some(ic::MAXIMIZE_2), "Maximize Active Panel", state.external_projects.preferences.shortcut_label(Shortcut::Maximize), true, state.dock.maximized.is_some()),
                MenuEntry::Separator,
                item("OpenProjectSettingsBtn", Some(ic::SETTINGS), "Project Settings...", ""),
                item(crate::package_preview::OPEN, Some(ic::PACKAGE), "Asset Packages...", ""),
                item("ExtensionsBtn", Some(ic::PACKAGE), "Extensions...", ""),
                item("OpenBuildSettingsBtn", Some(ic::PACKAGE), "Build Settings...", "Ctrl+Shift+B"),
                item("OpenUndoHistoryBtn", Some(ic::HISTORY), "Undo History...", ""),
            ],
        ),
        OpenMenu::Layout => (
            "LayoutMenuBtn",
            vec![
                item_ex("Layout_Default", Some(ic::COLUMNS_2), "Default", "", true, state.layout == EditorLayout::Default),
                item_ex("Layout_TwoByThree", Some(ic::LAYOUT_GRID), "2 by 3 (Scene + Game)", "", true, state.layout == EditorLayout::TwoByThree),
                item_ex("Layout_Tall", Some(ic::COLUMNS_2), "Tall", "", true, state.layout == EditorLayout::Tall),
                item_ex("Layout_Wide", Some(ic::MAXIMIZE_2), "Wide", "", true, state.layout == EditorLayout::Wide),
                item_ex("Layout_CodeChat", Some(ic::FILE_CODE_2), "Code + Chat", "", true, state.layout == EditorLayout::CodeChat),
                MenuEntry::Separator,
                item("LoadCustomLayoutBtn", Some(ic::FOLDER_OPEN), "Load Saved Layout", ""),
                item("SaveCustomLayoutBtn", Some(ic::SAVE), "Save Layout", ""),
                item("LayoutProfilesBtn", Some(ic::COLUMNS_2), "Manage Layouts...", ""),
            ],
        ),
        OpenMenu::Help => (
            "Menu_Help",
            vec![
                item("HelpAboutBtn", Some(ic::INFO), "About MEngine", ""),
                item("HelpShortcutsBtn", Some(ic::CIRCLE_HELP), "Unity Shortcuts Reference", ""),
            ],
        ),
        OpenMenu::Create => ("Hier_Create", object_creation_entries(state, child_locked, OpenMenu::Create)),
        OpenMenu::HierContext => ("__CONTEXT__", build_hierarchy_context_menu(app, state)),
        OpenMenu::ProjectContext => ("__CONTEXT__", build_project_context_menu(state)),
        OpenMenu::CompContext => {
            let existing = crate::canvas_layout_actions::context_entries(state, app).unwrap_or_else(|| build_component_context_menu(state, app));
            if crate::inspector_actions::components::current_owner(state, app).is_some() {
                ("__ANCHOR__", prefab::augment_component_entries(app, state, existing))
            } else {
                ("__ANCHOR__", vec![item_ex("CompCtx_Stale", None, "Reopen the component menu", "", false, false)])
            }
        }
        OpenMenu::InspectorFolds => ("__CONTEXT__", crate::inspector_actions::folds::entries(state, app).into()),
        OpenMenu::StaticFlagsPick => ("InspStaticFlagsBtn", crate::inspector_pro::actions::build_static_flags_menu(state, app)),
        OpenMenu::FieldContext => ("__CONTEXT__", crate::inspector_pro::actions::build_field_context_menu(state, app)),
        OpenMenu::ComponentPresets => ("__ANCHOR__", Vec::new()),
        OpenMenu::InspectorPanelMenu => {
            let anchor_id = if state.inspector_pro.active_tab.is_empty() || state.inspector_pro.active_tab == "inspector" {
                "InspPanelMenuBtn"
            } else {
                "__ANCHOR__"
            };
            (anchor_id, crate::inspector_pro::actions::build_panel_menu(state))
        }
        OpenMenu::SceneContext => ("__CONTEXT__", build_scene_context_menu(app, state)),
        OpenMenu::DockTabContext => ("__ANCHOR__", build_dock_tab_context_menu(state)),
        OpenMenu::ConsoleContext => ("__CONTEXT__", build_console_context_menu(state)),
        OpenMenu::AnimatorContext => ("__CONTEXT__", crate::context_menus::build_animator_context_menu(state)),
        OpenMenu::AddComponent | OpenMenu::MeshPick | OpenMenu::MaterialPick | OpenMenu::AnimationPick(_) | OpenMenu::TexturePick(_) => {
            let (entries, focus) = crate::component_search::entries(state, app);
            search_focus = focus;
            let anchor = match state.open_menu {
                OpenMenu::MeshPick => state.component_search.model_anchor.unwrap_or("InspMeshField"),
                OpenMenu::MaterialPick => "MaterialPickBtn",
                OpenMenu::AnimationPick(crate::state::CompKind::Animator) => "AnimatorPickBtn",
                OpenMenu::AnimationPick(_) => "TimelinePickBtn",
                OpenMenu::TexturePick(map) => map.button(),
                _ => "OpenAddCompBtn",
            };
            (anchor, entries)
        }
        OpenMenu::ShaderPick => {
            let editable = crate::asset_db::material_inspector::active(state)
                || state.inspected_entity().is_some_and(|owner| crate::inspector_actions::material::editable(state, app, owner))
                || state.multi_selected();
            let cur = mesh.filter(|m| crate::asset_db::material_inspector::active(state) || state.inspected_entities().iter().all(|&e|
                app.world.get::<MeshRenderer>(e).is_some_and(|other| other.shading_model == m.shading_model))).map(|m| m.shading_model);
            let entries = crate::inspector_actions::material::SHADERS.iter().enumerate().map(|(id, &label)| {
                item_ex(format!("Shader_{id}"), None, label, "", editable, cur == Some(id as u32))
            }).collect();
            ("CycleShaderBtn", entries)
        }
        OpenMenu::SurfaceShaderPick => ("SurfaceShaderPickBtn", crate::inspector_actions::material::surface_shader_entries(state, app)),
        OpenMenu::LightTypePick => {
            use crate::state::CompKind;
            let kind = state.context_comp.unwrap_or(CompKind::DirectionalLight);
            let anchor = match kind { CompKind::SpotLight => "SpotLightType", CompKind::PointLight => "PointLightType", _ => "DirLightType" };
            (anchor, crate::inspector_actions::multi_components::light_types(state, app, kind))
        }
        OpenMenu::ShadowModePick => {
            let cur = mesh.filter(|m| state.inspected_entities().iter().all(|&e|
                app.world.get::<MeshRenderer>(e).is_some_and(|other| other.cast_shadows == m.cast_shadows))).map(|m| m.cast_shadows);
            let editable = mesh.is_some() && (state.multi_selected() || state.inspected_entity().is_some_and(|owner|
                crate::inspector_actions::components::blocked(state, app, owner).is_empty()));
            (
                "ShadowModePickBtn",
                vec![
                    item_ex("ShadowMode_0", None, "Off", "", editable, cur == Some(ShadowCastingMode::Off)),
                    item_ex("ShadowMode_1", None, "On", "", editable, cur == Some(ShadowCastingMode::On)),
                    item_ex("ShadowMode_2", None, "Two Sided", "", editable, cur == Some(ShadowCastingMode::TwoSided)),
                    item_ex("ShadowMode_3", None, "Shadows Only", "", editable, cur == Some(ShadowCastingMode::ShadowsOnly)),
                ],
            )
        }
        OpenMenu::AlbedoTexPick | OpenMenu::NormalTexPick => {
            if crate::inspector_2d::sprite_browser::active(state) {
                crate::inspector_2d::sprite_browser::attach(tree, root, state, [win_w, win_h]);
            }
            return;
        }
        OpenMenu::ColorPicker => {
            let script_anchor = state.script_ui.preview.as_ref().map(|preview| preview.target.id());
            let anchor_id = match &state.color_target {
                Some(ColorTarget::BaseColor) => "OpenColor_Base",
                Some(ColorTarget::Emissive) => "OpenColor_Emissive",
                Some(ColorTarget::LightColor(_, crate::inspector_actions::light3d::LightKind::Directional)) => "OpenColor_DirLight",
                Some(ColorTarget::LightColor(_, crate::inspector_actions::light3d::LightKind::Point)) => "OpenColor_PointLight",
                Some(ColorTarget::DirectionalColor) => "OpenColor_Directional",
                Some(ColorTarget::SpotColor) => "OpenColor_Spot",
                Some(ColorTarget::CameraClear(_)) => "OpenColor_Camera",
                Some(ColorTarget::Canvas(target)) => target.trigger(),
                Some(ColorTarget::GraphicEffect(kind)) => kind.color(),
                Some(ColorTarget::ImageGradient(endpoint)) => endpoint.id(),
                Some(ColorTarget::Trail(field)) => field.id(),
                Some(ColorTarget::LineRenderer2D) => crate::inspector_panel::line_renderer_2d::COLOR,
                Some(ColorTarget::Timeline2dRgb) => "Btn_Tl2dRgb",
                Some(ColorTarget::ScriptField { .. }) => script_anchor.as_deref().unwrap_or("InspectorBody"),
                Some(ColorTarget::ParticleStart) => "Particle2DStartColor",
                Some(ColorTarget::ParticleGradient) => "Particle2DGradientColor",
                Some(ColorTarget::RuleTileTint) => "OpenColor_RuleTileTint",
                Some(ColorTarget::TileTint) => "OpenColor_TileTint",
                Some(ColorTarget::SunColor(_)) => "OpenColor_Sun",
                Some(ColorTarget::SkyColor(_)) => "OpenColor_Sky",
                Some(ColorTarget::FogColor) => "OpenColor_Fog",
                None => "InspectorBody",
            };
            let r = find_rect(tree, anchor_id).unwrap_or(UiRect { x: win_w - 340.0, y: 200.0, width: 120.0, height: 24.0 });
            attach_color_picker(tree, root, app, state, r, [win_w, win_h]);
            return;
        }
        OpenMenu::TagPick => {
            let cur = header::common(state, app, header::tag);
            let mut items = UNITY_TAGS
                .iter()
                .enumerate()
                .map(|(i, &lbl)| item_ex(TAG_IDS[i], Some(ic::TAG), lbl, "", true, cur == Some(lbl)))
                .collect();
            crate::state::tag_layers::append_tags(state, cur.unwrap_or(""), &mut items);
            ("InspTagPick", items)
        }
        OpenMenu::LayerPick => {
            let cur = header::common(state, app, header::layer);
            let mut items = UNITY_LAYERS
                .iter()
                .enumerate()
                .map(|(i, &(lid, lbl))| item_ex(LAYER_IDS[i], None, lbl, format!("Layer {lid}"), true, cur == Some(lid)))
                .collect();
            crate::state::tag_layers::append_layers(state, cur.unwrap_or(0), &mut items);
            ("InspLayerPick", items)
        }
        OpenMenu::BodyKindPick => {
            let editable = crate::inspector_actions::components::menu_blocked(state, app).is_empty();
            let cur = header::common(state, app, |app, e| app.world.get::<RigidBody3D>(e).map(|r| r.kind)).flatten();
            (
                "RbKindPickBtn",
                vec![
                    item_ex("RbKind_Dynamic", None, "Dynamic", "", editable, cur == Some(BodyKind::Dynamic)),
                    item_ex("RbKind_Fixed", None, "Static (Fixed)", "", editable, cur == Some(BodyKind::Fixed)),
                    item_ex("RbKind_Kinematic", None, "Kinematic", "", editable, cur == Some(BodyKind::KinematicPosition)),
                ],
            )
        }
        OpenMenu::ColliderShapePick => {
            let editable = crate::inspector_actions::components::menu_blocked(state, app).is_empty();
            ("ColShapePickBtn", crate::inspector_components::physics_3d::advanced::geometry::shape_entries(state, app, editable))
        }
        OpenMenu::AudioClipPick => return,
        OpenMenu::AudioBusPick => ("AudioBusPickBtn", audio::Bus::ALL.into_iter().map(|bus| {
            let id = format!("AudioBusPick_{}", bus.label());
            let current = state.inspected_entity().and_then(|e| audio::actions::source(app, e)).is_some_and(|source| source.bus == bus);
            item_ex(&id, Some(ic::ACTIVITY), if bus == audio::Bus::Sfx { "Sfx (Default)" } else { bus.label() }, "", true, current)
        }).collect()),
        OpenMenu::AudioLoadTypePick => ("AudioImportLoadTypePickBtn", audio::LoadType::ALL.into_iter().enumerate().map(|(i, kind)| {
            let id = format!("AudioImportType_{i}");
            let current = state.audio.draft.as_ref().and_then(|draft| draft.settings).is_some_and(|settings| settings.load_type == kind);
            item_ex(&id, None, kind.label(), "", !state.is_playing, current)
        }).collect()),
        OpenMenu::ProjectCreate => ("ProjCreateBtn", create_asset_entries(state.is_playing)),
        OpenMenu::ProjectFavorites => (crate::project_panel::favorites::BUTTON, crate::project_panel::favorites::entries(state)),
        OpenMenu::ProjectTypeFilter => {
            let cur = state.project_type_filter;
            (
                "ProjTypeFilterBtn",
                vec![
                    item_ex("ProjType_All", None, "All Types", "", true, cur == AssetTypeFilter::All),
                    MenuEntry::Separator,
                    item_ex("ProjType_Models", Some(ic::BOX), "Models", "", true, cur == AssetTypeFilter::Models),
                    item_ex("ProjType_Textures", Some(ic::IMAGE), "Textures", "", true, cur == AssetTypeFilter::Textures),
                    item_ex("ProjType_Sprites", Some(ic::IMAGE), "Sprites", "", true, cur == AssetTypeFilter::Sprites),
                    item_ex("ProjType_Scenes", Some(ic::FLAME), "Scenes", "", true, cur == AssetTypeFilter::Scenes),
                    item_ex("ProjType_Materials", Some(ic::CIRCLE), "Materials", "", true, cur == AssetTypeFilter::Materials),
                    item_ex("ProjType_Scripts", Some(ic::FILE_CODE_2), "Scripts", "", true, cur == AssetTypeFilter::Scripts),
                    item_ex("ProjType_Fonts", Some('\u{e197}'), "Fonts", "", true, cur == AssetTypeFilter::Fonts),
                    item_ex("ProjType_Localization", Some(ic::GLOBE), "Localization", "", true, cur == AssetTypeFilter::Localization),
                    item_ex("ProjType_Audio", Some(ic::MUSIC), "Audio", "", true, cur == AssetTypeFilter::Audio),
                ],
            )
        }
        OpenMenu::Shading => ("ShadingBtn", shading_mode_entries(debug)),
        OpenMenu::SceneGizmoTypes => ("SceneGizmoTypesBtn", crate::viewport_scene::gizmo_types::entries(state)),
        OpenMenu::LocalePreview => ("__ANCHOR__", crate::localization_preview::entries(state)),
        OpenMenu::GameCamera => ("GameDisplayLbl", crate::game_input::camera::entries(app, state)),
        OpenMenu::GameCanvasWarnings => {
            let button = crate::viewport_tabs::canvas_warnings::BADGE;
            if find_rect(tree, button).is_none() { return; }
            (button, crate::viewport_tabs::canvas_warnings::entries(app, state, win_h))
        }
        OpenMenu::GameAspect => (
            "GameAspectBtn",
            vec![
                item_ex("Aspect_Free", None, "Free Aspect", "", true, state.game_aspect == GameAspect::Free),
                item_ex("Aspect_16x9", None, "16:9 Aspect", "", true, state.game_aspect == GameAspect::Ratio16x9),
                item_ex("Aspect_16x10", None, "16:10 Aspect", "", true, state.game_aspect == GameAspect::Ratio16x10),
                item_ex("Aspect_4x3", None, "4:3 Aspect", "", true, state.game_aspect == GameAspect::Ratio4x3),
                item_ex("Aspect_9x16", None, "9:16 Portrait", "", true, state.game_aspect == GameAspect::Ratio9x16),
                MenuEntry::Separator,
                item_ex("GameSize720p", None, "1280 × 720", "", true, state.game_aspect == GameAspect::Fixed([1280, 720])),
                item_ex("GameSize1080p", None, "1920 × 1080", "", true, state.game_aspect == GameAspect::Fixed([1920, 1080])),
                item_ex("GameSizePortrait", None, "1080 × 1920", "", true, state.game_aspect == GameAspect::Fixed([1080, 1920])),
                item("GameSizeCustom", None, "Custom resolution…", ""),
                MenuEntry::Separator,
                submenu("game-preview-camera", Some(ic::VIDEO), "Camera output", crate::game_input::camera::entries(app, state)),
                crate::game_input::safe_area::menu(&app.world),
            ],
        ),
    };

    if entries.is_empty() && matches!(anchor, crate::inspector_2d::text_overflow::PICK | crate::physics_2d::interpolation::PICK) { return; }
    let r = if anchor == "__CONTEXT__" {
        UiRect { x: state.context_pos[0], y: state.context_pos[1], width: 0.0, height: 0.0 }
    } else if anchor == "__ANCHOR__" {
        if state.context_anchor_id.is_empty() {
            UiRect { x: state.context_pos[0], y: state.context_pos[1], width: 0.0, height: 0.0 }
        } else {
            find_rect(tree, &state.context_anchor_id)
                .unwrap_or(UiRect { x: state.context_pos[0], y: state.context_pos[1], width: 0.0, height: 0.0 })
        }
    } else {
        find_rect(tree, anchor).unwrap_or(UiRect { x: 100.0, y: TITLE_H, width: 0.0, height: 0.0 })
    };
    let shared_component_menu = matches!(state.open_menu, OpenMenu::AddComponent | OpenMenu::Component)
        && crate::inspector_actions::multi_components::targets(state).len() > 1;
    if state.multi_selected() && !shared_component_menu { crate::scene_ops::multi_selection::disable_single_targets(&mut entries); }
    let (entries, search_focus) = if state.open_menu == OpenMenu::AddComponent && search_focus.is_none() {
        crate::component_search::presentation(state, entries, win_h)
    } else { (entries, search_focus) };
    if matches!(state.open_menu, OpenMenu::AddComponent | OpenMenu::MeshPick) {
        crate::component_search::remember_focus(state, search_focus.as_deref());
    }
    menu_popover(tree, state, root, [r.x, r.y, r.width, r.height], [win_w, win_h], entries, search_focus.as_deref());
    crate::inspector_actions::components::mark_popup(tree, root, state);
    if let Some(marker) = hierarchy_marker(state)
        .or_else(|| crate::project_panel::favorites::context_marker(state))
        .or_else(|| crate::component_search::popup_marker(state))
        .or_else(|| crate::inspector_raw_image::texture_picker::marker(state))
        .or_else(|| crate::inspector_particle_2d::flipbook_actions::marker(state))
        .or_else(|| crate::inspector_event_trigger::picker_marker(state))
        .or_else(|| crate::inspector_skin2d::picker_marker(state))
        .or_else(|| mesh_material_popup_marker(state))
    {
        let id = tree.spawn(marker, me_ui::WidgetKind::Panel, me_ui::UiStyle {
            absolute_pos: Some([0.0; 2]), width: Some(0.0), height: Some(0.0),
            hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(root, id);
    }
}

fn mesh_material_popup_marker(state: &EditorState) -> Option<String> {
    let (menu, owner) = state.skin_ui.mesh_menu_owner?;
    (matches!(menu, OpenMenu::ShaderPick | OpenMenu::ShadowModePick | OpenMenu::SurfaceShaderPick)
        && state.open_menu == menu && state.inspected_entity() == Some(owner))
        .then(|| format!("MeshMaterialPopup::{menu:?}::{}", owner.to_bits()))
}

pub(crate) fn mesh_material_item_current(tree: &UiTree, state: &mut EditorState, name: &str) -> bool {
    let menu = if name.starts_with("Shader_") {
        OpenMenu::ShaderPick
    } else if name.starts_with("SurfaceShader_") {
        OpenMenu::SurfaceShaderPick
    } else if name.starts_with("ShadowMode_") {
        OpenMenu::ShadowModePick
    } else {
        return true;
    };
    if state.open_menu != menu { return false; }
    if menu != OpenMenu::SurfaceShaderPick && (crate::asset_db::material_inspector::active(state) || state.inspected_entities().len() > 1) {
        return true;
    }
    let Some(marker) = mesh_material_popup_marker(state) else {
        state.close_menus();
        return false;
    };
    // Rows keep their command names across selections. The published tree must
    // also belong to the object that opened the live picker.
    find_rect(tree, &marker).is_some()
}

// A queued pointer press can still carry the hit tree of a dismissed popup.
// Edit, GameObject and both Hierarchy menus can target the active selection.
pub(crate) fn hierarchy_menu(menu: OpenMenu) -> bool {
    matches!(menu, OpenMenu::HierContext | OpenMenu::Create | OpenMenu::Edit | OpenMenu::GameObject)
}

fn hierarchy_marker(state: &EditorState) -> Option<String> {
    hierarchy_menu(state.open_menu).then(|| {
        let bits: Vec<_> = state.selected_entities().iter().map(|e| e.to_bits()).collect();
        format!("HierarchyTarget::{:?}::{bits:?}", state.open_menu)
    })
}

fn hierarchy_target_command(name: &str) -> bool {
    crate::scene_ops::create::menu_kind(name).is_some() || crate::scene_ops::multi_selection::single_target(name) || matches!(name,
        "HierDupBtn" | "HierCopyBtn" | "HierCutBtn" | "HierDelBtn"
        | "HierPasteBtn" | "HierPasteChildBtn" | "UnparentBtn" | "CreateParentBtn"
    )
}

pub(crate) fn hierarchy_item_current(tree: &UiTree, point: [f32; 2], state: &EditorState, name: &str) -> bool {
    if !hierarchy_target_command(name) { return true; }
    let rendered = tree.iter().find_map(|(_, node)| {
        node.name.starts_with("HierarchyTarget::").then_some(node.name.as_str())
    });
    // Shared commands are also available outside these popups.
    let hierarchy_only = name.starts_with("Hier");
    if !hierarchy_only && crate::controls_ctx::region_at(tree, point[0], point[1],
        &["ActivePopoverMenu", "ActiveSubPopoverMenu", "ActiveNestedPopoverMenu"]).is_none() {
        return true;
    }
    match rendered {
        Some(rendered) => hierarchy_marker(state).as_deref() == Some(rendered),
        None => !hierarchy_only && !(state.open_menu == OpenMenu::HierContext && crate::scene_ops::create::menu_kind(name).is_some()),
    }
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn add_component_entries(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    crate::component_search::entries(state, app).0
}

pub(crate) fn build_component_menu_tree(state: &EditorState, app: &App, enabled: bool) -> Vec<MenuEntry> {
    use crate::state::CompKind;
    let add = |id, icon, kind| crate::inspector_actions::multi_components::entry(state, app, id, icon, kind);
    let scripts = crate::inspector_panel::script_input::menu_entry(state, app);
    let from_inspector = state.open_menu == OpenMenu::AddComponent;
    let target = state.component_menu_target();
    let command = if from_inspector { "InspAddParticle2D" } else { crate::particle_2d_ops::ATTACH };
    let effects = crate::particle_2d_ops::component_menu(state, app, target, command);
    let audio = submenu("audio", Some(ic::MUSIC), "Audio", vec![add("AddComp_AudioSrc", ic::MUSIC, CompKind::AudioSource), add("AddComp_AudioLst", ic::BELL, CompKind::AudioListener)]);
    if !enabled {
        let follow = || crate::inspector_camera_follow_2d::actions::entry(state, app, None);
        return vec![submenu("comp-render-2d", Some(ic::IMAGE), "Rendering 2D", vec![crate::inspector_sorting_group::actions::add_entry(&app.world, target, state.is_playing, false), crate::inspector_ik2d::add_menu_item(app, state, false), follow()]), submenu("comp-render", Some(ic::SUN), "Rendering", vec![follow()]), scripts, crate::nav_actions::component_menu(app, state, target), crate::inspector_components::physics_3d::component_menu(state, app, target), crate::physics_2d::component_menu(state, app), effects, audio, item_ex("AddComp_Mesh", Some(ic::HEXAGON), "Select a GameObject first", "", false, false)];
    }
    let mut entries = vec![
        scripts,
        submenu(
            "comp-mesh",
            Some(ic::HEXAGON),
            "Mesh",
            vec![add("AddComp_Mesh", ic::HEXAGON, CompKind::MeshRenderer)],
        ),
        submenu(
            "comp-render",
            Some(ic::SUN),
            "Rendering",
            {
                let mut render_items = vec![
                    add("AddComp_Camera", ic::VIDEO, CompKind::Camera),
                    item_ex(crate::inspector_lod_group::ADD_COMPONENT, Some(ic::LAYERS), "LOD Group", "",
                        target.is_some_and(|entity| crate::inspector_actions::components::blocked(state, app, entity).is_empty()
                            && app.world.get::<me_render::LodGroup>(entity).is_none()), false),
                    crate::inspector_post_process_volume::add_entry(state, app, target),
                    crate::inspector_reflection_probe::add_entry(state, app, target),
                    crate::inspector_camera_follow_2d::actions::entry(state, app, target),
                    add("AddComp_DirLight", ic::SUN, CompKind::DirectionalLight),
                    add("AddComp_Light", ic::LIGHTBULB, CompKind::PointLight),
                    add("AddComp_SpotLight", ic::LIGHTBULB, CompKind::SpotLight),
                ];
                render_items.extend(crate::inspector_environment_3d::component_menu_entries(app, state, target, enabled));
                render_items.extend(crate::inspector_terrain_3d::component_menu_entries(app, state, target, enabled));
                render_items
            },
        ),
        crate::nav_actions::component_menu(app, state, target),
        crate::inspector_wave12_actions::ai_component_menu(app, state, target, enabled),
        crate::inspector_wave13::networking_component_menu(app, state, target, enabled),
        crate::inspector_components::physics_3d::component_menu(state, app, target),
        submenu("comp-physics-w12", Some(ic::BOX), "Physics (Advanced)", crate::inspector_wave12_actions::physics_component_entries(app, state, target)),
        audio,
        submenu(
            "comp-anim",
            Some(ic::ACTIVITY),
            "Animation",
            vec![
                add("AddComp_Timeline", ic::HISTORY, CompKind::Timeline),
                item_ex(crate::inspector_timeline_director::ADD_COMP_BTN, Some(ic::HISTORY), "Timeline Director", "",
                    !state.is_playing && target.is_some_and(|e| !state.locked_entities.contains(&e.to_bits()) && app.world.get::<me_scene::TimelineDirector>(e).is_none()), false),
                item_ex("AddComp_AnimationPlayer2D", Some(ic::HISTORY), "Animation Player 2D", "",
                    !state.is_playing && target.is_some_and(|e| !state.locked_entities.contains(&e.to_bits()) && app.world.get::<me_scene::AnimationPlayer2D>(e).is_none()), false),
                add("AddComp_Animator", ic::GIT_BRANCH, CompKind::Animator),
            ],
        ),
    ];
    entries.push(effects);
    entries.push(crate::physics_2d::component_menu(state, app));
    entries.extend(crate::canvas_menus::component_entries(app, target, enabled, state));
    if from_inspector {
        entries.push(crate::inspector_panel::trail::add_entry(state, app));
        entries.push(crate::inspector_panel::line_renderer_2d::add_entry(state, app));
    }
    if let Some(target) = target {
        let reason = crate::inspector_actions::components::blocked(state, app, target);
        if !reason.is_empty() { crate::component_search::disable_items(&mut entries, reason); }
    }
    crate::inspector_actions::multi_components::filter_menu(&mut entries, state, app);
    if from_inspector && let Some(kind) = crate::inspector_actions::components::paste_as_new::batch_kind(state, app) {
        entries.push(item("CompCtx_PasteNew", Some(ic::CLIPBOARD), &format!("Paste {} As New", kind.label()), ""));
    }
    entries
}

pub(crate) fn asset_entries(state: &EditorState, mesh: Option<&MeshRenderer>, maps: Option<&me_scene::MaterialMaps>, skin: Option<&me_render::SkinnedMesh3D>, query: &str) -> Vec<MenuEntry> {
    let map = match state.open_menu { OpenMenu::TexturePick(map) => Some(map), _ => None };
    let (prefix, icon) = match state.open_menu {
        OpenMenu::MeshPick => ("SkinMesh", ic::HEXAGON),
        OpenMenu::AnimationPick(crate::state::CompKind::Animator) => ("PickAnimator", ic::GIT_BRANCH),
        OpenMenu::AnimationPick(_) => ("PickTimeline", ic::ACTIVITY),
        OpenMenu::TexturePick(map) => (map.prefix(), ic::IMAGE),
        _ => ("PickMaterial", ic::CIRCLE),
    };
    let selected = if state.open_menu == OpenMenu::MeshPick { skin.map(|skin| skin.model_path.as_str()) }
        else { map.and_then(|map| maps?.get_map(map)).map(|reference| state.project_textures.resolved(reference).path.as_str()) };
    let query = query.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    let matches = |text: &str| words.iter().all(|word| text.contains(word));
    let mut files = Vec::new();
    let accepts = |e: &crate::state::DiskAssetEntry| match state.open_menu {
        OpenMenu::MeshPick => !e.is_dir && crate::inspector_skinned_3d::is_model(&e.path),
        OpenMenu::AnimationPick(kind) => !e.is_dir && crate::asset_db::animation::kind(&e.path) == Some(kind),
        OpenMenu::TexturePick(_) => e.is_material_texture(),
        _ => e.is_material(),
    };
    for (idx, e) in state.asset_index.iter().enumerate().filter(|(_, e)| accepts(e)) {
        let path = state.rel_path(&e.path);
        if words.is_empty() || matches(&path.to_lowercase()) { files.push((e.name.as_str(), path, idx)); }
    }
    files.sort_unstable();
    let mut out = Vec::with_capacity(files.len() + 1);
    if let Some(map) = map {
        let none = map.empty_label();
        if matches(&none.to_lowercase()) { out.push(item_ex(format!("{prefix}_None"), Some(ic::X), none, "", true, selected.is_none() && mesh.is_some_and(|m| map.layer(m) == 0))); }
    }
    for (name, path, idx) in files {
        let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
        out.push(item_ex(format!("{prefix}_Asset_{idx}"), Some(icon), name, dir, true, selected == Some(path.as_str())));
    }
    out
}
