//! Audio Inspector actions and transaction boundaries.

use super::{host, importer, Bus, Clip, Mutation, Owner, Playback, Source, Transport};
use crate::inspector_actions::multi_components::Value;
use crate::state::{CompKind, EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_ecs::Entity;
use me_scene::TransactionBatch;
use std::path::Path;

#[path = "inspector_audio_distance.rs"]
mod distance;
#[path = "inspector_audio_listener_actions.rs"]
pub(super) mod listener;
pub(crate) use distance::{adjust_distance, authored_source, commit_distance, normalized_distance, sync_source_edit};
pub(super) use distance::{effective_range, valid_distance};

pub(crate) fn source(app: &App, entity: Entity) -> Option<Source> {
    if let Some(host) = host(app) { return host.source(app, entity); }
    app.world.get::<me_audio::AudioSource>(entity).map(super::production::project_source)
}

pub(crate) fn select(state: &mut EditorState, app: &mut App, entity: Option<Entity>, panel: FocusPanel) {
    select_group(state, app, crate::selection::Selection::single(entity), panel);
}

pub(crate) fn select_group(state: &mut EditorState, app: &mut App, selection: crate::selection::Selection, panel: FocusPanel) {
    let entity = selection.active();
    let switching = state.selected_entities() != selection.entities() || matches!(state.audio.preview_owner, Some(Owner::Asset(_))) || importer::active(state);
    if switching && state.audio.draft.is_some() && importer::guard(state, importer::Deferred::Select(selection.clone(), panel)) { return; }
    if switching { importer::invalidate_preview(state, app); }
    state.focus_panel = panel;
    state.select_entities(selection, app);
    crate::color_picker::cancel_stale_canvas_picker(app, state);
    if panel == FocusPanel::Hierarchy {
        state.script_ui.reveal_hierarchy.set(entity);
        if let Some(entity) = entity {
            crate::panels::hierarchy_order::expand_ancestors(&app.world, state, entity);
        }
    }
}

pub(crate) fn create(state: &mut EditorState, app: &mut App, name: String, parent: Option<Entity>, source: Option<Source>, position: [f32; 3]) -> bool {
    if state.is_playing || state.is_paused { return false; }
    let label = if source.is_some() { "Create Audio Source" } else { "Create Audio Listener" };
    let Some(batch) = host(app).and_then(|host| host.plan(app, label, Mutation::Create { name, parent, source, position })) else { return false };
    state.commit_creation(app, batch)
}

pub(crate) fn editable_source(state: &EditorState) -> Option<Entity> {
    state.inspected_entity().filter(|e| can_edit_source(state, *e))
}

fn can_edit_source(state: &EditorState, entity: Entity) -> bool {
    (state.is_playing || !state.is_paused) && !state.locked_entities.contains(&entity.to_bits())
}

pub(crate) fn add(state: &mut EditorState, app: &mut App, entities: Vec<Entity>, listener: bool) {
    let label = if listener { "Add Audio Listener" } else { "Add Audio Source" };
    let mut ops = Vec::with_capacity(entities.len());
    // A headless shell can author components without an audio device. Never
    // turn a live host's rejection into a second, unguarded mutation.
    for entity in entities {
        let edit = if listener { Mutation::Listener(entity, true) } else { Mutation::Source(entity, Some(Source::default())) };
        let batch = match host(app) {
            Some(host) => host.plan(app, label, edit),
            None => super::production::plan(app, label, edit),
        };
        let Some(batch) = batch.filter(|batch| !batch.ops.is_empty()) else {
            state.status_message = format!("{label} is unavailable for the selection");
            return;
        };
        ops.extend(batch.ops);
    }
    if !ops.is_empty() && state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some() {
        if listener { state.audio.fold_listener = false; } else { state.fold_audio = false; }
    }
}

fn commit(state: &mut EditorState, app: &mut App, label: &str, edit: Mutation) -> bool {
    if state.is_playing || state.is_paused { return false; }
    host(app).and_then(|host| host.plan(app, label, edit)).is_some_and(|batch| state.commit_tx(app, batch).is_some())
}

fn changed(state: &mut EditorState, app: &mut App, entity: Entity, old: Source, new: Source, label: &str) -> bool {
    if !can_edit_source(state, entity) { return false; }
    if old == new || distance::same_source_with_dirty_range(&old, &new) { return true; }
    let replace = old.clip != new.clip;
    if state.is_playing {
        let Some(host) = host(app) else { return false; };
        if replace { importer::transport(state, app, Owner::Runtime(entity), Transport::Stop); }
        host.live_source(app, entity, new);
    } else {
        if !commit(state, app, label, Mutation::Source(entity, Some(new))) { return false; }
        if state.audio.preview_owner == Some(Owner::Source(entity)) {
            if replace { importer::invalidate_preview(state, app); }
            else { super::production::sync_source_preview(app, entity, state.audio.preview_spatial); }
        }
    }
    true
}

pub(crate) fn edit_component(state: &mut EditorState, app: &mut App, entity: Entity, action: &str, listener: bool) -> bool {
    match (action, listener) {
        ("copy", listener) => state.audio.copied_source = if listener { None } else { distance::authored_source(app, entity) },
        ("reset", true) => { listener::set_enabled(state, app, entity, true, "Reset Audio Listener"); }
        ("remove", true) => { commit(state, app, "Remove Audio Listener", Mutation::Listener(entity, false)); }
        ("remove", false) if !state.is_playing && !state.is_paused => {
            importer::invalidate_preview(state, app);
            commit(state, app, "Remove Audio Source", Mutation::Source(entity, None));
        }
        ("reset", false) if !state.is_playing && !state.is_paused => {
            if can_edit_source(state, entity) && authored_source(app, entity).is_some_and(|value| value != Default::default())
                && commit(state, app, "Reset Audio Source", Mutation::ResetSource(entity)) && state.audio.preview_owner == Some(Owner::Source(entity)) {
                importer::invalidate_preview(state, app);
            }
        }
        ("paste", false) if !state.is_playing && !state.is_paused => distance::paste_source(state, app, entity),
        ("paste", true) => {
            if let Some((CompKind::AudioListener, Value::AudioListener(value))) = &state.copied_multi_component {
                listener::set_enabled(state, app, entity, value.enabled, "Paste Audio Listener");
            }
        }
        ("reset" | "paste" | "remove", _) => {}
        _ => return false,
    }
    true
}

pub(crate) struct ClipView { pub name: String, pub frames: u64, pub sample_rate: u32, pub error: Option<String> }

pub(crate) fn clip_view(app: &App, state: &EditorState, clip: &Clip) -> ClipView {
    let invalid = |name, message| ClipView { name, frames: 0, sample_rate: 0, error: message };
    match clip {
        Clip::None => invalid("(None)".into(), None),
        Clip::BuiltIn(name) => ClipView { name: (*name).into(), frames: if *name == "chime" { 12_000 } else { 7_200 }, sample_rate: 48_000, error: None },
        Clip::Asset { guid, path } => {
            let label = Path::new(path).file_name().unwrap_or_default().to_string_lossy();
            let Some(host) = host(app) else { return invalid(format!("Missing Audio ({label})"), Some("Audio asset unavailable.".into())); };
            let Some(path) = host.resolve(app, &state.project_root, *guid) else { return invalid(format!("Missing Audio ({label})"), Some("Audio reference could not be resolved.".into())); };
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            match host.asset(app, &state.project_root, &path) {
                Ok(asset) => ClipView { name, frames: asset.clip.frames, sample_rate: asset.clip.sample_rate, error: None },
                Err(error) => invalid(format!("Invalid Audio ({name})"), Some(error.message)),
            }
        }
    }
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn active_listeners(app: &App) -> Vec<Entity> {
    let listener = me_scene::resolve_scene_audio_listener(&app.world);
    listener.active.into_iter().chain(listener.conflicts).collect()
}

pub(crate) fn find_bus(name: &str) -> Option<Bus> { Bus::ALL.into_iter().find(|bus| bus.label() == name) }

pub(crate) struct DropAudioAsset<'a> { pub path: &'a Path, pub entity: Option<Entity>, pub position: [f32; 3] }

pub(super) fn can_drop(state: &EditorState, app: &App, entity: Option<Entity>) -> bool {
    !state.is_playing && !state.is_paused && entity.is_none_or(|e| !state.locked_entities.contains(&e.to_bits()) && app.world.get::<me_ecs::LocalTransform>(e).is_some())
}

fn import_clip(state: &mut EditorState, app: &mut App, path: &Path) -> Option<Clip> {
    if !super::is_audio(path) { return None; }
    let host = host(app)?;
    let asset = host.asset(app, &state.project_root, path).or_else(|_| host.import(app, &state.project_root, path, None))
        .map_err(|error| state.status_message = error.message).ok()?;
    Some(Clip::Asset { guid: asset.guid, path: state.rel_path(path) })
}

pub(crate) fn shared_sources(state: &EditorState, app: &App) -> bool {
    state.inspected_entities().len() > 1 && state.inspected_entities().iter().all(|&e| can_drop(state, app, Some(e)) && app.world.get::<me_audio::AudioSource>(e).is_some())
}

fn assign_clip(state: &mut EditorState, app: &mut App, clip: Clip) {
    if !shared_sources(state, app) { return; }
    let clip = super::production::authored_clip(clip);
    crate::inspector_actions::fields::edit_selection(state, app, crate::state::CompKind::AudioSource, |value| {
        if let crate::inspector_actions::multi_components::Value::AudioSource(source) = value { source.clip.clone_from(&clip); }
    });
}

pub(super) fn drop_shared_clip(state: &mut EditorState, app: &mut App, path: &Path) -> bool {
    if !shared_sources(state, app) { return false; }
    let Some(clip) = import_clip(state, app, path) else { return false; };
    assign_clip(state, app, clip);
    true
}

pub(crate) fn drop_audio_asset(state: &mut EditorState, app: &mut App, DropAudioAsset { path, entity, position }: DropAudioAsset<'_>) -> bool {
    if !can_drop(state, app, entity) { return false; }
    if entity.is_some_and(|entity| app.world.get_entity(entity).is_err()) || !position.iter().all(|axis| axis.is_finite()) {
        state.status_message = "Audio drop target is no longer available".into();
        return false;
    }
    if let Err(error) = super::input::drop::validate_asset(state, app, path) {
        state.status_message = error;
        return false;
    }
    let Some(host) = host(app) else { return false };
    let asset = match host.asset_for_drop(app, &state.project_root, path) {
        Ok(asset) => asset,
        Err(error) => { state.status_message = error.message; return false; }
    };
    let clip = Clip::Asset { guid: asset.guid, path: state.rel_path(path) };
    if let Some(entity) = entity {
        if let Some(old) = source(app, entity) {
            let next = Source { clip: clip.clone(), ..old.clone() };
            changed(state, app, entity, old, next, "Bind Audio Clip");
            source(app, entity).is_some_and(|source| source.clip == clip)
        } else {
            commit(state, app, "Add Audio Source", Mutation::Source(entity, Some(Source { clip, ..Source::default() })))
        }
    } else {
        create(state, app, path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), None, Some(Source { clip, ..Source::default() }), position)
    }
}

fn ping(state: &mut EditorState, app: &mut App, clip: &Clip) {
    let Clip::Asset { guid, path } = clip else { return };
    let actual = host(app).and_then(|host| host.resolve(app, &state.project_root, *guid));
    let absolute = actual.unwrap_or_else(|| state.project_root.join(path));
    if absolute.is_file() {
        crate::control_actions::click_asset(state, absolute.clone(), false, false, app, None);
        if state.audio.deferred.is_none() {
            crate::inspector_pro::ping::ping_project_asset(state, &absolute, None, false);
            state.focus_panel = FocusPanel::Project;
        }
    } else if let Some(folder) = absolute.ancestors().skip(1).find(|folder| folder.is_dir() && folder.starts_with(&state.assets_root)) {
        crate::control_actions::click_asset(state, folder.to_owned(), true, false, app, None);
        state.focus_panel = FocusPanel::Project;
    }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !id.starts_with("Audio") && !matches!(id, "Fold_Audio" | "Fold_AudioLst" | "Fold_AudioMixer") { return false; }
    if id.starts_with("AudioImport") || id.starts_with("AudioAsset") { return false; }
    if id.starts_with("AudioEdit_") { return super::input::focus_number(id, state, app); }
    match id {
        "Fold_Audio" => state.fold_audio = !state.fold_audio,
        "Fold_AudioLst" => state.audio.fold_listener = !state.audio.fold_listener,
        "Fold_AudioMixer" => state.audio.mixer_open = !state.audio.mixer_open,
        "AudioRetryDeviceBtn" => { if let Some(host) = host(app) { host.retry_device(app); } }
        "AudioClipPickBtn" | "AudioRebindClipBtn" => super::picker::open(state, app),
        "AudioClipSearchInput" => super::picker::focus_search(state),
        "AudioClipPageNextBtn" => super::picker::page(state, app, true),
        "AudioClipPagePrevBtn" => super::picker::page(state, app, false),
        "AudioBusPickBtn" => state.open_menu = OpenMenu::AudioBusPick,
        _ if id.starts_with("AudioLst") || id.starts_with("AudioFix") && id != "AudioFixRangeBtn" => return listener::command(id, state, app),
        _ if id.starts_with("AudioBusMute_") => {
            if let (Some(host), Some(bus)) = (host(app), id.strip_prefix("AudioBusMute_").and_then(find_bus)) {
                let mut view = host.bus(app, bus);
                view.muted = !view.muted;
                host.set_bus(app, bus, view);
            }
        }
        _ => return source_command(id, state, app),
    }
    true
}

fn source_command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if id.starts_with("AudioClip_") || id == "AudioClipClearBtn" { return choose_clip(id, state, app); }
    let Some(entity) = state.inspected_entity() else { return false };
    let Some(old) = source(app, entity) else { return false };
    let mut next = old.clone();
    let owner = if state.is_playing { Owner::Runtime(entity) } else { Owner::Source(entity) };
    let view = || clip_view(app, state, &old.clip);
    match id {
        "AudioClipPingBtn" | "AudioLocateAssetBtn" => ping(state, app, &old.clip),
        "AudioPlayOnAwakeToggle" => next.awake = !old.awake,
        "AudioLoopToggle" => next.looping = !old.looping,
        "AudioLoopRegionCustomToggle" if old.looping => next.region = old.region.is_none().then(|| [0, view().frames]),
        "AudioSpatialToggle" => next.spatial = !old.spatial,
        "AudioFixRangeBtn" => {
            if old.spatial && !valid_distance(&old) {
                (next.min, next.max) = effective_range(&old);
                if commit_distance(state, app, entity, next) { state.audio.distance_adjusted = None; }
            }
            return true;
        }
        "AudioSrcPreviewSpatialToggle" if !state.is_playing && view().frames > 0 => {
            state.audio.preview_spatial = !state.audio.preview_spatial;
            if state.audio.preview_owner.as_ref() == Some(&owner) {
                importer::transport(state, app, owner, Transport::Spatial(state.audio.preview_spatial));
            }
        }
        "AudioSrcPreviewPlayPauseBtn" if !state.is_playing && view().frames > 0 => importer::toggle_transport(state, app, owner),
        "AudioSrcPreviewStopBtn" if !state.is_playing => importer::transport(state, app, owner, Transport::Stop),
        "AudioRetryPlayBtn" if !state.is_paused && view().frames > 0 => importer::transport(state, app, owner, Transport::Play { spatialize_preview: state.audio.preview_spatial }),
        "AudioRuntimePlayBtn" if state.is_playing && !state.is_paused && view().frames > 0 => importer::transport(state, app, owner, Transport::Play { spatialize_preview: false }),
        "AudioRuntimePauseResumeBtn" if state.is_playing && !state.is_paused => {
            let action = if importer::voice(state, app, &owner).playback == Playback::Paused { Transport::Resume } else { Transport::Pause };
            importer::transport(state, app, owner, action);
        }
        "AudioRuntimeStopBtn" if state.is_playing => importer::transport(state, app, owner, Transport::Stop),
        _ => {
            if let Some(bus) = id.strip_prefix("AudioBusPick_").and_then(find_bus) { next.bus = bus; }
            else { return false; }
        }
    }
    if id.starts_with("AudioBusPick_") { super::input::close_popup(state); }
    changed(state, app, entity, old, next, "Edit Audio Source");
    true
}

fn choose_clip(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let from_picker = id != "AudioClipClearBtn";
    if from_picker && !super::picker::target_current(state) { return true; }
    let clip = match id {
        "AudioClipClearBtn" | "AudioClip_None" => Clip::None,
        "AudioClip_BuiltIn_chime" => Clip::BuiltIn("chime"),
        "AudioClip_BuiltIn_beep" => Clip::BuiltIn("beep"),
        _ if id.starts_with("AudioClip_Asset_") => {
            let Some(clip) = super::picker::selected(id, state, app) else {
                state.status_message = "Audio clip is no longer available. Refresh Project assets and try again.".into();
                return true;
            };
            clip
        }
        _ => return false,
    };
    if state.inspected_entities().len() > 1 {
        if !from_picker { return false; }
        super::input::close_popup(state);
        assign_clip(state, app, clip);
        return true;
    }
    let Some(entity) = state.inspected_entity() else { return false; };
    let Some(old) = source(app, entity) else { return false; };
    if from_picker { super::input::close_popup(state); }
    let next = Source { clip, ..old.clone() };
    changed(state, app, entity, old, next, "Edit Audio Source");
    true
}

pub(crate) fn parse_number(id: &str, text: &str) -> Option<f64> {
    let value = text.trim().parse::<f64>().ok()?;
    (value.is_finite() && (!id.contains("Loop") || value >= 0.0 && text.trim().parse::<u64>().is_ok()) && (!id.ends_with("Priority") || value.fract() == 0.0)).then_some(value)
}

pub(crate) fn valid_number(id: &str, text: &str) -> bool { parse_number(id, text).is_some() }

pub(crate) fn distance_field(id: &str) -> bool { matches!(id, "AudioEdit_MinDist" | "AudioEdit_MaxDist") }

pub(crate) fn write_number(state: &mut EditorState, app: &mut App, id: &str, text: &str) -> bool {
    let Some(value) = parse_number(id, text) else { return false };
    if let Some(bus) = id.strip_prefix("AudioEdit_BusGain_").and_then(find_bus) {
        if let Some(host) = host(app) {
            let mut view = host.bus(app, bus);
            view.gain = value.clamp(0.0, 2.0) as f32;
            host.set_bus(app, bus, view);
        }
        return true;
    }
    let Some(entity) = editable_source(state) else { return false };
    let Some(old) = source(app, entity) else { return false };
    let mut next = old.clone();
    match id {
        "AudioEdit_Priority" => next.priority = value.clamp(0.0, 255.0) as u8,
        "AudioEdit_Volume" => next.volume = value.clamp(0.0, 2.0) as f32,
        "AudioEdit_Pitch" => next.pitch = me_audio::sanitize_pitch(value) as f32,
        "AudioEdit_LoopStart" | "AudioEdit_LoopEnd" => {
            if let Some(region) = &mut next.region { region[usize::from(id.ends_with("End"))] = text.trim().parse().unwrap_or_default(); }
        }
        "AudioEdit_MinDist" | "AudioEdit_MaxDist" => {
            if state.is_playing || !old.spatial { return false; }
            let edit_min = id.ends_with("MinDist");
            let distance = value.clamp(-f64::from(f32::MAX), f64::from(f32::MAX)) as f32;
            if !adjust_distance(&mut next, edit_min, distance) { return false; }
            let clamped = (!edit_min && distance < next.min + 0.01).then_some((entity, next.min, next.max));
            if (old.min, old.max) != (next.min, next.max) && !commit_distance(state, app, entity, next) { return false; }
            state.audio.distance_adjusted = clamped;
            return true;
        }
        _ => return false,
    }
    changed(state, app, entity, old, next, "Edit Audio Source")
}

pub(crate) fn finish_source_drag(state: &mut EditorState, app: &mut App, entity: Entity, initial: Source, cancel: bool) {
    let Some(host) = host(app) else { return };
    let Some(current) = host.source(app, entity) else { return };
    if current == initial || state.is_playing && !cancel { return; }
    host.live_source(app, entity, initial.clone());
    if !cancel { changed(state, app, entity, initial, current, "Edit Audio Source"); }
    else if state.audio.preview_owner == Some(Owner::Source(entity)) {
        super::production::sync_source_preview(app, entity, state.audio.preview_spatial);
    }
}
