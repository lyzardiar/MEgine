//! Dockable mixer, shared with Project Settings.

#[path = "audio_mixer_sends.rs"]
pub(crate) mod sends;

use crate::{audio_mixer_actions::{DraftTarget, builtin}, kit, state::{EditorState, audio::importer_ui as ui}, theme_ext::pk};
use me_app::App;
use me_audio::{AudioDeviceStatus, AudioEngine, MixerCurve};
use me_project::audio_mixer::{MixerGroupDef, MixerGroupId, MixerSnapshotId, MAX_MIXER_SNAPSHOTS, SceneLoadMixerPolicy};
use me_ui::{FlexDir, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

pub const DURATIONS: [f64; 4] = [0.0, 0.1, 0.25, 1.0];
pub const CURVES: [&str; 3] = ["Linear", "SmoothStep", "EqualPower"];

pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, width: f32, color: [f32; 4], enabled: bool) -> UiNodeId {
    let node = kit::text_btn(tree, state, id, None, label, false, 24.0, true, state.mixer.focus.as_deref() == Some(id), if enabled { color } else { pk::DIM });
    let mut style = UiStyle { width: Some(width), flex_shrink: 0.0, ..tree.get(node).unwrap().style };
    if width <= 28.0 && matches!(label, "M" | "S" | "▶") {
        style.pad = Some([2.0, 0.0, 2.0, 0.0]);
        let text = tree.get(node).unwrap().children[0];
        tree.set_style(text, UiStyle { text_align: TextAlign::Center, ..tree.get(text).unwrap().style });
    }
    tree.set_style(node, style);
    if enabled { state.mixer.focus_order.borrow_mut().push(id.into()); }
    else { tree.get_mut(node).unwrap().kind = WidgetKind::Panel; }
    tree.add_child(parent, node);
    node
}

pub(super) fn row(tree: &mut UiTree, parent: UiNodeId, id: &str, gap: f32) -> UiNodeId {
    kit::row_in(tree, parent, id, 24.0, gap, [0.0; 2])
}

pub(super) fn parameter_slider(tree: &mut UiTree, parent: UiNodeId, id: &str, width: f32, height: f32, fraction: f32, enabled: bool) {
    let bar = tree.spawn(id, if enabled { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel }, UiStyle {
        width: Some(width), height: Some(height), flex_shrink: 0.0, fill_color: pk::ZEBRA, ..Default::default()
    });
    ui::thin(tree, bar, format!("{id}::Track"), 0.0, (height - 4.0) * 0.5, width, 4.0, pk::INPUT_BORDER);
    ui::thin(tree, bar, format!("{id}::Thumb"), fraction.clamp(0.0, 1.0) * (width - 4.0).max(0.0), (height - 12.0) * 0.5, 4.0, 12.0, if enabled { pk::PINK } else { pk::DIM });
    tree.add_child(parent, bar);
}

pub(crate) fn leave_dialog(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let body = ui::column(tree, "MixerLeaveBody", width, 16.0);
    tree.add_child(parent, body);
    ui::text(tree, body, "MixerLeaveMessage", "AudioMixer.ron has unsaved changes.", pk::TEXT, false);
    let choices = row(tree, body, "MixerLeaveChoices", 4.0);
    let focus = crate::scene_leave::mixer_focus(state);
    for (index, (label, size, color, enabled)) in [
        ("Save Mixer & Continue", 146.0, pk::PINK, state.mixer.writable()),
        ("Discard", 64.0, pk::TEXT, true),
        ("Cancel", 64.0, pk::TEXT, true),
    ].into_iter().enumerate() {
        let node = button(tree, state, choices, crate::scene_leave::MIXER_CHOICES[index], label, size, color, enabled);
        if enabled && focus == Some(index) && let Some(node) = tree.get_mut(node) { node.style.border_color = pk::PINK; }
    }
    if let Some(error) = &state.mixer.notice { ui::notice(tree, body, "MixerLeaveError", error, width - 32.0, pk::ERR, me_ui::icons::lucide::TRIANGLE_ALERT); }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, width: f32, height: f32) -> UiNodeId {
    let root = tree.spawn("AudioMixerPane", WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(height), corner_radius: 0.0, clip_children: true, ..Default::default()
    });
    let body = ui::column(tree, "AudioMixerPane::Body", width, 8.0);
    tree.set_style(body, UiStyle { absolute_pos: Some([0.0, -state.mixer_scroll]), ..tree.get(body).unwrap().style });
    tree.add_child(root, body);
    let width = (width - 16.0).max(1.0);
    let mix = &state.mixer;
    let editable = mix.writable() && !state.is_playing;
    let top = row(tree, body, "MixerToolbar", 4.0);
    let title = if width < 284.0 { "Mixer" } else { "Audio Mixer · AudioMixer.ron" };
    let (save_label, save_width) = if width < 284.0 { ("💾", 28.0) } else { ("💾 Save Mixer", 108.0) };
    button(tree, state, top, "MixerTitle", &format!("{title}{}", if mix.dirty() { " *" } else { "" }), (width - save_width - 56.0).max(1.0), pk::IC_AUDIO, false);
    button(tree, state, top, "MixerUndo", "↶", 22.0, pk::TEXT, editable && mix.can_undo());
    button(tree, state, top, "MixerRedo", "↷", 22.0, pk::TEXT, editable && mix.can_redo());
    button(tree, state, top, "Btn_SaveAudioMixer", save_label, save_width, pk::PINK, editable);
    if width < 284.0 && editable && (mix.focus.as_deref() == Some("Btn_SaveAudioMixer") || state.hovered == "Btn_SaveAudioMixer") {
        ui::wrapped_text(tree, body, "MixerSaveHint", "Save Mixer", width, pk::TEXT);
    }
    if mix.writable() || mix.dirty() {
        let status = if mix.dirty() { "Unsaved changes" } else if mix.legacy() { "Built-in defaults · No mixer file" } else { "Saved" };
        ui::wrapped_text(tree, body, "MixerSaveState", status, width, pk::DIM);
    }
    if let Some(error) = mix.blocked() {
        let tint = if mix.corrupt() { pk::ERR } else { pk::WARN };
        ui::notice(tree, body, "MixerBlockedBanner", error, width, tint, me_ui::icons::lucide::TRIANGLE_ALERT);
        button(tree, state, body, "MixerReload", "Reload from Disk", width, pk::TEXT, !state.is_playing);
        if mix.corrupt() { button(tree, state, body, "MixerRecover", "Backup & Reset Default", width, pk::ERR, !state.is_playing); }
    } else if mix.legacy() {
        button(tree, state, body, "Btn_CreateAudioMixer", "+ Create AudioMixer.ron", width, pk::PINK, editable);
    }
    if mix.reload_confirm && !state.is_playing {
        ui::wrapped_text(tree, body, "MixerReloadConfirm", "Reload from disk and discard unsaved mixer changes?", width, pk::WARN);
        button(tree, state, body, "MixerConfirmReload", "Reload & Discard", width, pk::WARN, true);
        button(tree, state, body, "MixerCancelReload", "Cancel", width, pk::TEXT, true);
    }
    if state.is_playing {
        ui::wrapped_text(tree, body, "MixerLivePlay", "● LIVE PLAY MIXER — Edits & transitions revert on Stop", width, pk::PINK);
    }
    if let Some(audio) = app.world.get_non_send::<AudioEngine>() {
        runtime_feedback(tree, body, state, &audio, width);
    }
    if let Some(notice) = &mix.notice && Some(notice.as_str()) != mix.blocked() { ui::notice(tree, body, "MixerNotice", notice, width, pk::ERR, me_ui::icons::lucide::TRIANGLE_ALERT); }
    if !state.is_playing {
        let audition = row(tree, body, "MixerAudition", 4.0);
        button(tree, state, audition, "MixerAuditionClipPick", ["Audition: Chime", "Audition: Beep"][mix.audition], width - 64.0, pk::IC_AUDIO, true);
        button(tree, state, audition, "MixerAuditionPlayBtn", "▶", 28.0, pk::TEXT, true);
        button(tree, state, audition, "MixerAuditionStopBtn", "■", 28.0, pk::TEXT, mix.audition_active(app));
    }
    let (path_parent, path_width) = if width >= 544.0 {
        let columns = tree.spawn("MixerColumns", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, gap: 8.0, ..Default::default() });
        tree.add_child(body, columns);
        let left = ui::column(tree, "MixerSnapshotsAndGroups", 210.0, 0.0);
        let right = ui::column(tree, "MixerChannelStrips", width - 218.0, 0.0);
        tree.add_child(columns, left);
        tree.add_child(columns, right);
        snapshots(tree, app, state, left, 210.0, editable, true);
        for (depth, group) in mix.ordered_groups() { group_row(tree, state, left, 210.0, depth, group, editable); }
        let count = ((width - 218.0 + 4.0) / 82.0).floor().max(1.0) as usize;
        let groups = mix.ordered_groups();
        for chunk in groups.chunks(count) {
            let tracks = tree.spawn("MixerStripRow", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, gap: 4.0, ..Default::default() });
            tree.add_child(right, tracks);
            for &(depth, group) in chunk {
                let card = ui::column(tree, "MixerChannelStrip", 78.0, 0.0);
                tree.add_child(tracks, card);
                strip(tree, app, state, card, group, (78.0, depth), true);
            }
        }
        (right, width - 218.0)
    } else {
        snapshots(tree, app, state, body, width, editable, false);
        for (depth, group) in mix.ordered_groups() {
            strip(tree, app, state, body, group, (width, depth), false);
            if group.id == mix.group && width >= 284.0 { route_menu(tree, state, body, width, group, editable); }
        }
        if let Some(group) = mix.group(mix.group) {
            group_tools(tree, state, body, width, group, editable, width < 284.0);
            if width < 284.0 { route_menu(tree, state, body, width, group, editable); }
        }
        (body, width)
    };
    if let Some(group) = mix.group(mix.group) {
        let (readout, muted) = crate::inspector_audio_routing::path_readout(mix, app, group.id, state.is_playing);
        ui::wrapped_text(tree, path_parent, "MixerPathPreview", &readout, path_width, if muted { pk::WARN } else { pk::INFO });
        crate::audio_mixer_processing::build_order(tree, state, path_parent, path_width, group);
        crate::audio_mixer_low_pass::build(tree, app, state, path_parent, path_width, width < 284.0, group);
        crate::audio_mixer_reverb::build(tree, app, state, path_parent, path_width, width < 284.0, group);
        crate::audio_mixer_echo::build(tree, app, state, path_parent, path_width, width < 284.0, group);
        crate::audio_mixer_compressor::build(tree, app, state, path_parent, path_width, width < 284.0, group);
        crate::audio_mixer_processing::build(tree, state, path_parent, path_width, group);
        sends::build(tree, app, state, path_parent, path_width, group);
    }
    let bottom = row(tree, body, "MixerBottom", 8.0);
    let half = (width - 8.0) * 0.5;
    let can_add = mix.add_reason(mix.group);
    button(tree, state, bottom, "Btn_MixerAddGroup", if can_add.is_some() { "Limit reached" } else { "+ Group" }, half, pk::PINK, editable && can_add.is_none());
    let solo_active = app.world.get_non_send::<AudioEngine>().is_some_and(|audio| {
        mix.asset.groups.iter().any(|group| audio.mixer_group_solo(group.id) == Some(true))
    });
    button(tree, state, bottom, "Btn_MixerClearAllSolo", "Clear Solo", half, pk::WARN, solo_active);
    if mix.menu.as_deref() == Some("delete") {
        ui::notice(tree, body, "MixerDeleteConfirm", "Children move to the parent. Sources fall back to Master. Snapshot overrides are removed.", width, pk::WARN, me_ui::icons::lucide::TRIANGLE_ALERT);
        if mix.asset.groups.iter().any(|group| group.processing.ducking.is_some_and(|duck| duck.source == mix.group)) {
            ui::wrapped_text(tree, body, "MixerDeleteSidechains", "Sidechain Ducking inserts keyed by this group are removed.", width, pk::WARN);
        }
        button(tree, state, body, "MixerConfirmDelete", "Delete Group", width, pk::ERR, editable);
        button(tree, state, body, "MixerCancelMenu", "Cancel", width, pk::TEXT, true);
    }
    if let Some((target, value)) = &mix.draft {
        let field = match *target {
            DraftTarget::Gain(id) => format!("MixerGainEdit_{}", id.0),
            DraftTarget::GroupName(id) => {
                if let Some(group) = mix.group(id) {
                    ui::wrapped_text(tree, body, "MixerRenameTarget", &format!("Rename group {}", group.name), width, pk::TEXT);
                }
                "Inp_MixerGroupName".into()
            }
            DraftTarget::SnapshotName(id) => {
                if let Some(snapshot) = mix.asset.snapshots.iter().find(|snapshot| snapshot.id == id) {
                    ui::wrapped_text(tree, body, "MixerRenameTarget", &format!("Rename snapshot {}", snapshot.name), width, pk::TEXT);
                }
                "Inp_MixerSnapshotName".into()
            }
        };
        ui::text(tree, body, &field, &format!("{value}▏"), pk::INFO, false);
        let can_apply = if matches!(target, DraftTarget::Gain(_)) { mix.writable() || state.is_playing } else { editable };
        button(tree, state, body, "MixerCommitDraft", "Apply", width, pk::PINK, can_apply);
    }
    root
}

fn runtime_feedback(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, audio: &AudioEngine, width: f32) {
    let (device, color) = match audio.device_status() {
        AudioDeviceStatus::Hardware => ("Audio Device", pk::MUTED),
        AudioDeviceStatus::Headless => ("Headless 48kHz", pk::MUTED),
        AudioDeviceStatus::NoDevice => ("Headless 48kHz · No Device", pk::WARN),
        AudioDeviceStatus::DeviceLost => ("Headless 48kHz · Device Lost", pk::WARN),
    };
    ui::wrapped_text(tree, parent, "MixerDevice", device, width, color);
    if state.is_playing {
        let voices = audio.mixer_voice_routes().count();
        ui::text(tree, parent, "MixerLiveVoices", &format!("{voices}v · {} streaming", audio.active_stream_count()), pk::INFO, false);
    }
    if let Some((from, to, progress, curve)) = audio.mixer_snapshot_transition() {
        let curve = match curve { MixerCurve::LinearAmplitude => CURVES[0], MixerCurve::SmoothStep => CURVES[1], MixerCurve::EqualPower => CURVES[2] };
        let paused = if state.is_paused { " · Paused" } else { "" };
        ui::wrapped_text(tree, parent, "MixerTransitionStatus", &format!("{from} → {to} ({:.0}% · {curve}{paused})", progress * 100.0), width, pk::INFO);
        let bar = tree.spawn("MixerTransitionProgress", WidgetKind::Panel, UiStyle {
            width: Some(width), height: Some(3.0), corner_radius: 0.0, fill_color: pk::INPUT_BORDER, ..Default::default()
        });
        tree.add_child(parent, bar);
        ui::thin(tree, bar, "MixerTransitionProgress::Fill".into(), 0.0, 0.0, width * progress, 3.0, pk::INFO);
    } else if state.is_playing && state.is_paused {
        ui::text(tree, parent, "MixerPaused", "Paused", pk::MUTED, false);
    }
}

fn snapshots(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32, editable: bool, wide: bool) {
    let mix = &state.mixer;
    let snapshot = mix.selected_snapshot();
    let line = row(tree, parent, "MixerSnapshotBar", 4.0);
    let title = format!("{}{} ▾", if mix.asset.default_snapshot == snapshot.id { "★ " } else { "" }, snapshot.name);
    button(tree, state, line, "MixerSnapshotPick", &title, width - 32.0, pk::TEXT, true);
    button(tree, state, line, &format!("Btn_MixerPreviewSnap_{}", snapshot.id.0), "▶", 28.0, pk::OK, true);
    let time = row(tree, parent, "MixerTransition", 4.0);
    button(tree, state, time, "MixerDuration", &format!("{} s ▾", DURATIONS[mix.duration]), 84.0_f32.min(width * 0.46), pk::TEXT, true);
    button(tree, state, time, "MixerCurve", CURVES[mix.curve], width - 4.0 - 84.0_f32.min(width * 0.46), pk::TEXT, true);
    if crate::audio_mixer_input::snapshot_preview_active(state, app) {
        button(tree, state, parent, "MixerCancelSnapshotPreview", "Cancel Snapshot Preview", width, pk::TEXT, true);
    }
    if wide || mix.menu.as_deref() == Some("snapshots") {
        let mut snaps: Vec<_> = mix.asset.snapshots.iter().collect();
        snaps.sort_by_key(|item| item.id != MixerSnapshotId::DEFAULT);
        for item in snaps {
            let line = row(tree, parent, "MixerSnapshotRow", 4.0);
            button(tree, state, line, &format!("MixerSelectSnap_{}", item.id.0), &item.name, width - 32.0, pk::TEXT, true);
            if item.id == snapshot.id {
                button(tree, state, line, "MixerSnapshotTools", "⋮", 28.0, pk::INFO, editable);
            } else {
                button(tree, state, line, &format!("Btn_MixerPreviewSnap_{}", item.id.0), "▶", 28.0, pk::OK, true);
            }
        }
        button(tree, state, parent, "Btn_MixerAddSnapshot", "+ Snapshot", width, pk::PINK, editable && mix.asset.snapshots.len() < MAX_MIXER_SNAPSHOTS);
    }
    if mix.menu.as_deref() == Some("snapshot_tools") {
        let mutable = editable && snapshot.id != MixerSnapshotId::DEFAULT;
        for (id, label, enabled) in [
            ("MixerRenameSnapshot", "Rename", mutable), ("Btn_MixerDuplicateSnapshot", "Duplicate", editable && mix.asset.snapshots.len() < MAX_MIXER_SNAPSHOTS),
            ("MixerStartup", "Set as Startup Default", editable), ("MixerDeleteSnapshot", "Delete", mutable),
        ] { button(tree, state, parent, id, label, width, pk::TEXT, enabled); }
    }
    button(tree, state, parent, "Btn_MixerScenePolicy", match mix.asset.scene_load_policy {
        SceneLoadMixerPolicy::ResetToStartupSnapshot => "Reset to Startup Snapshot",
        SceneLoadMixerPolicy::KeepCurrentSnapshot => "Keep Current Snapshot",
    }, width, pk::TEXT, editable);
}

fn group_color(group: &MixerGroupDef) -> [f32; 4] {
    if group.id == MixerGroupId::MASTER { pk::PINK } else if builtin(group.id) { pk::IC_AUDIO } else { pk::INFO }
}

fn group_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, depth: usize, group: &MixerGroupDef, editable: bool) {
    let line = row(tree, parent, "MixerGroupTreeRow", 4.0);
    let reason = state.mixer.add_reason(group.id);
    let id = format!("MixerSelectGroup_{}", group.id.0);
    let select = button(tree, state, line, &id, &group_label(depth, group), width - 32.0, group_color(group), true);
    if depth > 1 { ui::thin(tree, select, format!("{id}::Guide"), 3.0, 0.0, 1.0, 24.0, pk::INPUT_BORDER); }
    button(tree, state, line, &format!("Btn_MixerAddChild_{}", group.id.0), if reason.is_some() { "×" } else { "+" }, 28.0, pk::PINK, editable && reason.is_none());
    if group.id == state.mixer.group {
        group_tools(tree, state, parent, width, group, editable, false);
        route_menu(tree, state, parent, width, group, editable);
    }
}

fn group_tools(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, group: &MixerGroupDef, editable: bool, show_output: bool) {
    let id = group.id.0;
    let line = row(tree, parent, "MixerGroupTools", 4.0);
    if show_output { route_button(tree, state, line, group, width - 64.0, editable, false); }
    button(tree, state, line, &format!("MixerRename_{id}"), "✎", 28.0, pk::TEXT, editable && !builtin(group.id));
    button(tree, state, line, &format!("Btn_MixerDeleteGroup_{id}"), "×", 28.0, pk::ERR, editable && !builtin(group.id));
}

fn route_button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, group: &MixerGroupDef, width: f32, editable: bool, wrap: bool) {
    let output = group.output.and_then(|id| state.mixer.group(id));
    let label = output.map_or_else(|| "Out: Device".into(), |item| format!("Out: {} ▾", item.name));
    let enabled = editable && output.is_some();
    let node = button(tree, state, parent, &format!("Btn_MixerRouteOut_{}", group.id.0), &label, width, pk::TEXT, enabled);
    if wrap { ui::wrap_button_label(tree, node, &label, width, if enabled { pk::TEXT } else { pk::DIM }); }
    else { tree.set_style(node, UiStyle { pad: Some([4.0, 0.0, 4.0, 0.0]), ..tree.get(node).unwrap().style }); }
}

fn route_menu(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, group: &MixerGroupDef, editable: bool) {
    let mix = &state.mixer;
    if mix.menu.as_deref() == Some("route") && group.output.is_some() {
        for (depth, candidate) in mix.ordered_groups() {
            let invalid = mix.parent_reason(group.id, candidate.id);
            let label = format!("{}{}", group_label(depth, candidate), invalid.map_or(String::new(), |reason| format!(" ({reason})")));
            let enabled = editable && invalid.is_none();
            let item = button(tree, state, parent, &format!("MixerParent_{}", candidate.id.0), &label, width, pk::TEXT, enabled);
            ui::wrap_button_label(tree, item, &label, width, if enabled { pk::TEXT } else { pk::DIM });
        }
    }
}

fn group_label(depth: usize, group: &MixerGroupDef) -> String {
    if depth == 1 { group.name.clone() } else { format!("{}└ {}", "  ".repeat((depth - 2).min(4)), group.name) }
}

fn strip(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, group: &MixerGroupDef, geometry: (f32, usize), vertical: bool) {
    let (width, depth) = geometry;
    let mix = &state.mixer;
    let id = group.id.0;
    let (author_volume, author_mute) = mix.values(group);
    let audio = app.world.get_non_send::<AudioEngine>();
    let live = audio.as_ref().and_then(|audio| audio.mixer_group_volume(group.id)).unwrap_or(author_volume);
    let muted = if state.is_playing { audio.as_ref().and_then(|audio| audio.mixer_group_muted(group.id)).unwrap_or(author_mute) } else { author_mute };
    let volume = if state.is_playing { live } else { author_volume };
    let target = audio.as_ref().filter(|audio| state.is_playing || audio.is_snapshot_transitioning())
        .and_then(|audio| audio.mixer_group_target_volume(group.id)).unwrap_or(volume);
    let solo = |id| audio.as_ref().and_then(|audio| audio.mixer_group_solo(id)).unwrap_or(false);
    let actual_mute = |group: &MixerGroupDef| audio.as_ref().and_then(|audio| audio.mixer_group_muted(group.id)).unwrap_or_else(|| mix.values(group).1);
    let inherited = mix.path(group.id).skip(1).any(actual_mute);
    let group_muted = mix.path(group.id).any(actual_mute);
    let solo_any = mix.asset.groups.iter().any(|group| solo(group.id));
    let solo_path = mix.path(group.id).any(|group| solo(group.id));
    let pass = solo_any && !solo_path && mix.asset.groups.iter().any(|child| solo(child.id) && mix.path(child.id).any(|node| node.id == group.id));
    let solo_muted = solo_any && !solo_path && !pass;
    let signal = if state.game_mute_audio || inherited || solo_muted { 0.0 } else {
        audio.as_ref().and_then(|audio| audio.mixer_group_live_gain(group.id)).unwrap_or(if group_muted { 0.0 } else { live })
    };
    let editable = state.is_playing || mix.writable();
    let mid = !vertical && width >= 284.0;
    let head = row(tree, parent, "MixerStripHeader", 2.0);
    let label = if vertical { group.name.clone() } else { group_label(depth, group) };
    let label_w = if vertical { width } else if mid { 70.0 } else { width - 98.0 };
    let select_id = format!("MixerStripSelect_{id}");
    let select = button(tree, state, head, &select_id, &label, label_w, group_color(group), true);
    if !vertical && depth > 1 { ui::thin(tree, select, format!("{select_id}::Guide"), 3.0, 0.0, 1.0, 24.0, pk::INPUT_BORDER); }
    let route_editable = !state.is_playing && mix.writable();
    if vertical { route_button(tree, state, parent, group, width, route_editable, true); }
    let controls = if vertical { row(tree, parent, "MixerStripControls", 2.0) } else { head };
    let mute = button(tree, state, controls, &format!("MixerMute_{id}"), "M", 20.0, if muted { pk::ERR } else if inherited { pk::WARN } else { pk::TEXT }, editable);
    if inherited && !muted { let style = &mut tree.get_mut(mute).unwrap().style; style.border_color = pk::WARN; style.border_width = 1.0; }
    button(tree, state, controls, &format!("MixerSolo_{id}"), "S", 20.0, if solo(group.id) { pk::WARN } else { pk::TEXT }, group.id != MixerGroupId::MASTER);
    if mid { fader(tree, state, head, group.id, width - 254.0, target, signal, false, editable); }
    let value_row = if vertical { row(tree, parent, "MixerStripValue", 2.0) } else { controls };
    button(tree, state, value_row, &format!("MixerGainEdit_{id}"), &format!("{volume:.2}"), 52.0, pk::TEXT, editable);
    if mid { route_button(tree, state, head, group, 82.0, route_editable, false); }
    if !mid { fader(tree, state, parent, group.id, width, target, signal, vertical, editable); }
    if group.id == MixerGroupId::MASTER && state.game_mute_audio { ui::text(tree, parent, "MixerGameMuteStatus", "Muted by Game Bar", pk::WARN, false); }
    if state.is_playing && let Some(audio) = &audio {
        let (direct, child) = audio.mixer_voice_routes().fold((0, 0), |(direct, child), route| {
            if route == group.id { (direct + 1, child) }
            else if mix.path(route).any(|node| node.id == group.id) { (direct, child + 1) }
            else { (direct, child) }
        });
        let count = if child == 0 { format!("{direct}v") } else { format!("{direct}v+{child}c") };
        ui::text(tree, parent, &format!("MixerVoices_{id}"), &count, pk::INFO, false);
    }
    if !group_muted && !state.game_mute_audio {
        if pass { ui::text(tree, parent, &format!("MixerPass_{id}"), "Pass-Thru", pk::INFO, false); }
        if solo_muted { ui::text(tree, parent, &format!("MixerSoloMuted_{id}"), "Solo-Muted", pk::DIM, false); }
    }
    let db = if volume == 0.0 { "−∞ dB".into() } else { format!("{:+.2} dB", 20.0 * volume.log10()) };
    ui::text(tree, parent, &format!("MixerDbLabel_{id}"), &db, pk::MUTED, true);
    if !state.is_playing && mix.selected_snapshot().overrides.contains_key(&group.id) {
        button(tree, state, parent, &format!("Btn_SnapClearOverride_{id}"), if vertical { "● ↺" } else { "● Override ↺" }, width, pk::INFO, editable);
    }
}

fn fader(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, group: MixerGroupId, width: f32, target: f32, live: f32, vertical: bool, enabled: bool) {
    let id = format!("MixerFader_{}", group.0);
    let height = if vertical { 108.0 } else { 20.0 };
    let bar = tree.spawn(&id, if enabled { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel }, UiStyle {
        width: Some(width), height: Some(height), flex_shrink: 0.0, fill_color: pk::ZEBRA, corner_radius: 0.0,
        border_width: if state.mixer.focus.as_deref() == Some(id.as_str()) { 1.0 } else { 0.0 }, border_color: pk::PINK, ..Default::default()
    });
    let (target, live) = ((target * 0.5).clamp(0.0, 1.0), (live * 0.5).clamp(0.0, 1.0));
    let shapes = if vertical {
        let middle = width * 0.5;
        let thumb = ((1.0 - target) * (height - 4.0)).max(0.0);
        [(middle - 2.0, 0.0, 4.0, height), (middle - 7.0, height * 0.5, 14.0, 1.0), (middle + 10.0, height * (1.0 - live), 3.0, height * live), (middle - 7.0, thumb, 14.0, 4.0)]
    } else {
        let thumb = target * (width - 4.0);
        [(0.0, 8.0, width, 4.0), (width * 0.5, 4.0, 1.0, 12.0), (0.0, 13.0, width * live, 3.0), (thumb, 4.0, 4.0, 12.0)]
    };
    for ((x, y, w, h), (name, color)) in shapes.into_iter().zip([("Track", pk::INPUT_BORDER), ("Unity", pk::TEXT), ("LiveBar", pk::OK), ("Thumb", pk::PINK)]) {
        if w > 0.0 && h > 0.0 { ui::thin(tree, bar, format!("{id}::{name}"), x, y, w, h, color); }
    }
    if enabled { state.mixer.focus_order.borrow_mut().push(id); }
    tree.add_child(parent, bar);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn insert_section_header(
    tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32,
    prefix: &str, title: &str, group: &MixerGroupDef, present: bool, bypassed: bool,
    show_lock_reason: bool, play_mode_when_present: bool, master_lock: bool,
) -> Option<UiNodeId> {
    let mix = &state.mixer;
    let body = ui::column(tree, &format!("{prefix}Section"), width, 0.0);
    tree.add_child(parent, body);
    ui::wrapped_text(tree, body, &format!("{prefix}Title"), title, width, pk::TEXT);
    ui::wrapped_text(tree, body, &format!("{prefix}Group"), &format!("Group: {}", group.name), width, pk::TEXT);
    if group.id == MixerGroupId::MASTER {
        ui::wrapped_text(tree, body, &format!("{prefix}State"), &format!("{title} unavailable on Master"), width, pk::DIM);
        if master_lock && !mix.writable() { ui::wrapped_text(tree, body, &format!("{prefix}Mode"), "Read-only", width, pk::WARN); }
        return None;
    }
    let status = if !present { format!("No {title}") } else if bypassed { "Bypassed".into() } else { "Enabled".into() };
    ui::wrapped_text(tree, body, &format!("{prefix}State"), &status, width, pk::TEXT);
    ui::wrapped_text(tree, body, &format!("{prefix}Shared"), "Shared across all snapshots", width, pk::DIM);
    if show_lock_reason {
        if let Some(reason) = mix.blocked() {
            ui::wrapped_text(tree, body, &format!("{prefix}Mode"), "Read-only", width, pk::WARN);
            ui::wrapped_text(tree, body, &format!("{prefix}LockReason"), reason, width, pk::WARN);
        } else if state.is_playing && (!play_mode_when_present || present) {
            ui::wrapped_text(tree, body, &format!("{prefix}Mode"), "Temporary in Play · Reverts on Stop", width, pk::PINK);
        }
    } else if !mix.writable() {
        ui::wrapped_text(tree, body, &format!("{prefix}Mode"), "Read-only", width, pk::WARN);
    } else if state.is_playing && (!play_mode_when_present || present) {
        ui::wrapped_text(tree, body, &format!("{prefix}Mode"), "Temporary in Play · Reverts on Stop", width, pk::PINK);
    }
    Some(body)
}
