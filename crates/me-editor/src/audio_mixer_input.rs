//! Pointer and keyboard entry points for mixer authoring.

use crate::{audio_mixer_actions::{self as actions, DraftTarget, builtin, group_id, snapshot_id}, audio_mixer_panel::{CURVES, DURATIONS}, keyboard::EditorKeyInput, state::{ActiveModal, EditorState, FocusPanel, SettingsCategory}};
use me_app::App;
use me_audio::{AudioClipRef, AudioEngine, MixerCurve, MixerGroupRef, VoiceParams};
use me_project::audio_mixer::{MixerGroupId, SceneLoadMixerPolicy};
use winit::keyboard::KeyCode;
use crate::{audio_mixer_compressor as compressor, audio_mixer_echo as echo, audio_mixer_low_pass as low_pass, audio_mixer_processing as processing, audio_mixer_reverb as reverb};

pub(crate) fn leave_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.active_modal != ActiveModal::AudioMixerLeave { return false; }
    match name {
        "MixerLeaveSave" if state.mixer.draft.is_some() => {
            state.mixer.notice = Some("Cancel leaving, then apply or cancel the current mixer field edit.".into());
            return true;
        }
        "MixerLeaveSave" => if let Err(error) = state.mixer.save(&state.project_root) {
            state.mixer.notice = Some(error);
            return true;
        },
        "MixerLeaveDiscard" | "MixerLeaveCancel" | "CloseModalBtn" | "ModalBackdrop" => {},
        _ => return false,
    }
    let accepted = matches!(name, "MixerLeaveSave" | "MixerLeaveDiscard");
    match state.mixer.leave.take() {
        Some(actions::MixerLeave::Workspace) => crate::scene_leave::resume_after_mixer(state, app, accepted),
        Some(action @ (actions::MixerLeave::Tab(..) | actions::MixerLeave::Floating(_))) if accepted => {
            state.active_modal = ActiveModal::None;
            let closed = match action {
                   actions::MixerLeave::Tab(path, index) => state.dock.get_tab(&path, index).is_some_and(|tab| tab.id == actions::PANEL)
                       && state.dock.close_tab(&path, index).is_some(),
                   actions::MixerLeave::Floating(wid) => crate::sprite_draft_leave::closes_tab(&format!("FloatClose_{wid}"), state, actions::PANEL)
                       && crate::control_actions::close_floating(state, wid),
                   _ => false,
               };
               if closed {
                state.mixer.stop_audition(app);
                if name == "MixerLeaveDiscard" {
                    state.mixer = actions::MixerEditor::load(&state.project_root);
                    if !state.is_playing { state.mixer.notice = state.mixer.sync(app).err(); }
                }
            }
        }
        _ => state.active_modal = ActiveModal::None,
    }
    true
}

pub(crate) fn reveal_focus(tree: &me_ui::UiTree, state: &mut EditorState) -> bool {
    if !std::mem::take(&mut state.mixer.reveal_focus) { return false; }
    let (focus, viewport, scroll) = match state.focus_panel {
        FocusPanel::AudioMixer => (&state.mixer.focus, "AudioMixerPane", &mut state.mixer_scroll),
        FocusPanel::Inspector => (&state.audio.keyboard, "InspectorBody", &mut state.insp_scroll),
        _ => return false,
    };
    let Some(focus) = focus.as_deref() else { return false; };
    let region = echo::focus_region(focus);
    let Some(rect) = crate::controls_ctx::find_named_rect(tree, region.as_deref().unwrap_or(focus)) else { return false; };
    let Some(view) = crate::controls_ctx::find_named_rect(tree, viewport) else { return false; };
    let offset = rect.y - view.y;
    let delta = if offset < 0.0 || rect.height > view.height { offset } else { (offset + rect.height - view.height).max(0.0) };
    let delta = if state.mixer.compressor_input.invalid()
        && let Some(error) = crate::controls_ctx::find_named_rect(tree, &format!("{focus}Error"))
        && error.y + error.height - rect.y <= view.height && offset >= 0.0 {
        delta.max(error.y + error.height - view.y - view.height)
    } else { delta };
    let next = (*scroll + delta).max(0.0);
    if (*scroll - next).abs() < 0.01 { return false; }
    *scroll = next;
    true
}

pub(super) fn pointer_target(tree: &me_ui::UiTree, state: &mut EditorState, [x, y]: [f32; 2]) -> String {
    let target = crate::controls_ctx::hover_name(tree, x, y);
    if state.mixer.focus.as_deref() != Some(target.as_str()) { state.mixer.clear_insert_drafts(); }
    target
}

pub(super) fn mode_changed(state: &mut EditorState, playing: bool) {
    let mix = &mut state.mixer;
    mix.reload_confirm = false;
    mix.snapshot_preview = None;
    if mix.menu.as_deref() == Some(processing::SOURCE_MENU) || mix.menu.as_deref() == Some(crate::audio_mixer_panel::sends::MENU) { mix.menu = None; }
    mix.clear_insert_drafts();
    if mix.focus.as_deref().is_some_and(|id| id.starts_with("MixerReverb")
        || id.starts_with(crate::audio_mixer_panel::sends::PREFIX) && (!mix.writable() || playing)
        || id.starts_with(processing::PREFIX) && (!mix.writable() || playing)
        || id.starts_with("MixerCompressor") && (!mix.writable() || playing && matches!(id, compressor::ADD | compressor::REMOVE))
        || id.starts_with("MixerLowPass") && (!mix.writable() || playing && matches!(id, low_pass::ADD | low_pass::REMOVE))
        || id.starts_with("MixerEcho") && (!mix.writable() || playing && matches!(id, echo::ADD | echo::REMOVE))) {
        mix.focus_group();
    }
}

pub(crate) fn snapshot_preview_active(state: &EditorState, app: &App) -> bool {
    let Some(preview) = state.mixer.snapshot_preview.filter(|_| !state.is_playing) else { return false; };
    app.world.get_non_send::<AudioEngine>().is_some_and(|audio| {
        audio.active_mixer_snapshot().0 == preview
            && (preview != state.mixer.selected_snapshot().id || audio.is_snapshot_transitioning())
    })
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if crate::inspector_audio_routing::command(name, state, app) { return true; }
    match name {
        "Win_AudioMixer" | "OpenMixerPanelBtn" => { echo::finish_drag(&mut state.mixer, app, state.is_playing, true); state.mixer.clear_insert_drafts(); actions::open(state); return true; }
        "SettingsCat_AudioMixer" => { echo::finish_drag(&mut state.mixer, app, state.is_playing, true); state.mixer.clear_insert_drafts(); state.settings_category = SettingsCategory::AudioMixer; state.focus_panel = FocusPanel::AudioMixer; return true; }
        "MixerCancelSnapshotPreview" => {
            if snapshot_preview_active(state, app) {
                state.focus_panel = FocusPanel::AudioMixer;
                let mix = &mut state.mixer;
                mix.notice = mix.sync(app).err();
                if mix.notice.is_none() {
                    mix.snapshot_preview = None;
                    if matches!(mix.menu.as_deref(), Some("snapshots" | "snapshot_tools")) { mix.menu = None; }
                    mix.focus_control("MixerSnapshotPick");
                }
            }
            return true;
        }
        _ => {}
    }
    if !is_control(name) { return false; }
    if name == "MixerAuditionStopBtn" && !state.mixer.audition_active(app) { return true; }
    if !matches!(name, "MixerReload" | "MixerConfirmReload" | "MixerCancelReload") { state.mixer.reload_confirm = false; }
    echo::finish_drag(&mut state.mixer, app, state.is_playing, true);
    state.focus_panel = FocusPanel::AudioMixer;
    let author_action = matches!(name, "MixerUndo" | "MixerRedo" | "Btn_SaveAudioMixer" | "Btn_CreateAudioMixer");
    if state.is_playing && author_action { return true; }
    if state.mixer.compressor_input.dragging() { compressor::finish_drag(&mut state.mixer, app, state.is_playing, true); }
    if state.mixer.focus.as_deref() == Some(name) && (state.mixer.compressor_input.editing() || state.mixer.processing_draft.is_some()) { return true; }
    state.mixer.clear_insert_drafts();
    if compressor::command(name, state, app) || echo::command(name, state, app) || low_pass::command(name, state, app) || reverb::command(name, state, app) || processing::command(name, state, app) || crate::audio_mixer_panel::sends::command(name, state, app) { return true; }
    low_pass::finish_drag(&mut state.mixer, app, false);
    if state.mixer.writable() || !author_action { state.mixer.focus = Some(name.into()); }
    let result = apply(name, state, app);
    state.mixer.notice = result.err();
    true
}

fn is_control(name: &str) -> bool {
    name.starts_with("Mixer") || name.starts_with("Btn_Mixer") || name.starts_with("Btn_SnapClearOverride_") || matches!(name, "Btn_CreateAudioMixer" | "Btn_SaveAudioMixer")
}

fn apply(name: &str, state: &mut EditorState, app: &mut App) -> Result<(), String> {
    let playing = state.is_playing;
    let mix = &mut state.mixer;
    if let Some(id) = name.strip_prefix("Btn_MixerPreviewSnap_").and_then(snapshot_id) {
        if let Some(snapshot) = mix.asset.snapshots.iter().find(|snap| snap.id == id) {
            if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
                if !playing { audio.apply_mixer_asset(mix.asset.clone()).map_err(|error| error.to_string())?; }
                let curve = [MixerCurve::LinearAmplitude, MixerCurve::SmoothStep, MixerCurve::EqualPower][mix.curve];
                let key = if playing { snapshot.name.clone() } else { id.0.to_string() };
                audio.transition_to_snapshot(&key, DURATIONS[mix.duration], curve).map_err(|error| error.to_string())?;
                if !playing { mix.snapshot_preview = Some(id); }
            }
            if mix.menu.as_deref() == Some("snapshots") {
                mix.menu = None;
                mix.focus = Some("MixerSnapshotPick".into());
                mix.reveal_focus = true;
            }
        }
        return Ok(());
    }
    if let Some(id) = name.strip_prefix("MixerSelectSnap_").and_then(snapshot_id) {
        if mix.asset.snapshots.iter().any(|snap| snap.id == id) {
            mix.selected = id;
            let from_picker = mix.menu.as_deref() == Some("snapshots");
            mix.menu = if from_picker && !playing { Some("snapshot_tools".into()) } else { None };
            if from_picker {
                mix.focus = Some("MixerSnapshotPick".into());
                mix.reveal_focus = true;
            }
            if !playing {
                mix.sync(app)?;
                mix.snapshot_preview = None;
            }
        }
        return Ok(());
    }
    if let Some(id) = name.strip_prefix("MixerSelectGroup_").or_else(|| name.strip_prefix("MixerStripSelect_")).and_then(group_id) {
        if mix.group(id).is_some() { mix.group = id; mix.menu = None; }
        return Ok(());
    }
    if let Some(id) = name.strip_prefix("MixerMute_").and_then(group_id) {
        if let Some(group) = mix.group(id) {
            let muted = if playing { app.world.get_non_send::<AudioEngine>().and_then(|audio| audio.mixer_group_muted(id)).unwrap_or(group.muted) } else { mix.values(group).1 };
            mix.set_value(id, None, Some(!muted), app, playing);
        }
        return Ok(());
    }
    if let Some(id) = name.strip_prefix("MixerSolo_").and_then(group_id) {
        if id != MixerGroupId::MASTER && let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
            let solo = !audio.mixer_group_solo(id).unwrap_or(false);
            audio.set_mixer_group_solo(id, solo).map_err(|error| error.to_string())?;
            if !playing { if solo { mix.solo.insert(id); } else { mix.solo.remove(&id); } }
        }
        return Ok(());
    }
    match name {
        "MixerSnapshotPick" => { toggle_menu(&mut mix.menu, "snapshots"); return Ok(()); }
        "MixerSnapshotTools" => { toggle_menu(&mut mix.menu, "snapshot_tools"); return Ok(()); }
        "MixerCancelMenu" => { mix.menu = None; return Ok(()); }
        "MixerDuration" => { mix.duration = (mix.duration + 1) % DURATIONS.len(); return Ok(()); }
        "MixerCurve" => { mix.curve = (mix.curve + 1) % CURVES.len(); return Ok(()); }
        "Btn_MixerClearAllSolo" => {
            if !playing { mix.solo.clear(); }
            if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
                for group in &mix.asset.groups { let _ = audio.set_mixer_group_solo(group.id, false); }
            }
            return Ok(());
        }
        "MixerAuditionClipPick" => { mix.audition = 1 - mix.audition; return Ok(()); }
        "MixerAuditionPlayBtn" if !playing => {
            crate::state::audio::lifecycle(app, crate::state::audio::Lifecycle::StopPreview);
            state.audio.preview_owner = None;
            state.audio.preview_cursor = 0;
            mix.audition_voice = None;
            let mut audio = app.world.get_non_send_mut::<AudioEngine>().ok_or("Audio Engine unavailable")?;
            let clip = AudioClipRef::BuiltIn(["chime", "beep"][mix.audition].into());
            let group = MixerGroupRef { id: mix.group, name_hint: mix.group(mix.group).map_or_else(String::new, |group| group.name.clone()) };
            let voice = audio.play_group_preview(&clip, VoiceParams { looping: true, ..Default::default() }, group)
                .map_err(|error| error.to_string())?;
            mix.audition_voice = Some(voice);
            return Ok(());
        }
        "MixerAuditionStopBtn" => {
            mix.stop_audition(app);
            mix.focus_control("MixerAuditionPlayBtn");
            return Ok(());
        }
        _ => {}
    }
    if let Some(id) = name.strip_prefix("MixerGainEdit_").and_then(group_id) {
        if (playing || mix.writable()) && let Some(group) = mix.group(id) {
            let volume = if playing { app.world.get_non_send::<AudioEngine>().and_then(|audio| audio.mixer_group_volume(id)).unwrap_or(group.volume) } else { mix.values(group).0 };
            mix.draft = Some((DraftTarget::Gain(id), format!("{volume:.2}")));
        }
        return Ok(());
    }
    if name == "MixerCommitDraft" {
        let Some((target, draft)) = mix.draft.clone() else { return Ok(()); };
        if let DraftTarget::Gain(id) = target {
            if !playing && !mix.writable() { return Ok(()); }
            let volume = draft.parse::<f32>().ok().filter(|value| value.is_finite() && (0.0..=2.0).contains(value)).ok_or("Gain must be between 0 and 2")?;
            mix.set_value(id, Some(volume), None, app, playing);
            mix.draft = None;
            return Ok(());
        }
        if !playing && mix.writable() {
            let changed = mix.rename(target, &draft)?;
            mix.draft = None;
            if changed { mix.sync(app)?; }
        }
        return Ok(());
    }
    if playing { return Ok(()); }
    match name {
        "MixerCancelReload" => {
            mix.reload_confirm = false;
            mix.focus_control("MixerReload");
            return Ok(());
        }
        "MixerReload" if mix.dirty() || mix.draft.is_some() => {
            mix.reload_confirm = true;
            mix.menu = None;
            mix.focus_control("MixerCancelReload");
            return Ok(());
        }
        "MixerConfirmReload" if !mix.reload_confirm => return Ok(()),
        "MixerReload" | "MixerConfirmReload" | "MixerRecover" => {
            let group = mix.group;
            let layout = mix.focus_order.borrow().clone();
            if name == "MixerRecover" { mix.recover(&state.project_root)?; }
            else {
                mix.reload_confirm = false;
                mix.focus_control("MixerReload");
                mix.reload(&state.project_root)?;
            }
            if mix.group(group).is_some() { mix.group = group; }
            mix.focus_order.replace(layout);
            mix.focus_group();
            return mix.sync(app);
        }
        "Btn_CreateAudioMixer" | "Btn_SaveAudioMixer" => { return mix.save(&state.project_root); }
        _ => {}
    }
    if !mix.writable() { return Ok(()); }
    let changed = match name {
        "MixerUndo" | "MixerRedo" => mix.history(name == "MixerRedo"),
        "Btn_MixerAddGroup" => mix.add_group(mix.group)?,
        "Btn_MixerAddSnapshot" | "Btn_MixerDuplicateSnapshot" => mix.add_snapshot()?,
        "MixerDeleteSnapshot" => mix.delete_snapshot()?,
        "MixerStartup" => { let id = mix.selected; mix.edit(|asset| asset.default_snapshot = id)? }
        "Btn_MixerScenePolicy" => mix.edit(|asset| asset.scene_load_policy = match asset.scene_load_policy {
            SceneLoadMixerPolicy::ResetToStartupSnapshot => SceneLoadMixerPolicy::KeepCurrentSnapshot,
            SceneLoadMixerPolicy::KeepCurrentSnapshot => SceneLoadMixerPolicy::ResetToStartupSnapshot,
        })?,
        "MixerRenameSnapshot" if mix.selected != me_project::audio_mixer::MixerSnapshotId::DEFAULT => {
            mix.draft = Some((DraftTarget::SnapshotName(mix.selected), mix.selected_snapshot().name.clone()));
            return Ok(());
        }
        "MixerConfirmDelete" => { mix.menu = None; mix.delete_group(mix.group)? }
        _ => {
            if let Some(id) = name.strip_prefix("Btn_MixerAddChild_").and_then(group_id) { mix.add_group(id)? }
            else if let Some(id) = name.strip_prefix("MixerParent_").and_then(group_id) {
                if mix.menu.as_deref() != Some("route") || mix.group == MixerGroupId::MASTER || mix.parent_reason(mix.group, id).is_some() { return Ok(()); }
                mix.menu = None;
                mix.focus = Some(format!("Btn_MixerRouteOut_{}", mix.group.0));
                mix.reveal_focus = true;
                mix.reparent(mix.group, id)?
            }
            else if let Some(id) = name.strip_prefix("Btn_SnapClearOverride_").and_then(group_id) { mix.clear_override(id)? }
            else {
                if let Some(id) = name.strip_prefix("Btn_MixerRouteOut_").and_then(group_id).filter(|id| *id != MixerGroupId::MASTER && mix.group(*id).is_some()) {
                    let closing = mix.group == id && mix.menu.as_deref() == Some("route");
                    mix.group = id;
                    mix.menu = (!closing).then(|| "route".into());
                } else if let Some(id) = name.strip_prefix("Btn_MixerDeleteGroup_").and_then(group_id).filter(|id| !builtin(*id)) {
                    mix.group = id; mix.menu = Some("delete".into());
                } else if let Some(id) = name.strip_prefix("MixerRename_").and_then(group_id).filter(|id| !builtin(*id))
                    && let Some(group) = mix.group(id) {
                    let name = group.name.clone();
                    mix.group = id; mix.draft = Some((DraftTarget::GroupName(id), name));
                }
                return Ok(());
            }
        }
    };
    if changed { mix.sync(app)?; }
    if matches!(name, "MixerUndo" | "MixerRedo") { mix.focus_group(); }
    Ok(())
}

fn toggle_menu(menu: &mut Option<String>, value: &str) {
    *menu = (menu.as_deref() != Some(value)).then(|| value.into());
}

pub(crate) fn start_fader(name: &str, state: &mut EditorState, app: &App) -> bool {
    let Some(id) = name.strip_prefix("MixerFader_").and_then(group_id) else { return false; };
    state.focus_panel = FocusPanel::AudioMixer;
    state.mixer.clear_insert_drafts();
    state.mixer.focus = Some(name.into());
    state.mixer.begin_drag(id, app, state.is_playing);
    true
}

pub(crate) fn set_fader(name: &str, fraction: f32, state: &mut EditorState, app: &mut App) -> bool {
    let Some(id) = name.strip_prefix("MixerFader_").and_then(group_id) else { return false; };
    state.mixer.set_value(id, Some(fraction.clamp(0.0, 1.0) * 2.0), None, app, state.is_playing);
    true
}

pub(crate) fn slider_fraction(name: &str, rect: me_ui::UiRect, [x, y]: [f32; 2]) -> f32 {
    if name.starts_with("MixerFader_") && rect.height > 30.0 { ((rect.y + rect.height - y) / rect.height).clamp(0.0, 1.0) }
    else { ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0) }
}

pub(super) fn is_mixer_slider(name: &str) -> bool { name == low_pass::SLIDER || reverb::is_slider(name) || echo::is_slider(name) || compressor::is_slider(name) || crate::audio_mixer_panel::sends::is_slider(name) || name.starts_with("MixerFader_") }

pub(super) fn set_slider(name: &str, fraction: f32, state: &mut EditorState, app: &mut App) -> bool {
    compressor::set_slider(name, fraction, state, app) || low_pass::set_slider(name, fraction, state, app) || reverb::set_slider(name, fraction, state, app) || echo::set_slider(name, fraction, state, app) || crate::audio_mixer_panel::sends::set_slider(name, fraction, state, app) || set_fader(name, fraction, state, app)
}

impl crate::controls::EditorInputController {
    pub(crate) fn begin_mixer_fader(&mut self, name: &str, rect: me_ui::UiRect, state: &mut EditorState, app: &mut App) -> bool {
        if !low_pass::start_drag(name, state, app) && !reverb::start_drag(name, state, app) && !compressor::start_drag(name, state, app) && !echo::start_drag(name, state, app) && !crate::audio_mixer_panel::sends::start_drag(name, state, app) && !start_fader(name, state, app) { return false; }
        let fraction = slider_fraction(name, rect, self.cursor_px);
        set_slider(name, fraction, state, app);
        self.active_drag = Some(crate::controls::ActiveDrag::Slider { id: name.into(), rect, thumb: None });
        true
    }
}

pub(crate) fn key(input: EditorKeyInput<'_>, ctrl: bool, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    key_with_clipboard(input, ctrl, shift, state, app, crate::inspector_panel::script_console::paste_text)
}

pub(super) fn key_with_clipboard(input: EditorKeyInput<'_>, ctrl: bool, shift: bool, state: &mut EditorState, app: &mut App, clipboard: impl FnOnce() -> Option<String>) -> bool {
    if !input.pressed { return false; }
    if state.active_modal == ActiveModal::AudioMixerLeave {
        return input.code == Some(KeyCode::Escape) && leave_command("MixerLeaveCancel", state, app);
    }
    if crate::inspector_audio_routing::key(input, ctrl, shift, state, app) { return true; }
    if state.focus_panel != FocusPanel::AudioMixer
        && !(state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::AudioMixer) { return false; }
    if state.mixer.reload_confirm {
        match input.code {
            Some(KeyCode::Escape) => { command("MixerCancelReload", state, app); }
            Some(KeyCode::Tab | KeyCode::ArrowRight | KeyCode::ArrowLeft) => {
                let target = if state.mixer.focus.as_deref() == Some("MixerCancelReload") { "MixerConfirmReload" } else { "MixerCancelReload" };
                state.mixer.focus_control(target);
            }
            Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) if !input.repeat => {
                let target = if state.mixer.focus.as_deref() == Some("MixerConfirmReload") { "MixerConfirmReload" } else { "MixerCancelReload" };
                command(target, state, app);
            }
            _ => {}
        }
        return true;
    }
    if ctrl {
        if input.code == Some(KeyCode::KeyV) && state.mixer.focus.as_deref().is_some_and(compressor::is_number) {
            if !input.repeat && state.mixer.writable() {
                let text = clipboard().unwrap_or_else(|| state.clipboard_text.clone());
                compressor::paste(&text, state, app);
            }
            return true;
        }
        if (state.mixer.compressor_input.editing() || state.mixer.processing_draft.is_some()) && matches!(input.code, Some(KeyCode::KeyZ | KeyCode::KeyY)) { return true; }
        let name = match input.code {
            Some(KeyCode::KeyZ) => if shift { "MixerRedo" } else { "MixerUndo" }, Some(KeyCode::KeyY) => "MixerRedo", Some(KeyCode::KeyS) => "Btn_SaveAudioMixer",
            _ => return false,
        };
        if !input.repeat { command(name, state, app); }
        return true;
    }
    if input.code == Some(KeyCode::Escape) && compressor::finish_drag(&mut state.mixer, app, state.is_playing, true) { return true; }
    if compressor::key(&input, state, app) || echo::key(&input, state, app) || low_pass::key(&input, state, app) || reverb::key(&input, state, app) || processing::key(&input, state, app) { return true; }
    if let Some((_, draft)) = &mut state.mixer.draft {
        match input.code {
            Some(KeyCode::Escape) => state.mixer.draft = None,
            Some(KeyCode::Enter) => { command("MixerCommitDraft", state, app); }
            Some(KeyCode::Backspace) => { draft.pop(); }
            _ => if let Some(text) = input.text { draft.extend(text.chars().filter(|c| !c.is_control())); },
        }
        return true;
    }
    match input.code {
        Some(KeyCode::Escape) if state.mixer.menu.is_some() => {
            state.mixer.focus = match state.mixer.menu.take().as_deref() {
                Some("route") => Some(format!("Btn_MixerRouteOut_{}", state.mixer.group.0)),
                Some("snapshots" | "snapshot_tools") => Some("MixerSnapshotPick".into()),
                Some(processing::SOURCE_MENU) => Some(processing::SOURCE.into()),
                Some(crate::audio_mixer_panel::sends::MENU) => Some(crate::audio_mixer_panel::sends::ADD.into()),
                _ => state.mixer.focus.take(),
            };
            state.mixer.reveal_focus = true;
            true
        }
        Some(KeyCode::Escape) if state.audio.deferred.is_none() && snapshot_preview_active(state, app) => {
            if !input.repeat { command("MixerCancelSnapshotPreview", state, app); }
            true
        }
        Some(KeyCode::Tab | KeyCode::ArrowDown | KeyCode::ArrowUp) => {
            let order = state.mixer.focus_order.borrow();
            let stops: Vec<_> = order.iter().filter(|id| match state.mixer.menu.as_deref() {
                Some("route") => id.starts_with("MixerParent_"),
                Some(processing::SOURCE_MENU) => id.starts_with(processing::SOURCE_ITEM) || id.as_str() == processing::SOURCE,
                Some(crate::audio_mixer_panel::sends::MENU) => id.starts_with(crate::audio_mixer_panel::sends::TARGET_PREFIX) || id.as_str() == crate::audio_mixer_panel::sends::ADD,
                Some("snapshots") => id.starts_with("MixerSelectSnap_") || id.starts_with("Btn_MixerPreviewSnap_")
                    || matches!(id.as_str(), "Btn_MixerAddSnapshot" | "MixerSnapshotTools"),
                _ => true,
            }).collect();
            if stops.is_empty() { return true; }
            let backwards = shift || input.code == Some(KeyCode::ArrowUp);
            let position = stops.iter().position(|id| Some(*id) == state.mixer.focus.as_ref());
            let next = position.map_or(if backwards { stops.len() - 1 } else { 0 }, |index| (index + if backwards { stops.len() - 1 } else { 1 }) % stops.len());
            state.mixer.focus = Some(stops[next].clone());
            state.mixer.reveal_focus = true;
            true
        }
        Some(KeyCode::ArrowLeft | KeyCode::ArrowRight) => {
            let Some(id) = state.mixer.focus.as_deref().and_then(|name| name.strip_prefix("MixerFader_")).and_then(group_id) else { return false; };
            let Some(group) = state.mixer.group(id) else { return false; };
            let volume = if state.is_playing { app.world.get_non_send::<AudioEngine>().and_then(|audio| audio.mixer_group_volume(id)).unwrap_or(group.volume) } else { state.mixer.values(group).0 };
            let delta = if input.code == Some(KeyCode::ArrowLeft) { -0.01 } else { 0.01 };
            state.mixer.set_value(id, Some((volume + delta).clamp(0.0, 2.0)), None, app, state.is_playing);
            true
        }
        Some(KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter) if !shift => {
            if let Some(name) = state.mixer.focus.clone() { command(&name, state, app); }
            true
        }
        Some(KeyCode::Delete) => {
            let id = state.mixer.group;
            command(&format!("Btn_MixerDeleteGroup_{}", id.0), state, app)
        }
        _ => false,
    }
}
