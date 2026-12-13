use super::*;
use crate::{keyboard::EditorKeyInput, state::{FocusPanel, FocusedInput, OpenMenu}};
use me_ui::UiTree;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode as K, ModifiersState}};

impl Edit {
    pub(super) fn parse(&self) -> Result<(Asset, Option<&'static str>), String> {
        let mut next = self.base.value.clone()?;
        if self.field == 0 {
            next.name = self.buffer.trim().chars().filter(|c| !c.is_control()).collect();
            return Ok((next, None));
        }
        let n = self.buffer.trim().parse::<f32>().ok().filter(|n| n.is_finite())
            .ok_or("Enter a finite number or press Escape")?;
        let (dst, max, message) = if self.field == 1 {
            (&mut next.friction, 100.0, "Clamped Friction to [0.0, 100.0]")
        } else {
            (&mut next.restitution, 1.0, "Clamped Bounciness to [0.0, 1.0]")
        };
        *dst = n.clamp(0.0, max) + 0.0;
        let clamped = n != *dst;
        Ok((next, clamped.then_some(message)))
    }
}

fn apply(state: &mut EditorState, app: &mut App) -> bool {
    let Some(edit) = state.pmat_drafts.edit.take() else { return true; };
    if selected(state) != Some(edit.base.path.as_path()) || state.is_playing { return false; }
    match edit.parse() {
        Ok((next, message)) => {
            if !commit(state, app, &edit.base, next, Action::Apply) {
                state.pmat_drafts.edit = Some(edit);
                return false;
            }
            if let Some(message) = message { state.status_message = message.into(); }
            true
        }
        Err(message) => {
            state.status_message = message;
            state.pmat_drafts.edit = Some(edit);
            false
        }
    }
}

pub(crate) fn cancel(state: &mut EditorState, app: &mut App) {
    let drafts = &mut state.pmat_drafts;
    if drafts.edit.take().is_some() { state.ime_preedit.clear(); }
    drafts.menu = None;
    if let Some(drag) = drafts.drag.take() {
        restore(&drag, app);
        refresh(state, app);
    }
}

fn restore(drag: &Drag, app: &mut App) {
    if let Some(mut registry) = app.world.get_resource_mut::<PhysicsMaterial2DRegistry>()
        && registry.get(drag.base.guid) == Some(drag.value.data()) {
        if let Some(data) = drag.prior { registry.insert(drag.base.guid, data); }
        else { registry.remove(drag.base.guid); }
    }
}

pub(crate) fn motion(state: &mut EditorState, app: &mut App, x: f32) -> bool {
    if state.pmat_drafts.drag.is_none() { return false; }
    if state.is_playing || current(state).ok().as_ref() != state.pmat_drafts.drag.as_ref().map(|d| &d.base) {
        cancel(state, app);
        return true;
    }
    let drag = state.pmat_drafts.drag.as_mut().unwrap();
    let t = ((x - drag.left) / drag.width).clamp(0.0, 1.0);
    if !t.is_finite() { return true; }
    if drag.field == 0 { drag.value.friction = 2.0 * t; } else { drag.value.restitution = t; }
    app.world.init_resource::<PhysicsMaterial2DRegistry>();
    app.world.resource_mut::<PhysicsMaterial2DRegistry>().insert(drag.base.guid, drag.value.data());
    true
}

fn release(state: &mut EditorState, app: &mut App, x: f32) -> bool {
    if !motion(state, app, x) { return false; }
    if let Some(drag) = state.pmat_drafts.drag.take() {
        restore(&drag, app);
        if drag.base.value.as_ref().ok() == Some(&drag.value) { refresh(state, app); }
        else { commit(state, app, &drag.base, drag.value, Action::Apply); }
    }
    true
}

fn owned(id: &str) -> bool { id.starts_with("PMat2D") || id.starts_with("CanvasEdit_PMat2D_") }

pub(crate) fn pointer(tree: &UiTree, [x, y]: [f32; 2], button: MouseButton, event: ElementState,
    state: &mut EditorState, app: &mut App) -> bool {
    if !event.is_pressed() { return button == MouseButton::Left && release(state, app, x); }
    if selected(state).is_none() {
        cancel(state, app);
        return false;
    }
    let id = crate::controls_ctx::hover_name(tree, x, y);
    if owned(&id) && let Ok(rev) = current(state) {
        let marker = format!("PMat2D::icon-{}", rev.guid);
        if !tree.iter().any(|(_, node)| node.name == marker) { cancel(state, app); return true; }
    }
    if !owned(&id) || button != MouseButton::Left {
        cancel(state, app);
        return false;
    }
    if state.open_menu != OpenMenu::None { return false; }
    crate::keyboard::finish_text_focus(state, app);
    if let Some(field) = SLIDERS.iter().position(|key| *key == id) {
        if !state.is_playing && apply(state, app)
            && let Some(rect) = crate::controls_ctx::find_named_rect(tree, &id)
            && let Ok(base) = current(state) && let Ok(value) = base.value.clone() {
            state.pmat_drafts.menu = None;
            let prior = app.world.get_resource::<PhysicsMaterial2DRegistry>().and_then(|registry| registry.get(base.guid));
            state.pmat_drafts.drag = Some(Drag { base, value, field, prior, left: rect.x, width: rect.width.max(1.0) });
            motion(state, app, x);
        }
        return true;
    }
    command(&id, state, app)
}

fn pick(state: &mut EditorState, app: &mut App, index: usize) {
    let Some((rev, field)) = state.pmat_drafts.menu.take() else { return; };
    if field == 5 && index < view::PRESETS.len() { state.pmat_drafts.counterparty = index; return; }
    let Some(&rule) = RULES.get(index) else { return; };
    let Ok(mut next) = rev.value.clone() else { return; };
    if field == 3 { next.friction_combine = rule; } else { next.restitution_combine = rule; }
    commit(state, app, &rev, next, Action::Apply);
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let history = matches!(id, "UndoButton" | "RedoButton") && selected(state).is_some();
    if !owned(id) && !history { return false; }
    if selected(state).is_none() { cancel(state, app); return true; }
    if id == "PMat2DRevertBtn" {
        cancel(state, app);
        if !state.is_playing { refresh(state, app); }
        return true;
    }
    if id == "PMat2DCopyGuidBtn" {
        if let Ok(rev) = current(state) {
            state.status_message = if crate::inspector_panel::script_console::copy_clipboard(&rev.guid.to_string()) {
                "GUID copied"
            } else { "Clipboard unavailable" }.into();
        }
        return true;
    }
    if state.is_playing { cancel(state, app); return true; }
    if id == "PMat2DApplyBtn" { apply(state, app); return true; }
    if let Some(index) = id.strip_prefix("PMat2DOption_").and_then(|s| s.parse().ok()) {
        pick(state, app, index);
        return true;
    }
    if matches!(id, "UndoButton" | "RedoButton" | "PMat2DUndoBtn" | "PMat2DRedoBtn") {
        cancel(state, app);
        if let Ok(rev) = current(state) && let Some(h) = state.pmat_drafts.history(&rev) {
            let (stack, action) = if id.contains("Undo") { (&h.undo, Action::Undo) } else { (&h.redo, Action::Redo) };
            if let Some(next) = stack.last().cloned() { commit(state, app, &rev, next, action); }
        }
        return true;
    }
    if !apply(state, app) { return true; }
    let previous = state.pmat_drafts.menu.take();
    let Ok(rev) = current(state) else { return true; };
    if id == "PMat2DRepairAssetBtn" && let Some(value) = repair(&rev) {
        commit(state, app, &rev, value, Action::Repair);
        return true;
    }
    let Ok(value) = rev.value.clone() else { return true; };
    if let Some(field) = FIELDS.iter().position(|key| *key == id).or((id == "PMat2DCounterpartyPick").then_some(5)) {
        if field < 3 {
            let buffer = match field { 0 => value.name, 1 => value.friction.to_string(), _ => value.restitution.to_string() };
            state.pmat_drafts.edit = Some(Edit { base: rev, field, buffer, replace: true });
        } else if previous.as_ref() != Some(&(rev.clone(), field)) {
            state.pmat_drafts.menu = Some((rev, field));
        }
    } else if id == "PMat2DResetDefaultsBtn" {
        commit(state, app, &rev, Asset { name: value.name, ..Default::default() }, Action::Apply);
    } else if id == "PMat2DFoldSurface" {
        state.pmat_drafts.collapsed = !state.pmat_drafts.collapsed;
    } else if let Some(bits) = id.strip_prefix("PMat2DSelectRef_").and_then(|s| s.parse::<u64>().ok())
        && let Some((entity, ..)) = usage(app, rev.guid).into_iter().find(|(entity, ..)| entity.to_bits() == bits) {
        state.focus_panel = FocusPanel::Hierarchy;
        state.select_entity(Some(entity), app);
        state.insp_scroll = 0.0;
    }
    true
}

pub(crate) fn text(state: &mut EditorState, s: &str) -> bool {
    if state.is_playing || selected(state).is_none() || state.focused_input != FocusedInput::None { return false; }
    let Some(edit) = &mut state.pmat_drafts.edit else { return false; };
    if state.selected_asset.as_ref() != Some(&edit.base.path) { return false; }
    if s.chars().any(|c| !c.is_control()) {
        if std::mem::take(&mut edit.replace) { edit.buffer.clear(); }
        let remaining = 1024usize.saturating_sub(edit.buffer.chars().count());
        edit.buffer.extend(s.chars().filter(|c| !c.is_control()).take(remaining));
    }
    true
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState, app: &mut App) -> bool {
    if !input.pressed || state.focused_input != FocusedInput::None || state.open_menu != OpenMenu::None { return false; }
    if selected(state).is_none() || state.is_playing { cancel(state, app); return false; }
    let ctrl = mods.control_key() || mods.super_key();
    if ctrl && matches!(input.code, Some(K::KeyZ | K::KeyY)) {
        if !input.repeat {
            let redo = input.code == Some(K::KeyY) || mods.shift_key();
            command(if redo { "PMat2DRedoBtn" } else { "PMat2DUndoBtn" }, state, app);
        }
        return true;
    }
    let drafts = &state.pmat_drafts;
    let field = drafts.edit.as_ref().map(|e| e.field).or_else(|| drafts.menu.as_ref().map(|(_, f)| *f));
    if field.is_none() && drafts.drag.is_none() { return false; }
    match input.code {
        Some(K::Escape) => cancel(state, app),
        Some(K::Tab) if field.is_some() => {
            let next = (field.unwrap() + if mods.shift_key() { 4 } else { 1 }) % 5;
            command(FIELDS[next], state, app);
        }
        Some(K::Enter | K::NumpadEnter) if drafts.menu.is_some() => {
            state.pmat_drafts.menu = None;
        }
        Some(K::Enter | K::NumpadEnter) => { apply(state, app); }
        Some(K::ArrowDown | K::ArrowUp) if drafts.menu.is_some() => {
            let (rev, f) = drafts.menu.as_ref().unwrap();
            if let Ok(v) = &rev.value {
                let (pos, len) = match *f {
                    3 => (v.friction_combine as usize, 4),
                    4 => (v.restitution_combine as usize, 4),
                    _ => (drafts.counterparty, view::PRESETS.len()),
                };
                pick(state, app, (pos + if input.code == Some(K::ArrowUp) { len - 1 } else { 1 }) % len);
            }
        }
        Some(K::KeyA) if ctrl => if let Some(edit) = &mut state.pmat_drafts.edit { edit.replace = true; },
        Some(K::KeyV) if ctrl => if let Some(s) = crate::inspector_panel::script_console::paste_text() { text(state, &s); },
        Some(K::KeyC) if ctrl => if let Some(edit) = &drafts.edit { crate::inspector_panel::script_console::copy_clipboard(&edit.buffer); },
        Some(K::Backspace | K::Delete) => if let Some(edit) = &mut state.pmat_drafts.edit {
            if std::mem::take(&mut edit.replace) { edit.buffer.clear(); } else { edit.buffer.pop(); }
        },
        _ => if !ctrl && let Some(s) = input.text { text(state, s); },
    }
    true
}
