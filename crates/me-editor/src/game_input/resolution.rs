//! Fixed Game output is independent of the physical rectangle used to display it.
use crate::{
    keyboard::EditorKeyInput,
    kit,
    state::{ActiveModal, EditorState, FocusedInput, GameAspect},
    theme_ext::pk,
};
use me_app::App;
use me_ecs::World;
use me_ui::{
    FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind,
    text_edit::{TextEdit, TextMove},
};
use std::cell::Cell;
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn fixed(world: &World) -> Option<[u32; 2]> {
    match world.get_resource::<GameAspect>() {
        Some(GameAspect::Fixed(size)) => Some(*size),
        _ => None,
    }
}

pub(crate) fn sync(world: &mut World, mode: GameAspect) {
    if world.get_resource::<GameAspect>() != Some(&mode) {
        world.insert_resource(mode);
    }
}

pub(crate) fn validate(size: [u32; 2], device_limit: u32) -> Result<(), &'static str> {
    if size.into_iter().any(|side| !(64..=4096).contains(&side)) {
        return Err("Each side must be 64 to 4096 pixels.");
    }
    if size.into_iter().any(|side| side > device_limit) {
        return Err("Resolution exceeds the GPU texture limit.");
    }
    if u64::from(size[0]) * u64::from(size[1]) > 3840 * 2160 {
        return Err("Resolution exceeds the 8,294,400 pixel budget.");
    }
    Ok(())
}

pub(crate) fn parse_size(text: &str, device_limit: u32) -> Result<[u32; 2], &'static str> {
    let (w, h) = text
        .split_once(['x', 'X', '×'])
        .ok_or("Use WIDTHxHEIGHT in pixels.")?;
    let dimension = |s: &str| {
        s.trim()
            .parse::<u32>()
            .map_err(|_| "Use whole pixel dimensions.")
    };
    let size = [dimension(w)?, dimension(h)?];
    validate(size, device_limit)?;
    Ok(size)
}

pub(super) fn unsupported(world: &World) -> bool {
    fixed(world).is_some_and(|size| {
        validate(size, super::game_viewport_metrics(world).texture_limit).is_err()
    })
}

pub(super) fn camera_rect(world: &World, slot: UiRect) -> UiRect {
    fixed(world).map_or(slot, |[w, h]| UiRect {
        width: w as f32,
        height: h as f32,
        ..slot
    })
}

#[derive(Default)]
pub(crate) struct Draft {
    fields: [String; 2],
    field: usize,
    edit: TextEdit,
    scroll: [Cell<f32>; 2],
    error: Option<&'static str>,
    last_custom: Option<[u32; 2]>,
}

impl Draft {
    pub(crate) fn last_custom(&self) -> Option<[u32; 2]> { self.last_custom }

    pub(crate) fn from_saved_custom(last_custom: Option<[u32; 2]>) -> Self { Self { last_custom, ..Self::default() } }

    pub(crate) fn filter_saved_custom(&mut self, texture_limit: u32) {
        self.last_custom = self.last_custom.filter(|size| validate(*size, texture_limit).is_ok());
    }

    fn focus(&mut self, field: usize) {
        self.field = field;
        self.edit.select_all(&self.fields[field]);
    }

    fn insert(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if text.len() > 10 || !text.bytes().all(|ch| ch.is_ascii_digit()) {
            self.error = Some("Enter a whole number of pixels.");
            return;
        }
        let field = &mut self.fields[self.field];
        if field.len() - self.edit.selection().len() + text.len() > 10 {
            self.error = Some("Enter a shorter pixel dimension.");
            return;
        }
        self.edit.insert(field, text, Default::default());
        self.error = None;
    }

    fn size(&self) -> Result<[u32; 2], &'static str> {
        let number = |s: &String| {
            s.parse::<u32>()
                .map_err(|_| "Enter a whole number for both dimensions.")
        };
        Ok([number(&self.fields[0])?, number(&self.fields[1])?])
    }
}

fn choose(state: &mut EditorState, app: &mut App, mode: GameAspect) {
    if state.game_aspect != mode && state.game_capture_owned() {
        state.release_game_input();
        state.flush_game_pointer(app);
    }
    state.game_aspect = mode;
    sync(&mut app.world, mode);
}

pub(crate) fn menu_command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if super::safe_area::command(id, state, app) { return true; }
    let mode = match id {
        "Aspect_Free" => GameAspect::Free,
        "Aspect_16x9" => GameAspect::Ratio16x9,
        "Aspect_16x10" => GameAspect::Ratio16x10,
        "Aspect_4x3" => GameAspect::Ratio4x3,
        "Aspect_9x16" => GameAspect::Ratio9x16,
        "GameSize720p" => GameAspect::Fixed([1280, 720]),
        "GameSize1080p" => GameAspect::Fixed([1920, 1080]),
        "GameSizePortrait" => GameAspect::Fixed([1080, 1920]),
        "GameSizeCustom" => {
            if state.game_capture_owned() {
                state.release_game_input();
                state.flush_game_pointer(app);
            }
            let draft = &mut state.game_resolution;
            let size = draft.last_custom.unwrap_or(match state.game_aspect {
                GameAspect::Fixed(size) => size,
                _ => [1280, 720],
            });
            draft.fields = size.map(|side| side.to_string());
            draft.error = None;
            draft.focus(0);
            state.focused_input = FocusedInput::None;
            state.ime_preedit.clear();
            state.close_menus();
            state.active_modal = ActiveModal::GameResolution;
            return true;
        }
        _ => return false,
    };
    if let GameAspect::Fixed(size) = mode
        && let Err(error) = validate(size, super::game_viewport_metrics(&app.world).texture_limit)
    {
        state.status_message = error.into();
        return true;
    }
    choose(state, app, mode);
    true
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) {
    if state.active_modal != ActiveModal::GameResolution {
        return;
    }
    match id {
        "GameSizeWidth" => state.game_resolution.focus(0),
        "GameSizeHeight" => state.game_resolution.focus(1),
        "GameSizeCancel" | "CloseModalBtn" | "ModalBackdrop" => {
            state.active_modal = ActiveModal::None
        }
        "GameSizeApply" => {
            let result = state.game_resolution.size().and_then(|size| {
                validate(size, super::game_viewport_metrics(&app.world).texture_limit)?;
                Ok(size)
            });
            match result {
                Ok(size) => {
                    choose(state, app, GameAspect::Fixed(size));
                    state.game_resolution.last_custom = Some(size);
                    state.active_modal = ActiveModal::None;
                }
                Err(error) => state.game_resolution.error = Some(error),
            }
        }
        _ => {}
    }
}

pub(crate) fn key(
    input: EditorKeyInput<'_>,
    mods: ModifiersState,
    state: &mut EditorState,
    app: &mut App,
) {
    if !input.pressed {
        return;
    }
    let ctrl = mods.control_key() || mods.super_key();
    let draft = &mut state.game_resolution;
    match input.code {
        Some(KeyCode::Escape) => command("GameSizeCancel", state, app),
        Some(KeyCode::Enter | KeyCode::NumpadEnter) if !input.repeat => {
            command("GameSizeApply", state, app)
        }
        Some(KeyCode::Tab) if !input.repeat => draft.focus(1 - draft.field),
        Some(KeyCode::KeyA) if ctrl => draft.focus(draft.field),
        Some(KeyCode::KeyV) if ctrl && !input.repeat => {
            if let Some(text) = crate::inspector_panel::script_console::paste_text() {
                draft.insert(text.trim());
            }
        }
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            if draft.edit.delete(
                &mut draft.fields[draft.field],
                input.code == Some(KeyCode::Backspace),
                Default::default(),
            ) {
                draft.error = None;
            }
        }
        Some(key @ (KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End)) => {
            let movement = match key {
                KeyCode::Home => TextMove::Home,
                KeyCode::End => TextMove::End,
                KeyCode::ArrowLeft => TextMove::Left,
                _ => TextMove::Right,
            };
            draft
                .edit
                .move_caret(&draft.fields[draft.field], movement, mods.shift_key());
        }
        _ if !ctrl && !mods.alt_key() => {
            if let Some(text) = input.text.filter(|s| !s.chars().any(char::is_control)) {
                draft.insert(text);
            }
        }
        _ => {}
    }
}

pub(crate) fn build(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    app: &App,
    width: f32,
) {
    let draft = &state.game_resolution;
    for (i, (id, label)) in [
        ("GameSizeWidth", "Width (px)"),
        ("GameSizeHeight", "Height (px)"),
    ]
    .into_iter()
    .enumerate()
    {
        let row = kit::row(tree, format!("{id}Row"), 32.0, 6.0, [12.0; 2]);
        let label_node = kit::text(
            tree,
            format!("{id}Label"),
            label,
            12.0,
            pk::TEXT,
            FontKind::Sans,
            Some(95.0),
        );
        tree.add_child(row, label_node);
        let focus = i == draft.field;
        let button = tree.spawn(
            id,
            WidgetKind::Button {
                label: String::new(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                direction: me_ui::FlexDir::Row,
                pad: Some([6.0, 0.0, 6.0, 0.0]),
                width: Some((width - 146.0).max(40.0)),
                height: Some(24.0),
                fill_color: pk::INPUT,
                border_width: 1.0,
                border_color: if focus { pk::PINK } else { pk::INPUT_BORDER },
                ..Default::default()
            },
        );
        let idle = TextEdit::default();
        let edit = if focus { &draft.edit } else { &idle };
        let display = edit.display(&draft.fields[i], Default::default(), true);
        let line = kit::editable_line(
            tree,
            id,
            label,
            &display,
            (width - 158.0).max(30.0),
            &draft.scroll[i],
            focus,
        );
        tree.get_mut(button).unwrap().accessible_label =
            Some(format!("{label}, {}", draft.fields[i]));
        tree.add_child(button, line);
        tree.add_child(row, button);
        tree.add_child(parent, row);
    }
    let limit = super::game_viewport_metrics(&app.world)
        .texture_limit
        .min(4096);
    let hint = format!("64–{limit} px per side · up to 8,294,400 pixels");
    let message = kit::text(
        tree,
        "GameSizeMessage",
        draft.error.map_or(hint.as_str(), |msg| msg),
        12.0,
        if draft.error.is_some() {
            pk::ERR
        } else {
            pk::MUTED
        },
        FontKind::Sans,
        Some(width - 24.0),
    );
    tree.add_child(parent, message);
    let row = kit::row(tree, "GameSizeButtons", 34.0, 8.0, [12.0; 2]);
    for (id, label) in [("GameSizeCancel", "Cancel"), ("GameSizeApply", "Apply")] {
        let button = kit::text_btn(
            tree,
            state,
            id,
            None,
            label,
            false,
            24.0,
            true,
            id == "GameSizeApply",
            pk::HI,
        );
        tree.add_child(row, button);
    }
    tree.add_child(parent, row);
}

#[cfg(test)]
mod tests;
