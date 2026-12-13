use super::{FOLD, MENU, LAYER, ORDER, SCRUB, scope, group_name};
use crate::{canvas_ops, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use crate::menu_engine::{MenuEntry, item_ex};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity, SiblingIndex, World, WorldTransform};
use me_render::{SortingGroup, SORTING_LAYERS_2D};
use me_scene::{SceneName, SceneOp, TransactionBatch, capture_scene_subtree};
use me_ui::icons::lucide as ic;
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

pub(crate) const CREATE: &str = "CreateSortingGroupBtn";
pub(crate) const ADD: &str = "Add2D_SortingGroup";

#[derive(Default)]
pub(crate) struct Authoring {
    scrub: Option<OrderScrubSession>,
    flash: Option<(Entity, &'static str, [f32; 4], Instant)>,
    pub(crate) modifiers: [bool; 2],
}

pub(crate) fn flash_color(state: &EditorState, entity: Entity, id: &str) -> Option<[f32; 4]> {
    state.sorting_group.flash.filter(|&(owner, field, _, at)| owner == entity && field == id && at.elapsed() < Duration::from_millis(200)).map(|(_, _, color, _)| color)
}

fn flash(state: &mut EditorState, entity: Entity, field: &'static str, color: [f32; 4]) {
    state.sorting_group.flash = Some((entity, field, color, Instant::now()));
}

pub(crate) fn add_entry(world: &World, target: Option<Entity>, playing: bool, editable: bool) -> MenuEntry {
    let reason = if playing { "Read-only while playing" } else if target.is_none_or(|e| world.get_entity(e).is_err()) { "Select a GameObject" }
        else if target.is_some_and(|e| world.get::<SortingGroup>(e).is_some()) { "Already added" }
        else if !editable { "Entity is locked" } else { "" };
    item_ex(ADD, Some(ic::LAYERS), "Sorting Group", reason, reason.is_empty(), false)
}

fn create(state: &mut EditorState, app: &mut App) {
    if state.is_playing { return; }
    let selected = state.selected.filter(|e| app.world.get_entity(*e).is_ok());
    let canvas = selected.and_then(|e| canvas_ops::canvas_ancestor(&app.world, e)).is_some();
    let parent = selected.filter(|_| !canvas);
    let position = state.scene_ctx_point_2d.take().filter(|_| parent.is_none()).unwrap_or_default();
    let mut sibling = canvas_ops::next_sibling(&app.world, parent);
    for entity in app.world.archetypes().iter().flat_map(|archetype| archetype.entities()).map(|e| e.id()) {
        if app.world.get::<me_ecs::tilemap::Tilemap>(entity).is_some() && app.world.get::<ParentEntity>(entity).map(|parent| parent.0) == parent {
            sibling = sibling.max(canvas_ops::order_key(&app.world, entity).0.saturating_add(1));
        }
    }
    // Use the scene's single-transaction subtree insertion and its existing undo/redo and record-ID machinery.
    let mut template = World::new();
    let seed = template.spawn((SceneName("Sorting Group".into()), SortingGroup::default(), LocalTransform::IDENTITY, WorldTransform::default(), SiblingIndex(sibling))).id();
    let Some(subtree) = capture_scene_subtree(&mut template, seed) else { return; };
    let op = SceneOp::PasteSubtree { subtree: Box::new(subtree), parent, root_offset: position.to_array() };
    if let Some(entity) = commit(state, app, "Create Sorting Group", op).and_then(|created| created.first().copied()) {
        state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
        if let Some(parent) = parent { state.collapsed_nodes.remove(&parent.to_bits()); }
        state.canvas_fields_folded.remove(FOLD);
        state.selected_asset = None;
        state.rule_tile.show_inspector = false;
        state.select_entity(Some(entity), app);
        if !canvas { state.rect_tool = false; }
        if canvas { state.status_message = "Created Sorting Group at Scene Root (SortingGroup governs World 2D renderers)".into(); }
    }
}

fn commit(state: &mut EditorState, app: &mut App, label: &str, op: SceneOp) -> Option<Vec<Entity>> {
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] })
}

fn add(state: &mut EditorState, app: &mut App) {
    let target = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    state.close_menus();
    if state.is_playing { state.status_message = "Read-only while playing".into(); return; }
    let Some(entity) = target.filter(|e| app.world.get_entity(*e).is_ok()) else { state.status_message = "Select a GameObject".into(); return; };
    if state.locked_entities.contains(&entity.to_bits()) { return; }
    let duplicate = app.world.get::<SortingGroup>(entity).is_some();
    let op = SceneOp::AddSortingGroup { entity_bits: entity.to_bits(), group: SortingGroup::default() };
    if commit(state, app, "Add Sorting Group", op).is_some() { state.canvas_fields_folded.remove(FOLD); }
    else if duplicate { flash(state, entity, FOLD, pk::WARN); state.status_message = "Sorting Group · Already added".into(); }
}

fn write(state: &mut EditorState, app: &mut App, entity: Entity, group: SortingGroup, label: &str) {
    if app.world.get::<SortingGroup>(entity).is_none_or(|before| *before == group) { return; }
    if group.sorting_layer.trim().is_empty() || group.sorting_layer.len() > 64 {
        flash(state, entity, LAYER, pk::ERR);
        state.status_message = "Sorting Layer requires 1–64 UTF-8 bytes and a nonblank name".into();
        return;
    }
    if state.is_playing {
        *app.world.get_mut::<SortingGroup>(entity).unwrap() = group;
        app.tick_edit_only();
    } else { commit(state, app, label, SceneOp::UpdateSortingGroup { entity_bits: entity.to_bits(), group }); }
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    if !matches!(picker, LAYER | MENU) { return None; }
    let entity = state.inspected_entity()?;
    let group = app.world.get::<SortingGroup>(entity)?;
    let editable = !state.locked_entities.contains(&entity.to_bits());
    Some(if picker == LAYER {
        SORTING_LAYERS_2D.iter().enumerate().map(|(index, (name, rank))| {
            item_ex(format!("SortingGroupLayer_{index}"), None, *name, format!("{rank:+}"), editable, group.sorting_layer == *name)
        }).collect()
    } else {
        let enabled = editable && !state.is_playing;
        vec![item_ex("CompCtx_Reset", Some(ic::ROTATE_CCW), "Reset", "", enabled && *group != SortingGroup::default(), false),
            item_ex("CompCtx_Remove", Some(ic::TRASH_2), "Remove Component", "", enabled, false)]
    })
}

pub(crate) fn keep_menu(state: &EditorState, id: &str) -> bool {
    (id == ADD && state.open_menu == OpenMenu::Component)
        || (matches!(id, "CompCtx_Reset" | "CompCtx_Remove") && state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(MENU))
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    match id {
        CREATE => { create(state, app); return true; }
        ADD => { add(state, app); return true; }
        FOLD => { if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); } return true; }
        SCRUB => return true,
        _ => {}
    }
    let context = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(MENU);
    let layer = id.strip_prefix("SortingGroupLayer_").and_then(|index| index.parse::<usize>().ok()).and_then(|index| SORTING_LAYERS_2D.get(index));
    let locator = matches!(id, "Btn_SgPingGroup" | "Btn_SgSelectGroup" | "Btn_SgSelectDisabledGroup" | "Btn_SgSelectOuterGroup");
    if !matches!(id, MENU | LAYER | "Chk_SortingGroupEnabled" | "Chk_SortingGroupSortAtRoot" | "Btn_SortingGroupResetLayerDefault"
        | "CanvasEdit_SortingGroupOrder" | "SortingGroupOrderIncBtn" | "SortingGroupOrderDecBtn")
        && !(context && matches!(id, "CompCtx_Reset" | "CompCtx_Remove")) && layer.is_none() && !locator { return false; }
    if context && matches!(id, "CompCtx_Reset" | "CompCtx_Remove") { state.close_menus(); }
    let Some(entity) = state.inspected_entity() else { return true; };
    if locator { locate(id, state, app, entity); return true; }
    if state.locked_entities.contains(&entity.to_bits()) { return true; }
    let Some(mut group) = app.world.get::<SortingGroup>(entity).cloned() else { return true; };
    let label = match id {
        MENU => {
            state.canvas_picker_page = 0;
            crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CanvasPicker, MENU);
            return true;
        }
        LAYER => {
            state.canvas_picker_page = 0;
            crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CanvasPicker, LAYER);
            return true;
        }
        "CanvasEdit_SortingGroupOrder" => {
            if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(ORDER) { return true; }
            state.focus_panel = FocusPanel::Inspector;
            state.focused_input = FocusedInput::InspectorCanvas;
            state.numeric_field = Some(ORDER.into());
            state.numeric_draft = group.order_in_layer.to_string();
            state.canvas_replace_draft = true;
            return true;
        }
        "CompCtx_Remove" if !state.is_playing => {
            commit(state, app, "Remove Sorting Group", SceneOp::RemoveSortingGroup { entity_bits: entity.to_bits() });
            return true;
        }
        "CompCtx_Reset" if !state.is_playing => { group = SortingGroup::default(); "Reset Sorting Group" }
        "Chk_SortingGroupEnabled" => { group.enabled = !group.enabled; "Toggle Sorting Group" }
        "Chk_SortingGroupSortAtRoot" => { group.sort_at_root = !group.sort_at_root; "Change Sorting Group Root" }
        "Btn_SortingGroupResetLayerDefault" => { group.sorting_layer = "Default".into(); "Repair Sorting Group Layer" }
        "SortingGroupOrderIncBtn" | "SortingGroupOrderDecBtn" => {
            let amount = if state.canvas_pick_modifiers[0] { 10 } else { 1 };
            let delta = if id.ends_with("DecBtn") { -amount } else { amount };
            group.order_in_layer = group.order_in_layer.saturating_add(delta);
            "Change Sorting Group Order"
        }
        _ if layer.is_some() => {
            state.close_menus();
            group.sorting_layer = layer.unwrap().0.into();
            "Change Sorting Group Layer"
        }
        _ => return true,
    };
    write(state, app, entity, group, label);
    true
}

fn locate(id: &str, state: &mut EditorState, app: &mut App, entity: Entity) {
    cancel(state, app);
    let feedback = scope(&app.world, entity, id != "Btn_SgSelectOuterGroup");
    let target = match id {
        "Btn_SgSelectDisabledGroup" => feedback.disabled,
        _ => feedback.nearest.or(feedback.disabled),
    };
    let Some(target) = target else { return; };
    state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
    let mut current = target;
    for _ in 0..app.world.entities().len() {
        let Some(parent) = app.world.get::<ParentEntity>(current) else { break; };
        state.collapsed_nodes.remove(&parent.0.to_bits());
        current = parent.0;
    }
    state.hierarchy_search.clear();
    state.script_ui.reveal_hierarchy.set(Some(target));
    state.script_ui.hierarchy_flash = Some((target, Instant::now()));
    state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
    if id == "Btn_SgPingGroup" { state.status_message = format!("Ping '{}'", group_name(&app.world, target)); }
    else {
        state.selected_asset = None;
        state.rule_tile.show_inspector = false;
        state.inspector_locked = false;
        state.select_entity(Some(target), app);
        state.focus_panel = FocusPanel::Inspector;
    }
}

fn parse_order(text: &str) -> Option<(i32, bool)> {
    let text = text.trim();
    let (negative, digits) = if let Some(digits) = text.strip_prefix('-') { (true, digits) } else { (false, text.strip_prefix('+').unwrap_or(text)) };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) { return None; }
    let magnitude = digits.bytes().fold(0i64, |value, byte| value.saturating_mul(10).saturating_add(i64::from(byte - b'0')));
    let value = if negative { -magnitude } else { magnitude };
    let clamped = value.clamp(i64::from(i32::MIN), i64::from(i32::MAX));
    Some((clamped as i32, clamped != value))
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if field != ORDER { return false; }
    let Some(entity) = state.inspected_entity().filter(|e| !state.locked_entities.contains(&e.to_bits())) else { return true; };
    let Some(mut group) = app.world.get::<SortingGroup>(entity).cloned() else { return true; };
    let Some((order, saturated)) = parse_order(&state.numeric_draft) else {
        flash(state, entity, "CanvasEdit_SortingGroupOrder", pk::ERR);
        state.status_message = "Order in Layer requires an integer".into();
        return true;
    };
    if saturated { flash(state, entity, "CanvasEdit_SortingGroupOrder", pk::WARN); }
    group.order_in_layer = order;
    write(state, app, entity, group, "Change Sorting Group Order");
    true
}

pub(crate) fn order_key(code: KeyCode, state: &mut EditorState, app: &mut App, shift: bool) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas || state.numeric_field.as_deref() != Some(ORDER) { return false; }
    let delta = match code {
        KeyCode::ArrowUp => 1,
        KeyCode::ArrowDown => -1,
        KeyCode::Tab => { crate::inspector_2d_actions::commit_field(state, app); return true; }
        _ => return false,
    };
    let previous = state.inspected_entity().and_then(|entity| app.world.get::<SortingGroup>(entity)).map_or(0, |group| group.order_in_layer);
    let (order, _) = parse_order(&state.numeric_draft).unwrap_or((previous, false));
    state.numeric_draft = order.saturating_add(delta * if shift { 10 } else { 1 }).to_string();
    state.canvas_replace_draft = false;
    true
}

struct OrderScrubSession {
    entity: Entity,
    selection: Option<Entity>,
    origin: f32,
    before: i32,
    moved: bool,
    playing: bool,
    selection_changed: bool,
}

impl OrderScrubSession {
    fn current(&self, state: &EditorState) -> bool {
        !self.selection_changed && state.selected == self.selection && state.inspected_entity() == Some(self.entity) && state.is_playing == self.playing
            && !state.locked_entities.contains(&self.entity.to_bits())
    }
}

pub(crate) fn start(state: &mut EditorState, app: &App, x: f32) {
    let Some(entity) = state.inspected_entity().filter(|e| !state.locked_entities.contains(&e.to_bits())) else { return; };
    let Some(group) = app.world.get::<SortingGroup>(entity) else { return; };
    state.sorting_group.scrub = Some(OrderScrubSession { entity, selection: state.selected, origin: x, before: group.order_in_layer, moved: false, playing: state.is_playing, selection_changed: false });
}

pub(crate) fn dragging(state: &EditorState) -> bool { state.sorting_group.scrub.is_some() }

pub(crate) fn scrubbing(state: &EditorState, entity: Entity) -> bool {
    state.sorting_group.scrub.as_ref().is_some_and(|drag| drag.entity == entity && drag.moved)
}

pub(crate) fn selection_changed(state: &mut EditorState) {
    if let Some(drag) = state.sorting_group.scrub.as_mut() { drag.selection_changed = true; }
}

pub(crate) fn cancel_stale(state: &mut EditorState, app: &mut App) {
    if state.sorting_group.scrub.as_ref().is_some_and(|drag| !drag.current(state)) { cancel(state, app); }
}

pub(crate) fn motion(state: &mut EditorState, app: &mut App, x: f32) -> bool {
    let was_dragging = dragging(state);
    cancel_stale(state, app);
    let Some(drag) = state.sorting_group.scrub.as_mut() else { return was_dragging; };
    let distance = x - drag.origin;
    if !drag.moved && distance.abs() < 4.0 { return true; }
    drag.moved = true;
    let [shift, alt] = state.sorting_group.modifiers;
    let steps = (distance / if alt { 12.0 } else { 4.0 }).trunc() as i64;
    let delta = if shift && !alt { steps.saturating_mul(10) } else { steps };
    let order = i64::from(drag.before).saturating_add(delta).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    if let Some(mut group) = app.world.get_mut::<SortingGroup>(drag.entity) && group.order_in_layer != order {
        group.order_in_layer = order;
        app.tick_edit_only();
    }
    true
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, commit_edit: bool) -> bool {
    let Some(drag) = state.sorting_group.scrub.take() else { return false; };
    let commit_edit = commit_edit && drag.current(state);
    if !drag.moved || (commit_edit && drag.playing) { return true; }
    let Some(after) = app.world.get::<SortingGroup>(drag.entity).cloned() else { return true; };
    if after.order_in_layer == drag.before { return true; }
    app.world.get_mut::<SortingGroup>(drag.entity).unwrap().order_in_layer = drag.before;
    if commit_edit { write(state, app, drag.entity, after, "Change Sorting Group Order"); }
    app.tick_edit_only();
    true
}

pub(crate) fn cancel(state: &mut EditorState, app: &mut App) { finish(state, app, false); }

#[cfg(test)]
mod tests;
