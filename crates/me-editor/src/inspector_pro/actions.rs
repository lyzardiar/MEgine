//! Wave 3A Inspector Pro command handlers, menu builders, and field right-click routing.

use super::field_menu::{FieldContextTarget, build_field_context_entries_with_locate, canonical_property_path, default_field_value};
use super::{extended_menu, ping, presets, toolbar};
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

pub(crate) fn build_field_context_menu(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    let Some(target) = &state.inspector_pro.field_context_target else {
        return vec![item_ex("FieldMenu_None", None, "No field selected", "", false, false)];
    };
    let has_clip = !state.clipboard_text.trim().is_empty()
        || crate::inspector_panel::script_console::paste_text().is_some_and(|s| !s.trim().is_empty());
    let can_locate = ping::resolve_slot_asset(state, app, &target.node_id).is_some();
    build_field_context_entries_with_locate(target, has_clip, can_locate, state.inspector_pro.field_context_prefab_entries.clone())
}

fn normalize_field_target(name: &str) -> &str {
    let name = name.strip_suffix("::ax").unwrap_or(name);
    let base = name
        .strip_suffix("::caption")
        .or_else(|| name.strip_suffix("::lbl"))
        .or_else(|| name.strip_suffix("::Label"))
        .or_else(|| name.strip_suffix("::v"))
        .unwrap_or(name);
    match base {
        "Pos_Row" => "Scrub_Pos_X",
        "Rot_Row" => "Scrub_Rot_X",
        "Scale_Row" => "Scrub_Scale_X",
        "DirLightColorRow" => "OpenColor_DirLight",
        "PointLightColorRow" => "OpenColor_PointLight",
        "SpotColorRow" => "OpenColor_Spot",
        "CamClearRow" => "OpenColor_Camera",
        other => other,
    }
}

fn resolve_extended_property_path(name: &str) -> Option<String> {
    if let Some(p) = canonical_property_path(name) {
        return Some(p);
    }
    let exact = match name {
        "InspTagPick" => "gameObject.tag",
        "InspLayerPick" | "InspLayerBtn" => "gameObject.layer",
        "InspActiveToggle" => "gameObject.activeSelf",
        "InspStaticToggle" => "gameObject.isStatic",
        "InspMeshField" => "meshFilter.sharedMesh",
        "MaterialPickBtn" => "meshRenderer.sharedMaterial",
        "SurfaceShaderPickBtn" => "meshRenderer.surfaceShader",
        "Btn_Col3dMaterialPick" => "collider3d.material",
        "Particle3DMesh" => "particleSystem3D.mesh",
        "Particle3DTexture" => "particleSystem3D.texture",
        "Slot_Skin3dModel" => "skinnedMesh3D.model",
        "Slot_Anim2dClip" => "animationPlayer2D.clip",
        "Slot_Anim2dController" => "animationPlayer2D.controller",
        "Slot_AnimStateMotion2D" => "animatorController.state.motion2D",
        "SpriteMask2D_Source" => "spriteMask2D.sprite",
        "RawImageTexturePick" => "rawImage.texture",
        "AudioClipPickBtn" => "audioSource.clip",
        "UiTextFontPickBtn" => "uiText.font",
        "OpenColor_DirLight" => "directionalLight.color",
        "OpenColor_PointLight" => "pointLight.color",
        "OpenColor_Spot" => "spotLight.color",
        "OpenColor_Camera" => "camera.backgroundColor",
        "OpenColor_Base" => "material.baseColor",
        "OpenColor_Emissive" => "material.emissiveColor",
        _ => "",
    };
    if !exact.is_empty() {
        return Some(exact.to_owned());
    }
    if let Some(rest) = name.strip_prefix("OpenColor_") {
        return (!rest.is_empty()).then(|| format!("inspector.color.{}", rest.to_ascii_lowercase()));
    }
    if let Some(rest) = name.strip_prefix("W12") {
        let rest = rest.strip_suffix("_Val").unwrap_or(rest);
        return (!rest.is_empty()).then(|| format!("wave12.{rest}"));
    }
    if name.ends_with("Toggle") || name.ends_with("Pick") || name.ends_with("PickBtn") {
        return Some(format!("inspector.{name}"));
    }
    None
}

fn read_extended_display_value(state: &EditorState, app: &App, name: &str) -> Option<String> {
    if let Some(v) = field_ops::read_field_display_value(state, app, name) {
        return Some(v);
    }
    let entity = state.inspected_entity()?;
    match name {
        "InspTagPick" => Some(crate::inspector_actions::header::tag(app, entity).to_owned()),
        "InspLayerPick" | "InspLayerBtn" => {
            Some(crate::inspector_actions::header::layer(app, entity).to_string())
        }
        "InspActiveToggle" => Some(crate::inspector_actions::header::active(app, entity).to_string()),
        "InspStaticToggle" => common_static_flags(state, app).map(|m| (m != 0).to_string()),
        "OpenColor_DirLight" => app.world.get::<me_render::DirectionalLight>(entity)
            .map(|d| format!("{:.3}, {:.3}, {:.3}", d.color[0], d.color[1], d.color[2])),
        "OpenColor_PointLight" => app.world.get::<me_render::PointLight>(entity)
            .map(|p| format!("{:.3}, {:.3}, {:.3}", p.color[0], p.color[1], p.color[2])),
        "OpenColor_Spot" => app.world.get::<me_render::SpotLight>(entity)
            .map(|s| format!("{:.3}, {:.3}, {:.3}", s.color[0], s.color[1], s.color[2])),
        "OpenColor_Camera" => app.world.get::<me_render::Camera3D>(entity)
            .map(|c| format!("{:.3}, {:.3}, {:.3}, {:.3}", c.clear_color[0], c.clear_color[1], c.clear_color[2], c.clear_color[3])),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) fn open_field_context(state: &mut EditorState, app: &App, name: &str, cursor: [f32; 2]) -> bool {
    open_field_context_with_prefab(state, app, name, cursor, Vec::new())
}

pub(crate) fn open_field_context_with_prefab(
    state: &mut EditorState,
    app: &App,
    node_name: &str,
    cursor: [f32; 2],
    prefab_entries: Vec<crate::menu_engine::MenuEntry>,
) -> bool {
    let normalized = normalize_field_target(node_name);
    let slider_val_owned;
    let resolved = if normalized.starts_with("Slider_") && normalized.ends_with("_Row") {
        let stem = normalized.strip_suffix("_Row").unwrap();
        slider_val_owned = format!("{stem}_Val");
        slider_val_owned.as_str()
    } else {
        normalized
    };
    let is_field = resolved.starts_with("Scrub_")
        || resolved.starts_with("Slider_")
        || resolved.starts_with("CanvasEdit_")
        || resolved.starts_with("OpenColor_")
        || resolved.starts_with("W12")
        || matches!(
            resolved,
            "InspTagPick"
                | "InspLayerPick"
                | "InspLayerBtn"
                | "InspMeshField"
                | "MaterialPickBtn"
                | "SurfaceShaderPickBtn"
                | "Btn_Col3dMaterialPick"
                | "Particle3DMesh"
                | "Particle3DTexture"
                | "Slot_Skin3dModel"
                | "Slot_Anim2dClip"
                | "Slot_Anim2dController"
                | "Slot_AnimStateMotion2D"
                | "SpriteMask2D_Source"
                | "RawImageTexturePick"
                | "AudioClipPickBtn"
                | "UiTextFontPickBtn"
                | "InspActiveToggle"
                | "InspStaticToggle"
        )
        || resolved.ends_with("Toggle")
        || resolved.ends_with("Pick")
        || resolved.ends_with("PickBtn");
    if !is_field {
        return false;
    }
    let Some(path) = resolve_extended_property_path(resolved) else {
        return false;
    };
    let current = read_extended_display_value(state, app, resolved).unwrap_or_default();
    let default = default_field_value(resolved)
        .or_else(|| resolved.strip_suffix("_Val").and_then(default_field_value))
        .or_else(|| resolved.strip_prefix("Scrub_").and_then(default_field_value))
        .map(str::to_owned);
    let targets = state.inspected_entities();
    let editable = !state.is_playing
        && !targets.is_empty()
        && targets.iter().all(|e| !state.locked_entities.contains(&e.to_bits()));
    state.inspector_pro.field_context_target = Some(FieldContextTarget {
        node_id: resolved.to_owned(),
        property_path: path,
        current_value: current,
        default_value: default,
        editable,
    });
    state.inspector_pro.field_context_prefab_entries = prefab_entries;
    state.focus_panel = crate::state::FocusPanel::Inspector;
    state.context_anchor_id.clear();
    state.context_pos = cursor;
    state.menu_navigation.reset();
    state.open_menu = OpenMenu::FieldContext;
    true
}

const REORDER_HEADERS: &[&str] = &[
    "Fold_MeshFilter",
    "Fold_Mesh",
    "Fold_DecalProjector",
    "Fold_Material",
    "Fold_DirLight",
    "Fold_PointLight",
    "Fold_SpotLight",
    "Fold_Camera",
    "Fold_Light2D",
    "Fold_ShadowCaster2D",
    "Fold_NavLink3D",
    "Fold_NavObstacle3D",
    "Fold_NavSurface3D",
    "Fold_NavAgent3D",
    "Fold_RigidBody",
    "Fold_Collider",
    crate::inspector_components::physics_3d::advanced::FOLD,
    "Fold_Timeline",
    "Fold_Animator",
    "Fold_Audio",
    "Fold_AudioLst",
];

/// Determine which sibling component header `insert_before` the drag indicator should precede.
/// Returns `None` to append after the last sibling component.
pub(crate) fn resolve_comp_reorder_target(
    tree: &me_ui::UiTree,
    state: &EditorState,
    trigger: &str,
    cursor_y: f32,
) -> Option<String> {
    if state.is_playing || !REORDER_HEADERS.contains(&trigger) {
        return None;
    }
    let content_id = tree.find_by_name("InspectorContent")?;
    let content = tree.get(content_id)?;
    let mut siblings: Vec<(&str, f32)> = Vec::new();
    for &child_id in &content.children {
        let Some(child) = tree.get(child_id) else { continue; };
        let header = child.name.as_str();
        if header == trigger || !REORDER_HEADERS.contains(&header) {
            continue;
        }
        if !state.inspector_order.same_barrier_group(trigger, header) {
            continue;
        }
        siblings.push((header, child.computed_rect.y + child.computed_rect.height * 0.5));
    }
    siblings.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    siblings.into_iter().find(|&(_, mid_y)| mid_y > cursor_y).map(|(h, _)| h.to_owned())
}

/// Apply a drag-to-reorder component move in the project-wide Inspector display order.
pub(crate) fn apply_comp_reorder(
    state: &mut EditorState,
    _app: &mut App,
    trigger: &str,
    insert_before: Option<&str>,
) -> bool {
    if state.is_playing || !REORDER_HEADERS.contains(&trigger) {
        return false;
    }
    if state.inspector_order.move_before(&state.project_root, trigger, insert_before) {
        state.inspector_pro.bump_cache();
        state.status_message = "Inspector display order saved for this project. Execution order unchanged.".into();
        true
    } else {
        false
    }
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
            | "MeshFilterDetailsToggle"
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
        || ping::is_command(name)
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if ping::is_command(name) {
        return ping::command(name, state, app);
    }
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
        "MeshFilterDetailsToggle" => {
            state.inspector_pro.mesh_filter_details_open = !state.inspector_pro.mesh_filter_details_open;
            state.inspector_pro.bump_cache();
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
#[path = "actions_tests.rs"]
mod tests;
