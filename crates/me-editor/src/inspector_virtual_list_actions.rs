//! Transactions and input for the Canvas Virtual List Inspector.

use crate::canvas_ops::{self as canvas, edit_components, edit_op, control_node, rgba, stretch_rect};
use crate::menu_engine::{MenuEntry, item_ex};
use crate::inspector_virtual_list::{text_target_count, text_targets};
use crate::state::{EditorState, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasEntityTarget::{Existing, Spawned}, CanvasSpawn, CanvasSpawnParent as Parent};
use me_scene::{CanvasBindingSlot as Slot, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, SceneActive, SceneName, SceneOp, ScrollMovementType, ScrollRect, TransactionBatch, TransientSceneEntity, UiImage, UiText, UiTextAlignV, UiVirtualList, VirtualListRowBinding};
use me_ui::icons::lucide as ic;
use std::path::Path;

#[cfg(test)]
#[path = "invalid_reference.rs"]
mod invalid_reference;

pub(crate) const CREATE: &str = "Menu_CreateUiVirtualList";
pub(crate) const ADD: &str = "AddComp_UiVirtualList";
pub(crate) const FOLD: &str = "Fold_UiVirtualList";
pub(crate) const MENU: &str = "CompMenu_UiVirtualList";
pub(crate) const CHECK: &str = "Chk_VListEnabled";
pub(crate) const SCROLL: &str = "Slot_VListScrollRect";
pub(crate) const TEMPLATE: &str = "Slot_VListRowTemplate";
pub(crate) const BIND_MODE: &str = "Drop_VListBindMode";
pub(crate) const BIND_CHILD: &str = "Pick_VListBindChild";
pub(crate) const FIELDS: [(&str, &str); 11] = [
    ("Input_VListRowHeight", "Row Height"), ("Input_VListRowSpacing", "Row Spacing"),
    ("Input_VListPadLeft", "L"), ("Input_VListPadRight", "R"), ("Input_VListPadTop", "T"), ("Input_VListPadBottom", "B"),
    ("Input_VListItemCount", "Author Item Count"), ("Input_VListOverscan", "Overscan (K)"), ("Input_VListMaxPoolExtra", "Max Pool Extra"),
    ("Input_VListBindChild", "Child Text Name"), ("Input_VListBindTemplate", "Text Template"),
];

pub(crate) fn editable(state: &EditorState, world: &World, e: Entity) -> bool {
    !state.is_playing && !state.locked_entities.contains(&e.to_bits()) && world.get::<TransientSceneEntity>(e).is_none()
}

pub(crate) fn add_entry(state: &EditorState, world: &World, e: Option<Entity>, enabled: bool) -> MenuEntry {
    let added = e.is_some_and(|e| world.get::<UiVirtualList>(e).is_some());
    let hint = if added { "Already added" } else if state.is_playing { "Read-only while playing" } else { "" };
    item_ex(ADD, Some(ic::LIST), "Virtual List", hint, enabled && !added && e.is_some_and(|e| editable(state, world, e)), false)
}

fn commit(state: &mut EditorState, app: &mut App, label: &str, ops: Vec<SceneOp>) -> Option<Vec<Entity>> {
    state.commit_tx(app, TransactionBatch { label: label.into(), ops })
}

fn scroll_defaults() -> ScrollRect {
    ScrollRect { horizontal: false, vertical: true, movement_type: ScrollMovementType::Clamped, scroll_sensitivity: 30.0, drag_threshold_px: 6.0,
        normalized_position: [0.0, 1.0], ..Default::default() }
}

fn top_rect(height: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [1.0, 1.0], pivot: [0.0, 1.0], size_delta: [0.0, height], ..Default::default() }
}

fn append_template(nodes: &mut Vec<CanvasSpawn>, parent: Parent, sibling: u32, height: f32) {
    let index = nodes.len();
    let mut template = control_node("RowTemplate", parent, top_rect(height), vec![Edit::Active(Some(SceneActive(false))), Edit::Image(Some(UiImage { color: rgba(0x252B37FF), ..Default::default() }))]);
    template.sibling_index = sibling;
    nodes.push(template);
    let label = UiText { text: "Item #1 (row_0000)".into(), font_size: 16.0, v_align: UiTextAlignV::Middle, raycast_target: false, ..Default::default() };
    nodes.push(control_node("Label", Parent::Earlier(index), RectTransform { size_delta: [-24.0, 0.0], ..stretch_rect() }, vec![Edit::Text(Some(label))]));
}

fn viewport_content(parent: Parent, viewport_index: usize, sibling: u32) -> [CanvasSpawn; 2] {
    let mut viewport = control_node("Viewport", parent, stretch_rect(), vec![Edit::RectMask2D(Some(RectMask2D::default()))]);
    viewport.sibling_index = sibling;
    [viewport, control_node("Content", Parent::Earlier(viewport_index), top_rect(0.0), vec![])]
}

fn bind(owner: me_scene::transaction::CanvasEntityTarget, slot: Slot, target: Option<me_scene::transaction::CanvasEntityTarget>) -> SceneOp {
    SceneOp::BindCanvasControl { owner, slot, target }
}

pub(crate) fn create(state: &mut EditorState, app: &mut App) {
    state.scene_ctx_point_2d.take();
    if state.is_playing { return; }
    let world = &app.world;
    let existing = state.selected.filter(|&e| editable(state, world, e) && EditorState::is_entity_active(app, e) && canvas::canvas_ancestor(world, e).is_some())
        .or_else(|| canvas::active_canvas(app));
    let mut nodes = Vec::new();
    let parent = existing.map_or_else(|| { nodes.push(canvas::root_canvas(world)); Parent::Earlier(0) }, Parent::Existing);
    canvas::append_event_system(world, &mut nodes, existing.is_none());
    let root = nodes.len();
    let value = UiVirtualList { item_count: 20, row_spacing: 4.0, on_bind_row: default_binding(), ..Default::default() };
    let mut list = control_node("VirtualList", parent, RectTransform { size_delta: [280.0, 240.0], ..Default::default() },
        vec![Edit::Image(Some(UiImage { color: rgba(0x1B1F27D9), raycast_target: true, ..Default::default() })), Edit::ScrollRect(Some(scroll_defaults())), Edit::VirtualList(Some(value))]);
    list.sibling_index = existing.map_or(0, |e| canvas::next_sibling(world, Some(e)));
    nodes.push(list);
    nodes.extend(viewport_content(Parent::Earlier(root), root + 1, 0));
    append_template(&mut nodes, Parent::Earlier(root), 1, 48.0);
    let owner = Spawned(root);
    let ops = vec![SceneOp::SpawnCanvas(nodes), bind(owner, Slot::ScrollViewport, Some(Spawned(root + 1))), bind(owner, Slot::ScrollContent, Some(Spawned(root + 2))),
        bind(owner, Slot::VirtualListScrollRect, Some(owner)), bind(owner, Slot::VirtualListRowTemplate, Some(Spawned(root + 3)))];
    if let Some(entities) = commit(state, app, "Create Virtual List", ops) {
        select_reveal(state, app, entities[root]);
        state.set_rect_tool(true);
    }
}

fn select_reveal(state: &mut EditorState, app: &mut App, entity: Entity) {
    state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
    let mut current = Some(entity);
    for _ in 0..app.world.entities().len() {
        let Some(e) = current else { break };
        state.collapsed_nodes.remove(&e.to_bits());
        current = app.world.get::<ParentEntity>(e).map(|p| p.0);
    }
    state.select_entity(Some(entity), app);
}

fn default_binding() -> VirtualListRowBinding {
    VirtualListRowBinding::FormatChildText { child_name: "Label".into(), template: "Item #{number} ({key})".into() }
}

pub(crate) fn hide_play_templates(world: &mut World) {
    let templates: Vec<_> = world.query::<(Entity, &UiVirtualList)>().iter(world).filter_map(|(owner, list)| {
        let template = list.row_template.resolve(world)?;
        Slot::VirtualListRowTemplate.validate_target(world, owner, template).is_ok().then_some(template)
    }).collect();
    for template in templates { world.entity_mut(template).insert(SceneActive(false)); }
}

pub(crate) fn stop_canvas_play(world: &mut World) {
    world.resource_scope(|world, mut canvas: me_ecs::Mut<me_ui_bridge::CanvasRuntime>| {
        canvas.focus_lost(world);
        canvas.reset_virtual_lists(world);
    });
}

fn set(state: &mut EditorState, app: &mut App, e: Entity, label: &str, value: UiVirtualList) {
    if app.world.get::<UiVirtualList>(e) != Some(&value) { edit_components(state, app, e, label, [Edit::VirtualList(Some(value))]); }
}

pub(crate) fn slot(id: &str) -> Option<Slot> {
    match id { SCROLL => Some(Slot::VirtualListScrollRect), TEMPLATE => Some(Slot::VirtualListRowTemplate), _ => None }
}

pub(crate) fn drop_entity(state: &mut EditorState, app: &mut App, id: &str, target: Entity) -> bool {
    let Some(slot) = slot(id) else { return false };
    if let Some(e) = state.inspected_entity() && editable(state, &app.world, e) {
        change_binding(state, app, e, slot, Some(target));
    }
    true
}

fn change_binding(state: &mut EditorState, app: &mut App, owner: Entity, slot: Slot, target: Option<Entity>) {
    if let Some(target) = target && let Err(issue) = slot.validate_target(&app.world, owner, target) {
        state.log("WARN", format!("Virtual List binding: {issue:?}"));
        return;
    }
    if slot.binding(&app.world, owner).is_some_and(|binding| binding != Binding::Unassigned || target.is_some()) {
        commit(state, app, "Bind Virtual List Reference", vec![bind(Existing(owner), slot, target.map(Existing))]);
    }
}

pub(crate) fn drop_prefab(state: &mut EditorState, app: &mut App, id: &str, path: &Path) -> bool {
    if id != TEMPLATE || !crate::asset_db::is_prefab_asset(path) { return false; }
    let Some(owner) = state.inspected_entity().filter(|&e| editable(state, &app.world, e)) else { return true };
    match state.prepare_prefab_instance(path, app) {
        Ok((prefab, source, source_path)) => {
            let ops = vec![SceneOp::InstantiatePrefab { prefab: Box::new(prefab.clone()), source, root_offset: [0.0; 3], canvas_parent: Some(owner) },
                bind(Existing(owner), Slot::VirtualListRowTemplate, Some(Spawned(0)))];
            if let Some(spawned) = commit(state, app, "Bind Prefab Row Template", ops) {
                let by_source = spawned.iter().filter_map(|&entity| Some((app.world.get::<me_scene::PrefabInstanceNode>(entity)?.source_entity_id, entity))).collect();
                state.particle_inspector.prefab.register(&source_path, &prefab, &by_source);
            }
        }
        Err(issue) => state.log("ERR", issue),
    }
    true
}

fn open_picker(state: &mut EditorState, id: &str) {
    state.canvas_picker = Some(id.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    if picker == MENU { return Some(vec![item_ex("VList_Reset", None, "Reset", "", !state.is_playing, false), item_ex("VList_Remove", None, "Remove Component", "", !state.is_playing, false)]); }
    if picker == BIND_MODE { return Some([("None", "VList_BindNone"), ("Format Child Text", "VList_BindText")].into_iter().map(|(title, id)| item_ex(id, None, title, "", !state.is_playing, false)).collect()); }
    if picker == BIND_CHILD {
        let root = app.world.get::<UiVirtualList>(state.inspected_entity()?)?.row_template.resolve(&app.world)?;
        let targets = text_targets(&app.world, root);
        return Some(targets.iter().filter(|(entity, _)| *entity != root).map(|(entity, label)| {
            let unique = text_target_count(&targets, label) == 1;
            let reason = if unique { "" } else { "Duplicate name in Row Template" };
            item_ex(format!("VListChild_{}", entity.to_bits()), None, label, reason, !state.is_playing && unique, false)
        }).collect());
    }
    let slot = slot(picker)?;
    let owner = state.inspected_entity()?;
    let world = &app.world;
    let mut targets: Vec<_> = world.archetypes().iter().flat_map(|a| a.entities()).map(|entry| entry.id())
        .filter(|&e| slot.validate_target(world, owner, e).is_ok()).collect();
    targets.sort_by_key(|&e| (world.get::<SceneName>(e).map(|name| name.0.as_str()), e.to_bits()));
    let mut entries = vec![item_ex(&format!("VListPick_{picker}_0"), None, "Unassigned", "", !state.is_playing, false)];
    entries.extend(targets.into_iter().map(|e| {
        let name = world.get::<SceneName>(e).map_or("Entity", |name| name.0.as_str());
        item_ex(&format!("VListPick_{picker}_{}", e.to_bits()), None, name, "", !state.is_playing, false)
    }));
    Some(entries)
}

pub(crate) fn descendant(world: &World, node: Entity, ancestor: Entity) -> bool {
    let mut current = node;
    for _ in 0..world.entities().len() {
        if current == ancestor { return true; }
        let Some(parent) = world.get::<ParentEntity>(current) else { break };
        current = parent.0;
    }
    false
}

pub(crate) fn template_owner(world: &World, e: Entity, include_children: bool) -> Option<(Entity, Entity)> {
    world.archetypes().iter().flat_map(|a| a.entities()).filter_map(|entry| {
        let owner = entry.id();
        let template = world.get::<UiVirtualList>(owner)?.row_template.resolve(world)?;
        (template == e || (include_children && descendant(world, e, template))).then_some((owner, template))
    }).min_by_key(|(owner, _)| owner.to_bits())
}

pub(crate) fn scroll_owner(world: &World, e: Entity, value: &UiVirtualList) -> Option<Entity> {
    match value.scroll_rect { Binding::Unassigned if world.get::<ScrollRect>(e).is_some() => Some(e), binding => binding.resolve(world) }
}

pub(crate) fn content(world: &World, e: Entity, value: &UiVirtualList) -> Option<Entity> {
    world.get::<ScrollRect>(scroll_owner(world, e, value)?)?.content.resolve(world)
}

fn repair_scroll(state: &mut EditorState, app: &mut App, owner: Entity) {
    let nodes = viewport_content(Parent::Existing(owner), 0, canvas::next_sibling(&app.world, Some(owner)));
    commit(state, app, "Repair Virtual List Scroll Rect", vec![edit_op(owner, Edit::ScrollRect(Some(scroll_defaults()))), SceneOp::SpawnCanvas(nodes.into()),
        bind(Existing(owner), Slot::ScrollViewport, Some(Spawned(0))), bind(Existing(owner), Slot::ScrollContent, Some(Spawned(1))),
        bind(Existing(owner), Slot::VirtualListScrollRect, Some(Existing(owner)))]);
}

pub(crate) fn handle(name: &str, state: &mut EditorState, app: &mut App, mut e: Entity) -> bool {
    if name == FOLD { if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); } return true; }
    if name == ADD && state.open_menu == OpenMenu::Component { state.close_menus(); e = state.selected.unwrap_or(e); }
    if name == ADD {
        if editable(state, &app.world, e) && app.world.get::<UiVirtualList>(e).is_none() {
            let mut edits = Vec::new();
            if app.world.get::<RectTransform>(e).is_none() { edits.push(Edit::Rect(Some(RectTransform::default()))); }
            let scroll_rect = if app.world.get::<ScrollRect>(e).is_some() { Binding::bind_in_world(&app.world, e) } else { Binding::Unassigned };
            edits.push(Edit::VirtualList(Some(UiVirtualList { scroll_rect, ..Default::default() })));
            edit_components(state, app, e, "Add Virtual List", edits);
        }
        return true;
    }
    if name == "Btn_VListHideTemplate" && app.world.get::<UiVirtualList>(e).is_none() {
        let Some((owner, _)) = template_owner(&app.world, e, true) else { return true };
        e = owner;
    }
    let Some(mut value) = app.world.get::<UiVirtualList>(e).cloned() else { return false };
    let Some(field) = super::inspector_virtual_list::input::field_index(name).or_else(|| name.strip_prefix("CanvasEdit_").and_then(super::inspector_virtual_list::input::field_index)) else {
        return handle_button(name, state, app, e, &mut value);
    };
    if editable(state, &app.world, e) {
        state.numeric_field = Some(FIELDS[field].0.into());
        state.numeric_draft = super::inspector_virtual_list::input::display(&value, field);
        if field == 10 { state.virtual_list_template_caret = state.numeric_draft.len(); }
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = crate::state::FocusPanel::Inspector;
        state.canvas_replace_draft = field < 9;
    }
    true
}

fn handle_button(name: &str, state: &mut EditorState, app: &mut App, e: Entity, value: &mut UiVirtualList) -> bool {
    if !name.starts_with("Btn_VList") && !name.starts_with("VList") && !matches!(name, CHECK | MENU | SCROLL | TEMPLATE | BIND_MODE | BIND_CHILD) { return false; }
    if !editable(state, &app.world, e) { return true; }
    let template = value.row_template.resolve(&app.world);
    if let Some((picker, key)) = name.strip_prefix("VListPick_").and_then(|id| id.rsplit_once('_'))
        && let (Some(slot), Ok(bits)) = (slot(picker), key.parse::<u64>()) {
        if bits == 0 {
            change_binding(state, app, e, slot, None);
        } else if let Some(target) = Entity::try_from_bits(bits) {
            change_binding(state, app, e, slot, Some(target));
        }
        return true;
    }
    match name {
        MENU | SCROLL | TEMPLATE | BIND_MODE | BIND_CHILD => open_picker(state, name),
        "Btn_VListPickTemplate" => open_picker(state, TEMPLATE),
        "Btn_VListClearTemplate" => change_binding(state, app, e, Slot::VirtualListRowTemplate, None),
        "Btn_VListClearScroll" => change_binding(state, app, e, Slot::VirtualListScrollRect, None),
        "Btn_VListUseSelfScroll" => change_binding(state, app, e, Slot::VirtualListScrollRect, Some(e)),
        "Btn_VListPingTemplate" => { if let Some(target) = template { select_reveal(state, app, target); } }
        "Btn_VListPingScroll" => { if let Some(target) = scroll_owner(&app.world, e, value) { select_reveal(state, app, target); } }
        "Btn_VListCreateTemplate" => {
            let mut nodes = Vec::new();
            append_template(&mut nodes, Parent::Existing(e), canvas::next_sibling(&app.world, Some(e)), value.row_height.clamp(1.0, 16384.0));
            commit(state, app, "Create Default Row Template", vec![SceneOp::SpawnCanvas(nodes), bind(Existing(e), Slot::VirtualListRowTemplate, Some(Spawned(0)))]);
        }
        "Btn_VListEditTemplate" | "Btn_VListHideTemplate" => {
            if let Some(template) = template && editable(state, &app.world, template) {
                let show = name == "Btn_VListEditTemplate";
                if commit(state, app, if show { "Edit Row Template" } else { "Hide Row Template" }, vec![edit_op(template, Edit::Active(Some(SceneActive(show))))]).is_some() {
                    select_reveal(state, app, if show { template } else { e });
                }
            }
        }
        "VList_Remove" => edit_components(state, app, e, "Remove Virtual List", [Edit::VirtualList(None)]),
        "Btn_VListAddScrollRect" => repair_scroll(state, app, e),
        name if name.starts_with("VListChild_") => {
            let Some(root) = template else { return true; };
            let selected = name.strip_prefix("VListChild_").and_then(|id| id.parse().ok()).and_then(Entity::try_from_bits);
            let targets = text_targets(&app.world, root);
            if let Some((_, label)) = targets.iter().find(|(entity, _)| *entity != root && Some(*entity) == selected)
                && text_target_count(&targets, label) == 1
                && let VirtualListRowBinding::FormatChildText { child_name, .. } = &mut value.on_bind_row {
                child_name.clone_from(label);
                set(state, app, e, "Set Virtual List Text Child", value.clone());
            }
        }
        _ => return super::inspector_virtual_list::input::change_command(name, state, app, e, value),
    }
    true
}

pub(super) fn select_target(state: &mut EditorState, app: &mut App, entity: Entity) { select_reveal(state, app, entity); }
pub(super) fn commit_value(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, value: UiVirtualList) { set(state, app, entity, label, value); }

#[cfg(test)]
#[path = "virtual_picker.rs"]
mod virtual_picker;
