//! Mixer compressor controls and their authoring gestures.

use crate::{audio_mixer_actions::MixerEditor, audio_mixer_panel::{button, row}, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, audio::importer_ui as ui}, theme_ext::pk};
use crate::audio_mixer_number::Draft;
use me_app::App;
use me_audio::AudioEngine;
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupDef, MixerGroupId, MixerCompressorDef};
use me_ui::{UiNodeId, UiTree};
use winit::keyboard::KeyCode;

pub(super) const ADD: &str = "MixerCompressorAdd";
const BYPASS: &str = "MixerCompressorBypass";
pub(super) const REMOVE: &str = "MixerCompressorRemove";

#[derive(Clone, Copy, PartialEq)]
enum Field { Threshold, Ratio, Attack, Release }

impl Field {
    const ALL: [Self; 4] = [Self::Threshold, Self::Ratio, Self::Attack, Self::Release];
    fn id(self) -> &'static str { match self { Self::Threshold => "MixerCompressorThreshold", Self::Ratio => "MixerCompressorRatio", Self::Attack => "MixerCompressorAttack", Self::Release => "MixerCompressorRelease" } }
    fn slider(self) -> &'static str { match self { Self::Threshold => "MixerCompressorSliderThreshold", Self::Ratio => "MixerCompressorSliderRatio", Self::Attack => "MixerCompressorSliderAttack", Self::Release => "MixerCompressorSliderRelease" } }
    fn label(self) -> &'static str { match self { Self::Threshold => "Threshold", Self::Ratio => "Ratio", Self::Attack => "Attack", Self::Release => "Release" } }
    fn unit(self) -> &'static str { match self { Self::Threshold => "dBFS", Self::Ratio => ":1", Self::Attack | Self::Release => "ms" } }
    fn error(self) -> &'static str {
        match self {
            Self::Threshold => "Enter a number from -80 to 0 dBFS",
            Self::Ratio => "Enter a ratio from 1:1 to 20:1",
            Self::Attack => "Enter a number from 0.1 to 200 ms",
            Self::Release => "Enter a number from 1 to 2000 ms",
        }
    }
    fn range(self) -> (f64, f64) {
        match self {
            Self::Threshold => MixerCompressorDef::THRESHOLD_DB,
            Self::Ratio => MixerCompressorDef::RATIO,
            Self::Attack => MixerCompressorDef::ATTACK_MS,
            Self::Release => MixerCompressorDef::RELEASE_MS,
        }
    }
    fn step(self) -> f64 { if self == Self::Release { 1.0 } else { 0.1 } }
    fn value(self, value: MixerCompressorDef) -> f32 {
        match self { Self::Threshold => value.threshold_db, Self::Ratio => value.ratio, Self::Attack => value.attack_ms, Self::Release => value.release_ms }
    }
    fn set(self, target: &mut MixerCompressorDef, value: f32) {
        match self { Self::Threshold => target.threshold_db = value, Self::Ratio => target.ratio = value, Self::Attack => target.attack_ms = value, Self::Release => target.release_ms = value }
    }
}

struct Drag { group: MixerGroupId, field: Field, value: MixerCompressorDef, asset: Option<AudioMixerAsset> }

#[derive(Default)]
pub(crate) struct Input { draft: Option<(Field, Draft)>, drag: Option<Drag> }

impl Input {
    pub fn clear_draft(&mut self) { self.draft = None; }
    pub fn editing(&self) -> bool { self.draft.is_some() }
    pub fn dragging(&self) -> bool { self.drag.is_some() }
    pub fn invalid(&self) -> bool { self.draft.as_ref().is_some_and(|(_, draft)| draft.invalid) }
}

fn current(mix: &MixerEditor, app: &App, playing: bool, group: MixerGroupId) -> Option<MixerCompressorDef> {
    let authored = mix.group(group)?.compressor?;
    if playing { app.world.get_non_send::<AudioEngine>().and_then(|audio| audio.mixer_group_compressor(group)).or(Some(authored)) }
    else { Some(authored) }
}

fn set(mix: &mut MixerEditor, app: &mut App, playing: bool, group: MixerGroupId, value: MixerCompressorDef) -> Result<(), String> {
    if !mix.writable() || current(mix, app, playing, group).is_none_or(|old| old == value) { return Ok(()); }
    if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
        audio.set_mixer_group_compressor(group, value).map_err(|error| error.to_string())?;
    }
    if !playing {
        if mix.compressor_input.drag.is_some() {
            if let Some(item) = mix.asset.groups.iter_mut().find(|item| item.id == group) { item.compressor = Some(value); }
        } else {
            mix.edit(|asset| {
                if let Some(item) = asset.groups.iter_mut().find(|item| item.id == group) { item.compressor = Some(value); }
            })?;
        }
    }
    Ok(())
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("MixerCompressor") { return false; }
    let mix = &mut state.mixer;
    let group = mix.group;
    let playing = state.is_playing;
    if !mix.writable() || group == MixerGroupId::MASTER { return true; }
    mix.draft = None;
    let value = current(mix, app, playing, group);
    if let Some(field) = Field::ALL.into_iter().find(|field| field.id() == name) {
        if let Some(value) = value {
            let text = field.value(value).to_string();
            mix.compressor_input.draft = Some((field, Draft::new(text, true)));
            mix.focus_control(name);
        }
        return true;
    }
    mix.compressor_input.clear_draft();
    let result = match (name, value) {
        (ADD, None) | (REMOVE, Some(_)) if !playing => mix.edit(|asset| {
            if let Some(item) = asset.groups.iter_mut().find(|item| item.id == group) { item.compressor = (name == ADD).then(MixerCompressorDef::default); }
        }).and_then(|changed| {
            if changed { mix.sync(app)?; mix.focus_control(if name == ADD { BYPASS } else { ADD }); }
            Ok(())
        }),
        (BYPASS, Some(mut value)) => {
            mix.focus_control(BYPASS);
            value.bypass = !value.bypass;
            set(mix, app, playing, group, value)
        }
        _ => return true,
    };
    mix.notice = result.err();
    true
}

pub(super) fn is_slider(name: &str) -> bool { Field::ALL.into_iter().any(|field| field.slider() == name) }

pub(super) fn start_drag(name: &str, state: &mut EditorState, app: &App) -> bool {
    let Some(field) = Field::ALL.into_iter().find(|field| field.slider() == name) else { return false; };
    let mix = &mut state.mixer;
    if !mix.writable() || mix.compressor_input.drag.is_some() { return false; }
    let Some(value) = current(mix, app, state.is_playing, mix.group) else { return false; };
    state.focus_panel = FocusPanel::AudioMixer;
    mix.draft = None;
    mix.clear_insert_drafts();
    mix.focus_control(field.id());
    mix.compressor_input.drag = Some(Drag { group: mix.group, field, value, asset: (!state.is_playing).then(|| mix.asset.clone()) });
    true
}

pub(super) fn set_slider(name: &str, fraction: f32, state: &mut EditorState, app: &mut App) -> bool {
    let Some(field) = Field::ALL.into_iter().find(|field| field.slider() == name) else { return false; };
    let mix = &mut state.mixer;
    let Some(drag) = mix.compressor_input.drag.as_ref().filter(|drag| drag.field == field) else { return true; };
    let group = drag.group;
    if let Some(mut value) = current(mix, app, state.is_playing, group) {
        let (min, max) = field.range();
        let step = field.step();
        let fraction = f64::from(fraction.clamp(0.0, 1.0));
        let snapped = if fraction == 1.0 { max } else { (min + (fraction * (max - min) / step).round() * step).clamp(min, max) };
        field.set(&mut value, snapped as f32);
        mix.notice = set(mix, app, state.is_playing, group, value).err();
    }
    true
}

pub(super) fn finish_drag(mix: &mut MixerEditor, app: &mut App, playing: bool, cancel: bool) -> bool {
    let Some(drag) = mix.compressor_input.drag.take() else { return false; };
    if cancel {
        if let Some(asset) = drag.asset { mix.asset = asset; }
        if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
            mix.notice = audio.set_mixer_group_compressor(drag.group, drag.value).err().map(|error| error.to_string());
        }
    } else if !playing && let Some(asset) = drag.asset { mix.record(asset); }
    true
}

pub(super) fn key(input: &EditorKeyInput<'_>, state: &mut EditorState, app: &mut App) -> bool {
    edit_key(input, false, state, app)
}

pub(super) fn is_number(name: &str) -> bool { Field::ALL.into_iter().any(|field| field.id() == name) }

pub(super) fn paste(text: &str, state: &mut EditorState, app: &mut App) -> bool {
    edit_key(&EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) }, true, state, app)
}

fn edit_key(input: &EditorKeyInput<'_>, paste: bool, state: &mut EditorState, app: &mut App) -> bool {
    let mix = &mut state.mixer;
    let Some(field) = Field::ALL.into_iter().find(|field| Some(field.id()) == mix.focus.as_deref()) else { return false; };
    let group = mix.group;
    let playing = state.is_playing;
    let Some(mut value) = current(mix, app, playing, group).filter(|_| mix.writable()) else { return false; };
    if input.code == Some(KeyCode::Tab) { mix.compressor_input.clear_draft(); return false; }
    if input.code == Some(KeyCode::Escape) && mix.compressor_input.editing() { mix.compressor_input.clear_draft(); return true; }
    if let Some((_, draft)) = &mut mix.compressor_input.draft {
        let (min, max) = field.range();
        match input.code {
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                let text = draft.text().trim();
                let decimal = text.trim_start_matches(['+', '-']);
                let number = decimal.bytes().all(|ch| ch.is_ascii_digit() || ch == b'.').then(|| text.parse::<f64>().ok()).flatten();
                let Some(number) = number.filter(|number| (min..=max).contains(number)) else {
                    draft.invalid = true;
                    mix.reveal_focus = true;
                    return true;
                };
                field.set(&mut value, number as f32);
                mix.compressor_input.clear_draft();
                mix.notice = set(mix, app, playing, group, value).err();
            }
            _ => draft.edit_unbounded(input),
        }
        return true;
    }
    if matches!(input.code, Some(KeyCode::ArrowLeft | KeyCode::ArrowRight)) {
        let (min, max) = field.range();
        let step = if input.code == Some(KeyCode::ArrowLeft) { -field.step() } else { field.step() };
        let decimal = f64::from(field.value(value));
        let next = (decimal + step).clamp(min, max) as f32;
        if next != field.value(value) { field.set(&mut value, next); }
        mix.notice = set(mix, app, playing, group, value).err();
        return true;
    }
    if matches!(input.code, Some(KeyCode::Enter | KeyCode::NumpadEnter)) {
        mix.compressor_input.draft = Some((field, Draft::new(field.value(value).to_string(), true)));
        return true;
    }
    if let Some(text) = input.text.filter(|text| !text.is_empty() && (paste || !text.trim().is_empty() && text.bytes().all(|ch| ch.is_ascii_digit() || matches!(ch, b'.' | b'+' | b'-' | b' ')))) {
        mix.compressor_input.draft = Some((field, Draft::new(text.to_owned(), false)));
        return true;
    }
    false
}

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32, narrow: bool, group: &MixerGroupDef) {
    let mix = &state.mixer;
    let body = ui::column(tree, "MixerCompressorSection", width, 0.0);
    tree.add_child(parent, body);
    ui::wrapped_text(tree, body, "MixerCompressorTitle", "Compressor", width, pk::TEXT);
    ui::wrapped_text(tree, body, "MixerCompressorGroup", &format!("Group: {}", group.name), width, pk::TEXT);
    if group.id == MixerGroupId::MASTER {
        ui::wrapped_text(tree, body, "MixerCompressorState", "Compressor unavailable on Master", width, pk::DIM);
        return;
    }
    let value = current(mix, app, state.is_playing, group.id);
    let status = match value { None => "No Compressor", Some(value) if value.bypass => "Bypassed", _ => "Enabled" };
    ui::wrapped_text(tree, body, "MixerCompressorState", status, width, pk::TEXT);
    ui::wrapped_text(tree, body, "MixerCompressorShared", "Shared across all snapshots", width, pk::DIM);
    let live = mix.writable();
    let structural = live && !state.is_playing;
    if let Some(reason) = mix.blocked() {
        ui::wrapped_text(tree, body, "MixerCompressorMode", "Read-only", width, pk::WARN);
        ui::wrapped_text(tree, body, "MixerCompressorLockReason", reason, width, pk::WARN);
    }
    else if state.is_playing { ui::wrapped_text(tree, body, "MixerCompressorMode", "Temporary in Play · Reverts on Stop", width, pk::PINK); }
    let Some(value) = value else {
        button(tree, state, body, ADD, "+ Add Compressor", if narrow { width } else { width.min(156.0) }, pk::PINK, structural);
        return;
    };
    button(tree, state, body, BYPASS, if value.bypass { "[x] Bypass" } else { "[ ] Bypass" }, if narrow { width } else { width.min(156.0) }, pk::TEXT, live);
    for field in Field::ALL { parameter(tree, state, body, width, narrow, live, field, value); }
    button(tree, state, body, REMOVE, "Remove Compressor", if narrow { width } else { width.min(156.0) }, pk::ERR, structural);
}

fn parameter(tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, narrow: bool, enabled: bool, field: Field, value: MixerCompressorDef) {
    let line = row(tree, body, &format!("{}Row", field.id()), 4.0);
    let label_width = 70.0;
    let unit_width = 34.0;
    let number_width = if narrow { (width - label_width - unit_width - 8.0).max(1.0) } else { 88.0 };
    let slider_width = if narrow { width } else { (width - label_width - number_width - unit_width - 12.0).max(1.0) };
    let heading = ui::column(tree, &format!("{}LabelBox", field.id()), label_width, 0.0);
    tree.add_child(line, heading);
    ui::text(tree, heading, &format!("{}Label", field.id()), field.label(), pk::TEXT, false);
    let draft = state.mixer.compressor_input.draft.as_ref().filter(|(active, _)| *active == field && enabled).map(|(_, draft)| draft);
    let (min, max) = field.range();
    let fraction = ((f64::from(field.value(value)) - min) / (max - min)) as f32;
    if !narrow { super::audio_mixer_panel::parameter_slider(tree, line, field.slider(), slider_width, 24.0, fraction, enabled); }
    let number = if draft.is_some() { String::new() } else { field.value(value).to_string() };
    let number_box = button(tree, state, line, field.id(), &number, number_width, pk::TEXT, enabled);
    let style = tree.get(number_box).unwrap().style;
    tree.set_style(number_box, me_ui::UiStyle { clip_children: true, ..style });
    if let Some(draft) = draft {
        let [left, _, right, _] = style.pad.unwrap_or_default();
        let label = tree.get(number_box).unwrap().children[0];
        let label = tree.get_mut(label).unwrap();
        if let me_ui::WidgetKind::Label { text, font_size } = &mut label.kind {
            let width = number_width - left - right;
            *text = draft.display_fitting(|text| crate::kit::measure(text, *font_size, label.style.font) <= width);
            label.style.ellipsis = false;
        }
    }
    let unit = ui::column(tree, &format!("{}UnitBox", field.id()), unit_width, 0.0);
    tree.add_child(line, unit);
    ui::text(tree, unit, &format!("{}Unit", field.id()), field.unit(), pk::TEXT, false);
    if narrow { super::audio_mixer_panel::parameter_slider(tree, body, field.slider(), slider_width, 24.0, fraction, enabled); }
    if draft.is_some_and(|draft| draft.invalid) {
        ui::wrapped_text(tree, body, &format!("{}Error", field.id()), field.error(), width, pk::ERR);
    }
}
