use super::*;
use crate::inspector_actions::multi_components as components;

pub(crate) fn handle(name: &str, state: &mut EditorState, app: &mut App, e: Entity) -> bool {
    if drag_drop::handle(name, state, app, e) { return true; }
    if standard::handle(name, state, app, e) { return true; }
    if let Some(kind) = Control::from_menu(name) {
        menu::open(state, app, kind, e);
        return true;
    }
    if menu::command(name, state, app) { return true; }
    let _world = &app.world;
    for kind in Control::ALL {
        if name == kind.add_id() {
            components::add(state, app, components::targets(state).to_vec(), name);
            return true;
        }
        if name == kind.fold_id() {
            if !state.canvas_fields_folded.remove(name) { state.canvas_fields_folded.insert(kind.fold_id()); }
            return true;
        }
    }
    if enum_command(name, state, app) || input::repair(state, app, name) { return true; }
    if state.inspected_entities().len() > 1 && selection::command(name, state, app) { return true; }
    if is_field(name) {
        if state.numeric_field.as_deref() != Some(name) { start_field(state, app, e, name); }
        return true;
    }
    if name == "Btn_InputShowPassword" {
        if app.world.get::<UiInputField>(e).is_some_and(|v| v.content_type == InputContentType::Password) {
            state.canvas_controls.show_password = (state.canvas_controls.show_password != Some(e)).then_some(e);
        }
        return true;
    }
    if let Some(slot) = slot_by_id(name) {
        if state.locked_entities.contains(&e.to_bits()) { return true; }
        if let Some((_, _, picker, _)) = SLOTS.iter().find(|s| s.0 == slot) { open_picker(state, picker); }
        return true;
    }
    if name.starts_with("List_InputOn") && !event_editable(state, e) { return true; }
    if SLOTS.iter().any(|s| s.2 == name) || ENUMS.iter().any(|(id, _)| *id == name) {
        if !state.locked_entities.contains(&e.to_bits()) { open_picker(state, name); }
        return true;
    }
    if let Some((id, value)) = name.strip_prefix("CanvasControlPick_").and_then(|s| s.rsplit_once('_')) {
        if state.locked_entities.contains(&e.to_bits()) { return true; }
        if let Ok(value) = value.parse::<u64>() {
            if let Some((slot, _, _, _)) = SLOTS.iter().find(|s| s.2 == id) { bind(state, app, e, *slot, Entity::try_from_bits(value)); }
        }
        return true;
    }
    if let Some((slot, _, _, _)) = SLOTS.iter().find(|s| s.3 == name) {
        bind(state, app, e, *slot, None);
        return true;
    }
    if let Some(mut mask) = app.world.get::<RectMask2D>(e).copied() {
        match name {
            "Chk_RectMaskEnabled" => mask.enabled = !mask.enabled,
            "Btn_MaskPadReset" if mask.padding != [0.0; 4] => mask.padding = [0.0; 4],
            _ => return handle_scroll_or_input(name, state, app, e),
        }
        apply(state, app, e, "Edit Rect Mask 2D", Edit::RectMask2D(Some(mask)), None);
        return true;
    }
    handle_scroll_or_input(name, state, app, e)
}

pub(crate) fn inspector_key(key: winit::keyboard::KeyCode, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    use winit::keyboard::KeyCode;
    let Some(owner) = state.inspected_entity() else { return false; };
    if key == KeyCode::NumpadEnter && softness_draft(state).is_some() {
        crate::inspector_2d_actions::commit_field(state, app);
        return true;
    }
    if shift && key == KeyCode::Enter && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some("Input_FieldInitialText") {
        if state.inspected_entities().iter().all(|&e| app.world.get::<UiInputField>(e).is_some_and(|input| input.line_type != InputLineType::SingleLine)) {
            if std::mem::take(&mut state.canvas_replace_draft) { state.numeric_draft.clear(); }
            state.numeric_draft.push('\n');
        }
        return true;
    }
    if !shift && matches!(key, KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter) && state.focused_input == FocusedInput::None
        && let Some(id) = state.canvas_controls.focus.clone() {
        return handle(&id, state, app, owner);
    }
    false
}

fn open_picker(state: &mut EditorState, name: &str) {
    state.canvas_picker = Some(name.into()); state.canvas_picker_page = 0; state.open_menu = OpenMenu::CanvasPicker;
}

fn handle_scroll_or_input(name: &str, state: &mut EditorState, app: &mut App, e: Entity) -> bool {
    let world = &app.world;
    if let Some(mut scroll) = world.get::<ScrollRect>(e).copied() {
        let mut jump = None;
        match name {
            "Chk_ScrollEnabled" => scroll.enabled = !scroll.enabled,
            "Chk_ScrollHorizontal" => scroll.horizontal = !scroll.horizontal,
            "Chk_ScrollVertical" => scroll.vertical = !scroll.vertical,
            "Btn_ScrollJumpTop" | "Btn_ScrollJumpCenter" | "Btn_ScrollJumpBottom" => {
                scroll.normalized_position[1] = match name { "Btn_ScrollJumpTop" => 1.0, "Btn_ScrollJumpCenter" => 0.5, _ => 0.0 };
                jump = Some(ScrollMove::Axis(1));
            }
            "Btn_ScrollUseSelfViewport" => { bind(state, app, e, Slot::ScrollViewport, None); return true; }
            "Btn_ScrollClearMissing" => {
                let slot = if Slot::ScrollViewport.binding(world, e).is_some_and(|value| matches!(value.status(world), me_scene::CanvasEntityBinding::Missing(_))) { Slot::ScrollViewport } else { Slot::ScrollContent };
                bind(state, app, e, slot, None);
                return true;
            }
            "Btn_ScrollCreateContent" => {
                if state.locked_entities.contains(&e.to_bits()) { return true; }
                let viewport = Slot::ScrollViewport.resolve(world, e);
                let mut ops = Vec::new();
                if viewport.is_err() { ops.push(bind_op(e, Slot::ScrollViewport, None)); }
                let view = viewport.unwrap_or(e);
                let mut child = scroll_content(Parent::Existing(view));
                child.sibling_index = crate::canvas_ops::next_sibling(world, Some(view));
                ops.extend([SceneOp::SpawnCanvas(vec![child]), bind_op(e, Slot::ScrollContent, Some(CanvasEntityTarget::Spawned(0)))]);
                commit(state, app, "Created and bound Content", ops);
                return true;
            }
            "Btn_ScrollBindFirstChild" => {
                if let Some(target) = first_content(world, e) { bind(state, app, e, Slot::ScrollContent, Some(target)); }
                return true;
            }
            "Btn_ScrollReparentContent" => {
                if state.locked_entities.contains(&e.to_bits()) { return true; }
                if let Some((view, target)) = reparent_target(world, e) {
                    let index = crate::canvas_ops::next_sibling(world, Some(view));
                    commit(state, app, "Reparented Content under Viewport", vec![
                        SceneOp::SetParent { entity_bits: target.to_bits(), parent_bits: Some(view.to_bits()) }, edit_op(target, Edit::Sibling(Some(index))),
                        bind_op(e, Slot::ScrollContent, Some(CanvasEntityTarget::Existing(target))),
                    ]);
                }
                return true;
            }
            _ => return handle_input(name, state, app, e),
        }
        let label = match name { "Btn_ScrollJumpTop" => "Scroll to Top", "Btn_ScrollJumpCenter" => "Scroll to Center", "Btn_ScrollJumpBottom" => "Scroll to Bottom", _ => "Edit Scroll Rect" };
        apply(state, app, e, label, Edit::ScrollRect(Some(scroll)), jump);
        return true;
    }
    handle_input(name, state, app, e)
}

pub(crate) fn first_content(world: &World, e: Entity) -> Option<Entity> {
    let viewport = Slot::ScrollViewport.resolve(world, e).ok()?;
    candidates(world, e, Slot::ScrollContent).into_iter().find(|&child| world.get::<ParentEntity>(child).is_some_and(|p| p.0 == viewport))
}

fn handle_input(name: &str, state: &mut EditorState, app: &mut App, e: Entity) -> bool {
    let world = &app.world;
    let Some(mut input) = world.get::<UiInputField>(e).cloned() else { return false; };
    let label = match name {
        "Chk_InputInteractable" | "Chk_InputHeaderInteractable" => { input.interactable = !input.interactable; "Edit Input Field" }
        "Chk_InputReadOnly" => { input.read_only = !input.read_only; "Edit Input Field" }
        "Btn_InputAutoBindText" => {
            if let Some(target) = candidates(world, e, Slot::InputText).first().copied() { bind(state, app, e, Slot::InputText, Some(target)); }
            return true;
        }
        "Btn_InputCreateTextSubtree" | "Btn_InputCreatePlaceholder" => {
            if state.locked_entities.contains(&e.to_bits()) { return true; }
            let area = Slot::InputText.resolve(world, e).ok().and_then(|target| world.get::<ParentEntity>(target).map(|p| p.0))
                .filter(|&parent| is_descendant(world, parent, e)).or_else(|| text_area(world, e));
            let (slot, label, records) = if name == "Btn_InputCreateTextSubtree" {
                let parent = area.map(Parent::Existing).unwrap_or(Parent::Earlier(0));
                let mut records = Vec::new();
                if area.is_none() {
                    let mut new_area = input_text_area(Parent::Existing(e));
                    new_area.sibling_index = crate::canvas_ops::next_sibling(world, Some(e));
                    records.push(new_area);
                }
                let value = if input.content_type == InputContentType::Password { "" } else { &input.text };
                let mut text = input_text_node(parent, false, value);
                if let Some(area) = area { text.sibling_index = crate::canvas_ops::next_sibling(world, Some(area)); }
                records.push(text);
                (Slot::InputText, "Created and bound Text", records)
            } else {
                let parent = area.unwrap_or(e);
                let mut placeholder = input_text_node(Parent::Existing(parent), true, "");
                placeholder.sibling_index = crate::canvas_ops::next_sibling(world, Some(parent));
                (Slot::InputPlaceholder, "Created and bound Placeholder", vec![placeholder])
            };
            let target = CanvasEntityTarget::Spawned(records.len() - 1);
            let mut ops = vec![SceneOp::SpawnCanvas(records), bind_op(e, slot, Some(target))];
            if slot == Slot::InputText {
                ops.extend(clear_password_text_mirror(world, &input));
            }
            commit(state, app, label, ops);
            return true;
        }
        "Btn_InputFixChildRaycast" => {
            let mut ops = Vec::new();
            for slot in [Slot::InputText, Slot::InputPlaceholder] {
                if let Ok(target) = slot.resolve(world, e) && target != e && let Some(mut text) = world.get::<UiText>(target).cloned() && text.raycast_target {
                    text.raycast_target = false; ops.push(edit_op(target, Edit::Text(Some(text))));
                }
            }
            commit(state, app, "Disabled child text raycast", ops);
            return true;
        }
        _ => return false,
    };
    apply(state, app, e, label, Edit::InputField(Some(input)), None);
    true
}

fn text_area(world: &World, owner: Entity) -> Option<Entity> {
    world.archetypes().iter().flat_map(|a| a.entities()).map(|entry| entry.id()).filter(|&e| {
        world.get::<ParentEntity>(e).is_some_and(|p| p.0 == owner)
            && world.get::<RectMask2D>(e).is_some() && world.get::<SceneName>(e).is_some_and(|name| name.0 == "Text Area")
    }).min_by_key(|&e| crate::canvas_ops::order_key(world, e))
}

fn enum_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    use crate::inspector_actions::{fields::edit_selection, multi_components::Value};
    let selected = name.strip_prefix("CanvasControlPick_").and_then(|s| s.rsplit_once('_'));
    let id = selected.map_or(name, |(id, _)| id);
    let Some(&(_, choices)) = ENUMS.iter().find(|&&(key, _)| key == id) else { return false; };
    let control = if id == "Drop_ScrollMovementType" { Control::Scroll } else { Control::Input };
    if id.starts_with("List_InputOn") && !state.inspected_entities().iter().all(|&e| event_editable(state, e)) { return true; }
    if !selection::editable(state, &app.world, control) || state.canvas_fields_folded.contains(control.fold_id()) { return true; }
    let Some((_, value)) = selected else { open_picker(state, id); return true; };
    let Some(index) = value.parse::<usize>().ok().filter(|&i| i < choices.len()) else { return true; };
    if id == "Drop_FieldContentType" { state.canvas_controls.show_password = None; }
    if id == "List_InputOnEndEdit" {
        if let Some(e) = state.inspected_entity() && let Some(mut input) = app.world.get::<UiInputField>(e).cloned() {
            let current = match input.on_end_edit { InputTextBinding::None => 0, InputTextBinding::SyncText { .. } => 1, InputTextBinding::ScriptCallback { .. } => 2 };
            if current != index {
                input.on_end_edit = match index {
                    1 => InputTextBinding::SyncText { target_name: String::new(), prefix: String::new() },
                    2 => InputTextBinding::ScriptCallback { fn_name: String::new() },
                    _ => InputTextBinding::None,
                };
                commit(state, app, "Edit Input Field Event", vec![edit_op(e, Edit::InputField(Some(input)))]);
            }
        }
        return true;
    }
    edit_selection(state, app, crate::state::CompKind::CanvasControl(control), |v| match v {
        Value::Scroll(s) => s.movement_type = if index == 0 { ScrollMovementType::Clamped } else { ScrollMovementType::Unrestricted },
        Value::Input(i) => input::pick(i, id, index),
        _ => {}
    });
    true
}
