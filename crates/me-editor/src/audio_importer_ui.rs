//! Project AudioImporter layout, preview controls and shared audio widgets.

use super::{importer, host, LoadType, Owner, Playback, Voice};
use crate::{kit, panels::set_scroll_max, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;

pub(crate) fn column(tree: &mut UiTree, id: &str, w: f32, pad: f32) -> UiNodeId {
    tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), gap: 4.0, pad: Some([pad, 4.0, pad, 6.0]), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() })
}

pub(crate) fn text(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4], mono: bool) {
    let node = kit::text_grow(tree, id, value, 11.0, color, if mono { FontKind::Mono } else { FontKind::Sans });
    if tree.get(parent).is_some_and(|parent| parent.style.direction == FlexDir::Column) {
        let mut style = tree.get(node).unwrap().style.clone();
        style.width = None;
        style.flex_grow = 0.0;
        tree.set_style(node, style);
    }
    tree.add_child(parent, node);
}

pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, icon: Option<char>, label: &str, w: f32, color: [f32; 4], enabled: bool, active: bool) -> UiNodeId {
    let focused = enabled && state.audio.keyboard.as_deref() == Some(id);
    let color = if !enabled { pk::DIM } else { color };
    let node = if label.is_empty() && let Some(icon) = icon {
        kit::icon_btn(tree, state, id, icon, w, 13.0, active || focused, color)
    } else {
        kit::text_btn(tree, state, id, icon, label, false, 24.0, true, active || focused, color)
    };
    let mut style = tree.get(node).unwrap().style.clone();
    style.width = Some(w);
    if !enabled { tree.get_mut(node).unwrap().kind = WidgetKind::Panel; }
    tree.set_style(node, style);
    if enabled { state.audio.focus_order.borrow_mut().push(id.into()); }
    tree.add_child(parent, node);
    node
}

pub(crate) fn toggle(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, w: f32, checked: bool, enabled: bool) {
    button(tree, state, parent, id, Some(if checked { ic::CHECK } else { ic::SQUARE }), label, w, if checked { pk::PINK } else { pk::TEXT }, enabled, false);
}

pub(crate) fn picker(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, icon: Option<(char, [f32; 4])>, label: &str, w: f32, open: bool, tint: Option<[f32; 4]>) {
    let node = crate::insp_widgets::picker_field(tree, state, id, icon, label, open);
    let mut style = tree.get(node).unwrap().style.clone();
    style.width = Some(w);
    style.flex_grow = 0.0;
    style.flex_shrink = 0.0;
    if let Some(tint) = tint { style.border_color = tint; }
    if state.audio.keyboard.as_deref() == Some(id) { style.border_color = pk::PINK; }
    tree.set_style(node, style);
    state.audio.focus_order.borrow_mut().push(id.into());
    tree.add_child(parent, node);
}

pub(crate) fn notice(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, w: f32, color: [f32; 4], icon: char) {
    let card = column(tree, id, w, 5.0);
    {
        let mut style = tree.get(card).unwrap().style.clone();
        style.border_color = color;
        style.border_width = 1.0;
        style.fill_color = pk::ZEBRA;
        tree.set_style(card, style);
    }
    let glyph = kit::icon(tree, format!("{id}::ic"), icon, 13.0, color);
    tree.add_child(card, glyph);
    thin(tree, card, format!("{id}::Accent"), 0.0, 0.0, 2.0, 24.0, color);
    wrapped_text(tree, card, &format!("{id}::Message"), value, w - 14.0, color);
    tree.add_child(parent, card);
}

pub(crate) fn wrapped_text(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, width: f32, color: [f32; 4]) {
    wrapped_text_with_font(tree, parent, id, value, width, color, FontKind::Sans);
}

pub(crate) fn wrapped_text_with_font(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, width: f32, color: [f32; 4], font: FontKind) {
    let column = tree.spawn(id, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(width), flex_shrink: 0.0, ..Default::default()
    });
    for (index, line) in wrap_lines(value, width - 2.0, font).into_iter().enumerate() {
        let node = kit::text(tree, format!("{id}::line{index}"), &line, 11.0, color, font, Some(width));
        tree.get_mut(node).unwrap().style.ellipsis = false;
        tree.add_child(column, node);
    }
    tree.add_child(parent, column);
}

// The text-only kit button already owns its first label. Keep all extra lines
// under the same hit target and tab stop.
pub(crate) fn wrap_button_label(tree: &mut UiTree, node: UiNodeId, value: &str, width: f32, color: [f32; 4]) {
    let lines = wrap_lines(value, width - 17.0, FontKind::Sans);
    let button = tree.get(node).unwrap();
    let label = button.children[0];
    let id = button.name.clone();
    let height = Some((17.0 * lines.len() as f32 + 6.0).max(24.0));
    tree.set_style(node, UiStyle { direction: FlexDir::Column, align_items: None, gap: 0.0, height, ..button.style });
    if let Some(first) = lines.first() {
        tree.get_mut(label).unwrap().kind = WidgetKind::Label { text: first.clone(), font_size: 11.0 };
        tree.set_style(label, UiStyle { width: None, height: Some(17.0), flex_grow: 0.0, ellipsis: false, ..tree.get(label).unwrap().style });
    }
    for (index, line) in lines.into_iter().enumerate().skip(1) {
        text(tree, node, &format!("{id}::line{index}"), &line, color, false);
    }
}

fn wrap_lines(value: &str, width: f32, font: FontKind) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in value.split_whitespace() {
        if !line.is_empty() {
            let joined = format!("{line} {word}");
            if kit::measure(&joined, 11.0, font) <= width {
                line = joined;
                continue;
            }
            lines.push(std::mem::take(&mut line));
        }
        if kit::measure(word, 11.0, font) <= width {
            line.push_str(word);
            continue;
        }
        for character in word.chars() {
            line.push(character);
            if line.len() > character.len_utf8() && kit::measure(&line, 11.0, font) > width {
                line.pop();
                lines.push(std::mem::take(&mut line));
                line.push(character);
            }
        }
    }
    if !line.is_empty() { lines.push(line); }
    lines
}

pub(crate) fn title(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str) {
    let line = kit::hline(tree, format!("{id}::line"));
    tree.add_child(parent, line);
    text(tree, parent, id, label, pk::HI, false);
}

pub(crate) fn offset_time(frame: u64, rate: u32, short: bool) -> String {
    let millis = frame.saturating_mul(1000) / u64::from(rate.max(1));
    let (minutes, seconds) = (millis / 60_000, (millis / 1_000) % 60);
    if short { format!("{minutes:02}:{seconds:02}.{}", millis % 1000 / 100) } else { format!("{minutes:02}:{seconds:02}.{:03}", millis % 1000) }
}

pub(crate) fn thin(tree: &mut UiTree, parent: UiNodeId, id: String, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(w), height: Some(h), corner_radius: 0.0, fill_color: color, ..Default::default() });
    tree.add_child(parent, node);
}

pub(crate) fn seek(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, w: f32, fraction: f32, peaks: Option<&[f32; 64]>, enabled: bool) {
    let h = if peaks.is_some() { 48.0 } else { 20.0 };
    let fraction = fraction.clamp(0.0, 1.0);
    let focus = state.audio.keyboard.as_deref() == Some(id);
    let scalar = matches!(id, "Slider_AudioPriority" | "Slider_AudioVol" | "Slider_AudioPitch");
    let bar = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        width: Some(w), height: Some(h), flex_shrink: 0.0, fill_color: if scalar { pk::CLEAR } else { pk::ZEBRA }, border_width: if focus { 1.0 } else { 0.0 }, border_color: pk::PINK, corner_radius: 0.0, ..Default::default()
    });
    if let Some(peaks) = peaks {
        let step = w / 64.0;
        let width = (step - 0.6).clamp(1.0, 3.0);
        for (i, peak) in peaks.iter().enumerate() {
            let height = 1.0 + 43.0 * peak.clamp(0.0, 1.0);
            let x = (i as f32 + 0.5) * step;
            thin(tree, bar, format!("{id}::peak{i}"), x - width * 0.5, (h - height) * 0.5, width, height, if x <= fraction * w { pk::IC_AUDIO } else { pk::DIM });
        }
    } else if scalar {
        thin(tree, bar, format!("{id}::track"), 0.0, 9.0, w, 3.0, crate::inspector_style::EDGE);
        crate::insp_widgets::slider_marks(tree, bar, w, h, fraction);
    } else {
        thin(tree, bar, format!("{id}::track"), 0.0, 9.0, w, 3.0, pk::INPUT_BORDER);
        if fraction > 0.0 { thin(tree, bar, format!("{id}::fill"), 0.0, 9.0, w * fraction, 3.0, pk::IC_AUDIO); }
    }
    let head_id = if id == "AudioRuntimeSeekSlider" { "AudioRuntimeSeek" } else { id };
    if !scalar { thin(tree, bar, format!("{head_id}::head"), (fraction * w - 1.0).clamp(0.0, (w - 2.0).max(0.0)), 0.0, 2.0, h, pk::PINK); }
    if enabled { state.audio.focus_order.borrow_mut().push(id.into()); }
    else { tree.get_mut(bar).unwrap().kind = WidgetKind::Panel; }
    tree.add_child(parent, bar);
}

pub(crate) fn ratio(voice: &Voice, frames: u64) -> f32 { (voice.frame as f64 / frames.max(1) as f64).clamp(0.0, 1.0) as f32 }

pub(crate) fn clock_text(voice: &Voice, frames: u64, rate: u32, narrow: bool) -> String {
    let current = offset_time(voice.frame, rate, narrow);
    let end = offset_time(frames, rate, narrow);
    if narrow { format!("{current} / {}", &end[..end.len() - 2]) } else { format!("{current} / {end} (F{})", voice.frame) }
}

pub(crate) fn device(tree: &mut UiTree, app: &App, parent: UiNodeId, id: &str) {
    if let Some(status) = host(app).and_then(|host| host.device_status(app)) { text(tree, parent, id, status, pk::WARN, false); }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let narrow = w < 260.0;
    let usable = (w - 20.0).max(96.0);
    let root = tree.spawn("AudioImporter", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), clip_children: true, corner_radius: 0.0, fill_color: pk::SIDE, ..Default::default() });
    let body = column(tree, "AudioImporterBody", w, 10.0);
    let mut style = tree.get(body).unwrap().style.clone();
    style.absolute_pos = Some([0.0, -state.insp_scroll]);
    tree.set_style(body, style);
    tree.add_child(root, body);
    let header = kit::row(tree, "AudioAssetHdr", 26.0, 4.0, [0.0; 2]);
    let glyph = kit::icon(tree, "AudioAssetHdr::ic", ic::MUSIC, 14.0, pk::IC_AUDIO);
    tree.add_child(header, glyph);
    text(tree, header, "AudioAssetHdr::name", &path.file_name().unwrap_or_default().to_string_lossy(), pk::HI, false);
    button(tree, state, header, "AssetRevealBtn", Some(ic::FOLDER_OPEN), if narrow { "" } else { "Show in Explorer" }, if narrow { 24.0 } else { 130.0 }, pk::TEXT, true, false);
    tree.add_child(body, header);
    if !narrow { text(tree, body, "AudioAssetHdr::path", &state.rel_path(path), pk::MUTED, false); }
    if super::unsupported(path) {
        let ext = path.extension().unwrap_or_default().to_string_lossy();
        notice(tree, body, "AudioUnsupportedBanner", &format!("'.{ext}' cannot be imported or previewed. Convert the source to PCM/Float WAV (.wav) or single-stream Vorbis (.ogg), then add the converted file to Project."), usable, pk::ERR, ic::CIRCLE_X);
        set_scroll_max(state, 3, (186.0 - h).max(0.0));
        return root;
    }
    let Some(draft) = state.audio.draft.as_ref().filter(|draft| draft.path == path) else {
        text(tree, body, "AudioImportUnavailable", "Audio import is unavailable", pk::WARN, false);
        set_scroll_max(state, 3, 0.0);
        return root;
    };
    device(tree, app, body, "AudioAssetHdr::device");
    if let Some(deferred) = &state.audio.deferred {
        let bar = column(tree, "AudioImportDirtyBar", usable, 0.0);
        let reimport = matches!(deferred, importer::Deferred::Reimport(_));
        let message = if reimport { "Reimport with unapplied settings? Apply the draft or discard it and reimport saved settings.".into() }
            else { format!("Unapplied Audio Import settings for '{}'", path.file_name().unwrap_or_default().to_string_lossy()) };
        notice(tree, bar, "AudioImportDirtyBar::notice", &message, usable, pk::WARN, ic::TRIANGLE_ALERT);
        let row = kit::row(tree, "AudioImportDirtyBar::actions", 24.0, 4.0, [0.0; 2]);
        for (id, label) in [("Apply", "Apply"), ("Discard", "Discard"), ("Stay", "Stay")] {
            button(tree, state, row, &format!("AudioImportDirty{id}Btn"), None, label, (usable - 8.0) / 3.0, if id == "Apply" { pk::PINK } else { pk::TEXT }, !state.is_playing && (!draft.loading || id == "Stay"), false);
        }
        tree.add_child(bar, row);
        tree.add_child(body, bar);
    }
    if draft.loading {
        text(tree, body, "AudioPreviewLoading", "Loading audio preview…", pk::MUTED, false);
        set_scroll_max(state, 3, 0.0);
        return root;
    }
    let asset = match &draft.asset {
        Ok(asset) => asset,
        Err(error) => {
            notice(tree, body, "AudioImportErrorBanner", &error.message, usable, pk::ERR, ic::CIRCLE_X);
            if error.retained_cook { text(tree, body, "AudioLastValidCook", "Last valid cook retained", pk::WARN, false); }
            button(tree, state, body, "AudioImportReimportBtn", Some(ic::REFRESH_CW), "Reimport", 108.0, pk::TEXT, !state.is_playing, false);
            set_scroll_max(state, 3, (230.0 - h).max(0.0));
            return root;
        }
    };
    let guid = asset.guid.to_string();
    let guid = if narrow && guid.len() >= 8 { format!("{}…{}", &guid[..4], &guid[guid.len() - 4..]) } else { guid };
    text(tree, body, "AudioAssetHdr::guid", &format!("GUID: {guid}"), pk::MUTED, true);
    let settings = draft.settings.unwrap_or(asset.settings);
    title(tree, body, "AudioImporterTitle", "Audio Importer (.meta)");
    if let Some(error) = &draft.error { notice(tree, body, "AudioImportErrorBanner", error, usable, pk::ERR, ic::CIRCLE_X); }
    let settings_row = if narrow {
        text(tree, body, "AudioLoadTypeLabel", "Load Type", pk::TEXT, false);
        body
    } else {
        let row = kit::row(tree, "AudioLoadTypeRow", 24.0, 6.0, [0.0; 2]);
        text(tree, row, "AudioLoadTypeLabel", "Load Type", pk::TEXT, false);
        tree.add_child(body, row);
        row
    };
    let settings_width = if narrow { usable } else { (usable * 0.66).max(154.0) };
    if state.is_playing {
        button(tree, state, settings_row, "AudioImportLoadTypePickBtn", None, settings.load_type.label(), settings_width, pk::TEXT, false, false);
        text(tree, body, "AudioImportPlayLocked", "Import settings are read-only in Play", pk::MUTED, false);
    } else {
        picker(tree, state, settings_row, "AudioImportLoadTypePickBtn", None, settings.load_type.label(), settings_width, state.open_menu == crate::state::OpenMenu::AudioLoadTypePick, None);
    }
    let streaming = settings.load_type == LoadType::Streaming;
    toggle(tree, state, body, "AudioImportForceMonoToggle", "Force To Mono", usable, settings.force_to_mono, !state.is_playing);
    toggle(tree, state, body, "AudioImportPreloadToggle", if streaming && narrow { "Preload (Header 0 B)" } else { "Preload Audio Data" }, usable, settings.preload, !streaming && !state.is_playing);
    if streaming && !narrow { text(tree, body, "AudioImportPreloadHint", "Header-only (0 B sample RAM)", pk::MUTED, false); }
    let actions = kit::row(tree, "AudioImportButtons", 24.0, 6.0, [0.0; 2]);
    for (id, label, color) in [("AudioImportRevertBtn", "Revert", pk::TEXT), ("AudioImportApplyBtn", "Apply", pk::PINK)] {
        button(tree, state, actions, id, None, label, if narrow { (usable - 12.0) / 3.0 } else { 68.0 }, color, draft.dirty() && !state.is_playing, false);
    }
    button(tree, state, actions, "AudioImportReimportBtn", None, "Reimport", if narrow { (usable - 12.0) / 3.0 } else { 78.0 }, pk::TEXT, !state.is_playing, false);
    tree.add_child(body, actions);
    title(tree, body, "AudioClipSummary", if narrow { "Clip Summary" } else { "Imported Clip Summary (MECOOK02 Header)" });
    let clip = &asset.clip;
    let channels = |count| if count == 1 { "Mono (1 ch)" } else { "Stereo (2 ch)" };
    text(tree, body, "AudioClipFormat", &format!("{} · {}", clip.codec, sample_rate_label(clip.sample_rate)), pk::TEXT, false);
    text(tree, body, "AudioClipSourceChannels", &format!("Source: {}", channels(clip.source_channels)), pk::TEXT, false);
    text(tree, body, "AudioClipChannels", &format!("Imported: {}", channels(clip.channels)), pk::TEXT, false);
    let draft_channels = if settings.force_to_mono { 1 } else { clip.source_channels };
    if draft_channels != clip.channels {
        text(tree, body, "AudioClipDraftChannels", &format!("After Apply: {}", channels(draft_channels)), pk::WARN, false);
    }
    text(tree, body, "AudioClipDuration", &format!("{} · {} f", offset_time(clip.frames, clip.sample_rate, false), clip.frames), pk::TEXT, true);
    text(tree, body, "AudioClipPeak", &format!("Peak {:.2} dBFS", clip.peak_dbfs), pk::TEXT, true);
    let memory = match asset.settings.load_type {
        LoadType::Streaming => "≤ 512 KiB Stream · 0 B Cache".to_owned(),
        LoadType::DecompressOnLoad => format!("{:.1} KiB PCM", clip.frames as f64 * 8.0 / 1024.0),
        LoadType::CompressedInMemory => format!("{:.1} KiB compressed", clip.payload_bytes as f64 / 1024.0),
    };
    text(tree, body, "AudioClipBudget", &memory, pk::TEXT, true);
    title(tree, body, "AudioAssetAudition", if narrow { "Audition (Preview Slot)" } else { "Asset Audition (Exclusive Preview Slot · Non-Dirty)" });
    let owner = Owner::Asset(path.to_owned());
    let voice = importer::voice(state, app, &owner);
    let row = kit::row(tree, "AudioAssetTransport", 24.0, 4.0, [0.0; 2]);
    let (icon, label) = play_pause(&voice);
    let ready = !state.is_playing && clip.frames != 0;
    let can_stop = voice.playback != Playback::Stopped || voice.frame != 0;
    for (id, icon, label, enabled, active) in [
        ("AudioAssetPreviewPlayPauseBtn", icon, label, ready, false),
        ("AudioAssetPreviewStopBtn", ic::SQUARE, "Stop", ready && can_stop, false),
        ("AudioAssetPreviewLoopToggle", ic::ROTATE_CW, "Loop", ready, state.audio.asset_loop),
    ] {
        button(tree, state, row, id, Some(icon), if narrow { "" } else { label }, if narrow { 24.0 } else { 70.0 }, if active { pk::PINK } else { pk::TEXT }, enabled, active);
    }
    if narrow { text(tree, row, "AudioAssetClock", &clock_text(&voice, clip.frames, clip.sample_rate, true), pk::TEXT, true); }
    tree.add_child(body, row);
    if !narrow { text(tree, body, "AudioAssetClock", &clock_text(&voice, clip.frames, clip.sample_rate, false), pk::TEXT, true); }
    if let Some(message) = &clip.waveform_warning {
        wrapped_text(tree, body, "AudioWaveformWarning", message, usable, pk::WARN);
    }
    seek(tree, state, body, "AudioAssetWaveBar", usable, ratio(&voice, clip.frames), clip.waveform_warning.is_none().then_some(&clip.peaks), ready);
    if state.audio.keyboard.as_deref() == Some("AudioAssetWaveBar") && ready {
        wrapped_text(tree, body, "AudioAssetSeekKeys", "Space: Play / Pause · Left / Right: Seek · Home / End: First / Last frame", usable, pk::MUTED);
    }
    diagnostic(tree, state, body, &owner, &voice, usable);
    set_scroll_max(state, 3, (480.0 + if state.audio.deferred.is_some() { 100.0 } else { 0.0 } - h).max(0.0));
    root
}

fn sample_rate_label(rate: u32) -> String {
    let whole = rate / 1000;
    let remainder = rate % 1000;
    if remainder == 0 { format!("{whole} kHz") }
    else { format!("{whole}.{} kHz", format!("{remainder:03}").trim_end_matches('0')) }
}

pub(crate) fn play_pause(voice: &Voice) -> (char, &'static str) {
    match voice.playback { Playback::Stopped => (ic::PLAY, "Play"), Playback::Playing => (ic::PAUSE, "Pause"), Playback::Paused => (ic::PLAY, "Resume") }
}

pub(crate) fn diagnostic(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, owner: &Owner, voice: &Voice, w: f32) {
    if let Some((warning, message)) = state.audio.transport_error.as_ref().filter(|(key, _)| key == owner)
        .map(|(_, text)| (false, text.as_str()))
        .or_else(|| voice.diagnostic.as_ref().map(|(warning, text)| (*warning, text.as_str())))
    {
        notice(tree, parent, "AudioTransportError", message, w, if warning { pk::WARN } else { pk::ERR }, if warning { ic::TRIANGLE_ALERT } else { ic::CIRCLE_X });
    }
}

pub(crate) fn tooltip(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, [w, h]: [f32; 2]) -> bool {
    let id = if state.mixer.focus.as_deref() == Some("Btn_SaveAudioMixer") && state.focus_panel == crate::state::FocusPanel::AudioMixer {
        "Btn_SaveAudioMixer"
    } else { state.hovered.as_str() };
    let content = match id {
        "AudioAssetHdr" => {
            let Some(path) = state.selected_asset.as_deref() else { return false };
            let bytes = std::fs::metadata(path).map_or_else(|_| String::new(), |meta| format!(" · {} B", meta.len()));
            format!("{}{bytes}", state.rel_path(path))
        }
        "AudioAssetWaveBar" | "AudioSrcPreviewScrub" | "AudioRuntimeSeekSlider" => {
            let owner = if id == "AudioAssetWaveBar" {
                let Some(path) = &state.selected_asset else { return false };
                Owner::Asset(path.clone())
            } else {
                let Some(entity) = state.inspected_entity() else { return false };
                if state.is_playing { Owner::Runtime(entity) } else { Owner::Source(entity) }
            };
            let voice = importer::voice(state, app, &owner);
            format!("Frame {} · Loop #{}", voice.frame, voice.loops)
        }
        "GameMuteBtn" => if state.game_mute_audio { "Unmute Game Audio".into() } else { "Mute Game Audio".into() },
        "Btn_SaveAudioMixer" => {
            let Some(rect) = crate::controls_ctx::find_named_rect(tree, id) else { return false; };
            if rect.width > 28.0 { return false; }
            "Save Mixer".into()
        }
        _ => return false,
    };
    let Some(anchor) = crate::controls_ctx::find_named_rect(tree, id) else { return false };
    let width = (kit::measure(&content, 11.0, FontKind::Sans) + 18.0).min(w).min(560.0);
    let label = kit::text(tree, "AudioTooltip::label", &content, 11.0, pk::TEXT, FontKind::Sans, Some(width));
    let mut style = tree.get(label).unwrap().style.clone();
    style.absolute_pos = Some([anchor.x.clamp(0.0, (w - width).max(0.0)), (anchor.y + anchor.height + 2.0).min(h - 23.0)]);
    style.height = Some(21.0);
    style.fill_color = pk::POPOVER;
    style.border_width = 1.0;
    style.border_color = pk::INPUT_BORDER;
    style.overlay = true;
    style.hit_test_transparent = true;
    tree.set_style(label, style);
    tree.add_child(root, label);
    true
}
