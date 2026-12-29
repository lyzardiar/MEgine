use super::*;
use crate::{keyboard::EditorKeyInput, state::{ActiveModal, FocusedInput, OpenMenu}};
use me_app::App;
use me_ui::{UiTree, text_edit::TextMove};
use winit::{event::{ElementState, Ime, MouseButton}, keyboard::{KeyCode as K, ModifiersState}};

enum Action { Edit(Target), Kind(usize), SetKind(usize, DataKind), Toggle(usize), Remove(usize), Add, Save, Reload }

impl Action {
    fn parse(id: &str) -> Option<Self> {
        Some(match id {
            "DataAssetAdd" => Self::Add,
            "DataAssetSave" => Self::Save,
            "DataAssetReload" => Self::Reload,
            "DataAssetSchema" => Self::Edit(Target::Schema),
            _ => {
                let (action, field) = id.strip_prefix("DataAssetField")?.split_once('_')?;
                if action == "Type" {
                    let (index, kind) = field.split_once('_')?;
                    let (kind, _) = TYPES.iter().find(|(_, name)| *name == kind)?;
                    return Some(Self::SetKind(index.parse().ok()?, *kind));
                }
                let index = field.parse().ok()?;
                match action {
                    "Name" => Self::Edit(Target::Name(index)),
                    "Value" => Self::Edit(Target::Value(index)),
                    "Kind" => Self::Kind(index),
                    "Bool" => Self::Toggle(index),
                    "Remove" => Self::Remove(index),
                    _ => return None,
                }
            }
        })
    }
}

pub(crate) fn active(state: &EditorState) -> bool {
    !state.is_playing && state.focused_input == FocusedInput::None
        && state.active_modal == ActiveModal::None && !crate::scene_leave::blocking(state)
        && state.open_menu == OpenMenu::None && selected(state).is_some_and(|path| {
            state.script_ui.data_asset.focus.as_ref().is_some_and(|focus| focus.path == path)
        })
}

pub(crate) fn ime_owner(state: &EditorState) -> Option<u64> {
    state.script_ui.data_asset.focus.as_ref().filter(|_| active(state)).map(|focus| focus.serial)
}

pub(crate) fn ime_anchor(tree: &UiTree, state: &EditorState) -> Option<[f32; 4]> {
    let focus = state.script_ui.data_asset.focus.as_ref().filter(|_| active(state))?;
    let rect = crate::controls_ctx::find_named_rect(tree, &format!("{}::caret", focus.line_id()))?;
    let body = crate::controls_ctx::find_named_rect(tree, "InspectorBody")?;
    if !body.contains(rect.x, rect.y) { return None; }
    let s = tree.scale_factor;
    Some([rect.x * s, rect.y * s, rect.width * s, rect.height * s])
}

pub(crate) fn cancel(state: &mut EditorState) {
    let editor = &mut state.script_ui.data_asset;
    if let Some(focus) = editor.focus.take() {
        if editor.drafts.get(&focus.path).is_some_and(|draft| draft.form == draft.base.form) { editor.drafts.remove(&focus.path); }
    }
    editor.kind_menu = None;
}

pub(crate) fn pointer(tree: &UiTree, [x, y]: [f32; 2], button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    if !event.is_pressed() { return false; }
    let id = crate::controls_ctx::hover_name(tree, x, y);
    if button != MouseButton::Left || Action::parse(&id).is_none() {
        cancel(state);
        state.script_ui.data_asset.reload = None;
        return false;
    }
    if state.open_menu != OpenMenu::None { return false; }
    let Some(path) = selected(state) else { cancel(state); return true; };
    let marker = owner_marker(state, path);
    if !tree.iter().any(|(_, node)| node.name == marker) {
        cancel(state);
        return true;
    }
    command(&id, state, app)
}

fn set_notice(state: &mut EditorState, path: &Path, message: String, error: bool) {
    state.status_message = message.clone();
    state.script_ui.data_asset.notice = Some((path.into(), message, error));
}

fn replace_cache(state: &mut EditorState, path: &Path, revision: Rc<Revision>) {
    let editor = &mut state.script_ui.data_asset;
    editor.cached.replace(Some(Cached { path: path.into(), index_revision: state.asset_index_revision, result: Ok(revision) }));
    editor.drafts.remove(path);
}

fn reload(state: &mut EditorState, path: &Path) {
    let editor = &mut state.script_ui.data_asset;
    if editor.drafts.get(path).is_some_and(|draft| draft.form != draft.base.form) && editor.reload.as_deref() != Some(path) {
        editor.reload = Some(path.into());
        editor.notice = None;
        return;
    }
    editor.reload = None;
    editor.cached.replace(None);
    match current(state, path) {
        Ok(revision) => {
            replace_cache(state, path, revision);
            set_notice(state, path, "Reloaded Data asset.".into(), false);
        }
        Err(error) => set_notice(state, path, error, true),
    }
}

fn save(state: &mut EditorState, path: &Path) {
    let Some(draft) = state.script_ui.data_asset.drafts.get(path).filter(|draft| draft.form != draft.base.form) else { return; };
    match draft.form.asset().and_then(|asset| publish(&state.project_root, &draft.base, &asset)) {
        Ok(revision) => {
            replace_cache(state, path, revision);
            state.script_ui.invalidate_assets();
            set_notice(state, path, "Saved Data asset.".into(), false);
        }
        Err(error) => set_notice(state, path, error, true),
    }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(action) = Action::parse(id) else { return false; };
    let Some(path) = selected(state).map(Path::to_path_buf) else { cancel(state); return true; };
    if state.is_playing { cancel(state); return true; }
    let previous_menu = state.script_ui.data_asset.kind_menu.clone();
    cancel(state);
    crate::keyboard::finish_text_focus(state, app);
    if matches!(action, Action::Reload) { reload(state, &path); return true; }
    state.script_ui.data_asset.reload = None;
    if matches!(action, Action::Save) { save(state, &path); return true; }

    let base = state.script_ui.data_asset.drafts.get(&path).map(|draft| Rc::clone(&draft.base))
        .map_or_else(|| current(state, &path), Ok);
    let Ok(base) = base else { return true; };
    let editor = &mut state.script_ui.data_asset;
    if matches!(&action, Action::SetKind(index, _) if previous_menu.as_ref() != Some(&(path.clone(), *index))) { return true; }
    editor.notice = None;
    let draft = editor.drafts.entry(path.clone()).or_insert_with(|| Draft { form: base.form.clone(), base });
    match action {
        Action::Edit(target) => {
            if let Some(original) = target.get(&draft.form).cloned() {
                let mut edit = TextEdit::default();
                edit.select_all(&original);
                editor.focus_serial = editor.focus_serial.wrapping_add(1);
                editor.focus = Some(Focus { path, target, serial: editor.focus_serial, original, edit, scroll: Cell::new(0.0) });
            }
            return true;
        }
        Action::Kind(index) if index < draft.form.fields.len() => {
            if previous_menu.as_ref() != Some(&(path.clone(), index)) { editor.kind_menu = Some((path.clone(), index)); }
        }
        Action::SetKind(index, kind) => {
            if let Some(field) = draft.form.fields.get_mut(index) && field.kind != kind {
                field.kind = kind;
                field.value = match kind { DataKind::Bool => "false", DataKind::I32 | DataKind::F32 => "0", DataKind::String => "" }.into();
            }
        }
        Action::Toggle(index) => {
            if let Some(field) = draft.form.fields.get_mut(index).filter(|field| field.kind == DataKind::Bool) {
                field.value = if field.value == "true" { "false" } else { "true" }.into();
            }
        }
        Action::Remove(index) if draft.form.fields.len() > 1 && index < draft.form.fields.len() => { draft.form.fields.remove(index); }
        Action::Add => draft.form.add(),
        _ => {}
    }
    if draft.form == draft.base.form { editor.drafts.remove(&path); }
    true
}

impl Authoring {
    fn edit_value(&mut self) -> Option<(&mut Focus, &mut String)> {
        let focus = self.focus.as_mut()?;
        let value = focus.target.edit(&mut self.drafts.get_mut(&focus.path)?.form)?;
        Some((focus, value))
    }
}

pub(crate) fn text(state: &mut EditorState, input: &str) -> bool {
    if !active(state) { return false; }
    let editor = &mut state.script_ui.data_asset;
    if let Some((focus, value)) = editor.edit_value() && focus.edit.insert(value, input, Default::default()) { editor.notice = None; }
    true
}

pub(crate) fn route_ime(state: &mut EditorState, owner: u64, event: Ime) {
    if ime_owner(state) != Some(owner) { return; }
    let editor = &mut state.script_ui.data_asset;
    let Some((focus, value)) = editor.edit_value() else { return; };
    match event {
        Ime::Preedit(text, cursor) => focus.edit.set_preedit(&text, cursor, Default::default()),
        Ime::Commit(text) => {
            if focus.edit.commit_preedit(value, &text, Default::default()) { editor.notice = None; }
        }
        Ime::Disabled => focus.edit.cancel_preedit(),
        Ime::Enabled => unreachable!(),
    }
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState, app: &mut App) -> bool {
    if !input.pressed { return false; }
    let control = mods.control_key() || mods.super_key();
    if !active(state) { cancel(state); return false; }
    if state.script_ui.data_asset.focus.as_ref().is_some_and(|focus| focus.edit.is_composing()) {
        if input.code == Some(K::Escape) { cancel(state); }
        return true;
    }
    let editor = &mut state.script_ui.data_asset;
    let Some((focus, value)) = editor.edit_value() else { return true; };
    let options = Default::default();
    match input.code {
        Some(K::KeyS) if control => { if !input.repeat { command("DataAssetSave", state, app); } }
        Some(K::KeyA) if control => focus.edit.select_all(value),
        Some(K::KeyC) if control => {
            if let Some(selection) = focus.edit.copy_selection(value, options) { crate::inspector_panel::script_console::copy_clipboard(selection); }
        }
        Some(K::Backspace | K::Delete) => {
            if focus.edit.delete(value, input.code == Some(K::Backspace), options) { editor.notice = None; }
        }
        Some(code @ (K::ArrowLeft | K::ArrowRight | K::Home | K::End)) => {
            let direction = match code { K::ArrowLeft => TextMove::Left, K::ArrowRight => TextMove::Right, K::Home => TextMove::Home, _ => TextMove::End };
            focus.edit.move_caret(value, direction, mods.shift_key());
        }
        Some(K::Escape) => {
            *value = focus.original.clone();
            cancel(state);
        }
        Some(K::KeyV) if control => if let Some(content) = crate::inspector_panel::script_console::paste_text() { text(state, &content); },
        Some(K::Enter | K::NumpadEnter) => cancel(state),
        Some(K::Tab) => {
            cancel(state);
            return false;
        }
        _ => if !control && let Some(text_input) = input.text { text(state, text_input); },
    }
    true
}
