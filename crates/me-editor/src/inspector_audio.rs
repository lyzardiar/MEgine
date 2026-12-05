//! AudioSource, AudioListener and shared bus readouts in the Inspector.

use super::{actions, host, importer, importer_ui as ui, Bus, Clip, Owner, Playback, Source};
use crate::{insp_widgets::component_header, kit, state::{EditorState, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let source = actions::source(app, entity);
    let listener = app.world.get::<me_audio::AudioListener>(entity).is_some();
    if source.is_none() && !listener { return; }
    if let Some(source) = &source {
        state.audio.focus_order.borrow_mut().push("Fold_Audio".into());
        let open = !state.fold_audio;
        component_header(tree, state, parent, "Fold_Audio", Some((ic::MUSIC, pk::IC_AUDIO)), "Audio Source", open, Some(("CompMenu_AudioSrc", ic::MORE_VERTICAL)));
        if open { build_source(tree, app, state, parent, entity, source, width); }
    }
    if listener {
        state.audio.focus_order.borrow_mut().push("Fold_AudioLst".into());
        component_header(tree, state, parent, "Fold_AudioLst", Some((ic::BELL, pk::IC_AUDIO)), "Audio Listener", !state.audio.fold_listener, Some(("CompMenu_AudioLst", ic::MORE_VERTICAL)));
        if !state.audio.fold_listener { build_listener(tree, app, state, parent, entity, width); }
    }
    component_header(tree, state, parent, "Fold_AudioMixer", Some((ic::ACTIVITY, pk::IC_AUDIO)), "Audio Mixer", state.audio.mixer_open, None);
    state.audio.focus_order.borrow_mut().push("Fold_AudioMixer".into());
    if state.audio.mixer_open {
        let body = ui::column(tree, "AudioMixerSummary", width, 8.0);
        tree.add_child(parent, body);
        ui::text(tree, body, "AudioMixerSummary::Counts", &format!("{} Groups · {} Snapshots", state.mixer.asset.groups.len(), state.mixer.asset.snapshots.len()), pk::IC_AUDIO, false);
        ui::button(tree, state, body, "OpenMixerPanelBtn", None, "Open Mixer ↗", width - 16.0, pk::TEXT, true, false);
    }
}

fn build_source(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, source: &Source, width: f32) {
    let body = ui::column(tree, "InspAudioBody", width, 8.0);
    tree.add_child(parent, body);
    let w = width - 16.0;
    let narrow = width < 260.0;
    let clip = actions::clip_view(app, state, &source.clip);
    let has_clip = source.clip != Clip::None;
    let clip_row = kit::row(tree, "AudioClipRow", 24.0, 4.0, [0.0; 2]);
    if narrow { ui::text(tree, clip_row, "AudioClipLabel", "Audio Clip", pk::TEXT, false); }
    let picker_width = if narrow { w } else { w - 112.0 };
    if !narrow {
        let label = kit::text(tree, "AudioClipLabel", "Audio Clip", 11.0, pk::TEXT, FontKind::Sans, Some(52.0));
        tree.add_child(clip_row, label);
        clip_picker(tree, state, clip_row, &clip, picker_width);
    }
    ui::button(tree, state, clip_row, "AudioClipPingBtn", Some(ic::LOCATE_FIXED), "", 24.0, pk::TEXT, matches!(source.clip, Clip::Asset { .. }), false);
    ui::button(tree, state, clip_row, "AudioClipClearBtn", Some(ic::X), "", 24.0, pk::TEXT, has_clip, false);
    tree.add_child(body, clip_row);
    if narrow { clip_picker(tree, state, body, &clip, picker_width); }
    if clip.error.is_some() && let Clip::Asset { guid, path } = &source.clip {
        ui::notice(tree, body, "AudioSourceDiagBanner", &format!("{} GUID: {guid} · Last Path: {path}", clip.error.as_deref().unwrap_or_default()), w, pk::ERR, ic::CIRCLE_X);
        ui::button(tree, state, body, "AudioRebindClipBtn", Some(ic::LOCATE_FIXED), "Rebind Clip…", 112.0, pk::TEXT, true, false);
    }

    crate::inspector_audio_routing::build(tree, app, state, body, entity, w);
    ui::toggle(tree, state, body, "AudioPlayOnAwakeToggle", "Play On Awake", w, source.awake, true);
    let loop_row = kit::row(tree, "AudioLoopRow", 24.0, 4.0, [0.0; 2]);
    ui::toggle(tree, state, loop_row, "AudioLoopToggle", "Loop", 61.0, source.looping, true);
    if source.looping {
        ui::toggle(tree, state, loop_row, "AudioLoopRegionCustomToggle", if narrow { "Custom Region" } else { "Custom Loop Region" }, (w - 65.0).min(158.0), source.region.is_some(), true);
    }
    tree.add_child(body, loop_row);
    if let (true, Some([start, end])) = (source.looping, source.region) {
        let invalid = start >= end || clip.frames > 0 && start >= end.min(clip.frames);
        number_pair(tree, state, body, [("AudioEdit_LoopStart", "Loop Start (f)", start.to_string()), ("AudioEdit_LoopEnd", "Loop End (f)", end.to_string())], w, invalid);
        if invalid { ui::notice(tree, body, "AudioLoopRegionWarning", "Loop Start ≥ End. Runtime uses the full clip.", w, pk::WARN, ic::TRIANGLE_ALERT); }
    }
    let tier = match source.priority { 0 => "Highest", 1..=64 => "High", 65..=191 => "Standard", _ => "Low" };
    let gain = if source.volume > 0.0 { format!("{:+.1} dB", 20.0 * source.volume.log10()) } else { "−∞ dB".into() };
    scalar(tree, state, body, ("Slider_AudioPriority", "AudioEdit_Priority"), &format!("Priority · {tier}"), source.priority.to_string(), f32::from(source.priority) / 255.0, w);
    scalar(tree, state, body, ("Slider_AudioVol", "AudioEdit_Volume"), &format!("Volume · {gain}"), format!("{:.2}", source.volume), source.volume * 0.5, w);
    scalar(tree, state, body, ("Slider_AudioPitch", "AudioEdit_Pitch"), "Pitch", format!("{:.2}", source.pitch), (source.pitch - 0.25) / 2.75, w);
    ui::toggle(tree, state, body, "AudioSpatialToggle", "3D Spatial", w, source.spatial, true);
    if source.spatial {
        number_pair(tree, state, body, [("AudioEdit_MinDist", "Min Distance (u)", format!("{:.2}", source.min)), ("AudioEdit_MaxDist", "Max Distance (u)", format!("{:.2}", source.max))], w, false);
        let listener = me_scene::resolve_scene_audio_listener(&app.world);
        let position = app.world.get::<me_ecs::WorldTransform>(entity).map_or(me_base::Vec3::ZERO, me_ecs::WorldTransform::translation);
        let position = if position.is_finite() { position } else { listener.position };
        let (gain, pan) = me_audio::evaluate_source_spatial(listener.position, listener.right, position, source.min, source.max);
        ui::text(tree, body, "AudioSpatialReadout", &format!("Dist {:.1}u · Gain {gain:.2} · Pan {pan:+.2}", listener.position.distance(position)), pk::MUTED, false);
        if state.audio.distance_adjusted == Some(entity) {
            ui::text(tree, body, "AudioDistanceWarning", "Adjusted to keep Max above Min", pk::WARN, false);
        }
    } else {
        ui::text(tree, body, "AudioSpatialReadout", "2D · Gain 1.00 · Pan 0.00 (Center)", pk::MUTED, false);
    }
    build_transport(tree, app, state, body, entity, &clip, w, narrow);
}

fn clip_picker(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, clip: &actions::ClipView, w: f32) {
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

fn build_listener(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let body = ui::column(tree, "InspAudioListenerBody", width, 10.0);
    tree.add_child(parent, body);
    let w = width - 20.0;
    let listener = me_scene::resolve_scene_audio_listener(&app.world);
    let status = |tree: &mut UiTree, text, color, icon| ui::notice(tree, body, "AudioListenerStatus", text, w, color, icon);
    let name = |e| app.world.get::<me_scene::SceneName>(e).map_or("GameObject", |name| name.0.as_str());
    if listener.active == Some(entity) {
        if listener.conflicts.is_empty() { status(tree, "Active Spatial Listener", pk::OK, ic::CHECK); }
        else {
            status(tree, &format!("Active Primary Listener (1 of {} active · Duplicate listeners muted)", listener.conflict_record_ids.len()), pk::WARN, ic::TRIANGLE_ALERT);
            for &other in &listener.conflicts {
                ui::text(tree, body, &format!("AudioListenerDuplicate_{}", other.to_bits()), name(other), pk::MUTED, false);
            }
            ui::button(tree, state, body, "AudioLstSelectConflictBtn", Some(ic::LOCATE_FIXED), "Select Next Duplicate", w.min(164.0), pk::TEXT, true, false);
        }
        let (p, r) = (listener.position, listener.right);
        ui::text(tree, body, "AudioListenerPosition", &format!("Pos ({:.2}, {:.2}, {:.2})", p.x, p.y, p.z), pk::TEXT, true);
        ui::text(tree, body, "AudioListenerRight", &format!("Right ({:.2}, {:.2}, {:.2})", r.x, r.y, r.z), pk::TEXT, true);
    } else if let (Some(winner), Some(id)) = (listener.active, listener.active_record_id) && listener.conflicts.contains(&entity) {
        status(tree, &format!("Shadowed · '{}' (#{id}) is active earlier in hierarchy", name(winner)), pk::WARN, ic::TRIANGLE_ALERT);
        ui::button(tree, state, body, "AudioLstSelectWinnerBtn", Some(ic::LOCATE_FIXED), "Select Active Listener", w.min(164.0), pk::TEXT, true, false);
        ui::button(tree, state, body, "AudioLstRemoveSelfBtn", Some(ic::X), "Remove This Listener", w.min(164.0), pk::TEXT, !state.is_playing, false);
    } else {
        let text = if app.world.get::<me_audio::AudioListener>(entity).is_some_and(|component| !component.enabled) { "Disabled Listener" }
            else if !EditorState::is_entity_active(app, entity) { "Inactive (GameObject disabled in hierarchy)" }
            else if app.world.get::<me_ecs::WorldTransform>(entity).is_none() { "Waiting for World Transform" }
            else { "Standby Camera Listener" };
        status(tree, text, pk::MUTED, ic::INFO);
        if listener.active.is_none() { ui::text(tree, body, "AudioListenerFallback", "Fallback: origin (0, 0, 0), Right +X", pk::MUTED, false); }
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
            let caption = kit::text(tree, format!("{id}Label"), label, 11.0, pk::TEXT, FontKind::Sans, Some((w - 6.0) * 0.5 - 68.0));
            tree.add_child(field, caption);
        } else { ui::text(tree, field, &format!("{id}Label"), label, pk::TEXT, false); }
        numeric(tree, state, field, id, &value, warning);
        tree.add_child(row, field);
    }
    if wide { tree.add_child(parent, row); }
}

fn scalar(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, (slider, edit): (&str, &str), label: &str, value: String, fraction: f32, w: f32) {
    let row = kit::row(tree, format!("{slider}Row"), 24.0, 6.0, [0.0; 2]);
    ui::text(tree, row, &format!("{slider}Label"), label, pk::TEXT, false);
    if w >= 360.0 { ui::seek(tree, state, row, slider, w * 0.48, fraction, None, true); }
    numeric(tree, state, row, edit, &value, false);
    tree.add_child(parent, row);
    if w < 360.0 { ui::seek(tree, state, parent, slider, w, fraction, None, true); }
}

fn numeric(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, value: &str, warning: bool) {
    let focused = state.audio.number.as_ref().is_some_and(|draft| draft.id == id);
    let draft = if focused { &state.audio.number.as_ref().unwrap().text } else { value };
    let node = kit::search_box(tree, id, draft, "", focused, &state.ime_preedit);
    let mut style = tree.get(node).unwrap().style.clone();
    style.width = Some(64.0);
    style.flex_grow = 0.0;
    style.flex_shrink = 0.0;
    style.border_color = if focused && !actions::valid_number(id, draft) { pk::ERR } else if warning { pk::WARN } else { style.border_color };
    tree.set_style(node, style);
    tree.add_child(parent, node);
    state.audio.focus_order.borrow_mut().push(id.into());
}


pub(crate) fn profiler(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    let focus_count = state.audio.focus_order.borrow().len();
    build_mixer(tree, app, state, parent, width);
    state.audio.focus_order.borrow_mut().truncate(focus_count);
    if let Some(engine) = app.world.get_non_send::<me_audio::AudioEngine>() {
        ui::text(tree, parent, "AudioProfilerCache", &format!("Cached sample data · {:.1} KiB", engine.cached_bytes() as f64 / 1024.0), pk::MUTED, true);
    }
}
