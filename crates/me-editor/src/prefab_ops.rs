//! Prefab Inspector action routing and transaction gates.

use super::{apply, component_fold, field_controls, focus, hierarchy_label, source_record, TOP_LOCK};
use me_scene::transaction::PrefabApplyScope;
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::{Entity, ParentEntity};
use me_scene::{PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, SceneOp, TransactionBatch};
use me_scene::prefab_diff::{PrefabFieldId, read_prefab_field};
use me_scene::prefab_instance::nested::{SceneNestedPrefabPosition, revert_scene_position, scene_position};
use me_ui::UiTree;
use std::{cell::{Cell, RefCell}, collections::HashSet, path::{Component, Path, PathBuf}, time::Instant};
use winit::keyboard::KeyCode;

#[derive(Default)]
pub(crate) struct PrefabUi {
    pub apply: super::apply::ApplyUi,
    pub focus_fallbacks: Vec<String>,
    pub owner: Option<Entity>,
    pub target: Option<String>,
    pub anchor: [f32; 2],
    pub keyboard: Option<String>,
    pub tab_order: RefCell<Vec<String>>,
    pub layout_owner: Cell<Option<Entity>>,
    field_checkpoint: Option<(Entity, Option<u64>)>,
    pub field_hits: RefCell<Vec<(String, String)>>,
    pub menu_hits: RefCell<Vec<(String, String)>>,
    pub popup_rows: RefCell<Vec<(String, bool)>>,
    pub popup_field_apply: RefCell<HashSet<String>>,
    pub list_scroll: Cell<usize>,
    pub reveal: Cell<bool>,
    pub reveal_scroll: Cell<Option<f32>>,
    pub ping: Option<(PathBuf, Instant)>,
    pub lock_notice: Option<(Entity, Instant)>,
}

pub(super) fn linked(app: &App, entity: Entity) -> Option<&PrefabInstanceNode> {
    app.world.get::<PrefabInstanceNode>(entity)
}

pub(super) fn resolved(node: &PrefabInstanceNode) -> bool {
    matches!(node.source_state, PrefabSourceState::Resolved { .. })
}

pub(crate) fn revertible(state: &EditorState, entity: Entity, node: &PrefabInstanceNode) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && resolved(node) && apply::pending_reason(state, node).is_none() && !apply::writing(state)
        && !state.locked_entities.contains(&node.instance_root.to_bits())
        && !state.locked_entities.contains(&entity.to_bits())
}

fn source_revertible(state: &EditorState, node: &PrefabInstanceNode) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && resolved(node) && apply::pending_reason(state, node).is_none() && !apply::writing(state)
}

pub(super) fn can_revert_member(state: &EditorState, entity: Entity, node: &PrefabInstanceNode) -> bool {
    !state.locked_entities.contains(&entity.to_bits()) && source_revertible(state, node)
}

fn locked_members<'a>(state: &'a EditorState, app: &'a App, root: Entity) -> impl Iterator<Item = &'a PrefabInstanceNode> {
    state.locked_entities.iter().filter_map(move |bits| linked(app, Entity::try_from_bits(*bits)?))
        .filter(move |member| member.instance_root == root)
}

pub(crate) fn can_revert_instance(state: &EditorState, app: &App, node: &PrefabInstanceNode) -> bool {
    source_revertible(state, node) && locked_members(state, app, node.instance_root).next().is_none()
}

pub(crate) fn can_unpack(state: &EditorState, app: &App, node: &PrefabInstanceNode) -> bool {
    // A missing or invalid source must remain recoverable by unpacking its stored scene members.
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && !apply::writing(state) && locked_members(state, app, node.instance_root).next().is_none()
}

pub(crate) fn instance_editable(state: &EditorState, app: &App, root: Entity) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && !apply::writing(state) && locked_members(state, app, root).next().is_none()
}

pub(super) fn can_revert_position(
    state: &EditorState, app: &App, node: &PrefabInstanceNode, position: &SceneNestedPrefabPosition,
) -> bool {
    if !source_revertible(state, node) || position.issue.is_some() { return false; }
    let Some(scope) = app.world.get_resource::<PrefabSourceRegistry>()
        .and_then(|registry| registry.get(&node.source))
        .and_then(|entry| entry.nested.as_ref())
        .and_then(|nested| nested.positions.get(&position.position_id)) else { return false };
    // Use exactly the source IDs affected by revert_scene_position. Sibling
    // placements and other instances of this source are independent.
    !locked_members(state, app, node.instance_root).any(|member| {
        scope.members.values().any(|id| *id == member.source_entity_id)
    })
}

pub(super) fn source_path(state: &EditorState, node: &PrefabInstanceNode) -> Option<PathBuf> {
    let rel = match &node.source_state {
        PrefabSourceState::Resolved { resolved_path, .. } => resolved_path,
        PrefabSourceState::InvalidAsset { .. } => &node.source.path,
        _ => return None,
    };
    asset_path(state, rel)
}

fn asset_path(state: &EditorState, rel: &str) -> Option<PathBuf> {
    let path = Path::new(rel);
    if !path.components().all(|part| matches!(part, Component::Normal(_))) || !rel.ends_with(".prefab.ron") { return None; }
    let path = state.project_root.join(path);
    path.starts_with(&state.assets_root).then_some(path)
}

pub(super) fn nested_child_path(state: &EditorState, position: &SceneNestedPrefabPosition) -> Option<PathBuf> {
    if position.issue.is_some() { return None; }
    asset_path(state, &position.child.path)
}

pub(crate) fn nested_placement_locked(app: &App, entity: Entity, key: &str) -> bool {
    me_scene::prefab_diff::ROOT_PLACEMENT_KEYS.contains(&key)
        && scene_position(&app.world, entity).is_some_and(|position| position.scene_root == entity)
}

pub(super) fn variant_base_ref(app: &App, source: &PrefabSourceRef) -> Option<PrefabSourceRef> {
    let entry = app.world.get_resource::<PrefabSourceRegistry>()?.get(source)?;
    entry.variant.as_ref().map(|variant| PrefabSourceRef::from(&variant.base))
        .or_else(|| entry.variant_issue.as_ref().map(|issue| issue.base.clone()))
}

pub(super) fn variant_base(app: &App, node: &PrefabInstanceNode) -> Option<PrefabSourceRef> {
    variant_base_ref(app, &node.source)
}

pub(crate) fn child_locked(app: &App, entity: Entity) -> bool {
    linked(app, entity).is_some_and(|node| node.instance_root != entity)
}

pub(crate) fn topology_feedback(state: &mut EditorState, entity: Entity) {
    state.prefab_ui.lock_notice = Some((entity, Instant::now()));
    state.status_message = TOP_LOCK.into();
}

pub(crate) fn is_menu(menu: OpenMenu) -> bool {
    matches!(menu, OpenMenu::PrefabOverrides | OpenMenu::PrefabRevertAll | OpenMenu::PrefabFieldContext | OpenMenu::PrefabComponentContext)
}

pub(crate) fn on_selection(state: &mut EditorState, app: &App) {
    if state.inspected_entity().and_then(|entity| linked(app, entity)).is_some() {
        state.numeric_field = None;
        state.numeric_draft.clear();
        if matches!(state.focused_input, FocusedInput::InspectorName | FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas) {
            state.focused_input = FocusedInput::None;
            state.ime_preedit.clear();
        }
    }
    if is_menu(state.open_menu) || (state.open_menu == OpenMenu::CompContext
        && (crate::inspector_actions::components::stale_component_menu(state)
            || super::component_context_key(state).as_deref() == Some("mesh")))
        || matches!(state.open_menu, OpenMenu::CompContext | OpenMenu::ScriptSlotMenu | OpenMenu::CanvasPicker)
            && super::component_context_key(state).is_some()
    { state.close_menus(); }
    state.prefab_ui.owner = None;
    state.prefab_ui.target = None;
    state.prefab_ui.keyboard = None;
    state.prefab_ui.focus_fallbacks.clear();
    state.prefab_ui.list_scroll.set(0);
    state.prefab_ui.reveal_scroll.set(None);
}

fn menu(state: &mut EditorState, entity: Entity, kind: OpenMenu, target: Option<String>, anchor: [f32; 2]) {
    let same_owner = state.prefab_ui.owner == Some(entity);
    state.prefab_ui.field_checkpoint = None;
    state.close_menus();
    state.prefab_ui.owner = Some(entity);
    state.prefab_ui.target = target;
    state.prefab_ui.anchor = anchor;
    if !same_owner { state.prefab_ui.list_scroll.set(0); }
    state.prefab_ui.popup_rows.borrow_mut().clear();
    state.prefab_ui.popup_field_apply.borrow_mut().clear();
    state.open_menu = kind;
}

pub(crate) fn dismiss(state: &mut EditorState) -> bool {
    if !is_menu(state.open_menu) { return false; }
    let fallback = match state.open_menu {
        OpenMenu::PrefabOverrides => Some("PrefabOverridesBtn".into()),
        OpenMenu::PrefabRevertAll => Some("PrefabRevertMenuBtn".into()),
        OpenMenu::PrefabFieldContext => state.prefab_ui.owner.zip(state.prefab_ui.target.as_deref()).and_then(|(entity, key)| field_controls(key, entity).into_iter().next()),
        OpenMenu::PrefabComponentContext => state.prefab_ui.target.as_deref().and_then(component_fold),
        _ => None,
    };
    state.close_menus();
    state.prefab_ui.owner = None;
    state.prefab_ui.target = None;
    if let Some(id) = fallback { focus(state, id); }
    true
}

pub(crate) fn right_click(name: &str, state: &mut EditorState, app: &mut App, point: [f32; 2]) -> bool {
    let [entity] = state.inspected_entities() else { return false };
    let entity = *entity;
    if linked(app, entity).is_none() { return false; }
    if state.prefab_ui.layout_owner.get().is_some_and(|owner| owner != entity) { return false; }
    let key = state.prefab_ui.field_hits.borrow().iter().find(|(id, _)| id == name).map(|(_, key)| key.clone());
    let Some(key) = key else { return false };
    crate::keyboard::finish_text_focus(state, app);
    if state.inspected_entity() != Some(entity) { return true; }
    state.focus_panel = FocusPanel::Inspector;
    menu(state, entity, OpenMenu::PrefabFieldContext, Some(key), point);
    state.prefab_ui.field_checkpoint = Some((entity, history_id(app)));
    state.menu_navigation.focus = field_actions(state, app).into_iter().find(|id| id.starts_with("FieldCtx_Revert"));
    true
}

fn history_id(app: &App) -> Option<u64> {
    app.world.get_resource::<me_scene::TransactionLog>().and_then(me_scene::TransactionLog::last_undo_id)
}

fn field_actions(state: &EditorState, app: &App) -> Vec<String> {
    let Some(owner) = state.inspected_entity().filter(|e| state.prefab_ui.owner == Some(*e)) else { return Vec::new(); };
    let (Some(node), Some(key)) = (linked(app, owner), state.prefab_ui.target.as_deref()) else { return Vec::new(); };
    super::inspector_prefab_popup::field_entries(app, state, owner, node, key).into_iter().filter_map(|entry| match entry {
        crate::menu_engine::MenuEntry::Item { id, enabled: true, .. } => Some(id),
        _ => None,
    }).collect()
}

fn transact(state: &mut EditorState, app: &mut App, label: &str, op: SceneOp) -> bool {
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] }).is_some()
}

fn select_asset(state: &mut EditorState, node: &PrefabInstanceNode) {
    let Some(path) = source_path(state, node).filter(|path| path.is_file()) else { return };
    select_asset_path(state, path);
}

fn select_base(state: &mut EditorState, app: &App, node: &PrefabInstanceNode) {
    let Some(base) = variant_base(app, node) else { return; };
    let result = me_asset::PrefabAssetIndex::scan(&state.project_root).and_then(|index| {
        index.resolve_strict(base.guid, &base.path).map(|entry| entry.path.clone())
    });
    match result {
        Ok(path) if path.starts_with(&state.assets_root) => select_asset_path(state, path),
        Ok(_) => state.status_message = "Base Prefab is outside the assets folder".into(),
        Err(error) => state.status_message = format!("Base Prefab {}: {error}", base.path),
    }
}

fn select_asset_path(state: &mut EditorState, path: PathBuf) {
    let Some(parent) = path.parent() else { return };
    state.open_folder(parent.to_owned());
    state.project_search.clear();
    state.project_type_filter = Default::default();
    state.project_sprite_slice = 0;
    state.script_ui.project_reveal.set(true);
    state.prefab_ui.ping = Some((path.clone(), Instant::now()));
    state.inspector_pro.project_ping = Some(crate::inspector_pro::state_ext::ProjectPing {
        path: path.clone(),
        slice_id: None,
        started_at: Instant::now(),
        pending_scroll: std::cell::Cell::new(true),
    });
    state.selected_asset = Some(path);
    state.fold_assets = false;
    if state.dock.maximized.is_none() && !state.dock.is_tab_active("project") {
        let active = if state.focus_panel == FocusPanel::Hierarchy { "hierarchy" } else { "inspector" };
        let dock = state.dock.clone();
        state.open_dock_panel("project", "Project", &["console"]);
        if dock.is_tab_active(active) && !state.dock.is_tab_active(active) { state.dock = dock; }
    }
}

fn select_nested_asset(state: &mut EditorState, source: &PrefabSourceRef) {
    let result = me_asset::PrefabAssetIndex::scan(&state.project_root).and_then(|index| {
        index.resolve_strict(source.guid, &source.path).map(|entry| entry.path.clone())
    });
    match result {
        Ok(path) if path.starts_with(&state.assets_root) => {
            dismiss(state);
            select_asset_path(state, path);
            state.focus_panel = FocusPanel::Project;
        }
        Ok(_) => state.status_message = "Prefab source is outside the assets folder".into(),
        Err(error) => state.status_message = format!("Prefab source {}: {error}", source.path),
    }
}

/// Re-read and reconcile sources using the Editor's reload path.
pub(crate) fn rescan_sources(state: &mut EditorState, app: &mut App) {
    if state.is_playing { return; }
    if let Err(error) = state.try_reload_prefab_sources(app, None) { state.log("WARN", error); }
    state.refresh_assets();
}

fn fallback(state: &mut EditorState, entity: Entity, key: &str, component: bool) {
    let mut targets = if component { Vec::new() } else { field_controls(key, entity) };
    if key == "camera_target_texture" { targets.push(crate::render_texture_actions::CAMERA.into()); }
    if super::fields::collider_surface_field(key) { targets.push("Fold_Phys3dSurface".into()); }
    if let Some(toggle) = match key {
        "hinge_joint_2d.limits" => Some("P2HingeUseLimits"), "hinge_joint_2d.motor" => Some("P2HingeUseMotor"),
        "hinge_joint_3d.limits" => Some("Chk_Hj3dUseLimits"), "hinge_joint_3d.motor" => Some("Chk_Hj3dUseMotor"),
        _ => None,
    } { targets.push(toggle.into()); }
    targets.extend(super::fields::authoring_2d::fallback(key));
    targets.extend(super::fields::destination_fold(key));
    if component || super::fields::is_whole(key) { targets.push(apply::ghost_menu(key)); }
    // Projection, enabled maps and component presence can hide the primary control.
    targets.push("PrefabOverridesBtn".into());
    focus(state, targets[0].clone());
    state.prefab_ui.focus_fallbacks = targets;
}

fn jump(state: &mut EditorState, app: &mut App, entity: Entity, key: &str) {
    if state.inspector_locked && state.inspected_entity() != Some(entity) {
        state.status_message = format!("Unlock the Inspector to inspect '{}'", hierarchy_label(app, entity));
        return;
    }
    crate::keyboard::finish_text_focus(state, app);
    let mut ancestor = app.world.get::<ParentEntity>(entity).map(|parent| parent.0);
    let mut seen = std::collections::HashSet::new();
    while let Some(parent) = ancestor.filter(|parent| seen.insert(*parent)) {
        state.collapsed_nodes.remove(&parent.to_bits());
        ancestor = app.world.get::<ParentEntity>(parent).map(|parent| parent.0);
    }
    state.hierarchy_search.clear();
    state.select_entity(Some(entity), app);
    if key == "transform.scale" && app.world.get::<me_scene::RectTransform>(entity).is_some()
        && app.world.get::<me_scene::UiCanvas>(entity).is_none() {
        state.canvas_fields_folded.remove("Fold_Rect");
    } else if let Some(fold) = super::fields::destination_fold(key) {
        if fold == "Fold_Transform" { state.fold_transform = false; }
        else if fold == "Fold_MeshFilter" { state.fold_mesh_filter = false; }
        else if fold == "Fold_Mesh" {
            state.fold_mesh = false;
            crate::mesh_inspector::reveal_renderer_group(state, key);
        }
        else if fold == "Fold_Material" { state.fold_material = false; }
        else if fold == "Fold_Camera" {
            state.fold_camera = false;
            if key == "camera.pixel_perfect_2d" { state.canvas_fields_folded.remove("Fold_PixelPerfect2D"); }
        }
        else if fold == "Fold_Audio" { state.fold_audio = false; }
        else if fold == "Fold_AudioLst" { state.audio.fold_listener = false; }
        else if fold == "Fold_RigidBody" { state.fold_rigidbody = false; }
        else if fold == "Fold_Collider" {
            state.fold_collider = false;
            if super::fields::collider_surface_field(key) {
                state.canvas_fields_folded.insert("Fold_Phys3dSurface");
            }
        }
        else if fold == "Fold_DirLight" { state.fold_directional_light = false; }
        else if fold == "Fold_PointLight" { state.fold_point_light = false; }
        else if fold == "Fold_SpotLight" { state.fold_light = false; }
        else if let Some(crate::state::CompKind::GraphicEffect(kind)) = crate::inspector_actions::comp_from_trigger(&fold) {
            state.graphic_effects.collapsed[kind as usize] = false;
        }
        else if let Some(slot) = fold.strip_prefix("Fold_Script_").and_then(|slot| slot.parse::<u32>().ok()) {
            state.script_ui.folded_slots.remove(&(entity, slot));
        } else { state.canvas_fields_folded.remove(fold.as_str()); }
    }
    if matches!(key, "ui_text.font" | "ui_text.fallback_fonts") {
        state.canvas_fields_folded.remove("Fold_UiTextConfigured");
        state.canvas_fields_folded.remove("Fold_UiTextExtra");
        if key == "ui_text.fallback_fonts" { state.font_ui.local_folded = false; }
    }
    super::fields::authoring_2d::reveal(state, entity, key);
    state.focus_panel = FocusPanel::Inspector;
    if key.is_empty() { focus(state, "PrefabSelectAssetBtn".into()); } else { fallback(state, entity, key, false); }
}

fn revert_item(state: &mut EditorState, app: &mut App, entity: Entity, key: &str, component: bool, keep_popup: bool) {
    if !crate::inspector_image_fill::gradient::text::field_editable(key, state, &app.world, entity) { return; }
    if matches!(key, "collider_material_3d" | "physics_combine_3d") && app.world.get::<me_physics::Collider3D>(entity).is_none() { return; }
    let op = if component { SceneOp::RevertPrefabComponent { entity_bits: entity.to_bits(), component_key: key.into() } }
        else { SceneOp::RevertPrefabField { entity_bits: entity.to_bits(), field_key: key.into() } };
    if !transact(state, app, "Revert Prefab Override", op) { return; }
    if !keep_popup { fallback(state, entity, key, component); return; }
    let item = super::inspector_prefab_popup::item_id(app, entity, key);
    let rows = state.prefab_ui.popup_rows.borrow();
    let next = rows.iter().position(|(id, _)| id == &item).and_then(|index| rows.get(index + 1).or_else(|| index.checked_sub(1).and_then(|prev| rows.get(prev)))).map(|(id, _)| id.clone());
    drop(rows);
    if let Some(next) = next { focus(state, next); }
    else { dismiss(state); }
}

/// Called before generic menu closing and command dispatch, with the current hit tree.
pub(crate) fn click(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if (state.open_menu == OpenMenu::CompContext || state.open_menu == OpenMenu::CanvasPicker && state.component_menu_owner.is_some())
        && matches!(name, "CompCtx_RevertComp" | "CompCtx_RemoveAddedComp" | "CompCtx_ApplyPrefab")
        && crate::inspector_actions::components::current_owner(state, app).is_none()
    { return true; }
    if apply::command(name, state, app) { return true; }
    let hier = name.starts_with("HierPrefab");
    let row = name.starts_with("PrefabOvrItem_") || name.starts_with("PrefabOvrRevert_") || name.starts_with("PrefabOvrApply_");
    let control = hier || row || name.starts_with("Prefab") || name.starts_with("RevertField_")
        || name.starts_with("RevertRemovedComp_") || name.starts_with("FieldCtx_")
        || matches!(name, "CompCtx_RevertComp" | "CompCtx_RemoveAddedComp" | "CompCtx_ApplyPrefab");
    let component_menu = state.prefab_ui.menu_hits.borrow().iter().find(|(id, _)| id == name).map(|(_, key)| key.clone());
    if !control && component_menu.is_none() { return false; }
    let entity = if hier { state.selected } else { state.inspected_entity() };
    let Some(entity) = entity else { return control };
    if !hier && state.inspected_entities() != [entity] { return true; }
    if !hier && is_menu(state.open_menu) && state.prefab_ui.owner != Some(entity) { dismiss(state); return true; }
    if !hier && (name.starts_with("RevertField_") || name.starts_with("RevertRemovedComp_") || component_menu.is_some())
        && state.prefab_ui.layout_owner.get().is_some_and(|owner| owner != entity) { return true; }
    if linked(app, entity).is_none() { return control; }
    if !hier && name != "PrefabSelectAssetBtn" { state.focus_panel = FocusPanel::Inspector; }
    crate::keyboard::finish_text_focus(state, app);
    if !hier && state.inspected_entity() != Some(entity) { return true; }
    if name.starts_with("FieldCtx_") && state.open_menu == OpenMenu::PrefabFieldContext
        && state.prefab_ui.field_checkpoint.is_some_and(|checkpoint| checkpoint != (entity, history_id(app)))
    {
        dismiss(state);
        state.status_message = "Prefab history changed. Reopen the field menu.".into();
        return true;
    }
    let Some(node) = linked(app, entity).cloned() else { return control };
    let can_revert = can_revert_member(state, entity, &node);
    if let Some(key) = component_menu {
        // Preserve the existing component menu for components with other editor actions.
        if name.starts_with("CompMenu_") || name.starts_with(apply::GHOST_MENU) {
            menu(state, entity, OpenMenu::PrefabComponentContext, Some(key), [0.0; 2]);
            return true;
        }
        return false;
    }
    match name {
        "PrefabSelectAssetBtn" | "HierPrefabSelectAsset" => {
            if hier { state.close_menus(); }
            if app.world.get_resource::<PrefabSourceRegistry>().is_some_and(|registry| registry.nested_document(&node.source).is_some()
                || registry.get(&node.source).is_some_and(|entry| entry.nested_issue.is_some())) {
                let source = node.source_state.resolved_source().unwrap_or(node.source);
                select_nested_asset(state, &source);
            } else { select_asset(state, &node); }
        }
        "PrefabSelectNestedChildBtn" => {
            let Some(position) = scene_position(&app.world, entity) else { return true; };
            if nested_child_path(state, &position).is_none() { return true; }
            select_nested_asset(state, &position.child);
        }
        "PrefabRevertNestedPositionBtn" if scene_position(&app.world, entity)
            .is_some_and(|position| can_revert_position(state, app, &node, &position)) => {
            match revert_scene_position(&mut app.world, entity) {
                Ok(batch) if !batch.ops.is_empty() => { state.commit_tx(app, batch); }
                Ok(_) => {}
                Err(error) => state.status_message = error,
            }
            focus(state, name.into());
        }
        "PrefabSelectBaseBtn" | "PrefabPopupSelectBaseBtn" => {
            if state.open_menu == OpenMenu::PrefabOverrides { dismiss(state); }
            select_base(state, app, &node);
        }
        "PrefabSelectRootBtn" => { dismiss(state); jump(state, app, node.instance_root, ""); }
        "PrefabOverridesPopup" => {}
        "PrefabOverridesBtn" => {
            if state.open_menu == OpenMenu::PrefabOverrides { dismiss(state); }
            else {
                menu(state, entity, OpenMenu::PrefabOverrides, None, [0.0; 2]);
                state.prefab_ui.list_scroll.set(0);
                focus(state, "PrefabOverridesPopup".into());
            }
        }
        "PrefabRevertMenuBtn" if can_revert_instance(state, app, &node) => {
            if state.open_menu == OpenMenu::PrefabRevertAll { dismiss(state); }
            else { menu(state, entity, OpenMenu::PrefabRevertAll, None, [0.0; 2]); focus(state, "PrefabRevertWithOriginItem".into()); }
        }
        "PrefabPopupCloseBtn" => { dismiss(state); }
        "PrefabRescanSourceBtn" if !state.is_playing => {
            apply::rescan(state, app);
            if state.open_menu == OpenMenu::None { focus(state, "PrefabOverridesBtn".into()); }
        }
        apply::ALL if state.open_menu == OpenMenu::PrefabOverrides => apply::open(state, app, entity, PrefabApplyScope::Instance),
        "FieldCtx_ApplyField" if state.open_menu == OpenMenu::PrefabFieldContext => {
            if let Some(field) = state.prefab_ui.target.as_deref().and_then(|key| key.parse().ok()) {
                apply::open(state, app, entity, PrefabApplyScope::Field(field));
            }
        }
        apply::COMPONENT if matches!(state.open_menu, OpenMenu::PrefabComponentContext | OpenMenu::CompContext | OpenMenu::ScriptSlotMenu | OpenMenu::CanvasPicker) => {
            if let Some(scope) = super::component_context_key(state).and_then(|key| super::component_scope(app, state, entity, &key)) {
                apply::open(state, app, entity, scope);
            }
        }
        "PrefabUnpackBtn" | "HierPrefabUnpack" if can_unpack(state, app, &node) => {
            state.close_menus();
            state.prefab_ui.keyboard = None;
            transact(state, app, "Unpack Prefab", SceneOp::UnpackPrefabInstance { instance_root_bits: node.instance_root.to_bits() });
        }
        "PrefabRevertAllBtn" | "PrefabPopupRevertAllBtn" | "HierPrefabRevertAll" | "PrefabRevertWithOriginItem" if can_revert_instance(state, app, &node) => {
            state.close_menus();
            focus(state, "PrefabRevertAllBtn".into());
            let bits = node.instance_root.to_bits();
            let op = if name == "PrefabRevertWithOriginItem" { SceneOp::RevertPrefabInstanceWithOrigin { instance_root_bits: bits } }
                else { SceneOp::RevertPrefabInstance { instance_root_bits: bits } };
            transact(state, app, "Revert Prefab Instance", op);
        }
        "FieldCtx_RevertField" | "FieldCtx_RevertRootOrigin" if can_revert && state.open_menu == OpenMenu::PrefabFieldContext => {
            let key = state.prefab_ui.target.clone();
            dismiss(state);
            if let Some(key) = key {
                let placement = key.parse::<PrefabFieldId>().is_ok_and(|key| key.is_root_placement(entity == node.instance_root));
                if !nested_placement_locked(app, entity, &key)
                    && placement == (name == "FieldCtx_RevertRootOrigin") && (placement || node.overridden_fields.contains(&key)) {
                    revert_item(state, app, entity, &key, false, false);
                }
            }
        }
        "CompCtx_RevertComp" | "CompCtx_RemoveAddedComp" if can_revert && matches!(state.open_menu, OpenMenu::PrefabComponentContext | OpenMenu::CompContext | OpenMenu::ScriptSlotMenu | OpenMenu::CanvasPicker) => {
            let scope = super::component_context_key(state).and_then(|key| super::component_scope(app, state, entity, &key));
            state.close_menus();
            match scope {
                Some(PrefabApplyScope::MeshSection(section)) if name == "CompCtx_RevertComp" => {
                    let ops = section.fields().iter().copied().filter(|&key| node.overridden_fields.contains(key))
                        .map(|key| SceneOp::RevertPrefabField { entity_bits: entity.to_bits(), field_key: key.into() }).collect();
                    if state.commit_tx(app, TransactionBatch { label: "Revert Prefab Mesh Section".into(), ops }).is_some() {
                        focus(state, super::mesh_menu(section).into());
                    }
                }
                Some(PrefabApplyScope::Component(key)) if super::fields::marked_component(app, &node, key.as_str())
                    .is_some_and(|added| key.as_str() != "mesh" || added == (name == "CompCtx_RemoveAddedComp")) =>
                    revert_item(state, app, entity, key.as_str(), true, false),
                _ => {}
            }
        }
        _ => {
            if let Some(key) = name.strip_prefix("RevertField_").filter(|key| {
                node.overridden_fields.contains(*key) && super::fields::enabled(name, app, state, entity)
            }) {
                if key.parse::<PrefabFieldId>().is_ok_and(|key| !key.is_root_placement(entity == node.instance_root)) {
                    revert_item(state, app, entity, key, false, false);
                }
            } else if let Some(key) = name.strip_prefix("RevertRemovedComp_").filter(|key| can_revert && node.overridden_fields.contains(*key)) {
                revert_item(state, app, entity, key, true, false);
            } else if row && state.open_menu == OpenMenu::PrefabOverrides {
                let selecting = name.starts_with("PrefabOvrItem_");
                let applying = name.starts_with("PrefabOvrApply_");
                let id = name.splitn(3, '_').nth(1).and_then(|id| id.parse::<u64>().ok());
                let key = name.splitn(3, '_').nth(2);
                if let (Some(id), Some(key)) = (id, key)
                    && let Some(target) = super::members(app, node.instance_root).into_iter().find(|target| super::stable_id(app, *target) == id)
                    && let Some(target_node) = linked(app, target).filter(|target_node| target_node.instance_root == node.instance_root)
                    && super::overrides(app, target).contains(&key)
                    && !nested_placement_locked(app, target, key)
                {
                    if selecting { dismiss(state); jump(state, app, target, key); }
                    else if applying && super::fields::supports_list_apply(key) && (!state.inspector_locked || entity == target)
                        && let Ok(field) = key.parse::<PrefabFieldId>() {
                        let scope = PrefabApplyScope::Field(field);
                        if let Some(reason) = apply::scope_reason(app, state, target, &scope) {
                            state.status_message = reason.into();
                        } else {
                            dismiss(state);
                            jump(state, app, target, key);
                            apply::open(state, app, target, scope);
                        }
                    }
                    else if !applying && can_revert_member(state, target, target_node) {
                        let component = key.parse::<PrefabFieldId>().is_ok_and(|field| field.component_key() == Some(key));
                        revert_item(state, app, target, key, component, true);
                    }
                }
            }
        }
    }
    true
}

pub(crate) fn key(code: KeyCode, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    if apply::key(Some(code), true, false, [false, shift, false], state, app) { return true; }
    if code == KeyCode::Escape && dismiss(state) { return true; }
    if state.focus_panel != FocusPanel::Inspector { return false; }
    if state.focused_input != FocusedInput::None {
        if code != KeyCode::Tab || state.open_menu != OpenMenu::None
            || state.inspected_entity().and_then(|entity| linked(app, entity)).is_none() { return false; }
        let from = match state.focused_input {
            FocusedInput::InspectorName => Some("InspEntityName".into()),
            FocusedInput::InspectorNumber => state.numeric_field.as_ref().map(|field| format!("Scrub_{field}")),
            FocusedInput::InspectorCanvas => state.numeric_field.as_ref().map(|field| {
                let control = format!("CanvasEdit_{field}");
                if state.prefab_ui.tab_order.borrow().contains(&control) { control } else { field.clone() }
            }),
            _ => return false,
        };
        crate::keyboard::finish_text_focus(state, app);
        if let Some(from) = from { focus(state, from); }
    }
    if state.open_menu == OpenMenu::PrefabOverrides {
        let rows = state.prefab_ui.popup_rows.borrow();
        let apply_rows = state.prefab_ui.popup_field_apply.borrow();
        let selected = state.prefab_ui.keyboard.as_deref().unwrap_or("");
        let index = rows.iter().position(|(id, _)| id == selected || revert_id(id).as_deref() == Some(selected) || row_apply_id(id).as_deref() == Some(selected))
            .unwrap_or_else(|| state.prefab_ui.list_scroll.get().min(rows.len().saturating_sub(1)));
        let mut order = vec!["PrefabPopupCloseBtn".to_owned()];
        for (id, enabled) in rows.iter() {
            order.push(id.clone());
            if *enabled && let Some(id) = revert_id(id) { order.push(id); }
            if apply_rows.contains(id) && let Some(id) = row_apply_id(id) { order.push(id); }
        }
        if state.inspected_entity().and_then(|entity| linked(app, entity)).is_some_and(|node| can_revert_instance(state, app, node)) {
            order.push("PrefabPopupRevertAllBtn".into());
        }
        order.extend(state.prefab_ui.apply.actions.borrow().iter().map(|id| (*id).to_owned()));
        let action = if code == KeyCode::Tab {
            let current = order.iter().position(|id| id == selected).unwrap_or(usize::from(rows.first().is_some()));
            let next = if shift { current.checked_sub(1).unwrap_or(order.len() - 1) } else { (current + 1) % order.len() };
            Some((order[next].clone(), false))
        } else if matches!(code, KeyCode::Enter | KeyCode::Space) && selected.starts_with("PrefabPopup") && selected != "PrefabOverridesPopup" {
            Some((selected.into(), true))
        } else { rows.get(index).and_then(|(id, can_revert)| match code {
            KeyCode::ArrowUp => rows.get(index.saturating_sub(1)).map(|(id, _)| (id.clone(), false)),
            KeyCode::ArrowDown => rows.get((index + 1).min(rows.len() - 1)).map(|(id, _)| (id.clone(), false)),
            KeyCode::Delete | KeyCode::Backspace if *can_revert && (selected == id || selected == "PrefabOverridesPopup") => revert_id(id).map(|id| (id, true)),
            KeyCode::Enter | KeyCode::Space if selected == id || selected == "PrefabOverridesPopup" => Some((id.clone(), true)),
            KeyCode::Enter | KeyCode::Space if *can_revert && revert_id(id).as_deref() == Some(selected) => Some((selected.into(), true)),
            KeyCode::Enter | KeyCode::Space if apply_rows.contains(id) && row_apply_id(id).as_deref() == Some(selected) => Some((selected.into(), true)),
            _ => None,
        }) };
        drop(rows);
        drop(apply_rows);
        if let Some((id, activate)) = action {
            if activate { click(&id, state, app); } else { focus(state, id); }
        }
        return matches!(code, KeyCode::Tab | KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Delete | KeyCode::Backspace | KeyCode::Enter | KeyCode::Space);
    }
    if state.open_menu == OpenMenu::PrefabFieldContext && matches!(code, KeyCode::ArrowDown | KeyCode::ArrowUp | KeyCode::Tab | KeyCode::Enter | KeyCode::Space) {
        let actions = field_actions(state, app);
        let current = actions.iter().position(|id| state.menu_navigation.focus.as_ref() == Some(id));
        if matches!(code, KeyCode::Enter | KeyCode::Space) {
            // Never activate a different command when the focused item has become disabled.
            if let Some(index) = current { click(&actions[index], state, app); }
        } else if !actions.is_empty() {
            let back = code == KeyCode::ArrowUp || code == KeyCode::Tab && shift;
            let next = if back { current.and_then(|i| i.checked_sub(1)).unwrap_or(actions.len() - 1) }
                else { current.map_or(0, |i| (i + 1) % actions.len()) };
            state.menu_navigation.focus = Some(actions[next].clone());
        }
        return true;
    }
    if state.open_menu == OpenMenu::PrefabRevertAll && matches!(code, KeyCode::Enter | KeyCode::Space) {
        return click("PrefabRevertWithOriginItem", state, app);
    }
    if state.open_menu != OpenMenu::None || state.inspected_entity().and_then(|e| linked(app, e)).is_none() { return false; }
    if matches!(code, KeyCode::Enter | KeyCode::Space) && let Some(id) = keyboard_target(state) {
        if click(&id, state, app) { return true; }
        if let Some(menu) = match id.as_str() {
            "OpenAddCompBtn" => Some(OpenMenu::AddComponent),
            "InspTagPick" => Some(OpenMenu::TagPick),
            "InspLayerPick" => Some(OpenMenu::LayerPick),
            _ => None,
        } { state.open_menu = menu; return true; }
        if let Some(field) = crate::insp_widgets::number_control(&id) {
            if crate::inspector_actions::material::uv_field(field) {
                if let Some(entity) = state.inspected_entity()
                    && crate::inspector_actions::material::begin_uv(state, app, entity, field)
                {
                    crate::inspector_actions::material::release_uv(state, app, field, 0.0);
                }
                return true;
            }
            crate::inspector_actions::begin_number_edit(state, app, field);
            return true;
        }
        if crate::inspector_panel::script_input::press(state, app, &id, [0.0; 2], true) { return true; }
        return crate::control_actions::handle_unity_command(&id, state, app, None);
    }
    if code == KeyCode::Tab {
        let ids = state.prefab_ui.tab_order.borrow();
        let count = ids.len();
        if count == 0 { return false; }
        let current = focus_target(state, &ids).and_then(|target| ids.iter().position(|id| id == target));
        let next = match current {
            Some(index) if shift => index.checked_sub(1).unwrap_or(count - 1),
            Some(index) => (index + 1) % count,
            None if shift => count - 1,
            None => 0,
        };
        let next = ids[next].clone();
        drop(ids);
        focus(state, next); return true;
    }
    false
}

pub(super) fn focus_target<'a>(state: &'a EditorState, order: &[String]) -> Option<&'a String> {
    state.prefab_ui.focus_fallbacks.iter().chain(state.prefab_ui.keyboard.as_ref()).find(|id| order.contains(id))
}

pub(crate) fn keyboard_target(state: &EditorState) -> Option<String> {
    focus_target(state, &state.prefab_ui.tab_order.borrow()).cloned()
}

pub(crate) fn wheel(tree: &UiTree, state: &mut EditorState, point: [f32; 2], lines: f32) -> bool {
    if state.open_menu != OpenMenu::PrefabOverrides || !crate::workspace::find_rect(tree, "PrefabOverridesPopup").is_some_and(|r| r.contains(point[0], point[1])) { return false; }
    if state.prefab_ui.apply.session.is_some() {
        apply::scroll(state, (-lines).signum() as isize);
        return true;
    }
    let last = state.prefab_ui.popup_rows.borrow().len().saturating_sub(1);
    state.prefab_ui.list_scroll.set(state.prefab_ui.list_scroll.get().saturating_add_signed((-lines).signum() as isize).min(last));
    true
}

pub(super) fn revert_id(item: &str) -> Option<String> {
    Some(format!("PrefabOvrRevert_{}", item.strip_prefix("PrefabOvrItem_")?))
}

pub(super) fn row_apply_id(item: &str) -> Option<String> {
    Some(format!("PrefabOvrApply_{}", item.strip_prefix("PrefabOvrItem_")?))
}

pub(super) fn origin_preview(app: &App, entity: Entity, node: &PrefabInstanceNode, key: &str) -> Option<String> {
    let field = key.parse::<PrefabFieldId>().ok()?;
    let source = read_prefab_field(source_record(app, node)?, &field).ok()??;
    let current = match key {
        "transform.translation" => me_scene::prefab_diff::PrefabFieldValue::new(&app.world.get::<me_ecs::LocalTransform>(entity)?.translation).ok()?,
        "rect_transform.anchored_position" => me_scene::prefab_diff::PrefabFieldValue::new(&app.world.get::<me_scene::RectTransform>(entity)?.anchored_position).ok()?,
        _ => return None,
    };
    (source != current).then(|| source.as_ron().to_owned())
}
