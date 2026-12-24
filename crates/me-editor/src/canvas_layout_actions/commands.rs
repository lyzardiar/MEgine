//! Native command dispatch and reversible group authoring.

use super::*;

pub(crate) fn allows_rect_field(app: &App, entity: Entity, field: &str) -> bool {
    use me_ui_bridge::CanvasLayoutAxisSource as Source;
    if matches!(field, "PivotX" | "PivotY") || field.starts_with("Rect") || field.starts_with("Anchor") {
        if content_fit::screen_root(&app.world, entity) { return false; }
    }
    let size_axis = match field {
        "RectWidth" | "RectLeft" | "RectRight" => Some(0),
        "RectHeight" | "RectTop" | "RectBottom" => Some(1),
        _ => None,
    };
    if size_axis.is_some_and(|axis| matches!(content_fit::source(app, entity, axis), Source::SelfFitter | Source::AspectRatioFitter)) { return false; }
    if let Some(axis) = match field { "RectPosX" => Some(0), "RectPosY" => Some(1), _ => None }
        && frame(&app.world).and_then(|frame| frame.aspect_fit_status(entity)).is_some_and(|status| status.position_sources[axis] == Source::AspectRatioFitter) { return false; }
    let Some((_, group)) = driven_parent(app, entity) else { return true };
    let rect = app.world.get::<RectTransform>(entity).unwrap();
    match field {
        "RectWidth" => !group.kind.control_axes()[0] && rect.anchor_min[0] >= rect.anchor_max[0],
        "RectHeight" => !group.kind.control_axes()[1] && rect.anchor_min[1] >= rect.anchor_max[1],
        "RectPosX" | "RectPosY" | "RectLeft" | "RectRight" | "RectTop" | "RectBottom" | "AnchorMinX" | "AnchorMinY" | "AnchorMaxX" | "AnchorMaxY" => false,
        _ => true,
    }
}

fn edit_preferred(state: &mut EditorState, app: &mut App, entity: Entity, group: UiLayoutGroup, rect: RectTransform) {
    if matches!(group.kind, LayoutGroupKind::Grid(_)) { return; }
    let axes = group.kind.control_axes();
    let Some(first) = axes.iter().position(|&axis| axis) else { return };
    let mut element = app.world.get::<UiLayoutElement>(entity).copied().unwrap_or_default();
    for (axis, controlled) in axes.into_iter().enumerate() {
        if controlled {
            field_override(&mut element, 1, axis).get_or_insert(rect.size_delta[axis].max(0.0));
        }
    }
    set_element(state, app, entity, Some(element));
    state.canvas_fields_folded.remove(ELEMENT_FOLD);
    let field = OVERRIDES[1][first].0;
    if let Some(value) = field_value(&app.world, entity, field) { focus_number(state, field, value); }
}

fn use_fixed_size(state: &mut EditorState, app: &mut App, entity: Entity, group: UiLayoutGroup, mut rect: RectTransform) {
    let Some(size) = frame(&app.world).and_then(|frame| frame.layout_slot(entity)).map(|slot| slot.size().to_array()) else { return };
    let mut changed = false;
    for (axis, controlled) in group.kind.control_axes().into_iter().enumerate() {
        if !controlled && rect.anchor_min[axis] < rect.anchor_max[axis] {
            rect.anchor_min[axis] = 0.5;
            rect.anchor_max[axis] = 0.5;
            rect.size_delta[axis] = size[axis];
            changed = true;
        }
    }
    if changed { edit_components(state, app, entity, "Use Fixed Size", [Edit::Rect(Some(rect))]); }
}

pub(super) fn can_bake(state: &EditorState, app: &App, entity: Entity) -> bool {
    if state.inspected_entities() != [entity] || !components::editable(state, entity, Kind::LayoutGroup)
        || !app.world.get::<UiLayoutGroup>(entity).is_some_and(|g| g.enabled) { return false; }
    let Some(frame) = frame(&app.world) else { return false };
    frame.layout_group_info(entity).is_some() && !frame.nodes.iter().any(|node| state.locked_entities.contains(&node.entity.to_bits())
        && frame.layout_driver(node.entity).is_some_and(|driver| driver.parent == entity))
}

fn bake(state: &mut EditorState, app: &mut App, entity: Entity) -> Option<()> {
    if !can_bake(state, app, entity) { return None; }
    let mut group = *app.world.get::<UiLayoutGroup>(entity)?;
    let frame = frame(&app.world)?;
    let info = frame.layout_group_info(entity)?;
    let mut ops = Vec::new();
    let mut baked_count = 0;
    for node in &frame.nodes {
        if !frame.layout_driver(node.entity).is_some_and(|driver| driver.parent == entity) { continue; }
        let rect = *app.world.get::<RectTransform>(node.entity)?;
        let slot = frame.layout_slot(node.entity)?;
        let baked = rect_for_slot(rect, slot, node.parent_local_rect);
        if !baked.anchored_position.into_iter().chain(baked.size_delta).all(f32::is_finite) { return None; }
        if baked != rect {
            if crate::inspector_2d_actions::object_locked(state, &app.world, node.entity) { return None; }
            ops.push(edit_op(node.entity, Edit::Rect(Some(baked))));
        }
        baked_count += 1;
    }
    if baked_count != info.participating { return None; }
    group.enabled = false;
    ops.push(edit_op(entity, Edit::LayoutGroup(Some(group))));
    state.commit_tx(app, TransactionBatch { label: "Bake Layout Group".into(), ops })?;
    Some(())
}

fn move_slot(state: &mut EditorState, app: &mut App, entity: Entity, after: bool) {
    let Some(frame) = frame(&app.world) else { return };
    let Some(driver) = frame.layout_driver(entity) else { return };
    // Frame order follows the Hierarchy even when the layout reverses positions.
    let siblings = frame.nodes.iter().filter(|node| frame.layout_driver(node.entity).is_some_and(|other| other.parent == driver.parent));
    let target = if after {
        siblings.skip_while(|node| node.entity != entity).nth(1)
    } else {
        siblings.take_while(|node| node.entity != entity).last()
    };
    if let Some(target) = target { state.drop_sibling(app, entity, target.entity, after); }
}

pub(crate) fn handle_command(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if (name.starts_with("Layout") || name.starts_with("CanvasEdit_Layout")
        || name.starts_with("CanvasPick_Layout") || name.starts_with("Add2D_Layout")
        || matches!(name, "RectEditPrefSizeBtn" | "RectConvertPointAnchorBtn"))
        && state.inspected_entities().iter().any(|&e| crate::inspector_2d_actions::object_locked(state, &app.world, e)) { return true; }
    if aspect::handle(name, state, app, entity) || content_fit::handle(name, state, app, entity) { return true; }
    match name {
        GROUP_FOLD | ELEMENT_FOLD => {
            let fold = if name == GROUP_FOLD { GROUP_FOLD } else { ELEMENT_FOLD };
            if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        }
        GROUP_MENU | ELEMENT_MENU => {
            let anchor = if name == GROUP_MENU { GROUP_MENU } else { ELEMENT_MENU };
            crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CompContext, anchor);
            state.context_comp = crate::inspector_actions::comp_from_trigger(name);
        }
        "LayoutMenu_BakeToRects" => {
            if state.inspected_entities().len() != 1 { return true; }
            if bake(state, app, entity).is_none() { state.status_message = "Layout preview is unavailable for Bake".into(); }
        }
        "LayoutElemMenu_Reset" | "LayoutElemMenu_Remove" | "LayoutMenu_Reset" | "LayoutMenu_Remove" => {
            state.context_comp = Some(if name.starts_with("LayoutElem") { Kind::LayoutElement } else { Kind::LayoutGroup });
            components::context(if name.ends_with("Reset") { "CompCtx_Reset" } else { "CompCtx_Remove" }, state, app, entity);
        }
        "Add2D_LayoutElement" | "Add2D_LayoutHorizontal" | "Add2D_LayoutVertical" | "Add2D_LayoutGrid" => components::add(state, app, components::targets(state).to_vec(), name),
        "RectSelectLayoutParentBtn" | "RectEditPrefSizeBtn" | "RectConvertPointAnchorBtn" => {
            if state.inspected_entities().len() > 1 || name != "RectSelectLayoutParentBtn" && !components::editable(state, entity, Kind::LayoutElement) { return true; }
            if let Some((parent, group)) = driven_parent(app, entity) {
                let rect = *app.world.get::<RectTransform>(entity).unwrap();
                match name {
                    "RectSelectLayoutParentBtn" => {
                        if state.inspector_locked { state.locked_entity = Some(parent); state.insp_scroll = 0.0; }
                        state.select_entity(Some(parent), app);
                    }
                    "RectEditPrefSizeBtn" => edit_preferred(state, app, entity, group, rect),
                    _ => use_fixed_size(state, app, entity, group, rect),
                }
            }
        }
        "LayoutMovePrevBtn" | "LayoutMoveNextBtn" => {
            if state.inspected_entities().len() == 1 && components::editable(state, entity, Kind::LayoutGroup) { move_slot(state, app, entity, name == "LayoutMoveNextBtn"); }
        }
        _ => {
            if let Some(anchor) = GROUP_PICKERS.into_iter().find(|&id| id == name) {
                if !state.inspected_entities().iter().all(|&e| components::editable(state, e, Kind::LayoutGroup) && app.world.get::<UiLayoutGroup>(e).is_some_and(|g| anchor == "LayoutKindPickBtn" || matches!(g.kind, LayoutGroupKind::Grid(_)))) { return true; }
                state.canvas_picker_page = 0;
                crate::inspector_actions::components::MenuOwner::bind_shared_picker(state, OpenMenu::CanvasPicker, anchor);
            } else if let Some((picker, index)) = name.strip_prefix("CanvasPick_").and_then(|key| key.rsplit_once('_'))
                && let Some(entries) = picker_entries(picker) {
                if let Ok(index) = index.parse::<usize>() && index < entries.len() { apply_picker(state, app, picker, index); }
            } else if let Some(field) = name.strip_prefix("CanvasEdit_").filter(|field| field.starts_with("Layout")) {
                if state.numeric_field.as_deref() != Some(field) || state.focused_input != FocusedInput::InspectorCanvas {
                    let kind = if override_index(field, false).is_some() { Kind::LayoutElement } else { Kind::LayoutGroup };
                    if state.inspected_entities().iter().all(|&e| components::editable(state, e, kind))
                        && let Some(value) = selection_value(state, app, field) { focus_number(state, field, value); }
                }
            } else if toggle_group(state, app, name).is_none() && toggle_element(state, app, name).is_none() {
                return false;
            }
        }
    }
    true
}
