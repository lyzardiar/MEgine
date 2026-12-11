//! Low Pass controls and transactions for the shared Mixer panel.

use crate::{audio_mixer_actions::MixerEditor, audio_mixer_number::Draft, audio_mixer_panel::{button, parameter_slider, row}, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, audio::importer_ui as ui}, theme_ext::pk};
use me_app::App;
use me_audio::AudioEngine;
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupDef, MixerGroupId, MixerLowPassDef};
use me_ui::{UiNodeId, UiTree};
use winit::keyboard::KeyCode;

pub(super) const ADD: &str = "MixerLowPassAdd";
pub(super) const BYPASS: &str = "MixerLowPassBypass";
pub(super) const CUTOFF: &str = "MixerLowPassCutoff";
pub(super) const SLIDER: &str = "MixerLowPassSlider";
pub(super) const REMOVE: &str = "MixerLowPassRemove";
pub(super) const ERROR: &str = "Enter a number from 20 to 20000 Hz";
const MIN: f32 = 20.0;
const MAX: f32 = 20_000.0;

struct Drag { group: MixerGroupId, original: MixerLowPassDef, asset: Option<AudioMixerAsset> }

#[derive(Default)]
pub(crate) struct Input { draft: Option<Draft>, drag: Option<Drag> }

impl Input {
    pub fn clear_draft(&mut self) { self.draft = None; }
}

fn current(mix: &MixerEditor, app: &App, playing: bool, group: MixerGroupId) -> Option<MixerLowPassDef> {
    let authored = mix.group(group)?.low_pass?;
    if playing { app.world.get_non_send::<AudioEngine>().and_then(|audio| audio.mixer_group_low_pass(group)).or(Some(authored)) }
    else { Some(authored) }
}

fn update(asset: &mut AudioMixerAsset, group: MixerGroupId, value: Option<MixerLowPassDef>) {
    if let Some(item) = asset.groups.iter_mut().find(|item| item.id == group) { item.low_pass = value; }
}

fn set(mix: &mut MixerEditor, app: &mut App, playing: bool, group: MixerGroupId, value: MixerLowPassDef) -> Result<(), String> {
    if !mix.writable() || current(mix, app, playing, group).is_none_or(|old| old == value) { return Ok(()); }
    if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
        audio.set_mixer_group_low_pass(group, value).map_err(|error| error.to_string())?;
    }
    if !playing {
        if mix.low_pass_input.drag.is_some() { update(&mut mix.asset, group, Some(value)); }
        else { mix.edit(|asset| update(asset, group, Some(value)))?; }
    }
    Ok(())
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(name, ADD | BYPASS | CUTOFF | REMOVE) { return false; }
    let mix = &mut state.mixer;
    let group = mix.group;
    if !mix.writable() || group == MixerGroupId::MASTER || mix.low_pass_input.drag.is_some() { return true; }
    mix.draft = None;
    mix.low_pass_input.clear_draft();
    let value = current(mix, app, state.is_playing, group);
    let result = match (name, value) {
        (CUTOFF, Some(value)) => {
            mix.low_pass_input.draft = Some(Draft::new(value.cutoff_hz.to_string(), true));
            mix.focus_control(CUTOFF);
            Ok(())
        }
        (ADD, None) | (REMOVE, Some(_)) if !state.is_playing => {
            mix.edit(|asset| update(asset, group, (name == ADD).then(MixerLowPassDef::default))).and_then(|changed| {
                if changed { mix.sync(app)?; mix.focus_control(if name == ADD { BYPASS } else { ADD }); }
                Ok(())
            })
        }
        (BYPASS, Some(mut value)) => {
            mix.focus_control(BYPASS);
            value.bypass = !value.bypass;
            set(mix, app, state.is_playing, group, value)
        }
        _ => return true,
    };
    mix.notice = result.err();
    true
}

pub(super) fn start_drag(name: &str, state: &mut EditorState, app: &App) -> bool {
    if name != SLIDER { return false; }
    let mix = &mut state.mixer;
    if !mix.writable() || mix.low_pass_input.drag.is_some() { return false; }
    let Some(original) = current(mix, app, state.is_playing, mix.group) else { return false; };
    state.focus_panel = FocusPanel::AudioMixer;
    mix.draft = None;
    mix.clear_insert_drafts();
    mix.focus_control(CUTOFF);
    mix.low_pass_input.drag = Some(Drag { group: mix.group, original, asset: (!state.is_playing).then(|| mix.asset.clone()) });
    true
}

pub(super) fn set_slider(name: &str, fraction: f32, state: &mut EditorState, app: &mut App) -> bool {
    if name != SLIDER { return false; }
    let mix = &mut state.mixer;
    let Some(drag) = &mix.low_pass_input.drag else { return true; };
    let group = drag.group;
    if let Some(mut value) = current(mix, app, state.is_playing, group) {
        value.cutoff_hz = (MIN * (MAX / MIN).powf(fraction.clamp(0.0, 1.0))).round();
        mix.notice = set(mix, app, state.is_playing, group, value).err();
    }
    true
}

pub(super) fn finish_drag(mix: &mut MixerEditor, app: &mut App, cancel: bool) -> bool {
    let Some(drag) = mix.low_pass_input.drag.take() else { return false; };
    if cancel {
        if let Some(asset) = drag.asset { mix.asset = asset; }
        if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
            mix.notice = audio.set_mixer_group_low_pass(drag.group, drag.original).err().map(|error| error.to_string());
        }
    } else if let Some(asset) = drag.asset { mix.record(asset); }
    true
}

pub(super) fn key(input: &EditorKeyInput<'_>, state: &mut EditorState, app: &mut App) -> bool {
    let mix = &mut state.mixer;
    if mix.focus.as_deref() != Some(CUTOFF) || !mix.writable() { return false; }
    let group = mix.group;
    let playing = state.is_playing;
    let Some(mut value) = current(mix, app, playing, group) else { return false; };
    if mix.low_pass_input.drag.is_some() { return true; }
    if input.code == Some(KeyCode::Tab) { mix.low_pass_input.clear_draft(); return false; }
    if let Some(draft) = &mut mix.low_pass_input.draft {
        match input.code {
            Some(KeyCode::Escape) => mix.low_pass_input.clear_draft(),
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                let Some(number) = parse_cutoff(draft.text()) else { draft.invalid = true; return true; };
                value.cutoff_hz = number;
                mix.low_pass_input.clear_draft();
                mix.notice = set(mix, app, playing, group, value).err();
            }
            _ => draft.edit(input),
        }
        return true;
    }
    if let Some(step) = match input.code {
        Some(KeyCode::ArrowLeft | KeyCode::ArrowDown) => Some(-1.0),
        Some(KeyCode::ArrowRight | KeyCode::ArrowUp) => Some(1.0),
        _ => None,
    } {
        value.cutoff_hz = (value.cutoff_hz + step).clamp(MIN, MAX);
        mix.notice = set(mix, app, playing, group, value).err();
        return true;
    }
    if let Some(text) = input.text.filter(|text| !text.is_empty() && text.bytes().all(decimal_byte)) {
        mix.low_pass_input.draft = Some(Draft::new(text.chars().take(32).collect(), false));
        return true;
    }
    false
}

fn decimal_byte(ch: u8) -> bool { ch.is_ascii_digit() || matches!(ch, b'.' | b'+' | b'-') }

fn parse_cutoff(text: &str) -> Option<f32> {
    if !text.bytes().all(decimal_byte) { return None; }
    let number = text.parse::<f64>().ok()?;
    (f64::from(MIN)..=f64::from(MAX)).contains(&number).then_some(number as f32)
}

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32, narrow: bool, group: &MixerGroupDef) {
    let mix = &state.mixer;
    let body = ui::column(tree, "MixerLowPassSection", width, 0.0);
    tree.add_child(parent, body);
    ui::wrapped_text(tree, body, "MixerLowPassTitle", "Low Pass", width, pk::TEXT);
    ui::wrapped_text(tree, body, "MixerLowPassGroup", &format!("Group: {}", group.name), width, pk::TEXT);
    if group.id == MixerGroupId::MASTER {
        ui::wrapped_text(tree, body, "MixerLowPassState", "Low Pass unavailable on Master", width, pk::DIM);
        if !mix.writable() { ui::wrapped_text(tree, body, "MixerLowPassMode", "Read-only", width, pk::WARN); }
        return;
    }
    let value = current(mix, app, state.is_playing, group.id);
    let status = match value { None => "No Low Pass", Some(value) if value.bypass => "Bypassed", _ => "Enabled" };
    ui::wrapped_text(tree, body, "MixerLowPassState", status, width, pk::TEXT);
    ui::wrapped_text(tree, body, "MixerLowPassShared", "Shared across all snapshots", width, pk::DIM);
    let live = mix.writable();
    let structural = live && !state.is_playing;
    if !live { ui::wrapped_text(tree, body, "MixerLowPassMode", "Read-only", width, pk::WARN); }
    else if state.is_playing && value.is_some() { ui::wrapped_text(tree, body, "MixerLowPassMode", "Temporary in Play · Reverts on Stop", width, pk::PINK); }
    let Some(value) = value else {
        button(tree, state, body, ADD, "+ Add Low Pass", width.min(144.0), pk::PINK, structural);
        return;
    };
    button(tree, state, body, BYPASS, if value.bypass { "[x] Bypass" } else { "[ ] Bypass" }, width.min(144.0), pk::TEXT, live);
    cutoff(tree, state, body, width, narrow, live, value.cutoff_hz);
    button(tree, state, body, REMOVE, "Remove Low Pass", width.min(144.0), pk::ERR, structural);
}

fn cutoff(tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, narrow: bool, enabled: bool, cutoff_hz: f32) {
    let line = row(tree, body, "MixerLowPassCutoffRow", 4.0);
    let heading = ui::column(tree, "MixerLowPassCutoffLabelBox", 44.0, 0.0);
    tree.add_child(line, heading);
    ui::text(tree, heading, "MixerLowPassCutoffLabel", "Cutoff", pk::TEXT, false);
    let draft = state.mixer.low_pass_input.draft.as_ref().filter(|_| enabled);
    let number = draft.map_or_else(|| cutoff_hz.to_string(), Draft::display);
    let fraction = (cutoff_hz / MIN).ln() / (MAX / MIN).ln();
    if !narrow { parameter_slider(tree, line, SLIDER, (width - 184.0).max(1.0), 24.0, fraction, enabled); }
    button(tree, state, line, CUTOFF, &number, (width - 76.0).clamp(1.0, 104.0), pk::TEXT, enabled);
    let unit = ui::column(tree, "MixerLowPassCutoffUnitBox", 24.0, 0.0);
    tree.add_child(line, unit);
    ui::text(tree, unit, "MixerLowPassCutoffUnit", "Hz", pk::TEXT, false);
    if narrow { parameter_slider(tree, body, SLIDER, width, 24.0, fraction, enabled); }
    if draft.is_some_and(|draft| draft.invalid) { ui::wrapped_text(tree, body, "MixerLowPassCutoffError", ERROR, width, pk::ERR); }
}
