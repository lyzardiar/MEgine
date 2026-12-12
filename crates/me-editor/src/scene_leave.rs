//! All destructive editor navigation starts here. The low-level document loaders also serve
//! non-interactive startup, headless replays and already-confirmed requests.
use crate::{
    audio_mixer_actions::{self, MixerLeave},
    keyboard::EditorKeyInput,
    kit,
    state::{ActiveModal, EditorState, FocusedInput, WindowAction, audio},
    theme_ext::pk,
};
use me_app::App;
use me_render::SceneRenderer;
use me_ui::{FontKind, UiNodeId, UiTree};
use std::path::PathBuf;
use winit::keyboard::{KeyCode, ModifiersState};

#[cfg(test)]
mod tests;

pub(crate) enum Action {
    New,
    New2d,
    OpenProjectScene(PathBuf),
    Open(PathBuf),
    PhysicsSample,
    Startup(PathBuf),
    Project(PathBuf),
    Exit,
}

pub(crate) struct Pending {
    action: Action,
    previous: ActiveModal,
    prompt: Prompt,
    focus: usize,
    error: Option<String>,
    choices: LeaveChoices,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Prompt { Audio, InputActions, Scene }

#[derive(Default)]
struct LeaveChoices {
    audio_discard: bool,
    input_actions_discard: bool,
    mixer_resolved: bool,
}

pub(crate) fn blocking(state: &EditorState) -> bool {
    matches!(state.active_modal, ActiveModal::SceneLeave | ActiveModal::AudioMixerLeave)
}

pub(crate) fn finish_scene_text(state: &mut EditorState, app: &mut App) {
    if !state.is_playing && matches!(state.focused_input,
        FocusedInput::HierarchyRename | FocusedInput::InspectorName | FocusedInput::InspectorNumber
        | FocusedInput::InspectorCanvas | FocusedInput::InspectorScript)
    {
        crate::keyboard::finish_text_focus(state, app);
    }
}

pub(crate) fn sample(path: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    request(Action::Open(state.project_root.join(path)), state, app, renderer);
}

pub(crate) fn request(action: Action, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    request_with_choices(action, LeaveChoices::default(), state, app, renderer);
}

pub(crate) fn open_discarding_audio(path: PathBuf, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    request_with_choices(Action::Open(path), LeaveChoices { audio_discard: true, ..Default::default() }, state, app, renderer);
}

fn request_with_choices(action: Action, choices: LeaveChoices, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    // Repeated OS close requests must never replace the decision currently on screen.
    if blocking(state) || matches!(state.active_modal, ActiveModal::SceneOpen | ActiveModal::SceneSaveAs) { return; }
    let leaving_workspace = matches!(action, Action::Project(_) | Action::Exit);
    if leaving_workspace {
        state.input_actions.suspend_capture();
        if crate::player_build::wait_before_leave(state) { return; }
    }
    // An OS close may arrive while the Project delete confirmation owns the mouse.
    crate::asset_db::trash::cancel(state);
    // The confirmation can take the mouse release away from an active divider drag.
    state.project_split.cancel();
    crate::inspector_panel::prefab::apply::finish_write(state, app);
    finish_scene_text(state, app);

    // The importer normally prompts in the Inspector. An external preview or a settings
    // dialog can hide it, so resolve the same draft above the workspace in that case.
    let audio = !choices.audio_discard && state.audio.draft.as_ref().is_some_and(|draft| draft.dirty());
    let input_actions = leaving_workspace && !choices.input_actions_discard && state.input_actions.panel.borrow().is_dirty();
    let previous = state.active_modal;
    if !audio && !input_actions && !choices.mixer_resolved && leaving_workspace
        && audio_mixer_actions::request_leave(state, app, MixerLeave::Workspace)
    {
        state.release_game_input();
        state.flush_game_pointer(app);
        state.pending_scene_leave = Some(Pending { action, previous, prompt: Prompt::Scene, focus: 2, error: None, choices });
        return;
    }
    // A deferred Prefab refresh can make a previously clean edit snapshot dirty at Stop.
    if state.is_playing && !state.pre_play_dirty && state.pending_prefab_reload {
        state.exit_play_mode(app);
    }
    let dirty = if state.is_playing { state.pre_play_dirty } else { state.scene_dirty };
    if audio || input_actions || dirty {
        state.close_menus();
        state.release_game_input();
        state.flush_game_pointer(app);
        let prompt = if audio { Prompt::Audio } else if input_actions { Prompt::InputActions } else { Prompt::Scene };
        let focus = if prompt == Prompt::InputActions { 2 } else { 0 };
        state.pending_scene_leave = Some(Pending { action, previous, prompt, focus, error: None, choices });
        state.active_modal = ActiveModal::SceneLeave;
    } else {
        proceed(action, choices.audio_discard, state, app, renderer);
    }
}

fn proceed(action: Action, audio_discard: bool, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    // The low-level loaders ordinarily guard dirty audio edits as well. An
    // explicit Discard authorizes this attempt without clearing the draft.
    state.audio.scene_replacement_confirmed = audio_discard && !matches!(action, Action::Project(_) | Action::Exit);
    match action {
        Action::New => state.reset_default_scene(app),
        Action::New2d => state.new_2d_scene(app),
        Action::OpenProjectScene(path) => crate::scene_document::open_recent::load(state, app, renderer, &path),
        Action::Open(path) => state.load_mscene_path_into_viewport(&path, app, renderer),
        Action::PhysicsSample => crate::physics_2d::open_sample(state, app),
        Action::Startup(path) => crate::build_scenes::play_startup(state, app, &path),
        Action::Project(root) => crate::external_project_ui::schedule_native(state, root),
        Action::Exit => state.window_action = Some(WindowAction::CloseConfirmed),
    }
    state.audio.scene_replacement_confirmed = false;
}

const CHOICES: [&str; 3] = ["SceneLeaveSave", "SceneLeaveDiscard", "SceneLeaveCancel"];
pub(super) const MIXER_CHOICES: [&str; 3] = ["MixerLeaveSave", "MixerLeaveDiscard", "MixerLeaveCancel"];

pub(crate) fn mixer_focus(state: &EditorState) -> Option<usize> {
    state.pending_scene_leave.as_ref().map(|pending| pending.focus)
}

pub(crate) fn resume_after_mixer(state: &mut EditorState, app: &mut App, accepted: bool) {
    let Some(mut pending) = state.pending_scene_leave.take() else { return; };
    state.active_modal = pending.previous;
    if accepted {
        pending.choices.mixer_resolved = true;
        request_with_choices(pending.action, pending.choices, state, app, None);
    }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    if state.active_modal == ActiveModal::AudioMixerLeave {
        crate::audio_mixer_input::leave_command(id, state, app);
        return;
    }
    if state.active_modal != ActiveModal::SceneLeave { return; }
    let Some(mut pending) = state.pending_scene_leave.take() else { return; };
    let save = match id {
        "SceneLeaveCancel" | "CloseModalBtn" | "ModalBackdrop" => {
            state.active_modal = pending.previous;
            return;
        }
        "SceneLeaveSave" => true,
        "SceneLeaveDiscard" => false,
        _ => { state.pending_scene_leave = Some(pending); return; }
    };
    if pending.prompt == Prompt::Audio {
        if !save {
            pending.choices.audio_discard = true;
        } else if !audio::importer::resolve_dirty(state, app, true) {
            pending.error = Some("Audio import failed. Review the import settings and try again.".into());
            state.pending_scene_leave = Some(pending);
            return;
        }
        state.audio.deferred = None;
        state.active_modal = pending.previous;
        request_with_choices(pending.action, pending.choices, state, app, renderer);
        return;
    }
    if pending.prompt == Prompt::InputActions {
        if save {
            if let Err(error) = state.input_actions.panel.get_mut().save_authoring_draft() {
                pending.error = Some(error);
                state.pending_scene_leave = Some(pending);
                return;
            }
        } else {
            // Navigation may still be cancelled by a later prompt or fail to open the target.
            pending.choices.input_actions_discard = true;
        }
        state.active_modal = pending.previous;
        request_with_choices(pending.action, pending.choices, state, app, renderer);
        return;
    }
    if save {
        // Saving a Play world would serialize runtime-only edits. Stop restores the edit
        // document, selection and transaction log. Cancel, above, leaves Play untouched.
        if state.is_playing { state.exit_play_mode(app); }
        if !state.try_save_current_scene(app) {
            pending.error = Some(state.scene_save_conflict.map_or("Scene was not saved. Check the Console and try again.",
                |message| if message.contains("Reload Scene") { "Scene changed on disk. Cancel to Save As or Reload Scene." } else { message }).into());
            state.pending_scene_leave = Some(pending);
            return;
        }
    }
    state.active_modal = pending.previous;
    proceed(pending.action, pending.choices.audio_discard, state, app, renderer);
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    if !input.pressed || input.repeat { return; }
    if state.active_modal == ActiveModal::AudioMixerLeave {
        if input.code == Some(KeyCode::Escape) {
            crate::audio_mixer_input::leave_command(MIXER_CHOICES[2], state, app);
        } else if let Some(pending) = &mut state.pending_scene_leave {
            let writable = state.mixer.writable();
            match input.code {
                Some(KeyCode::Tab | KeyCode::ArrowLeft | KeyCode::ArrowRight) => {
                    let back = input.code == Some(KeyCode::ArrowLeft) || input.code == Some(KeyCode::Tab) && mods.shift_key();
                    let step = if back { 2 } else { 1 };
                    pending.focus = (pending.focus + step) % MIXER_CHOICES.len();
                    if pending.focus == 0 && !writable { pending.focus = step; }
                }
                Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) if mods.is_empty() => {
                    let selected = MIXER_CHOICES[pending.focus];
                    crate::audio_mixer_input::leave_command(selected, state, app);
                }
                Some(KeyCode::KeyS) if mods.control_key() || mods.super_key() => {
                    crate::audio_mixer_input::leave_command(MIXER_CHOICES[0], state, app);
                }
                _ => {}
            }
        }
        return;
    }
    let Some(pending) = &mut state.pending_scene_leave else { return; };
    let id = match input.code {
        Some(KeyCode::Escape) => CHOICES[2],
        Some(KeyCode::KeyS) if mods.control_key() || mods.super_key() => CHOICES[0],
        Some(KeyCode::Tab | KeyCode::ArrowLeft | KeyCode::ArrowRight) => {
            let back = input.code == Some(KeyCode::ArrowLeft) || input.code == Some(KeyCode::Tab) && mods.shift_key();
            pending.focus = (pending.focus + if back { 2 } else { 1 }) % CHOICES.len();
            return;
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) if mods.is_empty() => CHOICES[pending.focus],
        _ => return,
    };
    command(id, state, app, renderer);
}

pub(crate) fn title(state: &EditorState) -> &'static str {
    match state.pending_scene_leave.as_ref().map(|pending| pending.prompt) {
        Some(Prompt::Audio) => "Unsaved Audio Import Settings",
        Some(Prompt::InputActions) => "Unsaved Input Actions",
        _ => "Unsaved Scene Changes",
    }
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let Some(pending) = &state.pending_scene_leave else { return; };
    let destination = match &pending.action {
        Action::New => "creating a new scene".into(),
        Action::New2d => "creating a new 2D scene".into(),
        Action::OpenProjectScene(path) | Action::Open(path) => format!("opening {}", path.file_name().unwrap_or_default().to_string_lossy()),
        Action::PhysicsSample => "opening the Physics 2D sample".into(),
        Action::Startup(_) => "playing the startup scene".into(),
        Action::Project(root) => format!("opening project {}", root.display()),
        Action::Exit => "closing the editor".into(),
    };
    let (name, prompt, labels) = match pending.prompt {
        Prompt::Audio => {
            let name = state.audio.draft.as_ref().map(|draft| draft.path.display().to_string()).unwrap_or_default();
            (name, format!("Apply settings before {destination}?"), ["Apply", "Discard", "Cancel"])
        }
        Prompt::InputActions => ("InputActions.ron".into(), format!("Save changes before {destination}?"), ["Save", "Discard", "Cancel"]),
        Prompt::Scene => (state.active_scene_name.clone(), format!("Save changes before {destination}?"), ["Save", "Don't Save", "Cancel"]),
    };
    let mut line = |id, value: &str, color| {
        let row = kit::row(tree, format!("{id}Row"), 29.0, 0.0, [14.0, 14.0]);
        let text = kit::text(tree, id, value, 12.5, color, FontKind::Sans, Some(width - 28.0));
        tree.add_child(row, text);
        tree.add_child(parent, row);
    };
    line("SceneLeaveName", &name, pk::HI);
    line("SceneLeaveMessage", &prompt, pk::TEXT);
    if state.is_playing && pending.prompt == Prompt::Scene { line("SceneLeavePlay", "Save stops Play and writes the edit scene.", pk::TEXT); }
    if let Some(error) = &pending.error { line("SceneLeaveError", error, pk::ERR); }
    let row = kit::row(tree, "SceneLeaveChoices", 42.0, 8.0, [14.0, 14.0]);
    for (index, (id, label)) in CHOICES.into_iter().zip(labels).enumerate() {
        let focus = pending.focus == index;
        let button = kit::text_btn(tree, state, id, None, label, false, 28.0, true, focus, pk::HI);
        if focus && let Some(node) = tree.get_mut(button) { node.style.border_color = pk::PINK; }
        tree.add_child(row, button);
    }
    tree.add_child(parent, row);
}
