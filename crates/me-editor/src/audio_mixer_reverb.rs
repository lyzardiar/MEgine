//! Mixer reverb controls and their authoring gestures.

use crate::{audio_mixer_actions::MixerEditor, audio_mixer_panel::{button, row}, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, audio::importer_ui as ui}, theme_ext::pk};
use me_app::App;
use me_audio::AudioEngine;
use me_project::audio_mixer::{AudioMixerAsset, MixerGroupDef, MixerGroupId, MixerReverbDef};
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

const ADD: &str = "MixerReverbAdd";
const BYPASS: &str = "MixerReverbBypass";
const REMOVE: &str = "MixerReverbRemove";

#[derive(Clone, Copy, PartialEq)]
enum Field { Wet, Decay }

impl Field {
    const ALL: [Self; 2] = [Self::Wet, Self::Decay];
    fn id(self) -> &'static str { match self { Self::Wet => "MixerReverbWet", Self::Decay => "MixerReverbDecay" } }
    fn slider(self) -> &'static str { match self { Self::Wet => "MixerReverbSliderWet", Self::Decay => "MixerReverbSliderDecay" } }
    fn label(self) -> &'static str { match self { Self::Wet => "Wet", Self::Decay => "Decay (s)" } }
    fn unit(self) -> &'static str { match self { Self::Wet => "%", Self::Decay => " s" } }
    fn error(self) -> &'static str { match self { Self::Wet => "Enter a number from 0 to 100%", Self::Decay => "Enter a number from 0.2 to 5.0 s" } }
    fn range(self) -> (f32, f32) { match self { Self::Wet => (0.0, 100.0), Self::Decay => (0.2, 5.0) } }
    fn step(self) -> f64 { match self { Self::Wet => 1.0, Self::Decay => 0.1 } }
    fn value(self, reverb: MixerReverbDef) -> f32 { match self { Self::Wet => reverb.wet * 100.0, Self::Decay => reverb.decay_seconds } }
    fn display(self, reverb: MixerReverbDef) -> String {
        let value = self.value(reverb);
        if value > 0.0 && value < 0.00001 { format!("{value:e}") } else { value.to_string() }
    }
    fn set(self, reverb: &mut MixerReverbDef, value: f32) {
        match self { Self::Wet => reverb.wet = value / 100.0, Self::Decay => reverb.decay_seconds = value }
    }
}

struct Draft { field: Field, text: String, cursor: usize, select_all: bool, invalid: bool }
struct Drag { group: MixerGroupId, field: Field, value: MixerReverbDef, asset: Option<AudioMixerAsset> }

#[derive(Default)]
pub(crate) struct Input { draft: Option<Draft>, drag: Option<Drag> }

impl Input {
    pub fn clear_draft(&mut self) { self.draft = None; }
}

pub(super) fn pointer_target(tree: &UiTree, state: &mut EditorState, [x, y]: [f32; 2]) -> String {
    let target = crate::controls_ctx::hover_name(tree, x, y);
    if state.mixer.focus.as_deref() != Some(target.as_str()) { state.mixer.reverb_input.clear_draft(); }
    target
}

fn current(mix: &MixerEditor, app: &App, playing: bool, group: MixerGroupId) -> Option<MixerReverbDef> {
    let authored = mix.group(group)?.reverb?;
    if playing { app.world.get_non_send::<AudioEngine>().and_then(|audio| audio.mixer_group_reverb(group)).or(Some(authored)) }
    else { Some(authored) }
}

fn set(mix: &mut MixerEditor, app: &mut App, playing: bool, group: MixerGroupId, value: MixerReverbDef) -> Result<(), String> {
    if !mix.writable() || current(mix, app, playing, group).is_none_or(|old| old == value) { return Ok(()); }
    if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
        audio.set_mixer_group_reverb(group, value).map_err(|error| error.to_string())?;
    }
    if !playing {
        if mix.reverb_input.drag.is_some() {
            if let Some(item) = mix.asset.groups.iter_mut().find(|item| item.id == group) { item.reverb = Some(value); }
        } else {
            mix.edit(|asset| {
                if let Some(item) = asset.groups.iter_mut().find(|item| item.id == group) { item.reverb = Some(value); }
            })?;
        }
    }
    Ok(())
}

fn focus(mix: &mut MixerEditor, id: &str) {
    mix.focus = Some(id.into());
    mix.reveal_focus = true;
}

pub(super) fn focus_group(state: &mut EditorState) {
    let selection = if state.mixer.focus_order.borrow().iter().any(|id| id.starts_with("MixerSelectGroup_")) { "MixerSelectGroup_" } else { "MixerStripSelect_" };
    let id = format!("{selection}{}", state.mixer.group.0);
    focus(&mut state.mixer, &id);
}

pub(super) fn mode_changed(state: &mut EditorState) {
    state.mixer.reverb_input.clear_draft();
    if state.mixer.focus.as_deref().is_some_and(|id| id.starts_with("MixerReverb")) { focus_group(state); }
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("MixerReverb") { return false; }
    let mix = &mut state.mixer;
    let group = mix.group;
    let playing = state.is_playing;
    if !mix.writable() || group == MixerGroupId::MASTER { return true; }
    mix.draft = None;
    let value = current(mix, app, playing, group);
    if let Some(field) = Field::ALL.into_iter().find(|field| field.id() == name) {
        if let Some(value) = value {
            let text = field.display(value);
            mix.reverb_input.draft = Some(Draft { field, cursor: text.len(), text, select_all: true, invalid: false });
            focus(mix, name);
        }
        return true;
    }
    mix.reverb_input.clear_draft();
    let result = match (name, value) {
        (ADD, None) | (REMOVE, Some(_)) if !playing => mix.edit(|asset| {
            if let Some(item) = asset.groups.iter_mut().find(|item| item.id == group) { item.reverb = (name == ADD).then(MixerReverbDef::default); }
        }).and_then(|changed| {
            if changed { mix.sync(app)?; focus(mix, if name == ADD { BYPASS } else { ADD }); }
            Ok(())
        }),
        (BYPASS, Some(mut value)) => {
            focus(mix, BYPASS);
            value.bypass = !value.bypass;
            set(mix, app, playing, group, value)
        }
        _ => return true,
    };
    mix.notice = result.err();
    true
}

pub(super) fn mixer_slider(name: &str) -> bool { name.starts_with("MixerFader_") || Field::ALL.into_iter().any(|field| field.slider() == name) }

pub(super) fn start_drag(name: &str, state: &mut EditorState, app: &App) -> bool {
    let Some(field) = Field::ALL.into_iter().find(|field| field.slider() == name) else { return false; };
    let mix = &mut state.mixer;
    if !mix.writable() || mix.reverb_input.drag.is_some() { return false; }
    let Some(value) = current(mix, app, state.is_playing, mix.group) else { return false; };
    state.focus_panel = FocusPanel::AudioMixer;
    mix.draft = None;
    mix.reverb_input.clear_draft();
    focus(mix, field.id());
    mix.reverb_input.drag = Some(Drag { group: mix.group, field, value, asset: (!state.is_playing).then(|| mix.asset.clone()) });
    true
}

pub(super) fn set_slider(name: &str, fraction: f32, state: &mut EditorState, app: &mut App) -> bool {
    let Some(field) = Field::ALL.into_iter().find(|field| field.slider() == name) else { return false; };
    let mix = &mut state.mixer;
    let Some(drag) = mix.reverb_input.drag.as_ref().filter(|drag| drag.field == field) else { return true; };
    let group = drag.group;
    if let Some(mut value) = current(mix, app, state.is_playing, group) {
        let (min, max) = field.range();
        field.set(&mut value, min + fraction.clamp(0.0, 1.0) * (max - min));
        mix.notice = set(mix, app, state.is_playing, group, value).err();
    }
    true
}

pub(super) fn finish_drag(mix: &mut MixerEditor, app: &mut App, playing: bool, cancel: bool) -> bool {
    let Some(drag) = mix.reverb_input.drag.take() else { return false; };
    if cancel {
        if let Some(asset) = drag.asset { mix.asset = asset; }
        if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
            mix.notice = audio.set_mixer_group_reverb(drag.group, drag.value).err().map(|error| error.to_string());
        }
    } else if !playing && let Some(asset) = drag.asset { mix.record(asset); }
    true
}

pub(super) fn key(input: &EditorKeyInput<'_>, state: &mut EditorState, app: &mut App) -> bool {
    let mix = &mut state.mixer;
    let Some(field) = Field::ALL.into_iter().find(|field| Some(field.id()) == mix.focus.as_deref()) else { return false; };
    let group = mix.group;
    let playing = state.is_playing;
    let Some(mut value) = current(mix, app, playing, group).filter(|_| mix.writable()) else { return false; };
    if input.code == Some(KeyCode::Tab) { mix.reverb_input.clear_draft(); return false; }
    if input.code == Some(KeyCode::Escape) && mix.reverb_input.draft.is_some() { mix.reverb_input.clear_draft(); return true; }
    if let Some(draft) = &mut mix.reverb_input.draft {
        let (min, max) = field.range();
        match input.code {
            Some(KeyCode::Enter) => {
                let Some(number) = draft.text.parse::<f32>().ok().filter(|number| (min..=max).contains(number)) else {
                    draft.invalid = true;
                    return true;
                };
                if number != field.display(value).parse::<f32>().unwrap_or(f32::NAN) { field.set(&mut value, number); }
                mix.reverb_input.clear_draft();
                mix.notice = set(mix, app, playing, group, value).err();
            }
            Some(KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End) => {
                draft.cursor = match input.code {
                    Some(KeyCode::Home) => 0,
                    Some(KeyCode::End) => draft.text.len(),
                    Some(KeyCode::ArrowLeft) => if draft.select_all { 0 } else { draft.cursor.saturating_sub(1) },
                    _ => if draft.select_all { draft.text.len() } else { (draft.cursor + 1).min(draft.text.len()) },
                };
                draft.select_all = false;
            }
            Some(KeyCode::Backspace | KeyCode::Delete) => {
                if draft.select_all { draft.text.clear(); draft.cursor = 0; draft.select_all = false; }
                else if input.code == Some(KeyCode::Backspace) && draft.cursor > 0 { draft.cursor -= 1; draft.text.remove(draft.cursor); }
                else if input.code == Some(KeyCode::Delete) && draft.cursor < draft.text.len() { draft.text.remove(draft.cursor); }
            }
            _ => if let Some(text) = input.text {
                if draft.select_all { draft.text.clear(); draft.cursor = 0; draft.select_all = false; }
                for ch in text.chars().filter(|ch| ch.is_ascii() && !ch.is_ascii_control()).take(32usize.saturating_sub(draft.text.len())) {
                    draft.text.insert(draft.cursor, ch); draft.cursor += 1;
                }
            },
        }
        return true;
    }
    if matches!(input.code, Some(KeyCode::ArrowLeft | KeyCode::ArrowRight)) {
        let (min, max) = field.range();
        let step = if input.code == Some(KeyCode::ArrowLeft) { -field.step() } else { field.step() };
        let decimal = field.display(value).parse::<f64>().unwrap_or_else(|_| f64::from(field.value(value)));
        let next = (decimal + step).clamp(f64::from(min), f64::from(max)) as f32;
        if next != field.value(value) { field.set(&mut value, next); }
        mix.notice = set(mix, app, playing, group, value).err();
        return true;
    }
    if let Some(text) = input.text.filter(|text| !text.is_empty() && text.bytes().all(|ch| ch.is_ascii_digit() || ch == b'.')) {
        let text: String = text.chars().take(32).collect();
        mix.reverb_input.draft = Some(Draft { field, cursor: text.len(), text, select_all: false, invalid: false });
        return true;
    }
    false
}

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32, narrow: bool, group: &MixerGroupDef) {
    let mix = &state.mixer;
    let body = ui::column(tree, "MixerReverbSection", width, 0.0);
    tree.add_child(parent, body);
    ui::wrapped_text(tree, body, "MixerReverbTitle", "Reverb", width, pk::TEXT);
    ui::wrapped_text(tree, body, "MixerReverbGroup", &format!("Group: {}", group.name), width, pk::TEXT);
    if group.id == MixerGroupId::MASTER {
        ui::wrapped_text(tree, body, "MixerReverbState", "Reverb unavailable on Master", width, pk::DIM);
        return;
    }
    let value = current(mix, app, state.is_playing, group.id);
    let status = match value { None => "No Reverb", Some(value) if value.bypass => "Bypassed", _ => "Enabled" };
    ui::wrapped_text(tree, body, "MixerReverbState", status, width, pk::TEXT);
    ui::wrapped_text(tree, body, "MixerReverbShared", "Shared across all snapshots", width, pk::DIM);
    let live = mix.writable();
    let structural = live && !state.is_playing;
    if !live { ui::wrapped_text(tree, body, "MixerReverbMode", "Read-only", width, pk::WARN); }
    else if state.is_playing { ui::wrapped_text(tree, body, "MixerReverbMode", "Temporary in Play · Reverts on Stop", width, pk::PINK); }
    let Some(value) = value else {
        button(tree, state, body, ADD, "+ Add Reverb", width.min(144.0), pk::PINK, structural);
        return;
    };
    button(tree, state, body, BYPASS, if value.bypass { "[x] Bypass" } else { "[ ] Bypass" }, width.min(144.0), pk::TEXT, live);
    for field in Field::ALL { parameter(tree, state, body, width, narrow, live, field, value); }
    button(tree, state, body, REMOVE, "Remove Reverb", width.min(144.0), pk::ERR, structural);
}

fn parameter(tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, narrow: bool, enabled: bool, field: Field, value: MixerReverbDef) {
    let line = row(tree, body, &format!("{}Row", field.id()), 4.0);
    let heading = ui::column(tree, &format!("{}LabelBox", field.id()), width.min(76.0), 0.0);
    tree.add_child(line, heading);
    ui::text(tree, heading, &format!("{}Label", field.id()), field.label(), pk::TEXT, false);
    let draft = state.mixer.reverb_input.draft.as_ref().filter(|draft| draft.field == field && enabled);
    let number = if let Some(draft) = draft {
        if draft.select_all { draft.text.clone() } else { format!("{}▏{}", &draft.text[..draft.cursor], &draft.text[draft.cursor..]) }
    } else { field.display(value) };
    let (min, max) = field.range();
    let slider_width = if narrow { width } else { (width - 192.0).max(1.0) };
    if !narrow { slider(tree, line, field, slider_width, (field.value(value) - min) / (max - min), enabled); }
    button(tree, state, line, field.id(), &number, if narrow { (width - 108.0).max(1.0) } else { 80.0 }, pk::TEXT, enabled);
    let unit = ui::column(tree, &format!("{}UnitBox", field.id()), 24.0, 0.0);
    tree.add_child(line, unit);
    ui::text(tree, unit, &format!("{}Unit", field.id()), field.unit(), pk::TEXT, false);
    if narrow { slider(tree, body, field, slider_width, (field.value(value) - min) / (max - min), enabled); }
    if draft.is_some_and(|draft| draft.invalid) {
        ui::wrapped_text(tree, body, &format!("{}Error", field.id()), field.error(), width, pk::ERR);
    }
}

fn slider(tree: &mut UiTree, parent: UiNodeId, field: Field, width: f32, fraction: f32, enabled: bool) {
    let id = field.slider();
    let bar = tree.spawn(id, if enabled { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel }, UiStyle {
        width: Some(width), height: Some(20.0), flex_shrink: 0.0, fill_color: pk::ZEBRA, ..Default::default()
    });
    ui::thin(tree, bar, format!("{id}::Track"), 0.0, 8.0, width, 4.0, pk::INPUT_BORDER);
    ui::thin(tree, bar, format!("{id}::Thumb"), fraction.clamp(0.0, 1.0) * (width - 4.0).max(0.0), 4.0, 4.0, 12.0, if enabled { pk::PINK } else { pk::DIM });
    tree.add_child(parent, bar);
}
