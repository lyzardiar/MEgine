//! High-pass, band-pass, equalizer, and sidechain authoring controls.

use crate::{audio_mixer_actions::MixerEditor, audio_mixer_number::Draft, audio_mixer_panel::{button, row}, keyboard::EditorKeyInput, state::{EditorState, audio::importer_ui as ui}, theme_ext::pk};
use me_app::App;
use me_project::audio_mixer::{MixerDuckingDef, MixerEqBand, MixerEqDef, MixerFilterDef, MixerGroupDef, MixerGroupId, MixerInsert, MixerProcessingDef};
use me_ui::{UiNodeId, UiTree};
use winit::keyboard::KeyCode;

pub(super) const PREFIX: &str = "MixerProcessing";
pub(super) const SOURCE: &str = "MixerProcessingSource";
pub(super) const SOURCE_ITEM: &str = "MixerProcessingSource_";
pub(super) const SOURCE_MENU: &str = "processing_source";
const ORDER_PREFIX: &str = "MixerProcessingOrder";

fn order_control(insert: MixerInsert, down: bool) -> String { format!("{ORDER_PREFIX}{}_{insert:?}", if down { "Down" } else { "Up" }) }

fn move_insert(name: &str, mix: &mut MixerEditor, app: &mut App) {
    let Some(group) = mix.group(mix.group) else { return; };
    let id = group.id;
    let mut order = group.ordered_inserts();
    let Some((index, down)) = order.iter().enumerate().find_map(|(index, &insert)| {
        [false, true].into_iter().find(|&down| name == order_control(insert, down)).map(|down| (index, down))
    }) else { return; };
    let Some(target) = (if down { index.checked_add(1).filter(|&next| next < order.len()) } else { index.checked_sub(1) }) else { return; };
    order.swap(index, target);
    let focus = order_control(order[target], if target == 0 { true } else if target + 1 == order.len() { false } else { down });
    let explicit = order.iter().copied().ne(group.configured_inserts()).then_some(order);
    mix.menu = None;
    mix.notice = mix.edit(|asset| {
        if let Some(group) = asset.groups.iter_mut().find(|group| group.id == id) { group.insert_order = explicit; }
    }).and_then(|changed| if changed { mix.sync(app) } else { Ok(()) }).err();
    mix.focus_control(&focus);
}

pub(super) fn build_order(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, group: &MixerGroupDef) {
    let order = group.ordered_inserts();
    if order.len() < 2 { return; }
    let enabled = state.mixer.writable() && !state.is_playing;
    ui::wrapped_text(tree, parent, "MixerInsertOrderTitle", "Pre-fader Effect Order", width, pk::TEXT);
    let up = 36.0_f32.min(width * 0.25);
    let down = 46.0_f32.min(width * 0.30);
    for (index, &insert) in order.iter().enumerate() {
        let line = row(tree, parent, &format!("MixerInsertOrderRow_{insert:?}"), 4.0);
        let title = match insert {
            MixerInsert::HighPass => "High Pass",
            MixerInsert::BandPass => "Band Pass",
            MixerInsert::Eq => "Parametric EQ",
            MixerInsert::LowPass => "Low Pass",
            MixerInsert::Reverb => "Reverb",
            MixerInsert::Echo => "Echo",
            MixerInsert::Compressor => "Compressor",
        };
        ui::wrapped_text(tree, line, &format!("MixerInsertOrderLabel_{insert:?}"), title, (width - up - down - 8.0).max(1.0), pk::TEXT);
        button(tree, state, line, &order_control(insert, false), "Up", up, pk::TEXT, enabled && index > 0);
        button(tree, state, line, &order_control(insert, true), "Down", down, pk::TEXT, enabled && index + 1 < order.len());
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Slot { HighPass, BandPass, Eq, Ducking }

impl Slot {
    const ALL: [Self; 4] = [Self::HighPass, Self::BandPass, Self::Eq, Self::Ducking];

    fn title(self) -> &'static str {
        match self { Self::HighPass => "High Pass", Self::BandPass => "Band Pass", Self::Eq => "Parametric EQ", Self::Ducking => "Sidechain Ducking" }
    }

    fn control(self, action: &str) -> String {
        let effect = match self { Self::HighPass => "HighPass", Self::BandPass => "BandPass", Self::Eq => "Eq", Self::Ducking => "Ducking" };
        format!("{PREFIX}{effect}{action}")
    }

    fn bypass(self, spec: &mut MixerProcessingDef) -> Option<&mut bool> {
        match self {
            Self::HighPass => spec.high_pass.as_mut().map(|filter| &mut filter.bypass),
            Self::BandPass => spec.band_pass.as_mut().map(|filter| &mut filter.bypass),
            Self::Eq => spec.eq.as_mut().map(|eq| &mut eq.bypass),
            Self::Ducking => spec.ducking.as_mut().map(|duck| &mut duck.bypass),
        }
    }

    fn insert(self, spec: &mut MixerProcessingDef, source: Option<MixerGroupId>) {
        match self {
            Self::HighPass => spec.high_pass = Some(MixerFilterDef { frequency_hz: 125.0, ..Default::default() }),
            Self::BandPass => spec.band_pass = Some(MixerFilterDef::default()),
            Self::Eq => spec.eq = Some(MixerEqDef::default()),
            Self::Ducking => spec.ducking = source.map(MixerDuckingDef::new),
        }
    }

    fn remove(self, spec: &mut MixerProcessingDef) {
        match self { Self::HighPass => spec.high_pass = None, Self::BandPass => spec.band_pass = None, Self::Eq => spec.eq = None, Self::Ducking => spec.ducking = None }
    }
}

type Parameter = fn(&mut MixerProcessingDef) -> Option<&mut f32>;

struct Field {
    slot: Slot,
    id: &'static str,
    label: &'static str,
    range: (f32, f32),
    value: Parameter,
}

impl Field {
    const fn new(slot: Slot, id: &'static str, label: &'static str, range: (f32, f32), value: Parameter) -> Self { Self { slot, id, label, range, value } }
}

const FIELDS: [Field; 17] = [
    Field::new(Slot::HighPass, "MixerProcessingHighPassFrequency", "Frequency (Hz)", MixerFilterDef::FREQUENCY_HZ, |s| Some(&mut s.high_pass.as_mut()?.frequency_hz)),
    Field::new(Slot::HighPass, "MixerProcessingHighPassQ", "Q", MixerFilterDef::Q, |s| Some(&mut s.high_pass.as_mut()?.q)),
    Field::new(Slot::BandPass, "MixerProcessingBandPassFrequency", "Frequency (Hz)", MixerFilterDef::FREQUENCY_HZ, |s| Some(&mut s.band_pass.as_mut()?.frequency_hz)),
    Field::new(Slot::BandPass, "MixerProcessingBandPassQ", "Q", MixerFilterDef::Q, |s| Some(&mut s.band_pass.as_mut()?.q)),
    Field::new(Slot::Eq, "MixerProcessingEqLowFrequency", "Low frequency (Hz)", MixerFilterDef::FREQUENCY_HZ, |s| Some(&mut s.eq.as_mut()?.bands[0].frequency_hz)),
    Field::new(Slot::Eq, "MixerProcessingEqLowQ", "Low Q", MixerFilterDef::Q, |s| Some(&mut s.eq.as_mut()?.bands[0].q)),
    Field::new(Slot::Eq, "MixerProcessingEqLowGain", "Low gain (dB)", MixerEqBand::GAIN_DB, |s| Some(&mut s.eq.as_mut()?.bands[0].gain_db)),
    Field::new(Slot::Eq, "MixerProcessingEqMidFrequency", "Mid frequency (Hz)", MixerFilterDef::FREQUENCY_HZ, |s| Some(&mut s.eq.as_mut()?.bands[1].frequency_hz)),
    Field::new(Slot::Eq, "MixerProcessingEqMidQ", "Mid Q", MixerFilterDef::Q, |s| Some(&mut s.eq.as_mut()?.bands[1].q)),
    Field::new(Slot::Eq, "MixerProcessingEqMidGain", "Mid gain (dB)", MixerEqBand::GAIN_DB, |s| Some(&mut s.eq.as_mut()?.bands[1].gain_db)),
    Field::new(Slot::Eq, "MixerProcessingEqHighFrequency", "High frequency (Hz)", MixerFilterDef::FREQUENCY_HZ, |s| Some(&mut s.eq.as_mut()?.bands[2].frequency_hz)),
    Field::new(Slot::Eq, "MixerProcessingEqHighQ", "High Q", MixerFilterDef::Q, |s| Some(&mut s.eq.as_mut()?.bands[2].q)),
    Field::new(Slot::Eq, "MixerProcessingEqHighGain", "High gain (dB)", MixerEqBand::GAIN_DB, |s| Some(&mut s.eq.as_mut()?.bands[2].gain_db)),
    Field::new(Slot::Ducking, "MixerProcessingDuckingThreshold", "Threshold (dBFS)", MixerDuckingDef::THRESHOLD_DB, |s| Some(&mut s.ducking.as_mut()?.threshold_db)),
    Field::new(Slot::Ducking, "MixerProcessingDuckingReduction", "Reduction (dB)", MixerDuckingDef::REDUCTION_DB, |s| Some(&mut s.ducking.as_mut()?.reduction_db)),
    Field::new(Slot::Ducking, "MixerProcessingDuckingAttack", "Attack (ms)", MixerDuckingDef::ATTACK_MS, |s| Some(&mut s.ducking.as_mut()?.attack_ms)),
    Field::new(Slot::Ducking, "MixerProcessingDuckingRelease", "Release (ms)", MixerDuckingDef::RELEASE_MS, |s| Some(&mut s.ducking.as_mut()?.release_ms)),
];

fn set(mix: &mut MixerEditor, app: &mut App, value: MixerProcessingDef) {
    let id = mix.group;
    mix.notice = mix.edit(|asset| {
        if let Some(item) = asset.groups.iter_mut().find(|item| item.id == id) { item.processing = value; }
    }).and_then(|changed| if changed { mix.sync(app) } else { Ok(()) }).err();
}

fn source_choices(mix: &MixerEditor) -> impl Iterator<Item = &MixerGroupDef> {
    mix.asset.groups.iter().filter(|group| group.id != MixerGroupId::MASTER && group.id != mix.group)
}

fn source_label(mix: &MixerEditor, group: MixerGroupId) -> String {
    let mut path: Vec<_> = mix.path(group).take_while(|group| group.id != MixerGroupId::MASTER).map(|group| group.name.as_str()).collect();
    path.reverse();
    path.join(" / ")
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with(PREFIX) { return false; }
    let mix = &mut state.mixer;
    if state.is_playing || !mix.writable() || mix.group == MixerGroupId::MASTER { return true; }
    let Some(mut value) = mix.group(mix.group).map(|group| group.processing) else { return true; };
    mix.draft = None;
    if name.starts_with(ORDER_PREFIX) {
        move_insert(name, mix, app);
    } else if name == SOURCE {
        mix.menu = (mix.menu.as_deref() != Some(SOURCE_MENU) && value.ducking.is_some()).then(|| SOURCE_MENU.into());
        mix.focus_control(name);
    } else if let Some(id) = name.strip_prefix(SOURCE_ITEM).and_then(|id| id.parse().ok()).map(MixerGroupId) {
        if mix.menu.as_deref() == Some(SOURCE_MENU) && source_choices(mix).any(|source| source.id == id) && let Some(duck) = &mut value.ducking {
            duck.source = id;
            mix.menu = None;
            set(mix, app, value);
            mix.focus_control(SOURCE);
        }
    } else if let Some(field) = FIELDS.iter().find(|field| field.id == name) {
        if let Some(number) = (field.value)(&mut value) {
            mix.menu = None;
            mix.processing_draft = Some(Draft::new(number.to_string(), true));
            mix.focus_control(name);
        }
    } else {
        for slot in Slot::ALL {
            let focus = if name == slot.control("Add") && slot.bypass(&mut value).is_none() {
                let source = source_choices(mix).next().map(|group| group.id);
                slot.insert(&mut value, source);
                slot.control("Bypass")
            } else if name == slot.control("Remove") && slot.bypass(&mut value).is_some() {
                slot.remove(&mut value);
                slot.control("Add")
            } else if name == slot.control("Bypass") && let Some(bypass) = slot.bypass(&mut value) {
                *bypass = !*bypass;
                slot.control("Bypass")
            } else { continue; };
            mix.menu = None;
            set(mix, app, value);
            mix.focus_control(&focus);
            break;
        }
    }
    true
}

pub(super) fn key(input: &EditorKeyInput<'_>, state: &mut EditorState, app: &mut App) -> bool {
    let mix = &mut state.mixer;
    if mix.processing_draft.is_none() || state.is_playing || !mix.writable() { return false; }
    let Some(field) = FIELDS.iter().find(|field| Some(field.id) == mix.focus.as_deref()) else { return false; };
    match input.code {
        Some(KeyCode::Tab) => { mix.processing_draft = None; return false; }
        Some(KeyCode::Escape) => mix.processing_draft = None,
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
            let draft = mix.processing_draft.as_ref().unwrap();
            let (min, max) = field.range;
            let number = draft.text().trim().parse::<f32>().ok().filter(|number| (min..=max).contains(number));
            if let Some(number) = number && let Some(mut value) = mix.group(mix.group).map(|group| group.processing) && let Some(current) = (field.value)(&mut value) {
                *current = number;
                mix.processing_draft = None;
                set(mix, app, value);
            } else {
                mix.processing_draft.as_mut().unwrap().invalid = true;
                mix.reveal_focus = true;
            }
        }
        _ => mix.processing_draft.as_mut().unwrap().edit(input),
    }
    true
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, group: &MixerGroupDef) {
    if group.id == MixerGroupId::MASTER { return; }
    let mix = &state.mixer;
    let enabled = mix.writable() && !state.is_playing;
    let mut value = group.processing;
    for slot in Slot::ALL {
        let body = ui::column(tree, &slot.control("Section"), width, 0.0);
        tree.add_child(parent, body);
        let title = slot.title();
        let Some(bypass) = slot.bypass(&mut value).copied() else {
            button(tree, state, body, &slot.control("Add"), &format!("+ Add {title}"), width, pk::PINK, enabled);
            continue;
        };
        ui::wrapped_text(tree, body, &slot.control("Title"), title, width, pk::TEXT);
        button(tree, state, body, &slot.control("Bypass"), if bypass { "[x] Bypass" } else { "[ ] Bypass" }, width, pk::TEXT, enabled);
        if slot == Slot::Ducking && let Some(duck) = value.ducking {
            button(tree, state, body, SOURCE, &format!("Key source · {}", source_label(mix, duck.source)), width, pk::TEXT, enabled);
            if enabled && mix.menu.as_deref() == Some(SOURCE_MENU) {
                for source in source_choices(mix) {
                    button(tree, state, body, &format!("{SOURCE_ITEM}{}", source.id.0), &source_label(mix, source.id), width, pk::TEXT, true);
                }
            }
        }
        for field in FIELDS.iter().filter(|field| field.slot == slot) {
            let Some(number) = (field.value)(&mut value) else { continue; };
            let field_row = row(tree, body, &format!("{}Row", field.id), 4.0);
            let draft = mix.processing_draft.as_ref().filter(|_| mix.focus.as_deref() == Some(field.id));
            let label_width = (width * 0.62).max(1.0);
            let text = draft.map_or_else(|| number.to_string(), Draft::display);
            ui::wrapped_text(tree, field_row, &format!("{}Label", field.id), field.label, label_width, pk::TEXT);
            button(tree, state, field_row, field.id, &text, (width - label_width - 4.0).max(1.0), pk::TEXT, enabled);
            if draft.is_some_and(|draft| draft.invalid) {
                let (min, max) = field.range;
                ui::wrapped_text(tree, body, &format!("{}Error", field.id), &format!("Enter a value from {min} to {max}."), width, pk::ERR);
            }
        }
        button(tree, state, body, &slot.control("Remove"), &format!("Remove {title}"), width, pk::ERR, enabled);
    }
}
