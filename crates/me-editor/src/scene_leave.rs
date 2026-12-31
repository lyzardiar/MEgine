//! All destructive editor navigation starts here. The low-level document loaders also serve
//! non-interactive startup, headless replays and already-confirmed requests.
use crate::{
    audio_mixer_actions::{self, MixerLeave},
    keyboard::EditorKeyInput,
    kit,
    state::{ActiveModal, ColorTarget, EditorState, FocusedInput, OpenMenu, WindowAction, audio},
    theme_ext::pk,
};
use me_app::App;
use me_render::SceneRenderer;
use me_ui::{FontKind, UiNodeId, UiTree};
use std::path::PathBuf;
use winit::keyboard::{KeyCode, ModifiersState};

mod animation;
use animation::Document;

#[cfg(test)]
mod tests;

pub(crate) enum Action {
    New,
    New2d,
    OpenProjectScene(PathBuf),
    EditPrefab(PathBuf, Option<me_base::AssetGuid>),
    ClosePrefab,
    Open(PathBuf),
    Sample(crate::sample_presets::SamplePreset),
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

#[derive(PartialEq, Eq)]
enum Prompt { Inspector(&'static str), Audio, InputActions, Code(usize, String), Animation(Document, String), Scene }

#[derive(Default)]
struct LeaveChoices {
    inspector_discard: bool,
    audio_discard: bool,
    input_actions_discard: bool,
    discarded_code: std::collections::BTreeSet<usize>,
    mixer_resolved: bool,
    discarded_animations: std::collections::BTreeSet<Document>,
}

pub(crate) fn blocking(state: &EditorState) -> bool {
    matches!(state.active_modal, ActiveModal::SceneLeave | ActiveModal::AudioMixerLeave)
}

fn popup_draft(state: &EditorState, app: &App) -> Option<&'static str> {
    match state.open_menu {
        OpenMenu::CameraStack2D if crate::inspector_camera_stack_2d::mask_changed(state) => Some("Camera Stack 2D layer mask"),
        OpenMenu::ParticleCollisionLayers if crate::inspector_particle_2d::collision::popup::changed(state) => Some("Particle System 2D collision mask"),
        OpenMenu::ColorPicker => match &state.color_target {
            Some(ColorTarget::ImageGradient(_)) if crate::inspector_image_fill::gradient::changed(state) => Some("Image gradient"),
            Some(ColorTarget::GraphicEffect(_)) if crate::inspector_graphic_effects::color_changed(state) => Some("Graphic effect color"),
            Some(ColorTarget::Trail(_)) if crate::inspector_panel::trail::color_changed(state, app) => Some("Trail Renderer 2D color"),
            Some(ColorTarget::LineRenderer2D) if crate::inspector_panel::line_renderer_2d::color_changed(state, app) => Some("Line Renderer 2D color"),
            Some(ColorTarget::ParticleStart) if crate::inspector_particle_2d::start_color_changed(state, app) => Some("Particle System 2D start color"),
            _ if state.raw_image.tint_draft.as_ref().is_some_and(|draft| {
                draft.changed.contains(&true)
                    && (state.inspected_entities().is_empty() || state.inspected_entities().iter().any(|&entity| {
                        app.world.get::<me_scene::UiRawImage>(entity).is_none_or(|raw| {
                            let original = raw.preview_tint();
                            (0..4).any(|i| draft.changed[i] && original[i] != draft.color[i])
                        })
                    }))
            }) => Some("Raw Image tint"),
            _ => None,
        },
        _ => None,
    }
}

fn inspector_draft(state: &EditorState, app: &App) -> Option<&'static str> {
    let mut changes = [
        state.camera_follow.polygon.as_ref().is_some_and(|draft| draft.changed(state)).then_some("Camera Follow 2D polygon bounds"),
        crate::inspector_particle_2d::curve_changed(state).then_some("Particle System 2D curve or gradient"),
        crate::inspector_particle_3d::curve_changed(state).then_some("Particle System 3D curve or gradient"),
        popup_draft(state, app),
    ].into_iter().flatten();
    let first = changes.next()?;
    Some(if changes.next().is_some() { "Multiple pending Inspector edits" } else { first })
}

// These menus own Apply/Cancel drafts. Keep their controls and text alive
// beneath every confirmation, including a later mixer or scene decision.
pub(crate) fn close_transient_menus(state: &mut EditorState) {
    let keep = match state.open_menu {
        OpenMenu::CameraStack2D => crate::inspector_camera_stack_2d::mask_changed(state),
        OpenMenu::ParticleCollisionLayers => true,
        OpenMenu::ColorPicker => state.raw_image.tint_draft.is_some() || matches!(state.color_target,
            Some(ColorTarget::GraphicEffect(_) | ColorTarget::ImageGradient(_) | ColorTarget::Trail(_)
                | ColorTarget::LineRenderer2D | ColorTarget::ParticleStart | ColorTarget::ParticleGradient)),
        _ => false,
    };
    if !keep { state.close_menus(); }
}

// Startup and non-interactive loaders do not own a modal. Reject replacement
// before touching the world unless the active leave request authorized it.
pub(crate) fn check_replacement(state: &EditorState, app: &App) -> Result<(), String> {
    if !state.scene_document.inspector_discard_confirmed && let Some(name) = inspector_draft(state, app) {
        return Err(format!("{name}: Apply or Cancel in the Inspector before changing scenes."));
    }
    Ok(())
}

pub(crate) fn finish_scene_text(state: &mut EditorState, app: &mut App) {
    if state.open_menu == OpenMenu::ColorPicker && matches!(state.color_target, Some(ColorTarget::GraphicEffect(_) | ColorTarget::ImageGradient(_) | ColorTarget::Trail(_))) {
        return;
    }
    // Curve text belongs to the Apply/Cancel popup. Blurring an invalid key
    // here would restore the previous value before the user can cancel leaving.
    if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref().is_some_and(|field| {
        field.starts_with("Particle2DField_key.") && crate::inspector_particle_2d::curve_open(state)
            || field.starts_with("Particle3DField_key.") && crate::inspector_particle_3d::curve_open(state)
    }) { return; }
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
    if blocking(state) || matches!(state.active_modal, ActiveModal::SceneOpen | ActiveModal::SceneSaveAs | ActiveModal::SceneRecovery | ActiveModal::AssetTransfer) { return; }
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

    // A modal consumes the next pointer release. Keep the position reached so
    // far and end capture so that returning to the draft does not drag a key.
    crate::inspector_image_fill::gradient::finish_drag(state);
    crate::inspector_camera_follow_2d::polygon::finish_drag(state, true);
    crate::inspector_particle_2d::finish_curve_drag(state);
    crate::inspector_particle_3d::finish_curve_drag(state);
    // Unapplied Blend Trees follow their controller across scene changes. The
    // project cache is only discarded when exiting or switching projects.
    let inspector = if choices.inspector_discard { None } else {
        let other = inspector_draft(state, app);
        if leaving_workspace && state.animator2d.blend.has_unapplied_tree() {
            Some(if other.is_some() { "Inspector and Animator Blend Trees" } else { "Animator Blend Tree" })
        } else { other }
    };

    // The importer normally prompts in the Inspector. An external preview or a settings
    // dialog can hide it, so resolve the same draft above the workspace in that case.
    let audio = !choices.audio_discard && state.audio.draft.as_ref().is_some_and(|draft| draft.dirty());
    let input_actions = leaving_workspace && !choices.input_actions_discard && state.input_actions.panel.borrow().is_dirty();
    let code = if leaving_workspace { state.code.pending(&choices.discarded_code) } else { None };
    let previous = state.active_modal;
    // Scene changes retain the project's animation documents and their history.
    // Only replacing the workspace or exiting drops the caches.
    let animation = if leaving_workspace && inspector.is_none() && !audio && !input_actions {
        Document::next(state, &choices.discarded_animations)
    } else { None };
    if inspector.is_none() && !audio && !input_actions && code.is_none() && animation.is_none() && !choices.mixer_resolved && leaving_workspace
        && audio_mixer_actions::request_leave(state, app, MixerLeave::Workspace)
    {
        state.release_game_input();
        state.flush_game_pointer(app);
        state.scene_document.pending_scene_leave = Some(Pending { action, previous, prompt: Prompt::Scene, focus: 2, error: None, choices });
        return;
    }
    // A deferred Prefab refresh can make a previously clean edit snapshot dirty at Stop.
    if animation.is_none() && state.is_playing && !state.play_restore.pre_play_dirty && state.pending_prefab_reload {
        match &action {
            Action::OpenProjectScene(_) if inspector.is_some() || audio => {}
            Action::OpenProjectScene(path) => {
                if let Err(error) = crate::scene_document::open_recent::validate_before_stop(state, path, renderer.is_some()) {
                    state.log("ERR", error);
                    return;
                }
                state.exit_play_mode(app);
            }
            _ => { state.exit_play_mode(app); }
        }
    }
    let dirty = if state.is_playing { state.play_restore.pre_play_dirty } else { state.scene_dirty };
    if inspector.is_some() || audio || input_actions || code.is_some() || animation.is_some() || dirty {
        close_transient_menus(state);
        state.release_game_input();
        state.flush_game_pointer(app);
        let prompt = if let Some(name) = inspector { Prompt::Inspector(name) } else if audio { Prompt::Audio } else if input_actions { Prompt::InputActions }
            else if let Some((index, path)) = code { Prompt::Code(index, path) }
            else if let Some(doc) = animation { Prompt::Animation(doc, doc.name(state)) } else { Prompt::Scene };
        let focus = if matches!(prompt, Prompt::Inspector(_) | Prompt::InputActions | Prompt::Code(..) | Prompt::Animation(..))
            || prompt == Prompt::Scene && state.scene_document.legacy_scene_source.is_some() { 2 } else { 0 };
        state.scene_document.pending_scene_leave = Some(Pending { action, previous, prompt, focus, error: None, choices });
        state.active_modal = ActiveModal::SceneLeave;
    } else {
        proceed(action, choices, state, app, renderer);
    }
}

fn proceed(action: Action, choices: LeaveChoices, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    // Only a completed replacement clears drafts. A failed load or a later
    // cancellation must never consume a discard choice or authorize a retry.
    let replacing = !matches!(action, Action::Project(_) | Action::Exit);
    state.audio.scene_replacement_confirmed = choices.audio_discard && replacing;
    state.scene_document.inspector_discard_confirmed = choices.inspector_discard && replacing;
    match action {
        Action::New => state.reset_default_scene_with_renderer(app, renderer),
        Action::New2d => state.new_2d_scene(app),
        Action::OpenProjectScene(path) => crate::scene_document::open_recent::load(state, app, renderer, &path),
        Action::EditPrefab(path, guid) => {
            if let Err(error) = crate::scene_document::prefab::open(state, app, &path, guid, renderer) { state.log("ERR", error); }
        }
        Action::ClosePrefab => {
            if let Err(error) = crate::scene_document::prefab::close(state, app, renderer) { state.log("ERR", error); }
        }
        Action::Open(path) => state.load_mscene_path_into_viewport(&path, app, renderer),
        Action::Sample(preset) => match preset.resolve_in_project(&state.project_root) {
            Ok(path) => state.load_mscene_path_into_viewport(&path, app, renderer),
            Err(error) => state.log("ERR", error.to_string()),
        },
        Action::PhysicsSample => crate::physics_2d::open_sample(state, app),
        Action::Startup(path) => crate::build_scenes::play_startup(state, app, &path, renderer),
        Action::Project(root) => crate::external_project_ui::schedule_native(state, root),
        Action::Exit => {
            crate::scene_recovery::clear(state);
            state.window_action = Some(WindowAction::CloseConfirmed);
        }
    }
    state.scene_document.inspector_discard_confirmed = false;
    state.audio.scene_replacement_confirmed = false;
}

const CHOICES: [&str; 3] = ["SceneLeaveSave", "SceneLeaveDiscard", "SceneLeaveCancel"];
pub(super) const MIXER_CHOICES: [&str; 3] = ["MixerLeaveSave", "MixerLeaveDiscard", "MixerLeaveCancel"];

pub(crate) fn mixer_focus(state: &EditorState) -> Option<usize> {
    state.scene_document.pending_scene_leave.as_ref().map(|pending| pending.focus)
}

pub(crate) fn resume_after_mixer(state: &mut EditorState, app: &mut App, accepted: bool) {
    let Some(mut pending) = state.scene_document.pending_scene_leave.take() else { return; };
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
    let Some(mut pending) = state.scene_document.pending_scene_leave.take() else { return; };
    let save = match id {
        "SceneLeaveCancel" | "CloseModalBtn" | "ModalBackdrop" => {
            state.active_modal = pending.previous;
            return;
        }
        "SceneLeaveSave" => true,
        "SceneLeaveDiscard" => false,
        _ => { state.scene_document.pending_scene_leave = Some(pending); return; }
    };
    if matches!(pending.prompt, Prompt::Inspector(_)) {
        // Save and Ctrl+S cannot publish a staged Inspector edit.
        if save { state.scene_document.pending_scene_leave = Some(pending); return; }
        pending.choices.inspector_discard = true;
        state.active_modal = pending.previous;
        request_with_choices(pending.action, pending.choices, state, app, renderer);
        return;
    }
    if pending.prompt == Prompt::Audio {
        if !save {
            pending.choices.audio_discard = true;
        } else if !audio::importer::resolve_dirty(state, app, true) {
            pending.error = Some("Audio import failed. Review the import settings and try again.".into());
            state.scene_document.pending_scene_leave = Some(pending);
            return;
        }
        state.audio.deferred = None;
        state.active_modal = pending.previous;
        request_with_choices(pending.action, pending.choices, state, app, renderer);
        return;
    }
    if let Prompt::Code(index, _) = pending.prompt {
        if save {
            if let Err(error) = state.code.save(index, &state.project_root, &state.assets_root) {
                pending.error = Some(error);
                state.scene_document.pending_scene_leave = Some(pending);
                return;
            }
        } else {
            pending.choices.discarded_code.insert(index);
        }
        state.active_modal = pending.previous;
        request_with_choices(pending.action, pending.choices, state, app, renderer);
        return;
    }
    if pending.prompt == Prompt::InputActions {
        if save {
            if let Err(error) = state.input_actions.panel.get_mut().save_authoring_draft() {
                pending.error = Some(error);
                state.scene_document.pending_scene_leave = Some(pending);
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
    if let Prompt::Animation(doc, _) = pending.prompt {
        if save {
            if state.is_playing { state.exit_play_mode(app); }
            if let Err(error) = doc.save(state) {
                state.log("ERR", &error);
                pending.error = Some(error);
                state.scene_document.pending_scene_leave = Some(pending);
                return;
            }
        } else {
            pending.choices.discarded_animations.insert(doc);
        }
        state.active_modal = pending.previous;
        request_with_choices(pending.action, pending.choices, state, app, renderer);
        return;
    }
    if save {
        // Saving a Play world would serialize runtime-only edits. Stop restores the edit
        // document, selection and transaction log. Cancel, above, leaves Play untouched.
        if state.is_playing { state.exit_play_mode(app); }
        let saved = match &pending.action {
            Action::OpenProjectScene(path) => state.try_save_scene_before_open(app, path),
            _ => state.try_save_current_scene(app),
        };
        if !saved {
            pending.error = Some(state.scene_document.scene_save_conflict.map_or("Scene was not saved. Check the Console and try again.",
                |message| if message.contains("Reload Scene") { "Scene changed on disk. Cancel to Save As or Reload Scene." } else { message }).into());
            state.scene_document.pending_scene_leave = Some(pending);
            return;
        }
    }
    state.active_modal = pending.previous;
    proceed(pending.action, pending.choices, state, app, renderer);
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    if !input.pressed || input.repeat { return; }
    if state.active_modal == ActiveModal::AudioMixerLeave {
        if input.code == Some(KeyCode::Escape) {
            crate::audio_mixer_input::leave_command(MIXER_CHOICES[2], state, app);
        } else if let Some(pending) = &mut state.scene_document.pending_scene_leave {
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
    let Some(pending) = &mut state.scene_document.pending_scene_leave else { return; };
    let id = match input.code {
        Some(KeyCode::Escape) => CHOICES[2],
        Some(KeyCode::KeyS) if mods.control_key() || mods.super_key() => CHOICES[0],
        Some(KeyCode::Tab | KeyCode::ArrowLeft | KeyCode::ArrowRight) => {
            let back = input.code == Some(KeyCode::ArrowLeft) || input.code == Some(KeyCode::Tab) && mods.shift_key();
            if matches!(pending.prompt, Prompt::Inspector(_)) {
                pending.focus = if pending.focus == 2 { 1 } else { 2 };
                return;
            }
            pending.focus = (pending.focus + if back { 2 } else { 1 }) % CHOICES.len();
            return;
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) if mods.is_empty() => CHOICES[pending.focus],
        _ => return,
    };
    command(id, state, app, renderer);
}

pub(crate) fn title(state: &EditorState) -> &'static str {
    match state.scene_document.pending_scene_leave.as_ref().map(|pending| &pending.prompt) {
        Some(Prompt::Inspector(_)) => "Unapplied Inspector Changes",
        Some(Prompt::Animation(Document::Clip(_), _)) => "Unsaved Timeline Clip",
        Some(Prompt::Animation(Document::Controller(_), _)) => "Unsaved Animator Controller",
        Some(Prompt::Audio) => "Unsaved Audio Import Settings",
        Some(Prompt::InputActions) => "Unsaved Input Actions",
        Some(Prompt::Code(..)) => "Unsaved Code",
        _ if state.scene_document.prefab_document.is_some() => "Unsaved Prefab Changes",
        _ => "Unsaved Scene Changes",
    }
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let Some(pending) = &state.scene_document.pending_scene_leave else { return; };
    let destination = match &pending.action {
        Action::New => "creating a new scene".into(),
        Action::New2d => "creating a new 2D scene".into(),
        Action::EditPrefab(path, _) => format!("editing Prefab {}", path.file_name().unwrap_or_default().to_string_lossy()),
        Action::ClosePrefab => "returning to the scene".into(),
        Action::OpenProjectScene(path) | Action::Open(path) => format!("opening {}", path.file_name().unwrap_or_default().to_string_lossy()),
        Action::Sample(preset) => format!("opening {}", preset.menu_scene_name()),
        Action::PhysicsSample => "opening the Physics 2D sample".into(),
        Action::Startup(_) => "playing the startup scene".into(),
        Action::Project(root) => format!("opening project {}", root.display()),
        Action::Exit => "closing the editor".into(),
    };
    let (name, prompt, labels) = match pending.prompt {
        Prompt::Inspector(name) => (name.into(), format!("Discard changes before {destination}?"), ["", "Discard", "Keep Editing"]),
        Prompt::Code(_, ref name) | Prompt::Animation(_, ref name) => (name.clone(), format!("Save this asset before {destination}?"), ["Save", "Discard", "Cancel"]),
        Prompt::Audio => {
            let name = state.audio.draft.as_ref().map(|draft| draft.path.display().to_string()).unwrap_or_default();
            (name, format!("Apply settings before {destination}?"), ["Apply", "Discard", "Cancel"])
        }
        Prompt::InputActions => ("InputActions.ron".into(), format!("Save changes before {destination}?"), ["Save", "Discard", "Cancel"]),
        Prompt::Scene => {
            let save = if state.scene_document.legacy_scene_source.is_some() && state.active_scene_path.is_none() { "Save Native Copy" } else { "Save" };
            (state.active_scene_name.clone(), format!("Save changes before {destination}?"), [save, "Don't Save", "Cancel"])
        }
    };
    let mut line = |id: &str, value: &str, color| {
        let row = kit::row(tree, format!("{id}Row"), 29.0, 0.0, [14.0, 14.0]);
        let text = kit::text(tree, id, value, 12.5, color, FontKind::Sans, Some(width - 28.0));
        tree.add_child(row, text);
        tree.add_child(parent, row);
    };
    line("SceneLeaveName", &name, pk::HI);
    line("SceneLeaveMessage", &prompt, pk::TEXT);
    if matches!(pending.prompt, Prompt::Inspector(_)) {
        if let Some(summary) = crate::inspector_anim2d::pending_tree_summary(state)
            && matches!(pending.action, Action::Project(_) | Action::Exit)
        {
            line("SceneLeaveDraft", &summary, pk::TEXT);
            line("SceneLeaveReview", "Keep Editing to resume. Discard drops all drafts.", pk::TEXT);
        } else {
            line("SceneLeaveDraft", "Scene saves exclude drafts. Apply or cancel in the Inspector.", pk::TEXT);
        }
    }
    if state.is_playing && matches!(pending.prompt, Prompt::Animation(..)) {
        line("SceneLeavePlay", "Save stops Play and writes the authored asset.", pk::TEXT);
    }
    if state.is_playing && pending.prompt == Prompt::Scene { line("SceneLeavePlay", "Save stops Play and writes the edit scene.", pk::TEXT); }
    if pending.prompt == Prompt::Scene && state.scene_document.legacy_scene_source.is_some() {
        for (index, notice) in crate::scene_document::save_as::LEGACY_NOTICE.into_iter().enumerate() {
            line(&format!("SceneLeaveLegacy{index}"), notice, pk::HI);
        }
    }
    if let Some(error) = &pending.error { line("SceneLeaveError", error, pk::ERR); }
    let row = kit::row(tree, "SceneLeaveChoices", 42.0, 8.0, [14.0, 14.0]);
    for (index, (id, label)) in CHOICES.into_iter().zip(labels).enumerate() {
        if label.is_empty() { continue; }
        let focus = pending.focus == index;
        let button = kit::text_btn(tree, state, id, None, label, false, 28.0, true, focus, pk::HI);
        if focus && let Some(node) = tree.get_mut(button) { node.style.border_color = pk::PINK; }
        tree.add_child(row, button);
    }
    tree.add_child(parent, row);
}
