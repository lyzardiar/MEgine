//! Unity-aligned top menu bar popovers, Layout menu, Hierarchy `+` menu, Add Component menu,
//! and Scene/Game viewport picker popovers.

use crate::color_picker::attach_color_picker;
use crate::kit::{self, item, MenuEntry};
use crate::state::{
    AssetTypeFilter, BottomTab, ColorTarget, EditorLayout, EditorState, GameAspect, OpenMenu,
    RightTab, ViewportTab, UNITY_LAYERS, UNITY_TAGS,
};
use crate::workspace::{find_rect, TITLE_H};
use me_app::App;
use me_audio::AudioSource;
use me_ecs::ParentEntity;
use me_physics::{BodyKind, Collider3D, ColliderShape3D, RigidBody3D};
use me_render::{DebugViewMode, ExtractedScene, MeshRenderer};
use me_scene::{SceneLayer, SceneTag, TransactionLog};
use me_ui::icons::lucide as ic;
use me_ui::{UiNodeId, UiRect, UiTree};

const TAG_IDS: &[&str] = &["SetTag_0", "SetTag_1", "SetTag_2", "SetTag_3", "SetTag_4", "SetTag_5", "SetTag_6"];
const LAYER_IDS: &[&str] = &["SetLayer_0", "SetLayer_1", "SetLayer_2", "SetLayer_3", "SetLayer_4", "SetLayer_5", "SetLayer_6", "SetLayer_7"];

pub fn attach_active_popover(
    tree: &mut UiTree,
    root: UiNodeId,
    app: &App,
    state: &EditorState,
    win_w: f32,
    win_h: f32,
) {
    let has_sel = state.selected.is_some();
    let has_parent = state
        .selected
        .is_some_and(|e| app.world.get::<ParentEntity>(e).is_some());
    let debug = app.world.resource::<ExtractedScene>().debug_mode;
    let mesh = state.selected.and_then(|e| app.world.get::<MeshRenderer>(e)).copied();
    let tx_log = app.world.get_resource::<TransactionLog>();
    let undo_lbl = tx_log
        .and_then(|l| l.last_undo_label())
        .map(|s| format!("Undo {s}"))
        .unwrap_or_else(|| "Undo".into());
    let redo_lbl = tx_log
        .and_then(|l| l.last_redo_label())
        .map(|s| format!("Redo {s}"))
        .unwrap_or_else(|| "Redo".into());
    let can_undo = tx_log.is_some_and(|l| l.undo_len() > 0);
    let can_redo = tx_log.is_some_and(|l| l.redo_len() > 0);

    let (anchor, entries): (&str, Vec<MenuEntry<'_>>) = match state.open_menu {
        OpenMenu::None => return,
        OpenMenu::File => (
            "Menu_File",
            vec![
                item("ResetDefaultSceneBtn", Some(ic::FILE), "New Scene", "Ctrl+N"),
                item("LoadSunTempleBtn", Some(ic::FOLDER_OPEN), "Open Sample: Sun Temple", ""),
                MenuEntry::Separator,
                item("SaveSceneBtn", Some(ic::SAVE), "Save", "Ctrl+S"),
                MenuEntry::Separator,
                item("OpenBuildSettingsBtn", Some(ic::PACKAGE), "Build Settings...", "Ctrl+Shift+B"),
                MenuEntry::Separator,
                item("WinCloseBtn", None, "Exit", "Alt+F4"),
            ],
        ),
        OpenMenu::Edit => (
            "Menu_Edit",
            vec![
                MenuEntry::Item { id: "UndoButton", icon: Some(ic::UNDO_2), label: &undo_lbl, shortcut: "Ctrl+Z", enabled: can_undo, checked: false },
                MenuEntry::Item { id: "RedoButton", icon: Some(ic::REDO_2), label: &redo_lbl, shortcut: "Ctrl+Y", enabled: can_redo, checked: false },
                item("OpenUndoHistoryBtn", Some(ic::HISTORY), "Undo History", ""),
                MenuEntry::Separator,
                MenuEntry::Item { id: "HierDupBtn", icon: Some(ic::COPY), label: "Duplicate", shortcut: "Ctrl+D", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "HierDelBtn", icon: Some(ic::TRASH_2), label: "Delete", shortcut: "Del", enabled: has_sel, checked: false },
                MenuEntry::Separator,
                MenuEntry::Item { id: "InspFocusBtn", icon: Some(ic::CROSSHAIR), label: "Frame Selected", shortcut: "F", enabled: has_sel, checked: false },
                MenuEntry::Separator,
                MenuEntry::Item { id: "PlayButton", icon: Some(ic::PLAY), label: if state.is_playing { "Stop Play Mode" } else { "Play" }, shortcut: "Ctrl+P", enabled: true, checked: state.is_playing },
                MenuEntry::Item { id: "PauseButton", icon: Some(ic::PAUSE), label: "Pause", shortcut: "Ctrl+Shift+P", enabled: true, checked: state.is_paused },
                item("StepButton", Some(ic::ARROW_RIGHT), "Step Frame", "Ctrl+Alt+P"),
                MenuEntry::Separator,
                item("OpenProjectSettingsBtn", Some(ic::SETTINGS), "Project Settings...", ""),
            ],
        ),
        OpenMenu::Assets => (
            "Menu_Assets",
            vec![
                item("AssetCreate_Folder", Some(ic::FOLDER), "Create Folder", ""),
                item("AssetCreate_Scene", Some(ic::FLAME), "Create Scene", ""),
                item("AssetCreate_Material", Some(ic::CIRCLE), "Create Material", ""),
                item("AssetCreate_Script", Some(ic::FILE_CODE_2), "Create JS Script", ""),
                MenuEntry::Separator,
                item("AssetRefreshBtn", Some(ic::REFRESH_CW), "Refresh", "Ctrl+R"),
                item("AssetRevealBtn", Some(ic::FOLDER_OPEN), "Show in Explorer", ""),
            ],
        ),
        OpenMenu::GameObject => (
            "Menu_GameObject",
            vec![
                item("CreateEmptyBtn", Some(ic::BOX), "Create Empty", "Ctrl+Shift+N"),
                MenuEntry::Item { id: "CreateChildBtn", icon: Some(ic::PLUS), label: "Create Empty Child", shortcut: "Alt+Shift+N", enabled: has_sel, checked: false },
                MenuEntry::Separator,
                item("CreateCubeBtn", Some(ic::BOX), "3D Object: Cube", ""),
                item("CreateSphereBtn", Some(ic::CIRCLE), "3D Object: Sphere", ""),
                item("CreatePlaneBtn", Some(ic::SQUARE), "3D Object: Plane", ""),
                item("CreatePhysicsBoxBtn", Some(ic::PACKAGE), "3D Object: Physics Cube", ""),
                MenuEntry::Separator,
                item("CreateDirLightBtn", Some(ic::SUN), "Light: Directional Light", ""),
                item("CreateLightBtn", Some(ic::LIGHTBULB), "Light: Point Light", ""),
                item("CreateCameraBtn", Some(ic::VIDEO), "Camera", ""),
                item("CreateAudioBtn", Some(ic::MUSIC), "Audio: Audio Source", ""),
                MenuEntry::Separator,
                MenuEntry::Item { id: "AlignWithViewBtn", icon: Some(ic::CROSSHAIR), label: "Align With View", shortcut: "Ctrl+Shift+F", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "MoveToViewBtn", icon: Some(ic::LOCATE_FIXED), label: "Move To View", shortcut: "Ctrl+Alt+F", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "ToggleActiveBtn", icon: Some(ic::EYE), label: "Toggle Active State", shortcut: "Alt+Shift+A", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "UnparentBtn", icon: Some(ic::ARROW_LEFT), label: "Unparent", shortcut: "", enabled: has_parent, checked: false },
            ],
        ),
        OpenMenu::Component => (
            "Menu_Component",
            vec![
                MenuEntry::Item { id: "AddComp_Mesh", icon: Some(ic::HEXAGON), label: "Mesh: Mesh Renderer", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "AddComp_Camera", icon: Some(ic::VIDEO), label: "Rendering: Camera", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "AddComp_DirLight", icon: Some(ic::SUN), label: "Rendering: Directional Light", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "AddComp_Light", icon: Some(ic::LIGHTBULB), label: "Rendering: Point Light", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Separator,
                MenuEntry::Item { id: "AddComp_RigidBody", icon: Some(ic::PACKAGE), label: "Physics: Rigidbody 3D", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "AddComp_BoxCol", icon: Some(ic::BOX), label: "Physics: Box Collider", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "AddComp_SphereCol", icon: Some(ic::CIRCLE), label: "Physics: Sphere Collider", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "AddComp_CapsuleCol", icon: Some(ic::SHAPES), label: "Physics: Capsule Collider", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Separator,
                MenuEntry::Item { id: "AddComp_AudioSrc", icon: Some(ic::MUSIC), label: "Audio: Audio Source", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "AddComp_AudioLst", icon: Some(ic::BELL), label: "Audio: Audio Listener", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "AddComp_Timeline", icon: Some(ic::ACTIVITY), label: "Animation: Timeline Player", shortcut: "", enabled: has_sel, checked: false },
            ],
        ),
        OpenMenu::Window => (
            "Menu_Window",
            vec![
                MenuEntry::Item { id: "VpTab_Scene", icon: Some(ic::GLOBE), label: "Scene", shortcut: "Ctrl+1", enabled: true, checked: state.viewport_tab == ViewportTab::Scene },
                MenuEntry::Item { id: "VpTab_Game", icon: Some(ic::GAMEPAD_2), label: "Game", shortcut: "Ctrl+2", enabled: true, checked: state.viewport_tab == ViewportTab::Game },
                MenuEntry::Separator,
                MenuEntry::Item { id: "ToggleSidebarBtn", icon: Some(ic::LIST), label: "Hierarchy", shortcut: "Ctrl+B", enabled: true, checked: state.show_sidebar },
                MenuEntry::Item { id: "ToggleSidebarAssetsBtn", icon: Some(ic::FOLDER), label: "Sidebar Assets Split", shortcut: "", enabled: true, checked: state.show_sidebar_assets },
                MenuEntry::Separator,
                MenuEntry::Item { id: "Win_Project", icon: Some(ic::FILES), label: "Project", shortcut: "", enabled: true, checked: state.show_bottom && state.bottom_tab == BottomTab::Project },
                MenuEntry::Item { id: "Win_Console", icon: Some(ic::TERMINAL), label: "Console", shortcut: "Ctrl+Shift+C", enabled: true, checked: state.show_bottom && state.bottom_tab == BottomTab::Console },
                MenuEntry::Item { id: "Win_Profiler", icon: Some(ic::ACTIVITY), label: "Analysis: Profiler", shortcut: "Ctrl+7", enabled: true, checked: state.show_bottom && state.bottom_tab == BottomTab::Profiler },
                MenuEntry::Item { id: "Win_Timeline", icon: Some(ic::HISTORY), label: "Animation: Timeline", shortcut: "", enabled: true, checked: state.show_bottom && state.bottom_tab == BottomTab::Timeline },
                MenuEntry::Separator,
                MenuEntry::Item { id: "Win_Inspector", icon: Some(ic::SETTINGS), label: "Inspector", shortcut: "", enabled: true, checked: state.show_right && state.right_tab == RightTab::Inspector },
                MenuEntry::Item { id: "Win_Lighting", icon: Some(ic::SUN), label: "Rendering: Lighting", shortcut: "", enabled: true, checked: state.show_right && state.right_tab == RightTab::Lighting },
                MenuEntry::Item { id: "Win_Chat", icon: Some(ic::SPARKLES), label: "AI Copilot", shortcut: "", enabled: true, checked: state.show_right && state.right_tab == RightTab::Chat },
                MenuEntry::Separator,
                item("OpenProjectSettingsBtn", Some(ic::SETTINGS), "Project Settings...", ""),
                item("OpenBuildSettingsBtn", Some(ic::PACKAGE), "Build Settings...", "Ctrl+Shift+B"),
                item("OpenUndoHistoryBtn", Some(ic::HISTORY), "Undo History", ""),
            ],
        ),
        OpenMenu::Layout => (
            "LayoutMenuBtn",
            vec![
                MenuEntry::Item { id: "Layout_Default", icon: Some(ic::COLUMNS_2), label: "Default", shortcut: "", enabled: true, checked: state.layout == EditorLayout::Default },
                MenuEntry::Item { id: "Layout_TwoByThree", icon: Some(ic::LAYOUT_GRID), label: "2 by 3", shortcut: "", enabled: true, checked: state.layout == EditorLayout::TwoByThree },
                MenuEntry::Item { id: "Layout_Tall", icon: Some(ic::COLUMNS_2), label: "Tall", shortcut: "", enabled: true, checked: state.layout == EditorLayout::Tall },
                MenuEntry::Item { id: "Layout_Wide", icon: Some(ic::MAXIMIZE_2), label: "Wide", shortcut: "", enabled: true, checked: state.layout == EditorLayout::Wide },
            ],
        ),
        OpenMenu::Help => (
            "Menu_Help",
            vec![
                item("HelpAboutBtn", Some(ic::INFO), "About MEngine", ""),
                item("HelpShortcutsBtn", Some(ic::CIRCLE_HELP), "Unity Shortcuts Reference", ""),
            ],
        ),
        OpenMenu::Create => (
            "Hier_Create",
            vec![
                item("CreateEmptyBtn", Some(ic::BOX), "Create Empty", ""),
                MenuEntry::Item { id: "CreateChildBtn", icon: Some(ic::PLUS), label: "Create Empty Child", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Separator,
                item("CreateCubeBtn", Some(ic::BOX), "3D Cube", ""),
                item("CreateSphereBtn", Some(ic::CIRCLE), "3D Sphere", ""),
                item("CreatePlaneBtn", Some(ic::SQUARE), "3D Plane", ""),
                item("CreatePhysicsBoxBtn", Some(ic::PACKAGE), "Physics Cube", ""),
                MenuEntry::Separator,
                item("CreateDirLightBtn", Some(ic::SUN), "Directional Light", ""),
                item("CreateLightBtn", Some(ic::LIGHTBULB), "Point Light", ""),
                item("CreateCameraBtn", Some(ic::VIDEO), "Camera", ""),
                item("CreateAudioBtn", Some(ic::MUSIC), "Audio Source", ""),
            ],
        ),
        OpenMenu::HierContext => (
            "__CONTEXT__",
            vec![
                MenuEntry::Item { id: "HierRenameBtn", icon: Some(ic::FILE_TEXT), label: "Rename", shortcut: "F2", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "HierDupBtn", icon: Some(ic::COPY), label: "Duplicate", shortcut: "Ctrl+D", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "HierDelBtn", icon: Some(ic::TRASH_2), label: "Delete", shortcut: "Del", enabled: has_sel, checked: false },
                MenuEntry::Separator,
                MenuEntry::Item { id: "ToggleActiveBtn", icon: Some(ic::EYE), label: "Toggle Active", shortcut: "Alt+Shift+A", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "CreateChildBtn", icon: Some(ic::PLUS), label: "Create Empty Child", shortcut: "", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "UnparentBtn", icon: Some(ic::ARROW_LEFT), label: "Unparent", shortcut: "", enabled: has_parent, checked: false },
                MenuEntry::Item { id: "InspFocusBtn", icon: Some(ic::CROSSHAIR), label: "Focus", shortcut: "F", enabled: has_sel, checked: false },
                MenuEntry::Separator,
                item("CreateEmptyBtn", Some(ic::BOX), "Create Empty", ""),
                item("CreateCubeBtn", Some(ic::BOX), "3D Object: Cube", ""),
                item("CreateSphereBtn", Some(ic::CIRCLE), "3D Object: Sphere", ""),
                item("CreateLightBtn", Some(ic::LIGHTBULB), "Light: Point Light", ""),
            ],
        ),
        OpenMenu::AddComponent => (
            "OpenAddCompBtn",
            vec![
                item("AddComp_Mesh", Some(ic::HEXAGON), "MeshRenderer", ""),
                item("AddComp_Camera", Some(ic::VIDEO), "Camera", ""),
                item("AddComp_DirLight", Some(ic::SUN), "DirectionalLight", ""),
                item("AddComp_Light", Some(ic::LIGHTBULB), "PointLight", ""),
                MenuEntry::Separator,
                item("AddComp_RigidBody", Some(ic::PACKAGE), "Rigidbody 3D", ""),
                item("AddComp_BoxCol", Some(ic::BOX), "Box Collider", ""),
                item("AddComp_SphereCol", Some(ic::CIRCLE), "Sphere Collider", ""),
                item("AddComp_CapsuleCol", Some(ic::SHAPES), "Capsule Collider", ""),
                MenuEntry::Separator,
                item("AddComp_AudioSrc", Some(ic::MUSIC), "Audio Source", ""),
                item("AddComp_AudioLst", Some(ic::BELL), "Audio Listener", ""),
                item("AddComp_Timeline", Some(ic::ACTIVITY), "Timeline Player", ""),
            ],
        ),
        OpenMenu::MeshPick => {
            let cur = mesh.map(|m| m.mesh_id).unwrap_or(u32::MAX);
            (
                "InspMeshField",
                vec![
                    MenuEntry::Item { id: "MatMesh_0", icon: Some(ic::BOX), label: "Cube", shortcut: "", enabled: true, checked: cur == 0 },
                    MenuEntry::Item { id: "MatMesh_1", icon: Some(ic::CIRCLE), label: "Sphere", shortcut: "", enabled: true, checked: cur == 1 },
                    MenuEntry::Item { id: "MatMesh_2", icon: Some(ic::SQUARE), label: "Plane", shortcut: "", enabled: true, checked: cur == 2 },
                ],
            )
        }
        OpenMenu::ShaderPick => {
            let cur = mesh.map(|m| m.shading_model).unwrap_or(u32::MAX);
            (
                "CycleShaderBtn",
                vec![
                    MenuEntry::Item { id: "Shader_0", icon: None, label: "Standard PBR", shortcut: "", enabled: true, checked: cur == 0 },
                    MenuEntry::Item { id: "Shader_1", icon: None, label: "Toon", shortcut: "", enabled: true, checked: cur == 1 },
                    MenuEntry::Item { id: "Shader_2", icon: None, label: "Unlit", shortcut: "", enabled: true, checked: cur == 2 },
                ],
            )
        }
        OpenMenu::ColorPicker => {
            let anchor_id = match state.color_target {
                Some(ColorTarget::BaseColor) => "OpenColor_Base",
                Some(ColorTarget::Emissive) => "OpenColor_Emissive",
                Some(ColorTarget::LightColor) => "OpenColor_Light",
                Some(ColorTarget::CameraClear) => "OpenColor_Camera",
                Some(ColorTarget::SunColor) => "OpenColor_Sun",
                Some(ColorTarget::SkyColor) => "OpenColor_Sky",
                None => "RightPanel",
            };
            let r = find_rect(tree, anchor_id).unwrap_or(UiRect { x: win_w - 340.0, y: 200.0, width: 120.0, height: 24.0 });
            attach_color_picker(tree, root, app, state, r, [win_w, win_h]);
            return;
        }
        OpenMenu::TagPick => {
            let cur = state.inspected_entity().and_then(|e| app.world.get::<SceneTag>(e)).map(|t| t.0.as_str()).unwrap_or("Untagged");
            let items: Vec<MenuEntry<'_>> = UNITY_TAGS
                .iter()
                .enumerate()
                .map(|(i, &lbl)| MenuEntry::Item {
                    id: TAG_IDS[i],
                    icon: Some(ic::TAG),
                    label: lbl,
                    shortcut: "",
                    enabled: true,
                    checked: cur == lbl || (cur.is_empty() && i == 0),
                })
                .collect();
            ("InspTagPick", items)
        }
        OpenMenu::LayerPick => {
            let cur = state.inspected_entity().and_then(|e| app.world.get::<SceneLayer>(e)).map(|l| l.0).unwrap_or(0);
            let items: Vec<MenuEntry<'_>> = UNITY_LAYERS
                .iter()
                .enumerate()
                .map(|(i, &(lid, lbl))| MenuEntry::Item {
                    id: LAYER_IDS[i],
                    icon: None,
                    label: lbl,
                    shortcut: "",
                    enabled: true,
                    checked: cur == lid,
                })
                .collect();
            ("InspLayerPick", items)
        }
        OpenMenu::BodyKindPick => {
            let cur = state.inspected_entity().and_then(|e| app.world.get::<RigidBody3D>(e)).map(|r| r.kind);
            (
                "RbKindPickBtn",
                vec![
                    MenuEntry::Item { id: "RbKind_Dynamic", icon: None, label: "Dynamic", shortcut: "", enabled: true, checked: cur == Some(BodyKind::Dynamic) },
                    MenuEntry::Item { id: "RbKind_Fixed", icon: None, label: "Static (Fixed)", shortcut: "", enabled: true, checked: cur == Some(BodyKind::Fixed) },
                    MenuEntry::Item { id: "RbKind_Kinematic", icon: None, label: "Kinematic", shortcut: "", enabled: true, checked: cur == Some(BodyKind::KinematicPosition) },
                ],
            )
        }
        OpenMenu::ColliderShapePick => {
            let cur = state.inspected_entity().and_then(|e| app.world.get::<Collider3D>(e)).map(|c| c.shape);
            (
                "ColShapePickBtn",
                vec![
                    MenuEntry::Item { id: "ColShape_Box", icon: Some(ic::BOX), label: "Box Collider", shortcut: "", enabled: true, checked: matches!(cur, Some(ColliderShape3D::Cuboid { .. })) },
                    MenuEntry::Item { id: "ColShape_Sphere", icon: Some(ic::CIRCLE), label: "Sphere Collider", shortcut: "", enabled: true, checked: matches!(cur, Some(ColliderShape3D::Ball { .. })) },
                    MenuEntry::Item { id: "ColShape_Capsule", icon: Some(ic::SHAPES), label: "Capsule Collider", shortcut: "", enabled: true, checked: matches!(cur, Some(ColliderShape3D::CapsuleY { .. })) },
                ],
            )
        }
        OpenMenu::AudioClipPick => {
            let cur = state.inspected_entity().and_then(|e| app.world.get::<AudioSource>(e)).map(|s| s.clip_id.as_str()).unwrap_or("");
            (
                "AudioClipPickBtn",
                vec![
                    MenuEntry::Item { id: "AudioClip_chime", icon: Some(ic::MUSIC), label: "chime (built-in)", shortcut: "", enabled: true, checked: cur == "chime" },
                    MenuEntry::Item { id: "AudioClip_beep", icon: Some(ic::MUSIC), label: "beep (built-in)", shortcut: "", enabled: true, checked: cur == "beep" },
                ],
            )
        }
        OpenMenu::ProjectCreate => (
            "ProjCreateBtn",
            vec![
                item("AssetCreate_Folder", Some(ic::FOLDER), "Folder", ""),
                MenuEntry::Separator,
                item("AssetCreate_Scene", Some(ic::FLAME), "Scene (.mscene.ron)", ""),
                item("AssetCreate_Material", Some(ic::CIRCLE), "Material (.mat.ron)", ""),
                item("AssetCreate_Script", Some(ic::FILE_CODE_2), "JS Script (.js)", ""),
            ],
        ),
        OpenMenu::ProjectTypeFilter => {
            let cur = state.project_type_filter;
            (
                "ProjTypeFilterBtn",
                vec![
                    MenuEntry::Item { id: "ProjType_All", icon: None, label: "All Types", shortcut: "", enabled: true, checked: cur == AssetTypeFilter::All },
                    MenuEntry::Separator,
                    MenuEntry::Item { id: "ProjType_Models", icon: Some(ic::BOX), label: "Models", shortcut: "", enabled: true, checked: cur == AssetTypeFilter::Models },
                    MenuEntry::Item { id: "ProjType_Textures", icon: Some(ic::IMAGE), label: "Textures", shortcut: "", enabled: true, checked: cur == AssetTypeFilter::Textures },
                    MenuEntry::Item { id: "ProjType_Scenes", icon: Some(ic::FLAME), label: "Scenes", shortcut: "", enabled: true, checked: cur == AssetTypeFilter::Scenes },
                    MenuEntry::Item { id: "ProjType_Materials", icon: Some(ic::CIRCLE), label: "Materials", shortcut: "", enabled: true, checked: cur == AssetTypeFilter::Materials },
                    MenuEntry::Item { id: "ProjType_Scripts", icon: Some(ic::FILE_CODE_2), label: "Scripts", shortcut: "", enabled: true, checked: cur == AssetTypeFilter::Scripts },
                    MenuEntry::Item { id: "ProjType_Audio", icon: Some(ic::MUSIC), label: "Audio", shortcut: "", enabled: true, checked: cur == AssetTypeFilter::Audio },
                ],
            )
        }
        OpenMenu::ProjectContext => {
            let has_asset = state.selected_asset.is_some();
            (
                "__CONTEXT__",
                vec![
                    item("AssetCreate_Folder", Some(ic::FOLDER), "Create Folder", ""),
                    item("AssetCreate_Scene", Some(ic::FLAME), "Create Scene", ""),
                    item("AssetCreate_Material", Some(ic::CIRCLE), "Create Material", ""),
                    item("AssetCreate_Script", Some(ic::FILE_CODE_2), "Create JS Script", ""),
                    MenuEntry::Separator,
                    MenuEntry::Item { id: "AssetOpenSelectedBtn", icon: Some(ic::IMPORT), label: "Open / Import", shortcut: "", enabled: has_asset, checked: false },
                    MenuEntry::Item { id: "AssetDupBtn", icon: Some(ic::COPY), label: "Duplicate", shortcut: "", enabled: has_asset, checked: false },
                    MenuEntry::Item { id: "AssetDelBtn", icon: Some(ic::TRASH_2), label: "Delete", shortcut: "", enabled: has_asset, checked: false },
                    MenuEntry::Separator,
                    item("AssetRevealBtn", Some(ic::FOLDER_OPEN), "Show in Explorer", ""),
                    item("AssetRefreshBtn", Some(ic::REFRESH_CW), "Refresh", "Ctrl+R"),
                ],
            )
        }
        OpenMenu::Shading => (
            "ShadingBtn",
            vec![
                MenuEntry::Item { id: "ViewMode_Lit", icon: None, label: "Shaded (Lit)", shortcut: "1", enabled: true, checked: debug == DebugViewMode::Lit },
                MenuEntry::Item { id: "ViewMode_Wireframe", icon: None, label: "Wireframe", shortcut: "4", enabled: true, checked: debug == DebugViewMode::Wireframe },
                MenuEntry::Item { id: "ViewMode_Normal", icon: None, label: "Normals", shortcut: "2", enabled: true, checked: debug == DebugViewMode::Normal },
                MenuEntry::Item { id: "ViewMode_Albedo", icon: None, label: "Albedo", shortcut: "3", enabled: true, checked: debug == DebugViewMode::Albedo },
                MenuEntry::Item { id: "ViewMode_Depth", icon: None, label: "Depth", shortcut: "5", enabled: true, checked: debug == DebugViewMode::Depth },
                MenuEntry::Item { id: "ViewMode_Overdraw", icon: None, label: "Overdraw", shortcut: "6", enabled: true, checked: debug == DebugViewMode::Overdraw },
            ],
        ),
        OpenMenu::GameAspect => (
            "GameAspectBtn",
            vec![
                MenuEntry::Item { id: "Aspect_Free", icon: None, label: "Free Aspect", shortcut: "", enabled: true, checked: state.game_aspect == GameAspect::Free },
                MenuEntry::Item { id: "Aspect_16x9", icon: None, label: "16:9 Aspect", shortcut: "", enabled: true, checked: state.game_aspect == GameAspect::Ratio16x9 },
                MenuEntry::Item { id: "Aspect_16x10", icon: None, label: "16:10 Aspect", shortcut: "", enabled: true, checked: state.game_aspect == GameAspect::Ratio16x10 },
                MenuEntry::Item { id: "Aspect_4x3", icon: None, label: "4:3 Aspect", shortcut: "", enabled: true, checked: state.game_aspect == GameAspect::Ratio4x3 },
                MenuEntry::Item { id: "Aspect_9x16", icon: None, label: "9:16 Portrait", shortcut: "", enabled: true, checked: state.game_aspect == GameAspect::Ratio9x16 },
            ],
        ),
    };
    let r = if anchor == "__CONTEXT__" {
        UiRect { x: state.context_pos[0], y: state.context_pos[1], width: 0.0, height: 0.0 }
    } else {
        find_rect(tree, anchor).unwrap_or(UiRect { x: 100.0, y: TITLE_H, width: 0.0, height: 0.0 })
    };
    kit::menu_popover(tree, state, root, [r.x, r.y, r.width, r.height], [win_w, win_h], &entries);
}
