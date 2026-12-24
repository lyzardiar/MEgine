//! AudioSource, AudioListener and shared bus readouts in the Inspector.

use super::{actions, host, importer, importer_ui as ui, Bus, Clip, Owner, Playback, Source};
use crate::{insp_widgets::{component_header, component_header_checkable, disable_checkbox}, kit, state::{EditorState, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

#[path = "inspector_audio_spatial.rs"]
mod spatial;

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let source = actions::source(app, entity);
    let listener = app.world.get::<me_audio::AudioListener>(entity);
    if source.is_none() && listener.is_none() { return; }
    if let Some(source) = &source {
        state.audio.focus_order.borrow_mut().push("Fold_Audio".into());
        let open = !state.fold_audio;
        component_header(tree, state, parent, "Fold_Audio", Some((ic::MUSIC, pk::IC_AUDIO)), "Audio Source", open, Some(("CompMenu_AudioSrc", ic::MORE_VERTICAL)));
        if open { build_source(tree, app, state, parent, entity, source, width); }
    }
    if let Some(listener) = listener {
        let id = "AudioLstEnabledToggle";
        let open = !state.audio.fold_listener;
        state.audio.focus_order.borrow_mut().push("Fold_AudioLst".into());
        let check = component_header_checkable(tree, state, parent, "Fold_AudioLst", id, listener.enabled,
            Some((ic::BELL, pk::IC_AUDIO)), "Audio Listener", open, "CompMenu_AudioLst");
        if state.is_playing || state.is_paused || state.locked_entities.contains(&entity.to_bits()) { disable_checkbox(tree, check); }
        else {
            state.audio.focus_order.borrow_mut().push(id.into());
            if state.audio.keyboard.as_deref() == Some(id) {
                let style = &mut tree.get_mut(check).unwrap().style;
                style.border_width = 1.0;
                style.border_color = pk::PINK;
            }
        }
        if open { spatial::build_listener(tree, app, state, parent, entity, width); }
    }
    component_header(tree, state, parent, "Fold_AudioMixer", Some((ic::ACTIVITY, pk::IC_AUDIO)), "Audio Mixer", state.audio.mixer_open, None);
    state.audio.focus_order.borrow_mut().push("Fold_AudioMixer".into());
    if state.audio.mixer_open {
        let body = ui::column(tree, "AudioMixerSummary", width, 8.0);
        tree.add_child(parent, body);
        ui::text(tree, body, "AudioMixerSummary::Counts", &format!("{} Groups · {} Snapshots", state.mixer.asset.groups.len(), state.mixer.asset.snapshots.len()), pk::IC_AUDIO, false);
        if source.is_none() || state.fold_audio { ui::button(tree, state, body, "OpenMixerPanelBtn", None, "Open Mixer ↗", width - 16.0, pk::TEXT, true, false); }
        ui::text(tree, body, "AudioMixerSessionLabel", "Session Controls", pk::MUTED, false);
        build_mixer(tree, app, state, parent, width);
    }
}

fn build_source(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, source: &Source, width: f32) {
    let body = ui::column(tree, "InspAudioBody", width, 8.0);
    tree.add_child(parent, body);
    let w = width - 16.0;
    let narrow = width < 260.0;
    let editable = actions::editable_source(state) == Some(entity);
    if !editable {
        ui::wrapped_text(tree, body, "AudioSourceReadOnly", if state.locked_entities.contains(&entity.to_bits()) { "Locked in Hierarchy" } else { "Paused · Resume to edit" }, w, pk::MUTED);
    }
    let clip = actions::clip_view(app, state, &source.clip);
    let has_clip = source.clip != Clip::None;
    let clip_row = kit::row(tree, "AudioClipRow", 24.0, 4.0, [0.0; 2]);
    if narrow { ui::text(tree, clip_row, "AudioClipLabel", "Audio Clip", pk::TEXT, false); }
    let caption_width = crate::inspector_style::label_width(width) + 10.0;
    let picker_width = if narrow { w } else { w - caption_width - 60.0 };
    if !narrow {
        let label = kit::text(tree, "AudioClipLabel", "Audio Clip", 11.0, pk::TEXT, FontKind::Sans, Some(caption_width));
        tree.add_child(clip_row, label);
        clip_picker(tree, state, clip_row, &clip, picker_width);
    }
    ui::button(tree, state, clip_row, "AudioClipPingBtn", Some(ic::LOCATE_FIXED), "", 24.0, pk::TEXT, matches!(source.clip, Clip::Asset { .. }), false);
    ui::button(tree, state, clip_row, "AudioClipClearBtn", Some(ic::X), "", 24.0, pk::TEXT, has_clip && editable, false);
    tree.add_child(body, clip_row);
    if narrow { clip_picker(tree, state, body, &clip, picker_width); }
    if clip.error.is_some() && let Clip::Asset { guid, path } = &source.clip {
        ui::notice(tree, body, "AudioSourceDiagBanner", &format!("{} GUID: {guid} · Last Path: {path}", clip.error.as_deref().unwrap_or_default()), w, pk::ERR, ic::CIRCLE_X);
        ui::button(tree, state, body, "AudioRebindClipBtn", Some(ic::LOCATE_FIXED), "Rebind Clip…", 112.0, pk::TEXT, editable, false);
    }

    crate::inspector_audio_routing::build(tree, app, state, body, entity, w);
    toggle(tree, state, body, "AudioPlayOnAwakeToggle", "Play On Awake", source.awake);
    toggle(tree, state, body, "AudioLoopToggle", "Loop", source.looping);
    if source.looping { toggle(tree, state, body, "AudioLoopRegionCustomToggle", "Custom Loop Region", source.region.is_some()); }
    if let (true, Some([start, end])) = (source.looping, source.region) {
        let invalid = start >= end || clip.frames > 0 && start >= end.min(clip.frames);
        number_pair(tree, state, body, [("AudioEdit_LoopStart", "Loop Start (f)", start.to_string()), ("AudioEdit_LoopEnd", "Loop End (f)", end.to_string())], w, invalid);
        if invalid { ui::notice(tree, body, "AudioLoopRegionWarning", "Loop Start ≥ End. Runtime uses the full clip.", w, pk::WARN, ic::TRIANGLE_ALERT); }
    }
    let tier = match source.priority { 0 => "Highest", 1..=64 => "High", 65..=191 => "Standard", _ => "Low" };
    let gain = if source.volume > 0.0 { format!("{:+.1} dB", 20.0 * source.volume.log10()) } else { "−∞ dB".into() };
    scalar(tree, state, body, ("Slider_AudioPriority", "AudioEdit_Priority"), &format!("Priority · {tier}"), source.priority.to_string(), f32::from(source.priority) / 255.0, w);
    scalar(tree, state, body, ("Slider_AudioVol", "AudioEdit_Volume"), &format!("Volume · {gain}"), format!("{:.2}", source.volume), source.volume * 0.5, w);
    scalar(tree, state, body, ("Slider_AudioPitch", "AudioEdit_Pitch"), "Pitch", format!("{:.2}", source.pitch), super::pitch_fraction(source.pitch), w);
    toggle(tree, state, body, "AudioSpatialToggle", "3D Spatial", source.spatial);
    spatial::build_source(tree, app, state, body, entity, source, w);
    build_transport(tree, app, state, body, entity, &clip, w, narrow);
}

fn toggle(tree: &mut UiTree, state: &EditorState, body: UiNodeId, id: &str, label: &str, checked: bool) {
    let row = kit::row(tree, format!("{id}Row"), 24.0, 4.0, [0.0; 2]);
    let w = crate::insp_widgets::inspector_available_width(tree, body);
    let width = (crate::inspector_style::label_width(w) + 10.0).max(kit::measure(label, 11.0, FontKind::Sans) + 2.0);
    let editable = actions::editable_source(state).is_some();
    let caption = kit::text(tree, format!("{id}::label"), label, 11.0, if editable { pk::TEXT } else { pk::MUTED }, FontKind::Sans, Some(width));
    let check = crate::insp_widgets::checkbox_box(tree, id, checked);
    if !editable { tree.get_mut(check).unwrap().kind = me_ui::WidgetKind::Panel; }
    else if state.audio.keyboard.as_deref() == Some(id) {
        let style = &mut tree.get_mut(check).unwrap().style;
        style.border_width = 1.0;
        style.border_color = pk::PINK;
    }
    if editable { state.audio.focus_order.borrow_mut().push(id.into()); }
    tree.add_child(row, caption);
    tree.add_child(row, check);
    tree.add_child(body, row);
}

fn clip_picker(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, clip: &actions::ClipView, w: f32) {
    if actions::editable_source(state).is_none() {
        ui::button(tree, state, parent, "AudioClipPickBtn", Some(ic::MUSIC), &clip.name, w, pk::MUTED, false, false);
        return;
    }
    let tint = state.audio.drop_feedback.as_ref().filter(|(id, _)| id == "AudioClipPickBtn").map(|(_, valid)| if *valid { pk::OK } else { pk::ERR });
    let error = clip.error.is_some();
    ui::picker(tree, state, parent, "AudioClipPickBtn", Some((if error { ic::CIRCLE_X } else { ic::MUSIC }, if error { pk::ERR } else { pk::IC_AUDIO })), &clip.name, w, state.open_menu == OpenMenu::AudioClipPick, tint.or(error.then_some(pk::ERR)));
}

fn build_transport(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, clip: &actions::ClipView, w: f32, narrow: bool) {
    let owner = if state.is_playing { Owner::Runtime(entity) } else { Owner::Source(entity) };
    let voice = importer::voice(state, app, &owner);
    let ready = clip.frames > 0 && clip.error.is_none();
    let frame_count = if voice.frames == 0 { clip.frames } else { voice.frames };
    let rate = if voice.sample_rate == 0 { clip.sample_rate } else { voice.sample_rate };
    let row = kit::row(tree, "AudioSourceTransport", 24.0, 4.0, [0.0; 2]);
    let seek = if state.is_playing {
        ui::title(tree, parent, "AudioRuntimeTitle", "Live Runtime Voice");
        let id = voice.id.map_or_else(|| "—".into(), |id| format!("#{id}"));
        ui::text(tree, parent, "AudioRuntimeVoice", &format!("{id} · {:?} · {}", voice.playback, voice.residency), pk::TEXT, true);
        if state.is_paused { ui::text(tree, parent, "AudioRuntimeSessionPaused", &format!("Session Paused (Step #{})", state.play_step_count), pk::WARN, false); }
        let (icon, label) = ui::play_pause(&voice);
        for (id, icon, label, enabled) in [
            ("AudioRuntimePlayBtn", ic::ROTATE_CW, if voice.playback == Playback::Stopped { "Play" } else { "Restart" }, ready && !state.is_paused),
            ("AudioRuntimePauseResumeBtn", icon, label, voice.playback != Playback::Stopped && !state.is_paused),
            ("AudioRuntimeStopBtn", ic::SQUARE, "Stop", voice.playback != Playback::Stopped),
        ] {
            ui::button(tree, state, row, id, Some(icon), if narrow { "" } else { label }, if narrow { 24.0 } else { 76.0 }, pk::TEXT, enabled, false);
        }
        ui::text(tree, parent, "AudioRuntimeCounters", &format!("Loop #{} · Underrun {}", voice.loops, voice.underruns), pk::MUTED, true);
        "AudioRuntimeSeekSlider"
    } else {
        ui::title(tree, parent, "AudioSrcPreviewTitle", if narrow { "Audition (Non-Dirty)" } else { "Edit Audition (Preview Slot · Non-Dirty)" });
        ui::toggle(tree, state, parent, "AudioSrcPreviewSpatialToggle", if narrow { "3D" } else { "Spatialize" }, if narrow { 56.0 } else { 104.0 }, state.audio.preview_spatial, ready);
        let (icon, label) = ui::play_pause(&voice);
        ui::button(tree, state, row, "AudioSrcPreviewPlayPauseBtn", Some(icon), if narrow { "" } else if label == "Play" { "Audition" } else { label }, if narrow { 24.0 } else { 90.0 }, pk::TEXT, ready, false);
        ui::button(tree, state, row, "AudioSrcPreviewStopBtn", Some(ic::SQUARE), if narrow { "" } else { "Stop" }, if narrow { 24.0 } else { 70.0 }, pk::TEXT, ready, false);
        "AudioSrcPreviewScrub"
    };
    if narrow { ui::text(tree, row, "AudioSourceClock", &ui::clock_text(&voice, frame_count, rate, true), pk::TEXT, true); }
    tree.add_child(parent, row);
    if !narrow { ui::text(tree, parent, "AudioSourceClock", &ui::clock_text(&voice, frame_count, rate, false), pk::TEXT, true); }
    ui::seek(tree, state, parent, seek, w, ui::ratio(&voice, frame_count), None, ready && (!state.is_playing || voice.playback != Playback::Stopped));
    ui::device(tree, app, parent, "AudioSourceDevice");
    ui::diagnostic(tree, state, parent, &owner, &voice, w);
    if voice.diagnostic.is_some() || state.audio.transport_error.as_ref().is_some_and(|(key, _)| *key == owner) {
        ui::button(tree, state, parent, "AudioRetryPlayBtn", Some(ic::ROTATE_CW), "Retry Play", w.min(110.0), pk::TEXT, ready && !state.is_paused, false);
        if let Some(source) = actions::source(app, entity) && matches!(source.clip, Clip::Asset { .. }) {
            ui::button(tree, state, parent, "AudioLocateAssetBtn", Some(ic::LOCATE_FIXED), "Locate Asset", w.min(110.0), pk::TEXT, true, false);
        }
    }
}

pub(crate) fn build_mixer(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    let body = ui::column(tree, "AudioMixerBody", width, 8.0);
    tree.add_child(parent, body);
    let w = width - 16.0;
    for bus in Bus::ALL {
        let name = bus.label();
        let view = host(app).map_or_else(super::BusView::default, |host| host.bus(app, bus));
        let row = kit::row(tree, format!("AudioBusRow_{name}"), 24.0, 4.0, [if bus == Bus::Master { 0.0 } else { 12.0 }, 0.0]);
        let mute = ui::button(tree, state, row, &format!("AudioBusMute_{name}"), Some(ic::BELL), "", 22.0, if view.muted { pk::ERR } else { pk::TEXT }, host(app).is_some(), view.muted);
        if view.muted {
            let mut style = tree.get(mute).unwrap().style.clone();
            style.border_color = pk::ERR;
            style.border_width = 1.0;
            tree.set_style(mute, style);
        }
        ui::text(tree, row, &format!("AudioBusName_{name}"), name, pk::TEXT, false);
        let badge = kit::text(tree, format!("AudioBusVoices_{name}"), &format!("{}v", view.voices), 10.5, if view.voices > 0 { pk::OK } else { pk::MUTED }, FontKind::Mono, Some(24.0));
        tree.add_child(row, badge);
        numeric(tree, state, row, &format!("AudioEdit_BusGain_{name}"), &format!("{:.2}", view.gain), false);
        tree.add_child(body, row);
        if bus == Bus::Master && state.game_mute_audio { ui::text(tree, body, "AudioMasterGameMute", "Muted by Game Bar", pk::WARN, false); }
        ui::seek(tree, state, body, &format!("Slider_AudioBus_{name}"), w, view.gain * 0.5, None, host(app).is_some());
    }
    ui::device(tree, app, body, "AudioMixerDevice");
    ui::button(tree, state, body, "AudioRetryDeviceBtn", Some(ic::REFRESH_CW), "Retry Audio Device", w.min(150.0), pk::TEXT, host(app).is_some(), false);
}

fn number_pair(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, fields: [(&str, &str, String); 2], w: f32, warning: bool) {
    let wide = w >= 320.0;
    let row = if wide { kit::row(tree, format!("{}Pair", fields[0].0), 24.0, 6.0, [0.0; 2]) } else { parent };
    for (id, label, value) in fields {
        let field = kit::row(tree, format!("{id}Row"), 24.0, 4.0, [0.0; 2]);
        if wide {
            let input_width = if actions::distance_field(id) { 80.0 } else { 64.0 };
            let caption = kit::text(tree, format!("{id}Label"), label, 11.0, pk::TEXT, FontKind::Sans, Some((w - 6.0) * 0.5 - input_width - 4.0));
            tree.add_child(field, caption);
        } else { ui::text(tree, field, &format!("{id}Label"), label, pk::TEXT, false); }
        numeric(tree, state, field, id, &value, warning);
        tree.add_child(row, field);
    }
    if wide { tree.add_child(parent, row); }
}

fn scalar(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, (slider, edit): (&str, &str), label: &str, value: String, fraction: f32, w: f32) {
    let enabled = actions::editable_source(state).is_some();
    let row = kit::row(tree, format!("{slider}Row"), 24.0, 6.0, [0.0; 2]);
    ui::text(tree, row, &format!("{slider}Label"), label, pk::TEXT, false);
    if w >= 270.0 { ui::seek(tree, state, row, slider, w - crate::inspector_style::label_width(w + 16.0) - 88.0, fraction, None, enabled); }
    numeric(tree, state, row, edit, &value, false);
    tree.add_child(parent, row);
    if w < 270.0 { ui::seek(tree, state, parent, slider, w, fraction, None, enabled); }
}

fn numeric(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, value: &str, warning: bool) {
    let distance = actions::distance_field(id);
    let edit = state.audio.number.as_ref().filter(|draft| draft.id == id && draft.belongs_to(state));
    let focused = edit.is_some();
    let draft = edit.map_or(value, |draft| draft.text.as_str());
    let node = kit::search_box(tree, id, draft, "", focused, &state.ime_preedit);
    let mut style = tree.get(node).unwrap().style.clone();
    style.width = Some(if distance { 80.0 } else { 64.0 });
    if distance { style.font = FontKind::Mono; style.font_size = 11.0; style.pad = Some([5.0, 0.0, 5.0, 0.0]); }
    style.flex_grow = 0.0;
    style.flex_shrink = 0.0;
    style.border_color = if focused && !actions::valid_number(id, draft) { pk::ERR } else if warning { pk::WARN } else { style.border_color };
    let enabled = id.starts_with("AudioEdit_BusGain_") || actions::editable_source(state).is_some() && !(distance && state.is_playing);
    if !enabled { style.text_color = pk::MUTED; style.hit_test_transparent = true; }
    tree.set_style(node, style);
    tree.add_child(parent, node);
    if enabled { state.audio.focus_order.borrow_mut().push(id.into()); }
}


pub(crate) fn profiler(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    let focus_count = state.audio.focus_order.borrow().len();
    build_mixer(tree, app, state, parent, width);
    state.audio.focus_order.borrow_mut().truncate(focus_count);
    if let Some(engine) = app.world.get_non_send::<me_audio::AudioEngine>() {
        ui::text(tree, parent, "AudioProfilerCache", &format!("Cached sample data · {:.1} KiB", engine.cached_bytes() as f64 / 1024.0), pk::MUTED, true);
    }
}
