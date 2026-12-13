//! Authoring commands for Canvas drag sources and drop zones.

use crate::canvas_ops::{self, canvas_ancestor, edit_components};
use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::state::{EditorState, OpenMenu};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasSpawnParent as Parent};
use me_scene::{DragPreviewMode, DragScrollConflictPolicy, DragSourceBindingData as SourceEvent, DropZoneBindingData as ZoneEvent, RectTransform, RuntimeCanvasEntityBinding as Binding, SceneOp, TransactionBatch, UiCanvas, UiDragSource, UiDropZone, UiImage, UiText};
use me_ui::icons::lucide as ic;

mod appearance;
mod fields;
pub(crate) use appearance::{AlphaDrag, ZoneColor};
pub(crate) use fields::{source_kind, zone_kind};
mod slots;
pub(crate) use fields::{edit_field, is_field, valid_draft, value};
pub(crate) use slots::{Slot, drop_entity};

pub(crate) const ALPHA: &str = "DragPreviewAlphaSlider";
pub(crate) const SCROLL: &str = "Pick_DragScrollPolicy";
pub(crate) const PREVIEW: &str = "Pick_DragPreviewMode";
pub(crate) const SOURCE_EVENT: &str = "Pick_DragEventKind";
pub(crate) const ZONE_EVENT: &str = "Pick_DropEventKind";
pub(crate) const ADD_CHANNEL: &str = "Btn_DropAddChannel";
pub(crate) const CLEAR_CHANNELS: &str = "Btn_DropClearChannels";
pub(crate) const CHANNEL: &str = "CanvasEdit_DropChannel_";
pub(crate) const REMOVE_CHANNEL: &str = "Btn_DropRemoveChannel_";
pub(crate) const FIX: &str = "Btn_DragDropFixRaycast";
pub(crate) const FIX_INACTIVE: &str = "Activate this GameObject and its parents to receive raycasts";
pub(crate) const FIX_LOCKED: &str = "Unlock the graphic GameObject to enable its Raycast Target";
pub(crate) const LOCATE_GROUP: &str = "Btn_DragDropSelectCanvasGroup";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind { Source, Zone }

impl Kind {
    pub(crate) const ALL: [Self; 2] = [Self::Source, Self::Zone];
    pub(crate) fn title(self) -> &'static str { match self { Self::Source => "Drag Source", Self::Zone => "Drop Zone" } }
    fn template(self) -> &'static str { match self { Self::Source => "Draggable Item", Self::Zone => "Drop Zone" } }
    fn add(self) -> &'static str { match self { Self::Source => "Add2D_DragSource", Self::Zone => "Add2D_DropZone" } }
    fn create(self) -> &'static str { match self { Self::Source => "Menu_CreateUiDragItem", Self::Zone => "Menu_CreateUiDropZone" } }
    pub(crate) fn fold(self) -> &'static str { match self { Self::Source => "Fold_UiDragSource", Self::Zone => "Fold_UiDropZone" } }
    pub(crate) fn check(self) -> &'static str { match self { Self::Source => "Chk_DragSourceEnabled", Self::Zone => "Chk_DropZoneEnabled" } }
    pub(crate) fn menu(self) -> &'static str { match self { Self::Source => "Menu_DragSource", Self::Zone => "Menu_DropZone" } }
    pub(crate) fn icon(self) -> char { match self { Self::Source => ic::MOUSE_POINTER_2, Self::Zone => ic::SQUARE_DASHED } }
    pub(crate) fn enabled(self, world: &World, e: Entity) -> Option<bool> {
        match self { Self::Source => world.get::<UiDragSource>(e).map(|v| v.enabled), Self::Zone => world.get::<UiDropZone>(e).map(|v| v.enabled) }
    }
    fn component(self, remove: bool) -> Edit {
        match self { Self::Source => Edit::DragSource((!remove).then(UiDragSource::default)), Self::Zone => Edit::DropZone((!remove).then(UiDropZone::default)) }
    }
    fn reason(self, state: &EditorState, world: &World, e: Option<Entity>) -> Option<&'static str> {
        if state.is_playing { return Some("Read-only while playing"); }
        let Some(e) = e.filter(|&e| world.get_entity(e).is_ok()) else { return Some("Select an entity"); };
        if state.locked_entities.contains(&e.to_bits()) { return Some("Entity is locked"); }
        if world.get::<UiCanvas>(e).is_some() { return Some("Attach to a child UI element"); }
        self.enabled(world, e).map(|_| "Already added")
    }
}

pub(crate) fn editable(state: &EditorState, e: Entity) -> bool { !state.is_playing && !state.locked_entities.contains(&e.to_bits()) }

pub(crate) fn create_entries(playing: bool) -> impl Iterator<Item = MenuEntry> {
    Kind::ALL.into_iter().map(move |kind| item_ex(kind.create(), Some(kind.icon()), kind.template(), if playing { "Read-only while playing" } else { "" }, !playing, false))
}

pub(crate) fn add_entries(state: &EditorState, world: &World, owner: Option<Entity>, enabled: bool) -> [MenuEntry; 2] {
    Kind::ALL.map(|kind| {
        let reason = kind.reason(state, world, owner);
        item_ex(kind.add(), Some(kind.icon()), kind.title(), reason.unwrap_or(""), enabled && reason.is_none(), false)
    })
}

pub(crate) fn entry_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    for kind in Kind::ALL {
        if name == kind.create() {
            if !state.is_playing { create(state, app, kind); }
            return true;
        }
        if name == kind.add() {
            let owner = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
            state.close_menus();
            if kind.reason(state, &app.world, owner).is_none() && let Some(e) = owner {
                edit_components(state, app, e, &format!("Add {}", kind.title()), [kind.component(false)]);
                state.set_rect_tool(true);
            }
            return true;
        }
    }
    false
}

fn create(state: &mut EditorState, app: &mut App, kind: Kind) {
    state.scene_ctx_point_2d.take();
    let world = &app.world;
    let existing = state.selected.and_then(|e| canvas_ancestor(world, e)).or_else(|| canvas_ops::active_canvas(app));
    let mut records = Vec::new();
    let parent = existing.map_or_else(|| { records.push(canvas_ops::root_canvas(world)); Parent::Earlier(0) }, Parent::Existing);
    let index = records.len();
    let size = if kind == Kind::Source { 80.0 } else { 120.0 };
    let rect = RectTransform { size_delta: [size; 2], ..Default::default() };
    let color = if kind == Kind::Source { [0.20, 0.45, 0.62, 1.0] } else { [0.18, 0.39, 0.27, 1.0] };
    let mut record = canvas_ops::control_node(kind.template(), parent, rect, vec![Edit::Image(Some(UiImage { color, raycast_target: true, ..Default::default() })), kind.component(false)]);
    record.sibling_index = canvas_ops::next_sibling(world, existing);
    records.push(record);
    if let Some(entities) = state.commit_tx(app, TransactionBatch { label: format!("Create {}", kind.template()), ops: vec![SceneOp::SpawnCanvas(records)] }) {
        let e = entities[index];
        if let Some(canvas) = canvas_ancestor(&app.world, e) { state.collapsed_nodes.remove(&canvas.to_bits()); }
        state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
        state.select_entity(Some(e), app);
        state.set_rect_tool(true);
    }
}

pub(crate) fn edit_source(state: &mut EditorState, app: &mut App, e: Entity, update: impl FnOnce(&mut UiDragSource)) {
    if !editable(state, e) { return; }
    let Some(old) = app.world.get::<UiDragSource>(e) else { return };
    let mut value = old.clone();
    update(&mut value);
    value.normalize_values();
    if value != *old { edit_components(state, app, e, "Edit Drag Source", [Edit::DragSource(Some(value))]); }
}

pub(crate) fn edit_zone(state: &mut EditorState, app: &mut App, e: Entity, update: impl FnOnce(&mut UiDropZone)) {
    if !editable(state, e) { return; }
    let Some(old) = app.world.get::<UiDropZone>(e) else { return };
    let mut value = old.clone();
    update(&mut value);
    value.normalize_values();
    if value != *old { edit_components(state, app, e, "Edit Drop Zone", [Edit::DropZone(Some(value))]); }
}

pub(crate) fn is_check(name: &str) -> bool {
    matches!(name, "Chk_DragSourceInteractable" | "Chk_DragCustomThreshold" | "Chk_DropZoneInteractable" | "Chk_DropAllowSelf" | "Chk_DragActive" | "Chk_DropActive" | "Chk_DropSwap" | "Chk_DropResetPosition") || Kind::ALL.iter().any(|kind| kind.check() == name)
}

pub(crate) fn labels(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        SCROLL => &["Source Wins", "Axis Split (Orthogonal)"],
        PREVIEW => &["None", "Clone Source Graphic", "Custom Entity"],
        SOURCE_EVENT => &["None", "Set Text", "Set Entity Active", "Set Canvas Group Alpha", "Script Callback"],
        ZONE_EVENT => &["None", "Sync Payload Text", "Swap or Copy Sprite", "Reparent Source to Zone", "Set Entity Active", "Script Callback"],
        _ => return None,
    })
}

pub(crate) fn picker_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().and_then(Slot::from_id).is_some()
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, id: &str) -> Option<Vec<MenuEntry>> {
    if Kind::ALL.into_iter().any(|kind| kind.menu() == id) {
        return Some(vec![item(format!("DragDropPick_{id}_0"), None, "Reset", ""), item(format!("DragDropPick_{id}_1"), None, "Remove Component", "")]);
    }
    if let Some(labels) = labels(id) {
        return Some(labels.iter().enumerate().map(|(i, label)| item(format!("DragDropPick_{id}_{i}"), None, *label, "")).collect());
    }
    slots::picker_entries(state, app, id)
}

fn open_picker(state: &mut EditorState, id: &str) {
    state.canvas_picker = Some(id.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
}

fn pick(state: &mut EditorState, app: &mut App, e: Entity, id: &str, value: u64) {
    if let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.menu() == id) {
        if kind.enabled(&app.world, e).is_some() && value <= 1 {
            edit_components(state, app, e, &format!("{} {}", if value == 0 { "Reset" } else { "Remove" }, kind.title()), [kind.component(value == 1)]);
        }
        return;
    }
    if let Some(slot) = Slot::from_id(id) {
        if let Some(target) = Entity::try_from_bits(value) { slot.bind(state, app, e, Some(target)); }
        return;
    }
    if labels(id).is_none_or(|choices| value >= choices.len() as u64) { return; }
    let target = Binding::default();
    match id {
        SCROLL => edit_source(state, app, e, |v| v.scroll_conflict_policy = [DragScrollConflictPolicy::SourceWins, DragScrollConflictPolicy::AxisSplit][value as usize]),
        PREVIEW => edit_source(state, app, e, |v| v.preview_mode = [DragPreviewMode::None, DragPreviewMode::CloneSourceGraphic, DragPreviewMode::CustomEntity][value as usize]),
        SOURCE_EVENT => edit_source(state, app, e, |v| {
            if fields::source_kind(&v.on_drag_event) == value as usize { return; }
            v.on_drag_event = match value {
                1 => SourceEvent::SetText { target, template: "{phase}: {tag} x{qty}".into() },
                2 => SourceEvent::SetEntityActive { target, active_while_dragging: true },
                3 => SourceEvent::SetCanvasGroupAlpha { target, dragging_alpha: 0.65, idle_alpha: 1.0 },
                4 => SourceEvent::ScriptCallback { target, fn_name: String::new() },
                _ => SourceEvent::None,
            };
        }),
        ZONE_EVENT => edit_zone(state, app, e, |v| {
            if fields::zone_kind(&v.on_drop_event) == value as usize { return; }
            v.on_drop_event = match value {
                1 => ZoneEvent::SyncPayloadText { target, template: "{tag} x{qty} (#{dropCount})".into() },
                2 => ZoneEvent::SwapOrCopySprite { swap_with_source: true },
                3 => ZoneEvent::ReparentSourceToZone { target_parent: target, reset_anchored_position: true },
                4 => ZoneEvent::SetEntityActive { target, active_on_drop: true },
                5 => ZoneEvent::ScriptCallback { target, fn_name: String::new() },
                _ => ZoneEvent::None,
            };
        }),
        _ => {}
    }
}

pub(crate) fn handle(name: &str, state: &mut EditorState, app: &mut App, e: Entity) -> bool {
    if let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.fold() == name) {
        if !state.canvas_fields_folded.remove(name) { state.canvas_fields_folded.insert(kind.fold()); }
        return true;
    }
    if !editable(state, e) { return false; }
    if is_field(name) {
        if state.numeric_field.as_deref() != Some(name) { crate::inspector_canvas_control_actions::start_field(state, app, e, name); }
    } else if labels(name).is_some() || Slot::from_id(name).is_some() || Kind::ALL.iter().any(|kind| kind.menu() == name) {
        open_picker(state, name);
    } else if let Some((id, key)) = name.strip_prefix("DragDropPick_").and_then(|s| s.rsplit_once('_')) {
        if let Ok(value) = key.parse() { pick(state, app, e, id, value); }
    } else if slots::handle(name, state, app, e) {
    } else if let Some(index) = name.strip_prefix(REMOVE_CHANNEL).and_then(|index| index.parse::<usize>().ok()) {
        edit_zone(state, app, e, |v| { if index < v.accepted_channels.len() { v.accepted_channels.remove(index); } });
    } else {
        match name {
            "Chk_DragSourceEnabled" => edit_source(state, app, e, |v| v.enabled = !v.enabled),
            "Chk_DragSourceInteractable" => edit_source(state, app, e, |v| v.interactable = !v.interactable),
            "Chk_DragCustomThreshold" => edit_source(state, app, e, |v| v.drag_threshold_px = v.drag_threshold_px.is_none().then_some(6.0)),
            "Chk_DropZoneEnabled" => edit_zone(state, app, e, |v| v.enabled = !v.enabled),
            "Chk_DropZoneInteractable" => edit_zone(state, app, e, |v| v.interactable = !v.interactable),
            "Chk_DropAllowSelf" => edit_zone(state, app, e, |v| v.allow_self_drop = !v.allow_self_drop),
            "Chk_DragActive" => edit_source(state, app, e, |v| { if let SourceEvent::SetEntityActive { active_while_dragging, .. } = &mut v.on_drag_event { *active_while_dragging = !*active_while_dragging; } }),
            "Chk_DropActive" => edit_zone(state, app, e, |v| { if let ZoneEvent::SetEntityActive { active_on_drop, .. } = &mut v.on_drop_event { *active_on_drop = !*active_on_drop; } }),
            "Chk_DropSwap" => edit_zone(state, app, e, |v| { if let ZoneEvent::SwapOrCopySprite { swap_with_source } = &mut v.on_drop_event { *swap_with_source = !*swap_with_source; } }),
            "Chk_DropResetPosition" => edit_zone(state, app, e, |v| { if let ZoneEvent::ReparentSourceToZone { reset_anchored_position, .. } = &mut v.on_drop_event { *reset_anchored_position = !*reset_anchored_position; } }),
            ADD_CHANNEL => edit_zone(state, app, e, |v| {
                if v.accepted_channels.len() < 32 {
                    let channel = std::iter::once("default".to_owned()).chain((2..).map(|i| format!("channel-{i}"))).find(|s| !v.accepted_channels.contains(s)).unwrap();
                    v.accepted_channels.push(channel);
                }
            }),
            CLEAR_CHANNELS => edit_zone(state, app, e, |v| v.accepted_channels.clear()),
            FIX => {
                if !EditorState::is_entity_active(app, e) {
                    state.status_message = FIX_INACTIVE.into();
                    return true;
                }
                let (hit, graphic) = raycast(&app.world, e);
                if !hit {
                    if let Some(target) = graphic {
                        if !editable(state, target) {
                            state.status_message = FIX_LOCKED.into();
                            return true;
                        }
                        if let Some(mut image) = app.world.get::<UiImage>(target).cloned() {
                            image.raycast_target = true;
                            edit_components(state, app, target, "Enable Raycast Target", [Edit::Image(Some(image))]);
                        } else if let Some(mut raw) = app.world.get::<me_scene::UiRawImage>(target).cloned() {
                            raw.raycast_target = true;
                            edit_components(state, app, target, "Enable Raycast Target", [Edit::RawImage(Some(raw))]);
                        } else if let Some(mut text) = app.world.get::<UiText>(target).cloned() {
                            text.raycast_target = true;
                            edit_components(state, app, target, "Enable Raycast Target", [Edit::Text(Some(text))]);
                        }
                    } else { edit_components(state, app, e, "Add UI Image", [Edit::Image(Some(UiImage { raycast_target: true, ..Default::default() }))]); }
                }
            }
            LOCATE_GROUP => { if let Some(group) = blocked_group(&app.world, e) { slots::locate(state, app, group); } }
            _ => return false,
        }
    }
    true
}

pub(crate) fn ancestors(world: &World, e: Entity) -> impl Iterator<Item = Entity> + '_ {
    std::iter::successors(Some(e), |&node| {
        if world.get::<UiCanvas>(node).is_some() { None } else { world.get::<ParentEntity>(node).map(|parent| parent.0) }
    }).take(world.entities().len() as usize)
}

pub(crate) fn blocked_group(world: &World, e: Entity) -> Option<Entity> {
    let blocked = |group: me_scene::CanvasGroup| !group.interactable || !group.blocks_raycasts;
    let feedback = crate::inspector_canvas_group::feedback(world, e);
    if feedback.local.is_some_and(blocked) { Some(e) } else { feedback.source(blocked) }
}

pub(crate) fn raycast(world: &World, owner: Entity) -> (bool, Option<Entity>) {
    let mut graphic = None;
    for entity in std::iter::once(owner).chain(world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id()).filter(|&e| e != owner)) {
        let image_raycast = world.get::<UiImage>(entity).map(|image| image.raycast_target)
            .or_else(|| world.get::<me_scene::UiRawImage>(entity).map(|raw| raw.raycast_target));
        if let Some(raycast) = image_raycast.into_iter().chain(world.get::<UiText>(entity).map(|text| text.raycast_target)).reduce(|a, b| a || b)
            && ancestors(world, entity).any(|e| e == owner)
            && ancestors(world, entity).all(|e| world.get::<me_scene::SceneActive>(e).is_none_or(|active| active.0)) {
            if raycast { return (true, Some(entity)); }
            if graphic.is_none() { graphic = Some(entity); }
        }
    }
    (false, graphic)
}
