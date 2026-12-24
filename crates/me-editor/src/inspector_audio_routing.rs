//! Stable mixer-group binding through the scene transaction log.

use crate::{audio_mixer_actions::{MixerEditor, builtin, group_id}, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, audio::{actions, importer_ui as ui}}, theme_ext::pk};
use me_app::App;
use me_audio::{AudioBus, AudioEngine, AudioSource};
use me_ecs::Entity;
use me_project::audio_mixer::{MixerGroupId, MixerGroupRef};
use me_scene::SerializedAudioSource;
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};
use winit::keyboard::KeyCode;

#[cfg(test)]
#[path = "preview_route.rs"]
mod preview_route;

fn bus(id: MixerGroupId) -> Option<AudioBus> {
    match id {
        MixerGroupId::MASTER => Some(AudioBus::Master), MixerGroupId::MUSIC => Some(AudioBus::Music),
        MixerGroupId::SFX => Some(AudioBus::Sfx), MixerGroupId::UI => Some(AudioBus::Ui), _ => None,
    }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let Some(source) = app.world.get::<AudioSource>(entity) else { return; };
    let mix = &state.mixer;
    let id = source.output_group.as_ref().map_or_else(|| source.bus.into(), |group| group.id);
    let missing = mix.group(id).is_none();
    let group = if missing { MixerGroupId::MASTER } else { id };
    let label = if let Some(group) = mix.group(id) {
        if source.output_group.is_none() { format!("{} (Default) ▾", group.name) } else { format!("{} ▾", group.name) }
    } else {
        let hint = source.output_group.as_ref().map(|group| group.name_hint.as_str()).filter(|hint| !hint.is_empty());
        let short_id = id.0.to_string();
        format!("⚠ Missing '{}' (Fallback: Master) ▾", hint.unwrap_or(&short_id[..8]))
    };
    ui::text(tree, parent, "AudioOutputGroupLabel", "Output Group", pk::TEXT, false);
    let editable = crate::state::audio::actions::editable_source(state) == Some(entity);
    let color = if !editable { pk::DIM } else if missing { pk::WARN } else { pk::TEXT };
    let pick = ui::button(tree, state, parent, "AudioOutputGroupPickBtn", None, &label, width, color, editable, editable && state.mixer_group_picker == Some(entity));
    ui::wrap_button_label(tree, pick, &label, width, color);
    if missing { tree.get_mut(pick).unwrap().style.border_color = pk::WARN; }
    if missing {
        ui::notice(tree, parent, "AudioOrphanGroupCard", "Target group does not exist in AudioMixer.ron. Runtime routes directly to Master (bypasses Sfx/subgroups). Authored Group ID is preserved.", width, pk::WARN, ic::TRIANGLE_ALERT);
        ui::button(tree, state, parent, "Btn_AudioRelinkGroup", None, "Relink Group…", width, pk::PINK, editable, false);
        ui::button(tree, state, parent, "Btn_AudioResetDefaultSfx", None, "Reset to Sfx", width, pk::TEXT, editable, false);
    }
    if editable && state.mixer_group_picker == Some(entity) { picker(tree, app, state, parent, width); }
    let (readout, muted) = path_readout(mix, app, group, state.is_playing);
    ui::wrapped_text(tree, parent, "AudioRouteReadout", &readout, width, if missing || muted { pk::WARN } else { pk::MUTED });
    ui::button(tree, state, parent, "OpenMixerPanelBtn", None, "Open Mixer ↗", width, pk::TEXT, true, false);
}

pub(crate) fn path_readout(mix: &MixerEditor, app: &App, id: MixerGroupId, playing: bool) -> (String, bool) {
    let mut gain = 1.0;
    let mut muted = None;
    let audio = app.world.get_non_send::<AudioEngine>();
    let path: Vec<_> = mix.path(id).map(|group| {
        let (mut volume, mut mute) = mix.values(group);
        if playing && let Some(audio) = &audio {
            volume = audio.mixer_group_volume(group.id).unwrap_or(volume);
            mute = audio.mixer_group_muted(group.id).unwrap_or(mute);
        }
        gain *= volume;
        if mute && muted.is_none() { muted = Some(group.name.clone()); }
        format!("{} ({volume:.2})", group.name)
    }).collect();
    let suffix = muted.as_ref().map_or_else(String::new, |name| format!(" · Muted at '{name}'"));
    let db = if gain == 0.0 { "−∞".into() } else { format!("{:+.2}", 20.0 * gain.log10()) };
    (format!("Route: {} · Path Gain {gain:.3} ({db} dB){suffix}", path.join(" → ")), muted.is_some())
}

fn matches_group<'a>(mix: &'a MixerEditor, id: MixerGroupId, query: &str) -> Option<Vec<&'a str>> {
    let mut path: Vec<_> = mix.path(id).map(|node| node.name.as_str()).collect();
    path.reverse();
    (query.is_empty() || path.join("/").to_lowercase().contains(query)).then_some(path)
}

pub(crate) fn picker(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    if picker_owner(state, app).is_none() { return; }
    let search = &state.mixer_group_search;
    ui::button(tree, state, parent, "Inp_AudioGroupSearch", Some(ic::SEARCH), if search.is_empty() { "Search groups…" } else { search }, width, pk::TEXT, true, state.mixer_group_search_focus);
    let query = search.to_lowercase();
    let audio = if state.is_playing { app.world.get_non_send::<AudioEngine>() } else { None };
    let volume = |group: &me_project::audio_mixer::MixerGroupDef| {
        audio.as_ref().and_then(|audio| audio.mixer_group_volume(group.id)).unwrap_or_else(|| state.mixer.values(group).0)
    };
    let mut found = false;
    for (depth, group) in state.mixer.ordered_groups() {
        let Some(path) = matches_group(&state.mixer, group.id, &query) else { continue; };
        found = true;
        let gain = state.mixer.path(group.id).map(volume).product::<f32>();
        let flags = if group.id == MixerGroupId::SFX { " · Built-in · Default" } else if builtin(group.id) { " · Built-in" } else { "" };
        let local = volume(group);
        let label = format!("{}{} ({local:.2}{flags} · Eff {gain:.2})", if depth > 1 { "└ " } else { "" }, path.join(" / "));
        let id = format!("AudioGroupPick_{}", group.id.0);
        let item = ui::button(tree, state, parent, &id, None, &label, width, pk::IC_AUDIO, true, false);
        ui::wrap_button_label(tree, item, &label, width, pk::IC_AUDIO);
    }
    if !found { ui::wrapped_text(tree, parent, "AudioGroupNoMatches", "No matching groups", width, pk::MUTED); }
}

fn inspected_source(state: &EditorState, app: &App) -> Option<Entity> {
    state.inspected_entity().filter(|entity| app.world.get::<AudioSource>(*entity).is_some())
}

fn editable_picker_source(state: &EditorState, app: &App) -> Option<Entity> {
    if state.inspected_entities().len() > 1 {
        return state.active_inspected_entity().filter(|_| actions::shared_sources(state, app));
    }
    actions::editable_source(state).filter(|&entity| app.world.get::<AudioSource>(entity).is_some())
}

fn picker_owner(state: &EditorState, app: &App) -> Option<Entity> {
    let targets = state.inspected_entities();
    let expected = if targets.len() > 1 { targets } else { &[] };
    state.mixer_group_picker.filter(|&owner| state.audio.output_picker_targets.as_slice() == expected && Some(owner) == editable_picker_source(state, app))
}

fn close_picker(state: &mut EditorState) {
    state.mixer_group_picker = None;
    state.audio.output_picker_targets.clear();
    state.mixer_group_search_focus = false;
    state.audio.keyboard = Some("AudioOutputGroupPickBtn".into());
    state.mixer.reveal_focus = true;
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    match name {
        "AudioOutputGroupPickBtn" | "Btn_AudioRelinkGroup" => {
            let closing = name == "AudioOutputGroupPickBtn" && picker_owner(state, app).is_some();
            state.mixer_group_picker = if closing { None } else { editable_picker_source(state, app) };
            state.audio.output_picker_targets.clear();
            if state.mixer_group_picker.is_some() && state.inspected_entities().len() > 1 {
                state.audio.output_picker_targets = state.inspected_entities().to_vec();
            }
            state.mixer_group_search.clear();
            state.mixer_group_search_focus = false;
            state.audio.keyboard = Some("AudioOutputGroupPickBtn".into());
            state.focus_panel = FocusPanel::Inspector;
        }
        "Inp_AudioGroupSearch" => {
            state.mixer_group_search_focus = picker_owner(state, app).is_some();
            if state.mixer_group_search_focus { state.audio.keyboard = Some(name.into()); }
        }
        "Btn_AudioResetDefaultSfx" => {
            if inspected_source(state, app).is_some() { bind(state, app, MixerGroupId::SFX, true); }
        }
        _ => {
            let Some(id) = name.strip_prefix("AudioGroupPick_").and_then(group_id) else { return false; };
            if picker_owner(state, app).is_some() { bind(state, app, id, false); }
        }
    }
    true
}

pub(crate) fn bind(state: &mut EditorState, app: &mut App, id: MixerGroupId, reset: bool) {
    let Some(entity) = editable_picker_source(state, app) else { return; };
    let Some(group) = state.mixer.group(id) else { return; };
    let legacy_bus = if reset { AudioBus::Sfx } else if id == MixerGroupId::MASTER { AudioBus::Master } else {
        state.mixer.path(id).filter(|node| node.id != MixerGroupId::MASTER).filter_map(|node| bus(node.id)).last().unwrap_or(AudioBus::Sfx)
    };
    let canonical = id == MixerGroupId::MASTER || builtin(id) && group.output == Some(MixerGroupId::MASTER);
    let binding = (!(reset || canonical)).then(|| MixerGroupRef { id, name_hint: group.name.clone() });
    close_picker(state);
    if state.inspected_entities().len() > 1 {
        crate::inspector_actions::fields::edit_selection(state, app, crate::state::CompKind::AudioSource, |value| {
            if let crate::inspector_actions::multi_components::Value::AudioSource(v) = value {
                v.bus = legacy_bus;
                v.output_group.clone_from(&binding);
            }
        });
        return;
    }
    let Some(mut source) = app.world.get::<AudioSource>(entity).cloned() else { return; };
    if source.bus == legacy_bus && source.output_group == binding { return; }
    source.bus = legacy_bus;
    source.output_group = binding;
    if state.is_playing {
        app.world.entity_mut(entity).insert(source);
    } else {
        use crate::inspector_actions::multi_components as components;
        let value = components::Value::AudioSource(Box::new(SerializedAudioSource::from(&source)));
        components::commit(state, app, entity, crate::state::CompKind::AudioSource, value, "Change Output Group for");
    }
}

pub(crate) fn key(input: EditorKeyInput<'_>, ctrl: bool, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    if !input.pressed || state.focus_panel != FocusPanel::Inspector || picker_owner(state, app).is_none() { return false; }
    if input.code == Some(KeyCode::Escape) {
        close_picker(state);
        return true;
    }
    if ctrl { return false; }
    if matches!(input.code, Some(KeyCode::Tab | KeyCode::ArrowDown | KeyCode::ArrowUp)) {
        let focus = {
            let order = state.audio.focus_order.borrow();
            let stops: Vec<_> = order.iter().filter(|id| id.starts_with("AudioGroupPick_") || id.as_str() == "Inp_AudioGroupSearch").collect();
            let backward = shift || input.code == Some(KeyCode::ArrowUp);
            let current = stops.iter().position(|id| Some(id.as_str()) == state.audio.keyboard.as_deref());
            if stops.is_empty() { None } else {
                let next = current.map_or(if backward { stops.len() - 1 } else { 0 }, |index| (index + if backward { stops.len() - 1 } else { 1 }) % stops.len());
                Some(stops[next].to_string())
            }
        };
        state.mixer_group_search_focus = focus.as_deref() == Some("Inp_AudioGroupSearch");
        state.audio.keyboard = focus;
        state.mixer.reveal_focus = true;
        return true;
    }
    if !state.mixer_group_search_focus {
        if matches!(input.code, Some(KeyCode::Enter | KeyCode::Space)) && let Some(id) = state.audio.keyboard.clone() {
            return command(&id, state, app);
        }
        return false;
    }
    match input.code {
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
            let query = state.mixer_group_search.to_lowercase();
            let first = state.mixer.ordered_groups().into_iter().find(|(_, group)| matches_group(&state.mixer, group.id, &query).is_some()).map(|(_, group)| group.id);
            if let Some(id) = first { bind(state, app, id, false); }
        }
        Some(KeyCode::Backspace) => { state.mixer_group_search.pop(); }
        _ => if let Some(text) = input.text { state.mixer_group_search.extend(text.chars().filter(|c| !c.is_control())); },
    }
    true
}

pub(crate) fn update_name_hints(mix: &MixerEditor, scene: &mut me_scene::SceneAsset) {
    for record in &mut scene.entities {
        if let Some(reference) = record.audio_source.as_mut().and_then(|source| source.output_group.as_mut())
            && let Some(group) = mix.group(reference.id) { reference.name_hint.clone_from(&group.name); }
    }
}
