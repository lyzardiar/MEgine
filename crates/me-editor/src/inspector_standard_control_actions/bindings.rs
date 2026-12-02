use super::*;
use crate::canvas_ops::{next_sibling, standard_controls::StandardControlPart as Part};
use me_scene::transaction::{CanvasSpawn, CanvasSpawnParent as Parent};
use me_scene::{RectTransform, UiImage};

pub(crate) fn drop_entity(state: &mut EditorState, app: &mut App, id: &str, entity: Entity) -> bool {
    let Some(&(slot, _, _, _)) = SLOTS.iter().find(|(_, field, _, _)| *field == id) else { return false };
    if let Some(owner) = state.inspected_entity() { bind(state, app, owner, slot, Some(entity)); }
    true
}

fn bind_op(owner: Entity, slot: Slot, target: Option<CanvasEntityTarget>) -> SceneOp {
    SceneOp::BindCanvasControl { owner: CanvasEntityTarget::Existing(owner), slot, target }
}

pub(super) fn bind(state: &mut EditorState, app: &mut App, owner: Entity, slot: Slot, target: Option<Entity>) {
    if scrollbar::slot_index(slot).is_some() {
        bind_scrollbar(state, app, owner, slot, target);
        return;
    }
    let world = &app.world;
    if let Some(entity) = target && let Err(reason) = shared::validate(world, owner, slot, entity) {
        state.status_message = reason.into();
        return;
    }
    let Some(previous) = slot.binding(world, owner) else { return; };
    let binding = target.map_or(Binding::Unassigned, |target| Binding::bind_in_world(world, target));
    if previous == binding { return; }
    let ops = if slot == Slot::ToggleGroup {
        groups::bind_ops(app, owner, world.get::<UiToggle>(owner).unwrap().clone(), target, false)
    } else {
        let mut ops = vec![bind_op(owner, slot, target.map(CanvasEntityTarget::Existing))];
        if let Some(mut dropdown) = world.get::<UiDropdown>(owner).cloned() {
            match slot {
                Slot::DropdownCaptionText => dropdown.caption_text = binding,
                Slot::DropdownCaptionImage => dropdown.caption_image = binding,
                _ => { commit(state, app, "Edit Standard Control Binding", ops); return; }
            }
            ops.extend(options::caption_ops(world, owner, &dropdown));
        }
        ops
    };
    commit(state, app, "Edit Standard Control Binding", ops);
}

fn bind_scrollbar(state: &mut EditorState, app: &mut App, owner: Entity, slot: Slot, target: Option<Entity>) {
    if !scrollbar::editable(state, owner) { return; }
    let world = &app.world;
    let Some(previous) = slot.binding(world, owner) else { return; };
    if let Some(target) = target {
        let reason = if world.get_entity(target).is_err() {
            Some("Target is no longer available. Pick another target.".into())
        } else { slot.validate_target(world, owner, target).err().map(|error| scrollbar::diagnostic(world, slot, error)) };
        if let Some(reason) = reason {
            scrollbar::binding_feedback(state, owner, slot, reason);
            return;
        }
    }
    scrollbar::clear_feedback(state, slot);
    if target.map_or(previous == Binding::Unassigned, |target| previous.resolve(world) == Some(target)) { return; }
    let label = if target.is_some() { "Bind Scrollbar Reference" } else { "Clear Scrollbar Reference" };
    let ops = vec![bind_op(owner, slot, target.map(CanvasEntityTarget::Existing))];
    if state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some() { state.status_message = label.into(); }
    else { scrollbar::binding_feedback(state, owner, slot, "The reference could not be changed. Pick a target again or Clear.".into()); }
}

pub(crate) fn group_repair_target(world: &World, owner: Entity) -> Option<Entity> {
    let target = Slot::ToggleGroup.binding(world, owner)?.resolve(world)?;
    let canvas = canvas_ancestor(world, owner)?;
    (canvas_ancestor(world, target) == Some(canvas) && world.get::<UiToggleGroup>(target).is_none()).then_some(target)
}

fn ping(state: &mut EditorState, app: &mut App, target: Entity) {
    state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
    state.hierarchy_search.clear();
    state.fold_hierarchy = false;
    crate::canvas_binding_ui::select_in_hierarchy(state, app, target);
    state.script_ui.reveal_hierarchy.set(Some(target));
    state.focus_panel = FocusPanel::Hierarchy;
}

pub(super) fn handle(name: &str, state: &mut EditorState, app: &mut App, owner: Entity) -> bool {
    let world = &app.world;
    if let Some(&(slot, field, ping_id, _)) = SLOTS.iter().find(|(_, _, ping_id, clear)| *ping_id == name || *clear == name) {
        if name == ping_id {
            if let Some(target) = slot.binding(world, owner).and_then(|binding| binding.resolve(world)) { ping(state, app, target); }
        } else {
            bind(state, app, owner, slot, None);
            if scrollbar::slot_index(slot).is_some() { scrollbar::focus(state, field); }
        }
        return true;
    }
    if let Some(index) = name.strip_prefix("Btn_GroupPing_").and_then(|i| i.parse::<usize>().ok()) {
        if let Some(&target) = groups::members(world, owner).get(index) { ping(state, app, target); }
        return true;
    }
    match name {
        "Btn_ToggleAddGroupToTarget" => {
            if let Some(target) = group_repair_target(world, owner) && let Some(value) = world.get::<UiToggle>(owner).cloned() {
                let ops = groups::bind_ops(app, owner, value, Some(target), true);
                commit(state, app, "Add Toggle Group to Target", ops);
            }
        }
        "Btn_ToggleClearGroup" => bind(state, app, owner, Slot::ToggleGroup, None),
        "Btn_SliderRebuildParts" => {
            let ops = rebuild_slider(world, owner);
            commit(state, app, "Rebuild Slider Parts", ops);
        }
        "Btn_DropdownCreateCaption" => {
            let ops = rebuild_caption(world, owner);
            commit(state, app, "Create Dropdown Caption", ops);
        }
        "Btn_ToggleRebuildGraphic" => {
            let ops = rebuild_checkmark(world, owner);
            commit(state, app, "Create Toggle Graphic", ops);
        }
        _ => return false,
    }
    true
}

fn rebuild_slider(world: &World, owner: Entity) -> Vec<SceneOp> {
    let Some(slider) = world.get::<UiSlider>(owner).filter(|_| canvas_ancestor(world, owner).is_some()) else { return Vec::new(); };
    let vertical = slider::vertical(slider.direction);
    let mut records = Vec::new();
    let mut ops = Vec::new();
    for (slot, area, part) in [
        (Slot::SliderFill, Part::SliderFillArea, Part::SliderFill),
        (Slot::SliderHandle, Part::SliderHandleArea, Part::SliderHandle),
    ] {
        let current = slot.resolve(world, owner);
        if let Ok(entity) = current {
            if slot == Slot::SliderHandle && Slot::SliderTargetGraphic.resolve(world, owner).is_err()
                && Slot::SliderTargetGraphic.validate_target(world, owner, entity).is_ok() {
                ops.push(bind_op(owner, Slot::SliderTargetGraphic, Some(CanvasEntityTarget::Existing(entity))));
            }
            continue;
        }
        let mut area = slider::template(area, Parent::Existing(owner), next_sibling(world, Some(owner)), vertical);
        let mut part = slider::template(part, Parent::Earlier(0), 0, vertical);
        let parent = slider::child(world, owner, &area.name).filter(|&e| world.get::<RectTransform>(e).is_some() && world.get::<me_scene::UiCanvas>(e).is_none());
        let target = parent.and_then(|e| slider::child(world, e, &part.name)).filter(|&e| slot.validate_target(world, owner, e).is_ok()
            && (slot != Slot::SliderHandle || world.get::<UiImage>(e).is_some())).map(CanvasEntityTarget::Existing).unwrap_or_else(|| {
            let parent = parent.map(Parent::Existing).unwrap_or_else(|| {
                let index = records.len();
                area.sibling_index = area.sibling_index.saturating_add(records.iter().filter(|record: &&CanvasSpawn| matches!(record.parent, Some(Parent::Existing(e)) if e == owner)).count() as u32);
                records.push(area);
                Parent::Earlier(index)
            });
            let index = records.len();
            part.parent = Some(parent);
            if let Parent::Existing(parent) = parent { part.sibling_index = next_sibling(world, Some(parent)); }
            records.push(part);
            CanvasEntityTarget::Spawned(index)
        });
        ops.push(bind_op(owner, slot, Some(target)));
        if slot == Slot::SliderHandle && Slot::SliderTargetGraphic.resolve(world, owner).is_err() {
            ops.push(bind_op(owner, Slot::SliderTargetGraphic, Some(target)));
        }
    }
    if !records.is_empty() { ops.insert(0, SceneOp::SpawnCanvas(records)); }
    ops
}

fn rebuild_caption(world: &World, owner: Entity) -> Vec<SceneOp> {
    let slot = Slot::DropdownCaptionText;
    let Some(value) = world.get::<UiDropdown>(owner) else { return Vec::new(); };
    if canvas_ancestor(world, owner).is_none() || slot.resolve(world, owner).is_ok() { return Vec::new(); }
    if let Some(target) = slider::child(world, owner, "CaptionText").filter(|&target| slot.validate_target(world, owner, target).is_ok()) {
        let mut updated = value.clone();
        updated.caption_text = Binding::bind_in_world(world, target);
        let mut ops = vec![bind_op(owner, slot, Some(CanvasEntityTarget::Existing(target)))];
        ops.extend(options::caption_ops(world, owner, &updated));
        return ops;
    }
    let mut caption = Part::DropdownCaptionText.record(Parent::Existing(owner), next_sibling(world, Some(owner)));
    if let Some(text) = caption.components.iter_mut().find_map(|edit| if let Edit::Text(Some(text)) = edit { Some(text) } else { None }) {
        text.text = options::option_text(value).into();
    }
    vec![SceneOp::SpawnCanvas(vec![caption]),
        bind_op(owner, slot, Some(CanvasEntityTarget::Spawned(0)))]
}

fn rebuild_checkmark(world: &World, owner: Entity) -> Vec<SceneOp> {
    let slot = Slot::ToggleGraphic;
    if world.get::<UiToggle>(owner).is_none() || canvas_ancestor(world, owner).is_none() || slot.resolve(world, owner).is_ok() { return Vec::new(); }
    let parent = Slot::ToggleTargetGraphic.resolve(world, owner).ok().unwrap_or(owner);
    if let Some(target) = slider::child(world, parent, "Checkmark").filter(|&target| slot.validate_target(world, owner, target).is_ok()) {
        return vec![bind_op(owner, slot, Some(CanvasEntityTarget::Existing(target)))];
    }
    let checkmark = Part::ToggleCheckmark.record(Parent::Existing(parent), next_sibling(world, Some(parent)));
    vec![SceneOp::SpawnCanvas(vec![checkmark]),
        bind_op(owner, slot, Some(CanvasEntityTarget::Spawned(0)))]
}
