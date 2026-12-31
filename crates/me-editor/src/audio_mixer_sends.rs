//! Parallel send/return bus routing controls for the Audio Mixer panel.

use crate::{audio_mixer_actions::{MixerEditor, group_id}, audio_mixer_panel::{button, parameter_slider, row}, state::{EditorState, audio::importer_ui as ui}, theme_ext::pk};
use me_app::App;
use me_audio::AudioEngine;
use me_project::audio_mixer::{AudioMixerAsset, MAX_MIXER_SENDS_PER_GROUP, MixerGroupDef, MixerGroupId, MixerSendDef, validate_mixer_graph};
use me_ui::{UiNodeId, UiTree};

pub(crate) const PREFIX: &str = "MixerSend";
pub(crate) const ADD: &str = "MixerSendAdd";
pub(crate) const MENU: &str = "send_target";
pub(crate) const TARGET_PREFIX: &str = "MixerSendTarget_";
const MODE_PREFIX: &str = "MixerSendMode_";
const REMOVE_PREFIX: &str = "MixerSendRemove_";
const SLIDER_PREFIX: &str = "MixerSendSlider_";

struct Drag {
    group: MixerGroupId,
    target: MixerGroupId,
    original: AudioMixerAsset,
}

#[derive(Default)]
pub(crate) struct Input {
    drag: Option<Drag>,
}

pub(crate) fn is_slider(name: &str) -> bool { name.starts_with(SLIDER_PREFIX) }

/// Why `source` cannot send to `target`, or `None` when the send is valid.
pub(crate) fn target_reason(asset: &AudioMixerAsset, source: MixerGroupId, target: MixerGroupId) -> Option<&'static str> {
    if source == MixerGroupId::MASTER { return Some("Master"); }
    if target == MixerGroupId::MASTER { return Some("Master"); }
    if target == source { return Some("Self"); }
    let Some(group) = asset.groups.iter().find(|group| group.id == source) else { return Some("Missing"); };
    if group.sends.len() >= MAX_MIXER_SENDS_PER_GROUP { return Some("Limit"); }
    if group.sends.iter().any(|send| send.target == target) { return Some("Exists"); }
    let mut trial = asset.clone();
    trial.groups.iter_mut().find(|group| group.id == source)?.sends.push(MixerSendDef::new(target));
    validate_mixer_graph(&trial).err().map(|error| if error.code == "MixerSendCycle" { "Cycle" } else { "Invalid" })
}

pub(crate) fn summary(group: &MixerGroupDef) -> String {
    if group.sends.is_empty() {
        "Sends (0/8)".into()
    } else {
        format!("Sends ({}/{MAX_MIXER_SENDS_PER_GROUP})", group.sends.len())
    }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32, group: &MixerGroupDef) {
    if group.id == MixerGroupId::MASTER { return; }
    let mix = &state.mixer;
    let editable = mix.writable() && !state.is_playing;
    let live_sends = if state.is_playing {
        app.world.get_non_send::<AudioEngine>().and_then(|audio| audio.mixer_group_sends(group.id))
    } else {
        None
    };
    let sends = live_sends.unwrap_or(&group.sends);

    let header = row(tree, parent, "MixerSendHeader", 4.0);
    let can_add = editable && sends.len() < MAX_MIXER_SENDS_PER_GROUP;
    let add_w = 64.0_f32.min(width * 0.35);
    ui::wrapped_text(tree, header, "MixerSendTitle", &summary(group), (width - add_w - 4.0).max(1.0), pk::TEXT);
    button(tree, state, header, ADD, if sends.len() >= MAX_MIXER_SENDS_PER_GROUP { "Full" } else { "+ Send" }, add_w, pk::PINK, can_add);

    if mix.menu.as_deref() == Some(MENU) && editable {
        for candidate in &mix.asset.groups {
            if candidate.id == MixerGroupId::MASTER || candidate.id == group.id { continue; }
            let reason = target_reason(&mix.asset, group.id, candidate.id);
            let label = match reason {
                Some(reason) => format!("→ {} ({reason})", candidate.name),
                None => format!("→ {}", candidate.name),
            };
            let item = button(tree, state, parent, &format!("{TARGET_PREFIX}{}", candidate.id.0), &label, width, pk::TEXT, reason.is_none());
            ui::wrap_button_label(tree, item, &label, width, if reason.is_none() { pk::TEXT } else { pk::DIM });
        }
    }

    for send in sends {
        let target_name = mix.group(send.target).map_or("Missing", |item| item.name.as_str());
        let head = row(tree, parent, &format!("MixerSendRow_{}", send.target.0), 4.0);
        let mode_w = 42.0_f32.min(width * 0.22);
        let rem_w = 24.0;
        let label_w = (width - mode_w - rem_w - 8.0).max(1.0);
        ui::wrapped_text(tree, head, &format!("MixerSendLabel_{}", send.target.0), &format!("→ {target_name}"), label_w, pk::INFO);
        let mode_label = if send.pre_fader { "Pre" } else { "Post" };
        button(tree, state, head, &format!("{MODE_PREFIX}{}", send.target.0), mode_label, mode_w, if send.pre_fader { pk::WARN } else { pk::TEXT }, editable);
        button(tree, state, head, &format!("{REMOVE_PREFIX}{}", send.target.0), "×", rem_w, pk::ERR, editable);

        let level_row = row(tree, parent, &format!("MixerSendLevelRow_{}", send.target.0), 4.0);
        let readout_w = 46.0_f32.min(width * 0.28);
        let slider_w = (width - readout_w - 4.0).max(24.0);
        let fraction = (send.level / MixerSendDef::LEVEL.1).clamp(0.0, 1.0);
        parameter_slider(tree, level_row, &format!("{SLIDER_PREFIX}{}", send.target.0), slider_w, 20.0, fraction, editable);
        ui::text(tree, level_row, &format!("MixerSendLevel_{}", send.target.0), &format!("{:.2}", send.level), pk::MUTED, true);
    }
}

pub(crate) fn add_send(mix: &mut MixerEditor, source: MixerGroupId, target: MixerGroupId) -> Result<bool, String> {
    if let Some(reason) = target_reason(&mix.asset, source, target) { return Err(format!("Cannot add send ({reason})")); }
    mix.edit(|asset| {
        if let Some(group) = asset.groups.iter_mut().find(|group| group.id == source) {
            group.sends.push(MixerSendDef::new(target));
        }
    })
}

pub(crate) fn remove_send(mix: &mut MixerEditor, source: MixerGroupId, target: MixerGroupId) -> Result<bool, String> {
    mix.edit(|asset| {
        if let Some(group) = asset.groups.iter_mut().find(|group| group.id == source) {
            group.sends.retain(|send| send.target != target);
        }
    })
}

pub(crate) fn toggle_pre_fader(mix: &mut MixerEditor, source: MixerGroupId, target: MixerGroupId) -> Result<bool, String> {
    mix.edit(|asset| {
        if let Some(send) = asset.groups.iter_mut().find(|group| group.id == source).and_then(|group| group.sends.iter_mut().find(|send| send.target == target)) {
            send.pre_fader = !send.pre_fader;
        }
    })
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with(PREFIX) { return false; }
    if state.is_playing || !state.mixer.writable() { return true; }
    let mix = &mut state.mixer;
    let source = mix.group;
    let result = if name == ADD {
        mix.menu = (mix.menu.as_deref() != Some(MENU)).then(|| MENU.into());
        mix.focus = Some(ADD.into());
        return true;
    } else if let Some(target) = name.strip_prefix(TARGET_PREFIX).and_then(group_id) {
        mix.menu = None;
        mix.focus = Some(ADD.into());
        add_send(mix, source, target)
    } else if let Some(target) = name.strip_prefix(REMOVE_PREFIX).and_then(group_id) {
        mix.focus = Some(ADD.into());
        remove_send(mix, source, target)
    } else if let Some(target) = name.strip_prefix(MODE_PREFIX).and_then(group_id) {
        mix.focus = Some(name.into());
        toggle_pre_fader(mix, source, target)
    } else {
        return true;
    };
    mix.notice = result.and_then(|changed| if changed { mix.sync(app) } else { Ok(()) }).err();
    true
}

pub(crate) fn start_drag(name: &str, state: &mut EditorState, _app: &App) -> bool {
    let Some(target) = name.strip_prefix(SLIDER_PREFIX).and_then(group_id) else { return false; };
    if state.is_playing || !state.mixer.writable() { return true; }
    let source = state.mixer.group;
    if state.mixer.group(source).is_none_or(|group| !group.sends.iter().any(|send| send.target == target)) { return false; }
    state.focus_panel = crate::state::FocusPanel::AudioMixer;
    state.mixer.clear_insert_drafts();
    state.mixer.focus = Some(name.into());
    state.mixer.send_input.drag = Some(Drag { group: source, target, original: state.mixer.asset.clone() });
    true
}

pub(crate) fn set_slider(name: &str, fraction: f32, state: &mut EditorState, app: &mut App) -> bool {
    let Some(target) = name.strip_prefix(SLIDER_PREFIX).and_then(group_id) else { return false; };
    if state.is_playing || !state.mixer.writable() { return true; }
    let level = (fraction.clamp(0.0, 1.0) * MixerSendDef::LEVEL.1).clamp(MixerSendDef::LEVEL.0, MixerSendDef::LEVEL.1);
    let source = state.mixer.group;
    if let Some(send) = state.mixer.asset.groups.iter_mut().find(|group| group.id == source).and_then(|group| group.sends.iter_mut().find(|send| send.target == target)) {
        send.level = level;
    }
    if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
        let _ = audio.set_mixer_group_send_level(source, target, level);
    }
    true
}

pub(crate) fn finish_drag(mix: &mut MixerEditor, app: &mut App, cancel: bool) -> bool {
    let Some(drag) = mix.send_input.drag.take() else { return false; };
    if cancel {
        let restored = drag.original.groups.iter().find(|group| group.id == drag.group)
            .and_then(|group| group.sends.iter().find(|send| send.target == drag.target))
            .map(|send| send.level);
        mix.asset = drag.original;
        if let Some(level) = restored && let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
            let _ = audio.set_mixer_group_send_level(drag.group, drag.target, level);
        }
    } else {
        mix.record(drag.original);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_with_return_bus() -> (MixerEditor, MixerGroupId) {
        let root = std::env::temp_dir().join(format!("me-editor-sends-test-{}", std::process::id()));
        let mut mix = MixerEditor::load(&root);
        mix.add_group(MixerGroupId::MASTER).unwrap();
        let ret = mix.group;
        mix.group = MixerGroupId::SFX;
        (mix, ret)
    }

    #[test]
    fn send_candidates_filter_master_self_duplicates_and_cycles() {
        let (mut mix, ret) = editor_with_return_bus();
        assert_eq!(target_reason(&mix.asset, MixerGroupId::MASTER, ret), Some("Master"));
        assert_eq!(target_reason(&mix.asset, MixerGroupId::SFX, MixerGroupId::MASTER), Some("Master"));
        assert_eq!(target_reason(&mix.asset, MixerGroupId::SFX, MixerGroupId::SFX), Some("Self"));
        assert_eq!(target_reason(&mix.asset, MixerGroupId::SFX, ret), None);

        assert!(add_send(&mut mix, MixerGroupId::SFX, ret).unwrap());
        assert_eq!(target_reason(&mix.asset, MixerGroupId::SFX, ret), Some("Exists"));
        // Reverse edge ret -> SFX would create a feedback cycle.
        assert_eq!(target_reason(&mix.asset, ret, MixerGroupId::SFX), Some("Cycle"));
    }

    #[test]
    fn send_add_toggle_mode_remove_and_delete_target_cleanup() {
        let (mut mix, ret) = editor_with_return_bus();
        assert!(add_send(&mut mix, MixerGroupId::SFX, ret).unwrap());
        assert_eq!(summary(mix.group(MixerGroupId::SFX).unwrap()), "Sends (1/8)");
        assert!(!mix.group(MixerGroupId::SFX).unwrap().sends[0].pre_fader);

        assert!(toggle_pre_fader(&mut mix, MixerGroupId::SFX, ret).unwrap());
        assert!(mix.group(MixerGroupId::SFX).unwrap().sends[0].pre_fader);

        // Deleting the return bus removes dangling sends pointing to it.
        assert!(mix.delete_group(ret).unwrap());
        assert!(mix.group(MixerGroupId::SFX).unwrap().sends.is_empty());

        // Undo restores both the group and the send targeting it.
        assert!(mix.history(false));
        assert_eq!(mix.group(MixerGroupId::SFX).unwrap().sends.len(), 1);
        assert!(remove_send(&mut mix, MixerGroupId::SFX, ret).unwrap());
        assert!(mix.group(MixerGroupId::SFX).unwrap().sends.is_empty());
    }
}
