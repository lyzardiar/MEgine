use super::{FOCUS, FOLD, GROUPS, REMOVE, methods, parse_row, slot, slot_label};
use crate::{canvas_ops::{canvas_ancestor, edit_components}, inspector_canvas_control_actions::path, menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, FocusPanel, OpenMenu}};
use me_app::App;
use me_ecs::{Entity, LocalTransform, World};
use me_scene::{CanvasComponentEdit, CanvasTriggerKind, RectTransform, RuntimeCanvasEntityBinding as Binding, TransientSceneEntity, UiEventTrigger};
use me_ui::icons::lucide as ic;

const ADD: &str = "Add2D_EventTrigger";
const PICK: &str = "EventTriggerPick_";
const PAGE_SIZE: usize = 10;

pub(super) fn editable(state: &EditorState, entity: Entity) -> bool { !state.is_playing && !state.locked_entities.contains(&entity.to_bits()) }

pub(super) fn ordinary(world: &World, entity: Entity) -> bool {
    crate::canvas_nav_actions::kind(world, entity).is_none() && world.get::<me_scene::UiScrollbar>(entity).is_none()
}

fn eligible(world: &World, entity: Entity) -> bool { world.get::<RectTransform>(entity).is_some() && canvas_ancestor(world, entity).is_some() }

pub(crate) fn add_entry(state: &EditorState, world: &World, owner: Option<Entity>, enabled: bool) -> MenuEntry {
    let present = owner.is_some_and(|owner| world.get::<UiEventTrigger>(owner).is_some());
    let laid_out = owner.is_some_and(|owner| eligible(world, owner));
    let hint = if present { "Already added" } else if !laid_out { "Requires Canvas layout" } else { "" };
    item_ex(ADD, Some(ic::MOUSE_POINTER_2), "EventTrigger", hint, enabled && laid_out && !present && owner.is_some_and(|owner| editable(state, owner)), false)
}

pub(crate) fn picker_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().and_then(parse_row).is_some()
        && state.event_trigger_picker.is_some_and(|(owner, _)| state.inspected_entity() == Some(owner) && editable(state, owner))
}

pub(crate) fn picker_marker(state: &EditorState) -> Option<String> {
    let (owner, serial) = state.event_trigger_picker.filter(|_| picker_open(state))?;
    Some(format!("EventTriggerPicker::{}:{serial}", owner.to_bits()))
}

pub(crate) fn picker_row(id: &str) -> bool {
    id.starts_with(PICK) || matches!(id, "EventTriggerPrev" | "EventTriggerNext" | "EventTriggerCancel")
}

fn options(state: &EditorState, app: &App, owner: Entity, picker: &str) -> Option<Vec<(String, String)>> {
    let (group, row, field) = parse_row(picker)?;
    let binding = app.world.get::<UiEventTrigger>(owner)?.bindings(*CanvasTriggerKind::ALL.get(group)?).get(row)?;
    let target = binding.target.resolve(&app.world);
    let mut options = vec![("none".into(), "None".into())];
    match field {
        "Target" => {
            let mut targets: Vec<_> = app.world.archetypes().iter().flat_map(|a| a.entities()).map(|entry| entry.id())
                .filter(|&entity| app.world.get::<LocalTransform>(entity).is_some() && app.world.get::<TransientSceneEntity>(entity).is_none())
                .map(|entity| (entity.to_bits().to_string(), path(&app.world, entity))).collect();
            targets.sort_by(|a, b| a.1.cmp(&b.1));
            options.extend(targets);
        }
        "Slot" => {
            if let Some(scripts) = target.and_then(|entity| app.world.get::<me_script::ScriptComponents>(entity)) {
                options.extend(scripts.slots.iter().map(|slot| (slot.slot_id.to_string(), slot_label(slot))));
            }
        }
        "Method" => {
            if let Some(names) = target.zip(binding.slot_id).and_then(|(entity, id)| slot(&app.world, entity, id)).and_then(|slot| methods(state, slot)) {
                options.extend(names.iter().map(|name| (format!("method:{name}"), name.clone())));
            }
        }
        _ => return None,
    }
    Some(options)
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    let (owner, _) = state.event_trigger_picker.filter(|_| picker_open(state))?;
    let options = options(state, app, owner, picker)?;
    let last = options.len().saturating_sub(1) / PAGE_SIZE;
    let page = state.canvas_picker_page.min(last);
    let mut entries: Vec<_> = options.into_iter().skip(page * PAGE_SIZE).take(PAGE_SIZE)
        .map(|(value, label)| item(format!("{PICK}{value}"), None, label, "")).collect();
    if page > 0 { entries.push(item("EventTriggerPrev", None, "Previous", "")); }
    if page < last { entries.push(item("EventTriggerNext", None, "Next", "")); }
    entries.push(item("EventTriggerCancel", None, "Cancel", ""));
    Some(entries)
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name != ADD && name != FOLD && !super::is_control(name) { return false; }
    if let Some(fold) = std::iter::once(FOLD).chain(GROUPS.map(|(fold, _)| fold)).find(|&fold| fold == name) {
        state.close_menus();
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    if picker_row(name) && !picker_open(state) { return true; }
    if matches!(name, "EventTriggerPrev" | "EventTriggerNext") {
        state.canvas_picker_page = if name == "EventTriggerNext" { state.canvas_picker_page.saturating_add(1) } else { state.canvas_picker_page.saturating_sub(1) };
        state.canvas_controls.focus = state.canvas_picker.clone();
        return true;
    }
    let owner = if name == ADD && state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    if (name.starts_with(PICK) || name == "EventTriggerCancel") && picker_open(state) {
        state.canvas_controls.focus = state.canvas_picker.clone();
    }
    let choice = name.strip_prefix(PICK).zip(state.canvas_picker.clone()).filter(|_| picker_open(state));
    state.close_menus();
    if let Some(owner) = owner.filter(|&owner| editable(state, owner)) {
        state.focus_panel = FocusPanel::Inspector;
        if name == ADD {
            if eligible(&app.world, owner) && app.world.get::<UiEventTrigger>(owner).is_none() {
                edit_components(state, app, owner, "Add EventTrigger", [CanvasComponentEdit::EventTrigger(Some(UiEventTrigger::default()))]);
            }
        } else {
            edit(name, state, app, owner, choice);
        }
    }
    true
}

fn edit(name: &str, state: &mut EditorState, app: &mut App, owner: Entity, choice: Option<(&str, String)>) {
    let Some(before) = app.world.get::<UiEventTrigger>(owner) else { return; };
    let mut after = before.clone();
    let label = if name == REMOVE {
        edit_components(state, app, owner, "Remove EventTrigger", [CanvasComponentEdit::EventTrigger(None)]);
        return;
    } else if name == FOCUS && ordinary(&app.world, owner) {
        after.click_to_focus = !after.click_to_focus;
        "Change Click to Focus"
    } else if let Some(kind) = name.strip_prefix("EventTriggerAdd_").and_then(|i| i.parse::<usize>().ok()).and_then(|i| CanvasTriggerKind::ALL.get(i)) {
        let rows = after.bindings_mut(*kind);
        rows.push(Default::default());
        "Add EventTrigger Listener"
    } else if let Some((value, picker)) = choice {
        let Some(label) = apply_choice(state, app, owner, &mut after, &picker, value) else { return; };
        label
    } else if let Some((group, index, action)) = parse_row(name) {
        let Some(kind) = CanvasTriggerKind::ALL.get(group) else { return; };
        let rows = after.bindings_mut(*kind);
        if index >= rows.len() { return; }
        match action {
            "Target" | "Slot" | "Method" => {
                use std::sync::atomic::{AtomicU64, Ordering};
                static NEXT_PICKER: AtomicU64 = AtomicU64::new(1);
                state.event_trigger_picker = Some((owner, NEXT_PICKER.fetch_add(1, Ordering::Relaxed)));
                state.canvas_picker = Some(name.into());
                state.canvas_picker_page = 0;
                state.open_menu = OpenMenu::CanvasPicker;
                return;
            }
            "Up" if index > 0 => { rows.swap(index, index - 1); "Move EventTrigger Listener" }
            "Down" if index + 1 < rows.len() => { rows.swap(index, index + 1); "Move EventTrigger Listener" }
            "Delete" => { rows.remove(index); "Delete EventTrigger Listener" }
            _ => return,
        }
    } else { return; };
    if after != *before { edit_components(state, app, owner, label, [CanvasComponentEdit::EventTrigger(Some(after))]); }
}

fn apply_choice(state: &EditorState, app: &App, owner: Entity, trigger: &mut UiEventTrigger, picker: &str, value: &str) -> Option<&'static str> {
    if !options(state, app, owner, picker)?.iter().any(|(id, _)| id == value) { return None; }
    let (group, index, field) = parse_row(picker)?;
    let binding = trigger.bindings_mut(*CanvasTriggerKind::ALL.get(group)?).get_mut(index)?;
    let clear = value == "none";
    Some(match field {
        "Target" => {
            let target = if clear { Binding::Unassigned } else { Binding::bind_in_world(&app.world, Entity::try_from_bits(value.parse().ok()?)?) };
            if target != binding.target {
                binding.target = target;
                binding.slot_id = None;
                binding.method.clear();
            }
            "Change EventTrigger Target"
        }
        "Slot" => {
            let id = if clear { None } else { Some(value.parse().ok()?) };
            if id != binding.slot_id {
                binding.slot_id = id;
                let compatible = binding.target.resolve(&app.world).zip(id).and_then(|(target, id)| slot(&app.world, target, id))
                    .and_then(|slot| methods(state, slot)).is_some_and(|names| names.contains(&binding.method));
                if !compatible { binding.method.clear(); }
            }
            "Change EventTrigger Slot"
        }
        "Method" => {
            binding.method = if clear { String::new() } else { value.strip_prefix("method:")?.into() };
            "Change EventTrigger Method"
        }
        _ => return None,
    })
}
