//! Wave 3A Inspector Pro command handlers, menu builders, and field right-click routing.

use super::field_menu::{FieldContextTarget, build_field_context_entries, canonical_property_path, default_field_value};
use super::{extended_menu, presets, toolbar};
use crate::inspector_actions::{components, field_ops, folds, transforms};
use crate::menu_engine::{MenuEntry, item_ex, submenu};
use crate::state::{CompKind, EditorState, FocusedInput, OpenMenu};
use me_app::App;
use me_scene::{CanvasComponentEdit, SceneOp, SceneStaticFlags, TransactionBatch};
use me_ui::icons::lucide as ic;

const CANVAS_FOLD_IDS: &[&str] = &[
    crate::inspector_lod_group::HEADER,
    crate::inspector_decal::FOLD,
    crate::inspector_reflection_probe::FOLD,
    crate::inspector_post_process_volume::FOLD,
    "Fold_Rect",
    crate::inspector_2d::canvas_renderer::FOLD,
    "Fold_Sprite",
    "Fold_Canvas",
    "Fold_CanvasScaler",
    "Fold_UiImage",
    "Fold_UiText",
    "Fold_UiButton",
    "Fold_UiNavigation",
    "Fold_CanvasGroup",
    "Fold_UiMask",
    "Fold_SpriteMask2D",
    "Fold_UiRawImage",
    "Fold_SpriteShape2D",
    "Fold_SortingGroup",
    "Fold_UiVirtualList",
    "Fold_RectMask2D",
    "Fold_ScrollRect",
    "Fold_UiInputField",
    "Fold_UiSlider",
    "Fold_UiScrollbar",
    "Fold_UiToggle",
    "Fold_UiToggleGroup",
    "Fold_UiDropdown",
    "Fold_UiDragSource",
    "Fold_UiDropZone",
    "Fold_EventTrigger",
    "Fold_LayoutElement",
    "Fold_LayoutGroup",
    "Fold_ContentSizeFitter",
    "Fold_AspectRatioFitter",
    "Fold_AnimPlayer2D",
    "Fold_Light2D",
    "Fold_ShadowCaster2D",
    "Fold_NavSurface3D",
    "Fold_NavAgent3D",
    "Fold_NavLink3D",
    "Fold_NavObstacle3D",
    "Fold_NetworkObject3D",
    "Fold_NetworkTransform3D",
    "Fold_Tilemap",
    "Fold_Grid2D",
    "Fold_TilemapCollider2D",
    "Fold_SkinSwapRoot",
    "Fold_SpriteSkin2D",
    "Fold_SpriteIk2D",
    "Fold_FixedJoint3D",
    "Fold_HingeJoint3D",
    "Fold_DistanceJoint3D",
    "Fold_SpringJoint3D",
    "Fold_PrismaticJoint3D",
    "Fold_ConfigurableJoint3D",
    crate::inspector_ragdoll_3d::FOLD,
    crate::inspector_components::physics_3d::advanced::FOLD,
    "Fold_P3Geometry",
    "P2FoldBody",
    "P2FoldCollider",
    "P2FoldComposite",
    "P2FoldFixedJoint",
    "P2FoldHingeJoint",
    "P2FoldDistanceJoint",
    "P2FoldSpringJoint",
    "P2FoldPrismaticJoint",
    "P2FoldOneWay",
    "P2FoldAreaForce",
    "P2FoldSurfaceEffector",
    "P2FoldConstantForce",
    "P2FoldBuoyancyEffector",
    "P2FoldRelativeJoint",
];

pub(crate) fn preset_kind_slug(kind: CompKind) -> Option<&'static str> {
    Some(match kind {
        CompKind::Transform => "Transform",
        CompKind::DirectionalLight => "DirectionalLight",
        CompKind::PointLight => "PointLight",
        CompKind::SpotLight => "SpotLight",
        CompKind::Camera => "Camera3D",
        CompKind::AudioSource => "AudioSource",
        CompKind::UiText => "UiText",
        CompKind::UiImage => "UiImage",
        _ => return None,
    })
}

pub(crate) fn build_panel_menu(state: &EditorState) -> Vec<MenuEntry> {
    let tab_id = if state.inspector_pro.active_tab.is_empty() { "inspector" } else { state.inspector_pro.active_tab.as_str() };
    let is_debug = state.inspector_pro.debug_mode_for(tab_id);
    let is_locked = if tab_id == "inspector" {
        state.inspector_locked
    } else {
        state.inspector_pro.secondary_locked(tab_id)
    };
    let can_add = state.dock.next_secondary_inspector_id().is_some();
    let lock_cmd = if tab_id == "inspector" { "InspLockBtn".into() } else { format!("InspSecondaryLockBtn_{tab_id}") };
    vec![
        item_ex("InspPanelMenu_AddTab", Some(ic::PLUS), "Add Inspector Tab", if can_add { "" } else { "Max 4 tabs" }, can_add, false),
        MenuEntry::Separator,
        item_ex("InspPanelMenu_ToggleDebug", Some(ic::SETTINGS), if is_debug { "Normal Mode" } else { "Debug Mode" }, "", true, is_debug),
        item_ex(lock_cmd, Some(if is_locked { ic::LOCK } else { ic::LOCK_OPEN }), if is_locked { "Unlock" } else { "Lock" }, "", true, is_locked),
        MenuEntry::Separator,
        item_ex("InspPanelMenu_ExpandAll", Some(ic::CHEVRON_DOWN), "Expand All Components", "", true, false),
        item_ex("InspPanelMenu_CollapseAll", Some(ic::CHEVRON_RIGHT), "Collapse All Components", "", true, false),
        item_ex("InspPanelMenu_ResetOrder", Some(ic::ROTATE_CCW), "Reset Inspector Order", "", true, false),
    ]
}

pub(crate) fn common_static_flags(state: &EditorState, app: &App) -> Option<u8> {
    common_static_flags_for(state.inspected_entities(), app)
}

pub(crate) fn common_static_flags_for(targets: &[me_ecs::Entity], app: &App) -> Option<u8> {
    let (&first, rest) = targets.split_first()?;
    let read = |e| {
        if let Some(flags) = app.world.get::<SceneStaticFlags>(e) {
            flags.0 & SceneStaticFlags::EVERYTHING
        } else if app.world.get::<me_scene::SceneStatic>(e).is_some_and(|s| s.0) {
            SceneStaticFlags::EVERYTHING
        } else {
            SceneStaticFlags::NOTHING
        }
    };
    let mask = read(first);
    rest.iter().all(|&e| read(e) == mask).then_some(mask)
}

pub(crate) fn build_static_flags_menu(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    toolbar::build_static_flags_entries(common_static_flags(state, app))
}

pub(crate) fn build_field_context_menu(state: &EditorState, _app: &App) -> Vec<MenuEntry> {
    let Some(target) = &state.inspector_pro.field_context_target else {
        return vec![item_ex("FieldMenu_None", None, "No field selected", "", false, false)];
    };
    let has_clip = !state.clipboard_text.trim().is_empty()
        || crate::inspector_panel::script_console::paste_text().is_some_and(|s| !s.trim().is_empty());
    build_field_context_entries(target, has_clip, Vec::new())
}

pub(crate) fn open_field_context(state: &mut EditorState, app: &App, name: &str, cursor: [f32; 2]) -> bool {
    let is_field = name.starts_with("Scrub_")
        || name.starts_with("Slider_")
        || name.starts_with("CanvasEdit_");
    if !is_field {
        return false;
    }
    let Some(path) = canonical_property_path(name) else {
        return false;
    };
    let current = field_ops::read_field_display_value(state, app, name).unwrap_or_default();
    let default = default_field_value(name)
        .or_else(|| name.strip_suffix("_Val").and_then(default_field_value))
        .or_else(|| name.strip_prefix("Scrub_").and_then(default_field_value))
        .map(str::to_owned);
    let targets = state.inspected_entities();
    let editable = !state.is_playing
        && !targets.is_empty()
        && targets.iter().all(|e| !state.locked_entities.contains(&e.to_bits()));
    state.inspector_pro.field_context_target = Some(FieldContextTarget {
        node_id: name.to_owned(),
        property_path: path,
        current_value: current,
        default_value: default,
        editable,
    });
    state.focus_panel = crate::state::FocusPanel::Inspector;
    state.context_anchor_id.clear();
    state.context_pos = cursor;
    state.menu_navigation.reset();
    state.open_menu = OpenMenu::FieldContext;
    true
}

pub(crate) fn append_component_extras(
    entries: &mut Vec<MenuEntry>,
    state: &EditorState,
    _app: &App,
    kind: CompKind,
    editable: bool,
) {
    if kind == CompKind::Transform {
        entries.splice(
            1..1,
            [
                item_ex("CompCtx_CopyPos", Some(ic::COPY), "Copy Position", "", true, false),
                item_ex("CompCtx_CopyRot", Some(ic::COPY), "Copy Rotation", "", true, false),
                item_ex("CompCtx_CopyScale", Some(ic::COPY), "Copy Scale", "", true, false),
                item_ex("CompCtx_PastePos", Some(ic::CLIPBOARD), "Paste Position", "", editable, false),
                item_ex("CompCtx_PasteRot", Some(ic::CLIPBOARD), "Paste Rotation", "", editable, false),
                item_ex("CompCtx_PasteScale", Some(ic::CLIPBOARD), "Paste Scale", "", editable, false),
                MenuEntry::Separator,
            ],
        );
    }
    entries.push(MenuEntry::Separator);
    entries.push(item_ex("CompCtx_CopyPath", Some(ic::LINK), "Copy Component Path", "", true, false));
    if let Some(slug) = preset_kind_slug(kind) {
        let mut preset_items = vec![
            item_ex("CompCtx_SavePreset", Some(ic::SAVE), "Save Preset...", "", true, false),
        ];
        let saved = presets::list_presets(&state.project_root, slug);
        if !saved.is_empty() {
            preset_items.push(MenuEntry::Separator);
            for name in saved {
                preset_items.push(item_ex(
                    format!("CompPresetLoad_{name}"),
                    Some(ic::PACKAGE),
                    name,
                    "",
                    editable,
                    false,
                ));
            }
        }
        entries.push(submenu("comp-presets", Some(ic::PACKAGE), "Component Presets", preset_items));
    }
}

pub(crate) fn is_command(name: &str) -> bool {
    matches!(
        name,
        "InspDebugModeBtn"
            | "InspToolbarDebug"
            | "InspPanelMenuBtn"
            | "InspPanelMenu_AddTab"
            | "InspPanelMenu_ToggleDebug"
            | "InspPanelMenu_ExpandAll"
            | "InspPanelMenu_CollapseAll"
            | "InspPanelMenu_ResetOrder"
            | "InspToolbarExpandAll"
            | "InspToolbarCollapseAll"
            | "InspSearchBox"
            | "InspSearchClear"
            | "InspTransformSpaceBtn"
            | "InspStaticFlagsBtn"
            | "CompCtx_CopyPos"
            | "CompCtx_CopyRot"
            | "CompCtx_CopyScale"
            | "CompCtx_PastePos"
            | "CompCtx_PasteRot"
            | "CompCtx_PasteScale"
            | "CompCtx_CopyPath"
            | "CompCtx_SavePreset"
            | "FieldMenu_CopyValue"
            | "FieldMenu_PasteValue"
            | "FieldMenu_ResetDefault"
            | "FieldMenu_CopyPath"
            | "StaticFlag_Nothing"
            | "StaticFlag_Everything"
    ) || name.starts_with("InspSecondaryLockBtn_")
        || name.starts_with("InspDebugModeBtn_")
        || name.starts_with("InspPanelMenuBtn_")
        || name.starts_with("InspSearchBox_")
        || name.starts_with("InspSearchClear_")
        || name.starts_with("InspToolbarCollapseAll_")
        || name.starts_with("InspToolbarExpandAll_")
        || name.starts_with("InspToolbarDebug_")
        || name.starts_with("StaticFlag_")
        || name.starts_with("CompPresetLoad_")
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    state.inspector_pro.prune_closed_mut(&state.dock);
    if let Some(tab_id) = name.strip_prefix("InspSecondaryLockBtn_") {
        let targets = state.selected_entities().to_vec();
        let asset_path = state.selected_asset.clone();
        let tab = state.inspector_pro.secondary_mut(tab_id);
        tab.locked = !tab.locked;
        if tab.locked {
            tab.locked_entities = targets;
            tab.locked_asset_path = asset_path;
            tab.locked_asset = None;
        } else {
            tab.locked_entities.clear();
            tab.locked_asset_path = None;
            tab.locked_asset = None;
        }
        state.inspector_pro.bump_cache();
        return true;
    }
    if let Some(tab_id) = name.strip_prefix("InspDebugModeBtn_").or_else(|| name.strip_prefix("InspToolbarDebug_")) {
        let debug = state.inspector_pro.toggle_debug_mode(tab_id);
        state.status_message = if debug { "Inspector: Debug Mode" } else { "Inspector: Normal Mode" }.into();
        return true;
    }
    if let Some(tab_id) = name.strip_prefix("InspPanelMenuBtn_") {
        state.inspector_pro.active_tab = tab_id.to_owned();
        state.context_anchor_id = name.into();
        state.submenu_id = None;
        state.menu_navigation.reset();
        state.open_menu = OpenMenu::InspectorPanelMenu;
        return true;
    }
    if let Some(tab_id) = name.strip_prefix("InspSearchBox_") {
        state.inspector_pro.active_tab = tab_id.to_owned();
        state.focused_input = FocusedInput::InspectorSearch;
        state.focus_panel = crate::state::FocusPanel::Inspector;
        state.inspector_pro.bump_cache();
        return true;
    }
    if let Some(tab_id) = name.strip_prefix("InspSearchClear_") {
        state.inspector_pro.search_query_mut(tab_id).clear();
        state.inspector_pro.set_secondary_search_match_count(tab_id, None);
        state.inspector_pro.bump_cache();
        return true;
    }
    if name.starts_with("InspToolbarExpandAll_") {
        set_all_folds(state, app, false);
        return true;
    }
    if name.starts_with("InspToolbarCollapseAll_") {
        set_all_folds(state, app, true);
        return true;
    }
    if let Some(flag_key) = name.strip_prefix("StaticFlag_") {
        return apply_static_flag(flag_key, state, app);
    }
    if let Some(preset_name) = name.strip_prefix("CompPresetLoad_") {
        return load_component_preset(preset_name, state, app);
    }
    match name {
        "InspDebugModeBtn" | "InspToolbarDebug" => {
            let debug = state.inspector_pro.toggle_debug_mode("inspector");
            state.status_message = if debug { "Inspector: Debug Mode" } else { "Inspector: Normal Mode" }.into();
            true
        }
        "InspPanelMenu_ToggleDebug" => {
            let tab = if state.inspector_pro.active_tab.is_empty() {
                "inspector".to_owned()
            } else {
                state.inspector_pro.active_tab.clone()
            };
            let debug = state.inspector_pro.toggle_debug_mode(&tab);
            state.status_message = if debug { "Inspector: Debug Mode" } else { "Inspector: Normal Mode" }.into();
            true
        }
        "InspPanelMenuBtn" => {
            state.inspector_pro.active_tab = "inspector".into();
            state.context_anchor_id = name.into();
            state.submenu_id = None;
            state.menu_navigation.reset();
            state.open_menu = OpenMenu::InspectorPanelMenu;
            true
        }
        "InspPanelMenu_AddTab" => {
            if let Some(id) = state.dock.add_secondary_inspector("") {
                state.inspector_pro.secondary_mut(&id);
                state.status_message = format!("Opened secondary Inspector tab ({id})");
            } else {
                state.status_message = "Maximum of 4 Inspector tabs already open.".into();
            }
            state.inspector_pro.bump_cache();
            true
        }
        "InspPanelMenu_ExpandAll" | "InspToolbarExpandAll" => {
            set_all_folds(state, app, false);
            true
        }
        "InspPanelMenu_CollapseAll" | "InspToolbarCollapseAll" => {
            set_all_folds(state, app, true);
            true
        }
        "InspPanelMenu_ResetOrder" => {
            components::order::reset_project_order(state);
            true
        }
        "InspSearchBox" => {
            state.inspector_pro.active_tab = "inspector".into();
            state.focused_input = FocusedInput::InspectorSearch;
            state.focus_panel = crate::state::FocusPanel::Inspector;
            state.inspector_pro.bump_cache();
            true
        }
        "InspSearchClear" => {
            state.inspector_pro.search_query_mut("inspector").clear();
            state.inspector_pro.search_match_count.set(None);
            state.inspector_pro.bump_cache();
            true
        }
        "InspTransformSpaceBtn" => {
            state.inspector_pro.transform_world_space = !state.inspector_pro.transform_world_space;
            state.inspector_pro.bump_cache();
            true
        }
        "InspStaticFlagsBtn" => {
            state.context_anchor_id = name.into();
            state.submenu_id = None;
            state.menu_navigation.reset();
            state.open_menu = OpenMenu::StaticFlagsPick;
            true
        }
        "CompCtx_CopyPos" | "CompCtx_CopyRot" | "CompCtx_CopyScale" => {
            let row = match name { "CompCtx_CopyPos" => 0, "CompCtx_CopyRot" => 1, _ => 2 };
            if let Some(text) = transforms::copy_transform_vector(state, app, row) {
                state.clipboard_text = text;
            }
            true
        }
        "CompCtx_PastePos" | "CompCtx_PasteRot" | "CompCtx_PasteScale" => {
            let row = match name { "CompCtx_PastePos" => 0, "CompCtx_PasteRot" => 1, _ => 2 };
            let text = crate::inspector_panel::script_console::paste_text()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| state.clipboard_text.clone());
            transforms::paste_transform_vector(state, app, row, &text);
            state.inspector_pro.bump_cache();
            true
        }
        "CompCtx_CopyPath" => {
            if let Some(kind) = state.context_comp {
                let path = extended_menu::path_slug(kind);
                let _ = crate::inspector_panel::script_console::copy_clipboard(path);
                state.clipboard_text = path.to_owned();
                state.status_message = format!("Copied component path: {path}");
            }
            true
        }
        "CompCtx_SavePreset" => {
            save_component_preset(state, app);
            true
        }
        "FieldMenu_CopyValue" => {
            if let Some(target) = &state.inspector_pro.field_context_target {
                let val = target.current_value.clone();
                let _ = crate::inspector_panel::script_console::copy_clipboard(&val);
                state.clipboard_text = val.clone();
                state.status_message = format!("Copied value: {val}");
            }
            true
        }
        "FieldMenu_PasteValue" => {
            if let Some(target) = state.inspector_pro.field_context_target.clone() {
                let text = crate::inspector_panel::script_console::paste_text()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| state.clipboard_text.clone());
                field_ops::paste_field_value(state, app, &target.node_id, &text);
                state.inspector_pro.bump_cache();
            }
            true
        }
        "FieldMenu_ResetDefault" => {
            if let Some(target) = state.inspector_pro.field_context_target.clone() {
                field_ops::reset_field_to_default(state, app, &target.node_id);
                state.inspector_pro.bump_cache();
            }
            true
        }
        "FieldMenu_CopyPath" => {
            if let Some(target) = &state.inspector_pro.field_context_target {
                let path = target.property_path.clone();
                let _ = crate::inspector_panel::script_console::copy_clipboard(&path);
                state.clipboard_text = path.clone();
                state.status_message = format!("Copied property path: {path}");
            }
            true
        }
        _ => false,
    }
}

fn set_all_folds(state: &mut EditorState, app: &App, collapsed: bool) {
    state.fold_transform = collapsed;
    state.fold_mesh_filter = collapsed;
    state.fold_mesh = collapsed;
    state.fold_material = collapsed;
    state.fold_light = collapsed;
    state.fold_directional_light = collapsed;
    state.fold_point_light = collapsed;
    state.fold_camera = collapsed;
    state.fold_rigidbody = collapsed;
    state.fold_collider = collapsed;
    state.fold_audio = collapsed;
    state.audio.fold_listener = collapsed;
    state.fold_timeline = collapsed;
    state.fold_animator = collapsed;
    state.skin_ui.folded = collapsed;
    state.trail_inspector.collapsed = collapsed;
    state.graphic_effects.collapsed = [collapsed; 2];
    for &id in CANVAS_FOLD_IDS {
        if collapsed {
            state.canvas_fields_folded.insert(id);
        } else {
            state.canvas_fields_folded.remove(id);
        }
    }
    for id in [
        crate::inspector_camera_follow_2d::FOLD,
        crate::inspector_camera_follow_2d::TRANSITIONS,
        crate::inspector_camera_follow_2d::BOUNDS,
    ] {
        if collapsed {
            state.camera_follow.folded.insert(id);
        } else {
            state.camera_follow.folded.remove(id);
        }
    }
    if collapsed {
        let targets: Vec<_> = state.inspected_entities().to_vec();
        for entity in targets {
            if let Some(scripts) = app.world.get::<me_script::ScriptComponents>(entity) {
                for slot in &scripts.slots {
                    state.script_ui.folded_slots.insert((entity, slot.slot_id));
                }
            }
        }
    } else {
        state.script_ui.folded_slots.clear();
    }
    state.particle_inspector.set_component_open(!collapsed);
    state.particle_3d_inspector.folds[0] = !collapsed;
    state.line_renderer_2d.collapsed_for = if collapsed {
        state.inspected_entities().first().copied()
    } else {
        None
    };
    folds::save_folds(state);
    state.inspector_pro.bump_fold();
}

fn apply_static_flag(key: &str, state: &mut EditorState, app: &mut App) -> bool {
    let targets = state.inspected_entities().to_vec();
    if targets.is_empty() || state.is_playing {
        return true;
    }
    if targets.iter().any(|&e| state.locked_entities.contains(&e.to_bits())) {
        state.status_message = "Selection contains a locked GameObject".into();
        return true;
    }
    let current = common_static_flags(state, app).unwrap_or(0);
    let next_ops: Vec<SceneOp> = match key {
        "Nothing" => targets
            .into_iter()
            .map(|e| SceneOp::SetCanvasComponent {
                entity_bits: e.to_bits(),
                component: Box::new(CanvasComponentEdit::StaticFlags(Some(SceneStaticFlags(SceneStaticFlags::NOTHING)))),
            })
            .collect(),
        "Everything" => targets
            .into_iter()
            .map(|e| SceneOp::SetCanvasComponent {
                entity_bits: e.to_bits(),
                component: Box::new(CanvasComponentEdit::StaticFlags(Some(SceneStaticFlags(SceneStaticFlags::EVERYTHING)))),
            })
            .collect(),
        other => {
            let Ok(idx) = other.parse::<usize>() else { return false; };
            let Some(&(bit, _)) = SceneStaticFlags::ALL_FLAGS.get(idx) else { return false; };
            let enable = (current & bit) == 0;
            targets
                .into_iter()
                .map(|e| {
                    let existing = app.world.get::<SceneStaticFlags>(e).map(|f| f.0).unwrap_or_else(|| {
                        if app.world.get::<me_scene::SceneStatic>(e).is_some_and(|s| s.0) {
                            SceneStaticFlags::EVERYTHING
                        } else {
                            SceneStaticFlags::NOTHING
                        }
                    });
                    let updated = SceneStaticFlags(existing).with(bit, enable);
                    SceneOp::SetCanvasComponent {
                        entity_bits: e.to_bits(),
                        component: Box::new(CanvasComponentEdit::StaticFlags(Some(updated))),
                    }
                })
                .collect()
        }
    };
    if !next_ops.is_empty() {
        state.commit_tx(app, TransactionBatch { label: "Edit Static Flags".into(), ops: next_ops });
        state.inspector_pro.bump_cache();
    }
    true
}

fn save_component_preset(state: &mut EditorState, app: &App) {
    let Some(kind) = state.context_comp else { return; };
    let Some(slug) = preset_kind_slug(kind) else {
        state.status_message = "Presets are not supported for this component.".into();
        return;
    };
    let Some(entity) = state.active_inspected_entity().or_else(|| state.inspected_entities().first().copied()) else {
        return;
    };
    let Some(mut preset) = presets::capture_from_world(app, entity, slug) else {
        return;
    };
    preset.name = presets::next_preset_name(&state.project_root, slug);
    match presets::save_preset(&state.project_root, &preset) {
        Ok(_) => {
            state.status_message = format!("Saved preset '{}'", preset.name);
            state.inspector_pro.bump_cache();
        }
        Err(err) => state.status_message = format!("Save preset failed: {err}"),
    }
}

fn load_component_preset(preset_name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(kind) = state.context_comp else { return true; };
    let Some(slug) = preset_kind_slug(kind) else { return true; };
    let targets = state.inspected_entities().to_vec();
    if targets.is_empty() || state.is_playing {
        return true;
    }
    let preset = match presets::load_preset(&state.project_root, slug, preset_name) {
        Ok(p) => p,
        Err(err) => {
            state.status_message = format!("Load preset failed: {err}");
            return true;
        }
    };
    let mut ops = Vec::new();
    for e in targets {
        if state.locked_entities.contains(&e.to_bits()) {
            state.status_message = "Selection contains a locked GameObject".into();
            return true;
        }
        ops.extend(presets::apply_to_world_ops(app, e, &preset));
    }
    if !ops.is_empty() {
        state.commit_tx(app, TransactionBatch { label: format!("Apply Preset {preset_name}"), ops });
        state.inspector_pro.bump_cache();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::LocalTransform;
    use me_scene::{SceneActive, SceneLayer, SceneName, SceneTag};
    use me_ui::{UiTree, WidgetKind};

    fn collect_text(tree: &UiTree, root: me_ui::UiNodeId) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Some(n) = tree.get(id) else { continue };
            if let WidgetKind::Label { text, .. } = &n.kind {
                out.push(text.clone());
            }
            stack.extend_from_slice(&n.children);
        }
        out
    }

    #[test]
    fn secondary_locked_inspector_shows_own_values_is_readonly_and_prunes_when_closed() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let e_a = app.world.spawn((
            SceneName("PrimaryA".into()),
            SceneActive(true),
            SceneTag("Player".into()),
            SceneLayer(1),
            LocalTransform { translation: [1.0, 2.0, 3.0], ..LocalTransform::IDENTITY },
            me_ecs::WorldTransform::IDENTITY,
        )).id();
        let e_b = app.world.spawn((
            SceneName("SecondaryB".into()),
            SceneActive(false),
            SceneTag("Enemy".into()),
            SceneLayer(2),
            LocalTransform { translation: [9.0, 8.0, 7.0], ..LocalTransform::IDENTITY },
            me_ecs::WorldTransform::IDENTITY,
            me_render::PointLight::default(),
        )).id();
        state.select_entity(Some(e_b), &app);
        let tab_id = state.dock.add_secondary_inspector("").unwrap();
        assert_eq!(tab_id, "inspector#2");
        assert!(command("InspSecondaryLockBtn_inspector#2", &mut state, &mut app));

        // Change primary selection away from e_b so secondary tab becomes read-only.
        state.select_entity(Some(e_a), &app);
        let mut tree = UiTree::new_reusing_layout();
        let root = crate::inspector_panel::build_inspector_for_tab(&mut tree, &app, &state, "inspector#2", 320.0, 720.0);
        tree.set_root(root);
        tree.compute_layout(320.0, 720.0);

        assert!(tree.find_by_name("InspectorBody_inspector#2").is_some());
        let texts = collect_text(&tree, root);
        assert!(texts.iter().any(|t| t == "SecondaryB"));
        assert!(texts.iter().any(|t| t == "Enemy"));
        assert!(texts.iter().any(|t| t == "Locked Secondary Inspector (read-only)"));
        // Mutating controls inside a locked secondary tab must be neutralized to Panel.
        let add_btn = tree.find_by_name("OpenAddCompBtn").unwrap();
        assert!(matches!(tree.get(add_btn).unwrap().kind, WidgetKind::Panel));
        let name_box = tree.find_by_name("InspEntityName").unwrap();
        assert!(matches!(tree.get(name_box).unwrap().kind, WidgetKind::Panel));

        // Closing the tab prunes stale state.
        let (path, idx) = state.dock.tab_location("inspector#2").unwrap();
        state.dock.close_tab(&path, idx);
        state.inspector_pro.prune_closed(&state.dock);
        assert!(state.inspector_pro.with_secondary("inspector#2", |_| ()).is_none());
    }

    #[test]
    fn debug_and_toolbar_ids_target_explicit_tabs_and_reset_order_works_from_panel_menu() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let tab_id = state.dock.add_secondary_inspector("").unwrap();
        assert_eq!(tab_id, "inspector#2");

        // Primary button toggles primary even when active_tab points at secondary.
        state.inspector_pro.active_tab = "inspector#2".into();
        assert!(command("InspDebugModeBtn", &mut state, &mut app));
        assert!(state.inspector_pro.debug_mode_for("inspector"));
        assert!(!state.inspector_pro.debug_mode_for("inspector#2"));

        assert!(command("InspToolbarDebug_inspector#2", &mut state, &mut app));
        assert!(state.inspector_pro.debug_mode_for("inspector#2"));

        assert!(command("InspSearchBox_inspector#2", &mut state, &mut app));
        assert_eq!(state.inspector_pro.active_tab, "inspector#2");
        state.inspector_pro.search_query_mut("inspector#2").push_str("light");
        assert!(command("InspSearchClear_inspector#2", &mut state, &mut app));
        assert!(state.inspector_pro.search_query_for("inspector#2").is_empty());

        // P1-1: Reset order works directly from panel menu without context_comp.
        let tmp = std::env::temp_dir().join(format!("me_reset_order_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        state.project_root = tmp.clone();
        state.context_comp = None;
        assert!(command("InspPanelMenu_ResetOrder", &mut state, &mut app));
        assert!(state.status_message.contains("reset"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn set_all_folds_updates_legacy_canvas_camera_script_particle_and_line_folds() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let e = app.world.spawn((
            LocalTransform::IDENTITY,
            me_script::ScriptComponents {
                slots: vec![me_script::ScriptSlot { slot_id: 7, ..Default::default() }],
                ..Default::default()
            },
        )).id();
        state.select_entity(Some(e), &app);

        set_all_folds(&mut state, &app, true);
        assert!(state.fold_transform);
        assert!(state.canvas_fields_folded.contains("Fold_UiImage"));
        assert!(state.camera_follow.folded.contains(crate::inspector_camera_follow_2d::FOLD));
        assert!(state.script_ui.folded_slots.contains(&(e, 7)));
        assert!(!state.particle_3d_inspector.folds[0]);
        assert_eq!(state.line_renderer_2d.collapsed_for, Some(e));

        set_all_folds(&mut state, &app, false);
        assert!(!state.fold_transform);
        assert!(CANVAS_FOLD_IDS.iter().all(|id| !state.canvas_fields_folded.contains(id)));
        assert!(state.camera_follow.folded.is_empty());
        assert!(state.script_ui.folded_slots.is_empty());
        assert!(state.particle_3d_inspector.folds[0]);
        assert_eq!(state.line_renderer_2d.collapsed_for, None);
    }

    #[test]
    fn field_context_allows_both_slider_rail_and_val_box_and_vcam_reset_skips_rig_only() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let e = app.world.spawn((
            LocalTransform::IDENTITY,
            me_render::PointLight::default(),
            me_render::VirtualCameraRig2D::default(),
        )).id();
        state.select_entity(Some(e), &app);

        assert!(open_field_context(&mut state, &app, "Slider_LightIntensity", [10.0, 20.0]));
        assert_eq!(
            state.inspector_pro.field_context_target.as_ref().unwrap().property_path,
            "pointLight.intensity"
        );
        assert!(open_field_context(&mut state, &app, "Slider_LightIntensity_Val", [10.0, 20.0]));
        assert_eq!(
            state.inspector_pro.field_context_target.as_ref().unwrap().property_path,
            "pointLight.intensity"
        );

        // P1-5: rig-only entity must not gain a spurious VirtualCamera2D on Reset, nor expose CompMenu_VirtualCamera2D.
        let mut tree = UiTree::new();
        let content = tree.spawn("Content", WidgetKind::Panel, me_ui::UiStyle::default());
        crate::inspector_virtual_camera_2d::build(&mut tree, &app, &state, content, e, 300.0);
        assert!(tree.find_by_name("CompMenu_VirtualCamera2D").is_none());
        assert!(extended_menu::context_action("CompCtx_Reset", &mut state, &mut app, e, CompKind::VirtualCamera2D));
        assert!(app.world.get::<me_render::VirtualCamera2D>(e).is_none());
    }
}
