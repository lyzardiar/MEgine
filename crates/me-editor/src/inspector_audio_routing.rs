//! Stable mixer-group binding through the scene transaction log.

use crate::{audio_mixer_actions::{MixerEditor, builtin, group_id}, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, audio::importer_ui as ui}, theme_ext::pk};
use me_app::App;
use me_audio::{AudioBus, AudioEngine, AudioSource};
use me_ecs::Entity;
use me_project::audio_mixer::{MixerGroupId, MixerGroupRef};
use me_scene::{SceneOp, SerializedAudioSource, TransactionBatch};
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};
use winit::keyboard::KeyCode;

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
    ui::picker(tree, state, parent, "AudioOutputGroupPickBtn", Some((ic::MUSIC, pk::IC_AUDIO)), &label, width, state.mixer_group_picker == Some(entity), missing.then_some(pk::WARN));
    if missing {
        ui::notice(tree, parent, "AudioOrphanGroupCard", "Fallback: Master. The target group is missing. The authored Group ID is preserved.", width, pk::WARN, ic::TRIANGLE_ALERT);
        ui::button(tree, state, parent, "Btn_AudioRelinkGroup", None, "Relink Group…", width, pk::PINK, true, false);
        ui::button(tree, state, parent, "Btn_AudioResetDefaultSfx", None, "Reset to Sfx", width, pk::TEXT, true, false);
    }
    if state.mixer_group_picker == Some(entity) { picker(tree, state, parent, width); }
    let (path, gain, muted) = path_readout(mix, app, group, state.is_playing);
    let suffix = if let Some(muted) = muted { format!(" · Muted at '{muted}'") } else { String::new() };
    let db = if gain == 0.0 { "−∞".into() } else { format!("{:+.2}", 20.0 * gain.log10()) };
    ui::text(tree, parent, "AudioRouteReadout", &format!("Route: {path} · Path Gain {gain:.2} ({db} dB){suffix}"), if missing || !suffix.is_empty() { pk::WARN } else { pk::MUTED }, false);
    ui::button(tree, state, parent, "OpenMixerPanelBtn", None, "Open Mixer ↗", width, pk::TEXT, true, false);
}

fn path_readout(mix: &MixerEditor, app: &App, id: MixerGroupId, playing: bool) -> (String, f32, Option<String>) {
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
    (path.join(" → "), gain, muted)
}

fn picker(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32) {
    let search = &state.mixer_group_search;
    ui::button(tree, state, parent, "Inp_AudioGroupSearch", Some(ic::SEARCH), if search.is_empty() { "Search groups…" } else { search }, width, pk::TEXT, true, state.mixer_group_search_focus);
    let query = search.to_lowercase();
    for (depth, group) in state.mixer.ordered_groups() {
        let mut path: Vec<_> = state.mixer.path(group.id).map(|node| node.name.as_str()).collect();
        path.reverse();
        if !path.join("/").to_lowercase().contains(&query) { continue; }
        let gain = state.mixer.path(group.id).map(|node| state.mixer.values(node).0).product::<f32>();
        let label = format!("{}{}{} · {:.2}", "  ".repeat((depth - 1).min(4)), group.name, if builtin(group.id) { " • Built-in" } else { "" }, gain);
        let id = format!("AudioGroupPick_{}", group.id.0);
        let item = ui::button(tree, state, parent, &id, None, &label, width, pk::IC_AUDIO, true, false);
        tree.get_mut(item).unwrap().style.ellipsis = true;
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    match name {
        "AudioOutputGroupPickBtn" | "Btn_AudioRelinkGroup" => {
            let source = state.selected.filter(|entity| app.world.get::<AudioSource>(*entity).is_some());
            let closing = state.mixer_group_picker == source && name == "AudioOutputGroupPickBtn";
            state.mixer_group_picker = if closing { None } else { source };
            state.mixer_group_search.clear();
            state.mixer_group_search_focus = false;
            state.audio.keyboard = Some("AudioOutputGroupPickBtn".into());
            state.focus_panel = FocusPanel::Inspector;
        }
        "Inp_AudioGroupSearch" => state.mixer_group_search_focus = state.mixer_group_picker.is_some(),
        "Btn_AudioResetDefaultSfx" => { bind(state, app, MixerGroupId::SFX, true); }
        _ => {
            let Some(id) = name.strip_prefix("AudioGroupPick_").and_then(group_id) else { return false; };
            if state.mixer_group_picker == state.selected { bind(state, app, id, false); }
        }
    }
    true
}

pub(crate) fn bind(state: &mut EditorState, app: &mut App, id: MixerGroupId, reset: bool) {
    let Some(entity) = state.selected else { return; };
    let Some(mut source) = app.world.get::<AudioSource>(entity).cloned() else { return; };
    let Some(group) = state.mixer.group(id) else { return; };
    let legacy_bus = if id == MixerGroupId::MASTER { AudioBus::Master } else {
        state.mixer.path(id).filter(|node| node.id != MixerGroupId::MASTER).filter_map(|node| bus(node.id)).last().unwrap_or(AudioBus::Sfx)
    };
    let canonical = id == MixerGroupId::MASTER || builtin(id) && group.output == Some(MixerGroupId::MASTER);
    let binding = (!(reset || canonical)).then(|| MixerGroupRef { id, name_hint: group.name.clone() });
    state.mixer_group_picker = None;
    state.mixer_group_search_focus = false;
    if source.bus == legacy_bus && source.output_group == binding { return; }
    source.bus = legacy_bus;
    source.output_group = binding;
    if state.is_playing {
        app.world.entity_mut(entity).insert(source);
    } else {
        let op = SceneOp::SetAudioSource { entity_bits: entity.to_bits(), value: Some(SerializedAudioSource::from(&source)) };
        let _ = state.commit_tx(app, TransactionBatch { label: "Change Audio Output Group".into(), ops: vec![op] });
    }
}

pub(crate) fn key(input: EditorKeyInput<'_>, ctrl: bool, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    if !input.pressed || state.focus_panel != FocusPanel::Inspector || state.mixer_group_picker.is_none() { return false; }
    if input.code == Some(KeyCode::Escape) {
        state.mixer_group_picker = None;
        state.mixer_group_search_focus = false;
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
        return true;
    }
    if !state.mixer_group_search_focus {
        if matches!(input.code, Some(KeyCode::Enter | KeyCode::Space)) && let Some(id) = state.audio.keyboard.clone() {
            return command(&id, state, app);
        }
        return false;
    }
    match input.code {
        Some(KeyCode::Enter) => state.mixer_group_search_focus = false,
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
