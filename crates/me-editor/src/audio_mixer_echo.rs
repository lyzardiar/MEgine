//! Echo insert authoring and pointer/keyboard gestures shared by both Mixer views.

use crate::{audio_mixer_actions::MixerEditor, audio_mixer_number::Draft, audio_mixer_panel::{button, parameter_slider, row}, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, audio::importer_ui as ui}, theme_ext::pk};
use me_app::App;
use me_audio::AudioEngine;
use me_project::audio_mixer::{MixerEchoDef, MixerGroupDef, MixerGroupId};
use me_ui::{UiNodeId, UiTree};
use winit::keyboard::KeyCode;

pub(super) const ADD: &str = "MixerEchoAdd";
pub(super) const BYPASS: &str = "MixerEchoBypass";
pub(super) const REMOVE: &str = "MixerEchoRemove";

#[derive(Clone, Copy, PartialEq)]
enum Field { Delay, Feedback, Wet }

impl Field {
    const ALL: [Self; 3] = [Self::Delay, Self::Feedback, Self::Wet];
    fn id(self) -> &'static str { match self { Self::Delay => "MixerEchoDelay", Self::Feedback => "MixerEchoFeedback", Self::Wet => "MixerEchoWet" } }
    fn slider(self) -> &'static str { match self { Self::Delay => "MixerEchoSliderDelay", Self::Feedback => "MixerEchoSliderFeedback", Self::Wet => "MixerEchoSliderWet" } }
    fn label(self) -> &'static str { match self { Self::Delay => "Delay", Self::Feedback => "Feedback", Self::Wet => "Wet" } }
    fn unit(self) -> &'static str { if self == Self::Delay { "ms" } else { "%" } }
    fn error(self) -> &'static str { match self { Self::Delay => "Enter a number from 1 to 2000 ms", Self::Feedback => "Enter a number from 0 to 95%", Self::Wet => "Enter a number from 0 to 100%" } }
    fn range(self) -> (f64, f64) { match self { Self::Delay => (1.0, 2000.0), Self::Feedback => (0.0, 95.0), Self::Wet => (0.0, 100.0) } }
    fn display(self, echo: MixerEchoDef) -> String {
        let ratio = match self { Self::Delay => return echo.delay_ms.to_string(), Self::Feedback => echo.feedback, Self::Wet => echo.wet };
        let decimal = ratio.to_string();
        let precision = decimal.split_once('.').map_or(0, |(_, digits)| digits.len().saturating_sub(2));
        format!("{:.*}", precision, decimal.parse::<f64>().unwrap() * 100.0)
    }
    fn set(self, echo: &mut MixerEchoDef, displayed: f64) {
        match self {
            Self::Delay => echo.delay_ms = displayed as f32,
            Self::Feedback => echo.feedback = (displayed / 100.0) as f32,
            Self::Wet => echo.wet = (displayed / 100.0) as f32,
        }
    }
    fn fraction(self, echo: MixerEchoDef) -> f32 {
        let (min, max) = self.range();
        let number = match self { Self::Delay => f64::from(echo.delay_ms), Self::Feedback => f64::from(echo.feedback) * 100.0, Self::Wet => f64::from(echo.wet) * 100.0 };
        ((number - min) / (max - min)) as f32
    }
    fn slider_field(name: &str) -> Option<Self> { Self::ALL.into_iter().find(|field| field.slider() == name) }
}

struct Drag { group: MixerGroupId, field: Field, before: MixerEchoDef, preview: MixerEchoDef }

#[derive(Default)]
pub(crate) struct Input { draft: Option<(Field, Draft)>, drag: Option<Drag> }

impl Input {
    pub(super) fn clear_draft(&mut self) { self.draft = None; }
}

fn current(mix: &MixerEditor, app: &App, playing: bool, group: MixerGroupId) -> Option<MixerEchoDef> {
    let authored = mix.group(group)?.echo?;
    if let Some(drag) = mix.echo_input.drag.as_ref().filter(|drag| drag.group == group) { return Some(drag.preview); }
    if playing { return app.world.get_non_send::<AudioEngine>().and_then(|audio| audio.mixer_group_echo(group)).or(Some(authored)); }
    Some(authored)
}

fn hot_set(app: &mut App, group: MixerGroupId, value: MixerEchoDef) -> Result<(), String> {
    if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
        audio.set_mixer_group_echo(group, value).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn author(mix: &mut MixerEditor, group: MixerGroupId, value: Option<MixerEchoDef>) -> Result<bool, String> {
    mix.edit(|asset| {
        if let Some(item) = asset.groups.iter_mut().find(|item| item.id == group) { item.echo = value; }
    })
}

fn set(mix: &mut MixerEditor, app: &mut App, playing: bool, before: MixerEchoDef, value: MixerEchoDef) -> Result<(), String> {
    if before == value { return Ok(()); }
    let group = mix.group;
    hot_set(app, group, value)?;
    if !playing && let Err(error) = author(mix, group, Some(value)) {
        hot_set(app, group, before)?;
        return Err(error);
    }
    Ok(())
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with("MixerEcho") { return false; }
    let mix = &mut state.mixer;
    let group = mix.group;
    let playing = state.is_playing;
    if !mix.writable() || group == MixerGroupId::MASTER { return true; }
    mix.draft = None;
    let value = current(mix, app, playing, group);
    if let Some(field) = Field::ALL.into_iter().find(|field| field.id() == name) {
        if let Some(value) = value {
            mix.echo_input.draft = Some((field, Draft::new(field.display(value), true)));
            mix.focus_control(name);
        }
        return true;
    }
    let result = match (name, value) {
        (ADD, None) | (REMOVE, Some(_)) if !playing => author(mix, group, (name == ADD).then(MixerEchoDef::default)).and_then(|changed| {
            if changed { mix.sync(app)?; mix.focus_control(if name == ADD { BYPASS } else { ADD }); }
            Ok(())
        }),
        (BYPASS, Some(old)) => {
            mix.focus_control(BYPASS);
            set(mix, app, playing, old, MixerEchoDef { bypass: !old.bypass, ..old })
        }
        _ => return true,
    };
    mix.notice = result.err();
    true
}

pub(super) fn is_slider(name: &str) -> bool { Field::slider_field(name).is_some() }

pub(super) fn start_drag(name: &str, state: &mut EditorState, app: &App) -> bool {
    let Some(field) = Field::slider_field(name) else { return false; };
    let mix = &mut state.mixer;
    if !mix.writable() || mix.echo_input.drag.is_some() { return false; }
    let Some(value) = current(mix, app, state.is_playing, mix.group) else { return false; };
    state.focus_panel = FocusPanel::AudioMixer;
    mix.draft = None;
    mix.clear_insert_drafts();
    mix.focus_control(field.id());
    mix.echo_input.drag = Some(Drag { group: mix.group, field, before: value, preview: value });
    true
}

pub(super) fn set_slider(name: &str, fraction: f32, state: &mut EditorState, app: &mut App) -> bool {
    let Some(field) = Field::slider_field(name) else { return false; };
    let mix = &mut state.mixer;
    let Some(drag) = mix.echo_input.drag.as_mut().filter(|drag| drag.field == field) else { return true; };
    let (min, max) = field.range();
    let mut next = drag.preview;
    field.set(&mut next, (min + f64::from(fraction.clamp(0.0, 1.0)) * (max - min)).round());
    if next != drag.preview {
        mix.notice = hot_set(app, drag.group, next).map(|()| drag.preview = next).err();
    }
    true
}

pub(super) fn finish_drag(mix: &mut MixerEditor, app: &mut App, playing: bool, cancel: bool) -> bool {
    let Some(drag) = mix.echo_input.drag.take() else { return false; };
    if drag.preview == drag.before { return true; }
    if cancel || !mix.writable() {
        mix.notice = hot_set(app, drag.group, drag.before).err();
    } else if !playing && let Err(error) = author(mix, drag.group, Some(drag.preview)) {
        mix.notice = hot_set(app, drag.group, drag.before).err().or(Some(error));
    }
    true
}

pub(super) fn focus_region(name: &str) -> Option<String> {
    Field::ALL.into_iter().any(|field| field.id() == name).then(|| format!("{name}Parameter"))
}

pub(super) fn key(input: &EditorKeyInput<'_>, state: &mut EditorState, app: &mut App) -> bool {
    let mix = &mut state.mixer;
    let playing = state.is_playing;
    if mix.echo_input.drag.is_some() {
        if input.code == Some(KeyCode::Escape) { finish_drag(mix, app, playing, true); }
        return true;
    }
    let Some(field) = Field::ALL.into_iter().find(|field| Some(field.id()) == mix.focus.as_deref()) else { return false; };
    let Some(before) = current(mix, app, playing, mix.group).filter(|_| mix.writable()) else { return false; };
    let (min, max) = field.range();
    if let Some((_, draft)) = &mut mix.echo_input.draft {
        match input.code {
            Some(KeyCode::Tab) => { mix.echo_input.clear_draft(); return false; }
            Some(KeyCode::Escape) => mix.echo_input.clear_draft(),
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                let text = draft.text().trim();
                let number = text.bytes().all(|ch| ch.is_ascii_digit() || ch == b'.').then(|| text.parse::<f64>().ok()).flatten();
                let Some(number) = number.filter(|number| (min..=max).contains(number)) else {
                    draft.invalid = true;
                    mix.reveal_focus = true;
                    return true;
                };
                let mut value = before;
                if field.display(before).parse::<f64>().ok() != Some(number) { field.set(&mut value, number); }
                mix.echo_input.clear_draft();
                mix.notice = set(mix, app, playing, before, value).err();
            }
            _ => draft.edit(input),
        }
        return true;
    }
    if matches!(input.code, Some(KeyCode::ArrowLeft | KeyCode::ArrowRight)) {
        let delta = if input.code == Some(KeyCode::ArrowLeft) { -1.0 } else { 1.0 };
        let old = field.display(before).parse::<f64>().unwrap();
        let next = (old + delta).clamp(min, max);
        if old != next {
            let mut value = before;
            field.set(&mut value, next);
            mix.notice = set(mix, app, playing, before, value).err();
        }
        return true;
    }
    if let Some(text) = input.text.filter(|text| !text.is_empty() && text.bytes().all(|ch| ch.is_ascii_digit() || ch == b'.')) {
        mix.echo_input.draft = Some((field, Draft::new(text.chars().take(32).collect(), false)));
        return true;
    }
    false
}

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32, narrow: bool, group: &MixerGroupDef) {
    let mix = &state.mixer;
    let body = ui::column(tree, "MixerEchoSection", width, 0.0);
    tree.add_child(parent, body);
    ui::wrapped_text(tree, body, "MixerEchoTitle", "Echo", width, pk::TEXT);
    ui::wrapped_text(tree, body, "MixerEchoGroup", &format!("Group: {}", group.name), width, pk::TEXT);
    if group.id == MixerGroupId::MASTER {
        ui::wrapped_text(tree, body, "MixerEchoState", "Echo unavailable on Master", width, pk::DIM);
        return;
    }
    let value = current(mix, app, state.is_playing, group.id);
    let status = match value { None => "No Echo", Some(value) if value.bypass => "Bypassed", _ => "Enabled" };
    ui::wrapped_text(tree, body, "MixerEchoState", status, width, pk::TEXT);
    ui::wrapped_text(tree, body, "MixerEchoShared", "Shared across all snapshots", width, pk::DIM);
    if let Some(reason) = mix.blocked() {
        ui::wrapped_text(tree, body, "MixerEchoMode", "Read-only", width, pk::WARN);
        ui::wrapped_text(tree, body, "MixerEchoLockReason", reason, width, pk::WARN);
    } else if state.is_playing && value.is_some() {
        ui::wrapped_text(tree, body, "MixerEchoMode", "Temporary in Play · Reverts on Stop", width, pk::PINK);
    }
    let live = mix.writable();
    let structural = live && !state.is_playing;
    let control_width = if narrow { width } else { width.min(144.0) };
    let Some(value) = value else {
        button(tree, state, body, ADD, "+ Add Echo", control_width, pk::PINK, structural);
        return;
    };
    button(tree, state, body, BYPASS, if value.bypass { "[x] Bypass" } else { "[ ] Bypass" }, control_width, pk::TEXT, live);
    for field in Field::ALL { parameter(tree, state, body, width, narrow, live, field, value); }
    button(tree, state, body, REMOVE, "Remove Echo", control_width, pk::ERR, structural);
}

fn parameter(tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, narrow: bool, enabled: bool, field: Field, value: MixerEchoDef) {
    let id = field.id();
    let block = ui::column(tree, &format!("{id}Parameter"), width, 0.0);
    tree.add_child(body, block);
    let line = row(tree, block, &format!("{id}Row"), 4.0);
    let heading = ui::column(tree, &format!("{id}LabelBox"), 56.0, 0.0);
    tree.add_child(line, heading);
    ui::text(tree, heading, &format!("{id}Label"), field.label(), pk::TEXT, false);
    let draft = state.mixer.echo_input.draft.as_ref().filter(|(active, _)| *active == field && enabled).map(|(_, draft)| draft);
    let number = draft.map_or_else(|| field.display(value), Draft::display);
    let number_width = if narrow { (width - 88.0).max(1.0) } else { 88.0 };
    if !narrow { parameter_slider(tree, line, field.slider(), (width - 180.0).max(1.0), 24.0, field.fraction(value), enabled); }
    button(tree, state, line, id, &number, number_width, pk::TEXT, enabled);
    let unit = ui::column(tree, &format!("{id}UnitBox"), 24.0, 0.0);
    tree.add_child(line, unit);
    ui::text(tree, unit, &format!("{id}Unit"), field.unit(), pk::TEXT, false);
    if draft.is_some_and(|draft| draft.invalid) { ui::wrapped_text(tree, block, &format!("{id}Error"), field.error(), width, pk::ERR); }
    if narrow { parameter_slider(tree, block, field.slider(), width, 24.0, field.fraction(value), enabled); }
}
