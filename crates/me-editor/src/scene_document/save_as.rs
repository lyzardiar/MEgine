//! Save the current edit world as a distinct asset without reading the old file.
use super::{EditorState, is_binary_scene};
use crate::{asset_db::creation, keyboard::EditorKeyInput, kit, state::ActiveModal, theme_ext::pk};
use me_app::App;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic, text_edit::{TextEdit, TextMove}};
use std::{fs, io, path::{Path, PathBuf}};
use winit::keyboard::{KeyCode, ModifiersState};

const PAGE: usize = 3;
pub(crate) const LEGACY_NOTICE: [&str; 3] = [
    "The original .mscene stays on disk.",
    "Imported meshes and textures may be missing on reopen.",
    "The copy uses the destination scene environment.",
];

pub(crate) struct Draft {
    folder: PathBuf,
    children: Vec<PathBuf>,
    start: usize,
    name: String,
    extension: &'static str,
    edit: TextEdit,
    scroll: std::cell::Cell<f32>,
    pub(crate) preedit_cursor: Option<(usize, usize)>,
    error: Option<&'static str>,
}

fn editable(state: &EditorState) -> bool {
    state.scene_document.prefab_document.is_none() && !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && !state.external_projects.routed() && !crate::inspector_panel::prefab::apply::writing(state)
}

pub(crate) fn available(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::None && editable(state)
}

fn folders(state: &EditorState, folder: &Path) -> io::Result<Vec<PathBuf>> {
    let _pins = creation::pin_folder(state, folder)?;
    let mut children = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && creation::pin_folder(state, &entry.path()).is_ok() {
            children.push(entry.path());
        }
    }
    children.sort();
    Ok(children)
}

pub(crate) fn open(state: &mut EditorState, app: &mut App) {
    open_draft(state, app, false);
}

pub(super) fn open_imported(state: &mut EditorState, app: &mut App) {
    open_draft(state, app, true);
}

fn open_draft(state: &mut EditorState, app: &mut App, pick_available_name: bool) {
    if !available(state) { return; }
    crate::scene_leave::finish_scene_text(state, app);
    crate::scene_leave::close_transient_menus(state);
    state.input_actions.suspend_capture();
    state.release_game_input();
    state.flush_game_pointer(app);
    state.ime_preedit.clear();
    let current = state.active_scene_path.as_deref();
    let extension = if current.is_some_and(is_binary_scene) { ".mscene.bin" } else { ".mscene.ron" };
    let stem = state.active_scene_name.trim_end_matches(extension).trim_end_matches(".mscene");
    let mut name = if current.is_some() { format!("{stem} Copy") } else if state.scene_document.legacy_scene_source.is_some() {
        imported_copy_stem(state, stem).to_owned()
    } else { stem.to_owned() };
    let fallback = state.assets_root.join("scenes");
    let mut folder = current.and_then(Path::parent).unwrap_or(&fallback);
    let children = folders(state, folder).or_else(|_| {
        folder = &state.assets_root;
        folders(state, folder)
    });
    if pick_available_name && let Ok(path) = creation::available(folder, &name, "mscene.ron")
        && let Some(file) = path.file_name().and_then(|file| file.to_str())
    {
        name = file.trim_end_matches(extension).to_owned();
    }
    let error = children.is_err().then_some("Cannot read the project assets folder.");
    let mut edit = TextEdit::default();
    edit.select_all(&name);
    state.scene_document.scene_save_as = Some(Draft {
        folder: folder.to_owned(), children: children.unwrap_or_default(), start: 0,
        name, extension, edit, scroll: Default::default(), preedit_cursor: None, error,
    });
    state.active_modal = ActiveModal::SceneSaveAs;
}

pub(super) fn imported_copy_stem<'a>(state: &'a EditorState, title: &'a str) -> &'a str {
    if validate_name(title).is_ok() { return title; }
    state.scene_document.legacy_scene_source.as_deref().and_then(Path::file_stem).and_then(|stem| stem.to_str())
        .filter(|stem| validate_name(stem).is_ok()).unwrap_or("Imported Scene")
}

fn validate_name(name: &str) -> Result<(), &'static str> {
    let lower = name.to_ascii_lowercase();
    let device = lower.split('.').next().unwrap_or_default().trim_end();
    if name.is_empty() || name != name.trim() || name.starts_with('.') || name.ends_with('.')
        || name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*']) || name.chars().any(char::is_control)
        || matches!(device, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        || ["com", "lpt"].iter().any(|prefix| device.strip_prefix(prefix)
            .is_some_and(|n| matches!(n, "1"|"2"|"3"|"4"|"5"|"6"|"7"|"8"|"9"|"¹"|"²"|"³")))
    {
        return Err("Choose a valid file name without a path.");
    }
    if [".mscene.bin", ".mscene.ron", ".mscene"].iter().any(|suffix| lower.ends_with(suffix)) {
        return Err("Enter a name without the scene extension.");
    }
    Ok(())
}

fn save(state: &mut EditorState, app: &mut App, draft: &Draft) -> Result<(), &'static str> {
    if !editable(state) { return Err("Return to Edit Mode to save."); }
    let name = draft.name.as_str();
    validate_name(name)?;
    let path = draft.folder.join(format!("{name}{}", draft.extension));
    if state.active_scene_path.as_ref().is_some_and(|old| old.as_os_str().eq_ignore_ascii_case(path.as_os_str())) {
        return Err("Choose a different file from the current scene.");
    }
    // Keep these handles through capture. Creation independently enforces no replacement
    // for both files if another process claims either name after the check.
    let _pins = creation::check_vacant(state, &path).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => "A file or .meta already exists. Choose another name.",
        _ => "Cannot access the destination. Check the folder and name.",
    })?;
    state.try_save_scene_to(app, Some(path), None).then_some(()).ok_or("Scene was not saved. Check the Console and try again.")
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) {
    let Some(mut draft) = state.scene_document.scene_save_as.take() else { return; };
    let mut close = false;
    match id {
        "SceneSaveAsCancel" | "CloseModalBtn" | "ModalBackdrop" => close = true,
        "SceneSaveAsCreate" if state.ime_preedit.is_empty() => match save(state, app, &draft) {
            Ok(()) => close = true,
            Err(error) => draft.error = Some(error),
        },
        "SceneSaveAsName" => draft.edit.select_all(&draft.name),
        "SceneSaveAsPrev" => draft.start = draft.start.saturating_sub(PAGE),
        "SceneSaveAsNext" if draft.start + PAGE < draft.children.len() => draft.start += PAGE,
        _ => {
            let next = if id == "SceneSaveAsUp" && draft.folder != state.assets_root {
                draft.folder.parent()
            } else {
                id.strip_prefix("SceneSaveAsFolder").and_then(|index| index.parse::<usize>().ok())
                    .filter(|index| *index < PAGE).and_then(|index| draft.children.get(draft.start + index)).map(PathBuf::as_path)
            };
            if let Some(next) = next {
                match folders(state, next) {
                    Ok(children) => {
                        draft.folder = next.to_owned();
                        draft.children = children;
                        draft.start = 0;
                        draft.error = None;
                    }
                    Err(_) => draft.error = Some("Cannot open this folder."),
                }
            }
        }
    }
    if close {
        state.ime_preedit.clear();
        state.active_modal = ActiveModal::None;
    } else {
        state.scene_document.scene_save_as = Some(draft);
    }
}

pub(crate) fn insert(state: &mut EditorState, text: &str) {
    let Some(draft) = &mut state.scene_document.scene_save_as else { return; };
    if text.chars().any(char::is_control) || text.len() > 4096 {
        draft.error = Some("Use a single, shorter line of text.");
        return;
    }
    if draft.edit.insert(&mut draft.name, text, Default::default()) { draft.error = None; }
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState, app: &mut App) {
    if !input.pressed { return; }
    if !state.ime_preedit.is_empty() {
        if input.code == Some(KeyCode::Escape) { state.ime_preedit.clear(); }
        return;
    }
    let ctrl = mods.control_key() || mods.super_key();
    match input.code {
        Some(KeyCode::Escape) => command("SceneSaveAsCancel", state, app),
        Some(KeyCode::Enter | KeyCode::NumpadEnter) if !input.repeat && !ctrl => command("SceneSaveAsCreate", state, app),
        Some(KeyCode::KeyA) if ctrl => command("SceneSaveAsName", state, app),
        Some(KeyCode::KeyV) if ctrl && !input.repeat => {
            if let Some(text) = crate::inspector_panel::script_console::paste_text() { insert(state, &text); }
        }
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            if let Some(draft) = &mut state.scene_document.scene_save_as
                && draft.edit.delete(&mut draft.name, input.code == Some(KeyCode::Backspace), Default::default())
            { draft.error = None; }
        }
        Some(code @ (KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End)) => {
            let direction = match code {
                KeyCode::ArrowLeft => TextMove::Left,
                KeyCode::ArrowRight => TextMove::Right,
                KeyCode::Home => TextMove::Home,
                _ => TextMove::End,
            };
            if let Some(draft) = &mut state.scene_document.scene_save_as { draft.edit.move_caret(&draft.name, direction, mods.shift_key()); }
        }
        _ if !ctrl && !mods.alt_key() => {
            if let Some(text) = input.text.filter(|s| !s.chars().any(char::is_control)) { insert(state, text); }
        }
        _ => {}
    }
}

pub(crate) fn place_cursor(state: &mut EditorState, tree: &UiTree, x: f32) {
    if state.ime_preedit.is_empty() && let Some(draft) = &mut state.scene_document.scene_save_as
        && let Some(rect) = crate::workspace::find_rect(tree, "SceneSaveAsName::input")
    {
        let offset = kit::text_offset(&draft.name, x - rect.x + draft.scroll.get());
        draft.edit.move_to(&draft.name, offset, false);
    }
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let Some(draft) = &state.scene_document.scene_save_as else { return; };
    let row = |tree: &mut UiTree, name: &str, h| {
        let row = kit::row(tree, name, h, 6.0, [14.0, 14.0]);
        tree.add_child(parent, row);
        row
    };
    let button = |tree: &mut UiTree, row, id: &str, label: &str| {
        let button = kit::text_btn(tree, state, id, None, label, false, 24.0, true, id == "SceneSaveAsCreate", pk::HI);
        tree.add_child(row, button);
    };
    let nav = row(tree, "SceneSaveAsNav", 35.0);
    if draft.folder != state.assets_root { button(tree, nav, "SceneSaveAsUp", "Up"); }
    let path = state.rel_path(&draft.folder);
    let label = kit::text_grow(tree, "SceneSaveAsPath", if path.is_empty() { "Project" } else { &path }, 12.0, pk::HI, FontKind::Sans);
    tree.add_child(nav, label);
    if draft.start > 0 { button(tree, nav, "SceneSaveAsPrev", "Prev"); }
    if draft.start + PAGE < draft.children.len() { button(tree, nav, "SceneSaveAsNext", "Next"); }
    for index in 0..PAGE {
        let entry = row(tree, &format!("SceneSaveAsRow{index}"), 27.0);
        if let Some(path) = draft.children.get(draft.start + index) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let child = kit::text_btn(tree, state, &format!("SceneSaveAsFolder{index}"), Some(ic::FOLDER), &name, false, 24.0, false, false, pk::TEXT);
            tree.get_mut(child).unwrap().style.width = Some(width - 28.0);
            tree.add_child(entry, child);
        } else if index == 0 {
            let empty = kit::text_grow(tree, "SceneSaveAsEmpty", "No subfolders", 12.0, pk::MUTED, FontKind::Sans);
            tree.add_child(entry, empty);
        }
    }
    let field = row(tree, "SceneSaveAsField", 34.0);
    let name = tree.spawn("SceneSaveAsName", WidgetKind::Panel, UiStyle {
        direction: me_ui::FlexDir::Row, width: Some(0.0), flex_grow: 1.0, height: Some(26.0), pad: Some([6.0, 2.0, 6.0, 2.0]),
        border_width: 1.0, border_color: pk::PINK, fill_color: pk::INPUT, corner_radius: 4.0, ..Default::default()
    });
    let mut edit = draft.edit.clone();
    edit.set_preedit(&state.ime_preedit, draft.preedit_cursor, Default::default());
    let display = edit.display(&draft.name, Default::default(), true);
    let line = kit::editable_line(tree, "SceneSaveAsName", "Scene name", &display, width - 135.0, &draft.scroll, true);
    tree.add_child(name, line);
    let extension = kit::text(tree, "SceneSaveAsExtension", draft.extension, 12.0, pk::TEXT, FontKind::Sans, Some(87.0));
    tree.add_child(field, name);
    tree.add_child(field, extension);
    let info = row(tree, "SceneSaveAsInfo", 26.0);
    let hint = draft.error.unwrap_or("Creates a new scene and .meta. Existing files stay unchanged.");
    let message = kit::text_grow(tree, "SceneSaveAsMessage", hint, 12.0, if draft.error.is_some() { pk::ERR } else { pk::TEXT }, FontKind::Sans);
    tree.add_child(info, message);
    let imported = state.scene_document.legacy_scene_source.is_some();
    if imported {
        for (index, notice) in LEGACY_NOTICE.into_iter().enumerate() {
            let warning_row = row(tree, &format!("SceneSaveAsLegacy{index}Row"), 20.0);
            let label = kit::text_grow(tree, &format!("SceneSaveAsLegacy{index}"), notice, 12.0, pk::HI, FontKind::Sans);
            tree.add_child(warning_row, label);
        }
    }
    let actions = row(tree, "SceneSaveAsActions", 38.0);
    button(tree, actions, "SceneSaveAsCreate", if imported { "Save Native Copy" } else { "Save" });
    button(tree, actions, "SceneSaveAsCancel", "Cancel");
}
