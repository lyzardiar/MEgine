//! Production adapter from Editor commands to the shared asset, scene and audio engine.

use super::{AssetInfo, AudioHost, Bus, BusView, Clip, ImportError, ImportSettings, Lifecycle, Mutation, Owner, Playback, Source, Transport, Voice};
use me_app::App;
use me_audio::{AudioBus, AudioClipRef, AudioEngine, AudioListener, AudioSessionMode, AudioSource, BusState, MixerGroupRef, PlaybackState, VoiceParams};
use me_base::{AssetGuid, Vec3};
use me_ecs::{Entity, WorldTransform};
use me_scene::TransactionBatch;
use std::path::{Path, PathBuf};

#[path = "editor_audio_assets.rs"]
mod assets;
pub(crate) use assets::{index_ready, index_source, install_index, residency_stats};

struct EditorAudioHost;

#[derive(Default)]
struct Runtime {
    headless: bool,
    preview: Option<(Owner, VoiceParams)>,
    listener_warnings: u64,
    assets: assets::Index,
}

pub(crate) fn install(app: &mut App, headless: bool) {
    app.world.insert_non_send(super::Host(&EditorAudioHost));
    app.world.insert_non_send(Runtime { headless, ..Default::default() });
}

pub(crate) fn enter_play(state: &mut crate::state::EditorState, app: &mut App) {
    super::lifecycle(app, Lifecycle::GameMute(state.game_mute_audio));
    assets::refresh(app, &state.project_root);
    let refs = scene_clip_refs(&mut app.world);
    for error in prepare_scene_clips(&mut app.world, &state.project_root, &refs, true) { state.log("WARN", error); }
    crate::audio_mixer_echo::finish_drag(&mut state.mixer, app, false, true);
    let cancel = state.mixer.compressor_input.dragging();
    state.mixer.finish_drag(cancel, app, false);
    crate::audio_mixer_input::mode_changed(state, true);
    if let Err(error) = state.mixer.sync(app) { state.log("WARN", error); }
    super::lifecycle(app, Lifecycle::EnterPlay);
    state.play_audio_paused = Some(false);
    state.sync_game_lifecycle(app);
}

pub(crate) fn exit_play(state: &mut crate::state::EditorState, app: &mut App) {
    state.mixer.finish_drag(true, app, true);
    crate::audio_mixer_input::mode_changed(state, false);
    state.play_audio_paused = None;
    super::lifecycle(app, Lifecycle::ExitPlay);
}

// The scene switch callback borrows the world directly. Reuse the current
// project index on switches, without resetting the mixer or restarting Play.
pub(crate) fn scene_clip_refs(world: &mut me_ecs::World) -> Vec<AssetGuid> {
    let mut refs: Vec<_> = world.query::<&AudioSource>().iter(world).filter_map(|source| match &source.clip {
        AudioClipRef::Asset { guid, .. } => Some(*guid),
        _ => None,
    }).collect();
    refs.sort_unstable();
    refs.dedup();
    refs
}

pub(crate) fn prepare_scene_clips(world: &mut me_ecs::World, root: &Path, refs: &[AssetGuid], mount: bool) -> Vec<String> {
    if world.get_non_send::<Runtime>().is_none() { return Vec::new(); }
    assets::retain_clips(world, refs);
    if !mount { return Vec::new(); }
    refs.iter().filter_map(|&guid| assets::register(world, root, guid).err()).collect()
}

pub(crate) fn report_listener_warning(state: &mut crate::state::EditorState, app: &mut App) {
    let Some((count, active)) = app.world.get_non_send::<AudioEngine>().and_then(|audio| {
        let listener = audio.listener_telemetry();
        (!listener.conflicts.is_empty()).then(|| (audio.stats().listener_conflict_warnings, listener.active))
    }) else { return; };
    let Some(mut runtime) = app.world.get_non_send_mut::<Runtime>() else { return; };
    if count == runtime.listener_warnings { return; }
    runtime.listener_warnings = count;
    let label = active.and_then(|entity| app.world.get::<me_scene::SceneName>(entity)).map_or("AudioListener", |name| name.0.as_str());
    state.log("WARN", format!("Multiple active AudioListeners. Primary listener: {label}"));
}

pub(crate) fn advance_edit_preview(app: &mut App, seconds: f64) {
    if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>()
        && audio.session_mode() == AudioSessionMode::Edit && (audio.preview_slot().is_some() || audio.is_snapshot_transitioning()) {
        audio.advance_mock(seconds);
    }
    if app.world.get_non_send::<Runtime>().is_some_and(|runtime| runtime.preview.is_some())
        && app.world.get_non_send::<AudioEngine>().is_some_and(|audio| audio.preview_slot().is_none()) {
        release_preview(app);
    }
}

fn release_preview(app: &mut App) {
    app.world.non_send_mut::<Runtime>().preview = None;
    if app.world.get_non_send::<AudioEngine>().is_some_and(|audio| audio.session_mode() == AudioSessionMode::Edit) {
        assets::retain_clips(&mut app.world, &[]);
    }
}

pub(crate) fn clip_ref(source: &AudioSource) -> AudioClipRef {
    if source.clip == AudioClipRef::None && !source.clip_id.is_empty() { AudioClipRef::BuiltIn(source.clip_id.clone()) }
    else { source.clip.clone() }
}

pub(super) fn project_source(source: &AudioSource) -> Source {
    let clip = match clip_ref(source) {
        AudioClipRef::Asset { guid, path } => Clip::Asset { guid, path },
        AudioClipRef::BuiltIn(name) if name == "chime" => Clip::BuiltIn("chime"),
        AudioClipRef::BuiltIn(name) if name == "beep" => Clip::BuiltIn("beep"),
        _ => Clip::None,
    };
    Source {
        clip, bus: match source.bus { AudioBus::Master => Bus::Master, AudioBus::Music => Bus::Music, AudioBus::Sfx => Bus::Sfx, AudioBus::Ui => Bus::Ui },
        awake: source.play_on_awake, looping: source.looping, region: source.loop_region, priority: source.priority,
        volume: source.volume, pitch: source.pitch as f32, spatial: source.spatial, min: source.min_distance, max: source.max_distance,
    }
}

fn audio_bus(bus: Bus) -> AudioBus {
    match bus { Bus::Master => AudioBus::Master, Bus::Music => AudioBus::Music, Bus::Sfx => AudioBus::Sfx, Bus::Ui => AudioBus::Ui }
}

pub(crate) fn authored_clip(clip: Clip) -> AudioClipRef {
    match clip {
        Clip::None => AudioClipRef::None,
        Clip::BuiltIn(name) => AudioClipRef::BuiltIn(name.into()),
        Clip::Asset { guid, path } => AudioClipRef::Asset { guid, path },
    }
}

fn audio_source(value: Source, previous: Option<&AudioSource>) -> AudioSource {
    let (clip, clip_id) = if let Some(previous) = previous.filter(|previous| project_source(previous).clip == value.clip) {
        (previous.clip.clone(), previous.clip_id.clone())
    } else {
        (authored_clip(value.clip), String::new())
    };
    AudioSource {
        clip, clip_id, bus: audio_bus(value.bus), play_on_awake: value.awake, looping: value.looping,
        output_group: previous.and_then(|source| source.output_group.clone()),
        loop_region: value.region, priority: value.priority, volume: value.volume, pitch: f64::from(value.pitch),
        spatial: value.spatial, min_distance: value.min, max_distance: value.max,
        play_requested: previous.is_some_and(|source| source.play_requested),
    }
}

pub(super) fn plan(app: &App, label: &str, edit: Mutation) -> Option<TransactionBatch> {
    use me_ecs::LocalTransform;
    use me_scene::{SceneOp, SerializedAudioSource};
    let op = match edit {
        Mutation::Source(entity, value) => {
            let previous = app.world.get::<AudioSource>(entity);
            let value = value.map(|value| SerializedAudioSource::from(&audio_source(value, previous)));
            SceneOp::SetAudioSource { entity_bits: entity.to_bits(), value }
        }
        Mutation::ResetSource(entity) => SceneOp::SetAudioSource { entity_bits: entity.to_bits(), value: Some(SerializedAudioSource::default()) },
        Mutation::Listener(entity, present) => SceneOp::SetAudioListener { entity_bits: entity.to_bits(), present },
        Mutation::Create { name, parent, source, position } => {
            crate::scene_ops::create::plan(app, parent, &name, LocalTransform::from_translation(Vec3::from_array(position)), |entity| {
                if let Some(source) = source { entity.insert(audio_source(source, None)); } else { entity.insert(AudioListener::default()); }
            })?
        }
    };
    Some(TransactionBatch { label: label.into(), ops: vec![op] })
}

fn spatial(app: &App, entity: Entity, source: &AudioSource, enabled: bool) -> (f32, f32) {
    if !enabled || !source.spatial { return (source.volume, 0.0); }
    let listener = me_scene::resolve_scene_audio_listener(&app.world);
    let position = app.world.get::<WorldTransform>(entity).map_or(Vec3::ZERO, WorldTransform::translation);
    source.effective_gain_pan(&listener, position)
}

fn preview_group(source: &AudioSource) -> MixerGroupRef {
    source.output_group.clone().unwrap_or_else(|| MixerGroupRef { id: source.bus.into(), name_hint: String::new() })
}

fn start_voice(app: &mut App, root: &Path, owner: &Owner, spatialize_preview: bool) -> Result<(), String> {
    let session = app.world.get_non_send::<AudioEngine>().ok_or("Audio Engine unavailable")?.session_mode();
    if !matches!(owner, Owner::Runtime(_)) && session != AudioSessionMode::Edit { return Err("Audio preview requires Edit mode".into()); }
    let (clip, source, gain, pan) = match owner {
        Owner::Asset(path) => {
            let guid = assets::audition(app, root, path)?;
            (AudioClipRef::Asset { guid, path: String::new() }, AudioSource::default(), 1.0, 0.0)
        }
        Owner::Source(entity) | Owner::Runtime(entity) => {
            let source = app.world.get::<AudioSource>(*entity).cloned().ok_or("AudioSource was removed")?;
            if matches!(owner, Owner::Runtime(_)) && !crate::state::EditorState::is_entity_active(app, *entity) { return Err("AudioSource is inactive".into()); }
            let (gain, pan) = spatial(app, *entity, &source, spatialize_preview || matches!(owner, Owner::Runtime(_)));
            (clip_ref(&source), source, gain, pan)
        }
    };
    if !matches!(owner, Owner::Asset(_)) && let AudioClipRef::Asset { guid, .. } = clip { assets::register(&mut app.world, root, guid)?; }

    let mut audio = app.world.get_non_send_mut::<AudioEngine>().ok_or("Audio Engine unavailable")?;
    if let Owner::Runtime(entity) = owner {
        if audio.session_mode() != AudioSessionMode::Play || audio.session_paused() { return Err("Audio session is paused or stopped".into()); }
        return audio.play_entity_voice(*entity, &source, gain, pan).map(|_| ()).map_err(|error| error.to_string());
    }
    let params = VoiceParams::from_source(&source, gain, pan);
    let result = if matches!(owner, Owner::Source(_)) {
        audio.play_group_preview(&clip, params, preview_group(&source))
    } else {
        audio.play_preview(&clip, params)
    };
    if let Err(error) = result {
        release_preview(app);
        return Err(error.to_string());
    }
    let active = match clip { AudioClipRef::Asset { guid, .. } => Some(guid), _ => None };
    assets::retain_clips(&mut app.world, active.as_slice());
    if let Some(mut runtime) = app.world.get_non_send_mut::<Runtime>() {
        runtime.preview = Some((owner.clone(), params));
    }
    Ok(())
}

pub(crate) fn canonicalize_paths(app: &mut App, root: &Path, scene: &mut me_scene::SceneAsset) {
    assets::refresh(app, root);
    assets::canonicalize_paths(app, scene);
}

pub(crate) fn sync_source_preview(app: &mut App, entity: Entity, spatialize: bool) {
    let owner = Owner::Source(entity);
    let _ = EditorAudioHost.transport(app, Path::new(""), &owner, Transport::Spatial(spatialize));
}

impl AudioHost for EditorAudioHost {
    fn asset(&self, app: &App, root: &Path, path: &Path) -> Result<AssetInfo, ImportError> { assets::info(app, root, path) }

    fn asset_for_drop(&self, app: &mut App, root: &Path, path: &Path) -> Result<AssetInfo, ImportError> {
        assets::bind_source(app, root, path)
    }

    fn inspect_asset(&self, app: &mut App, root: &Path, path: &Path) -> Result<AssetInfo, ImportError> {
        assets::inspect(app, root, path)
    }

    fn inspection_worker(&self, app: &App) -> Option<super::inspection::ReadPreview> {
        app.world.get_non_send::<Runtime>().filter(|runtime| !runtime.headless)
            .map(|_| assets::read_preview as super::inspection::ReadPreview)
    }

    fn accept_inspection(&self, app: &mut App, root: &Path, path: &Path, asset: &AssetInfo) {
        assets::accept_inspection(app, root, path, asset);
    }

    fn refresh_assets(&self, app: &mut App, root: &Path) { assets::refresh(app, root); }

    fn resolve(&self, app: &App, root: &Path, guid: AssetGuid) -> Option<PathBuf> { assets::resolve(app, root, guid) }

    fn audio_assets(&self, app: &App, root: &Path) -> Vec<(PathBuf, AssetGuid)> { assets::entries(app, root) }

    fn clip_catalog(&self, app: &App, root: &Path) -> Option<std::rc::Rc<super::picker::Catalog>> {
        assets::catalog(app, root)
    }

    fn import(&self, app: &mut App, root: &Path, path: &Path, settings: Option<ImportSettings>) -> Result<AssetInfo, ImportError> {
        assets::import(app, root, path, settings, None)
    }

    fn import_draft(&self, app: &mut App, root: &Path, path: &Path, settings: ImportSettings, expected: &super::inspection::Revision) -> Result<AssetInfo, ImportError> {
        assets::import(app, root, path, Some(settings), Some(expected))
    }

    fn source(&self, app: &App, entity: Entity) -> Option<Source> { app.world.get::<AudioSource>(entity).map(project_source) }

    fn plan(&self, app: &App, label: &str, edit: Mutation) -> Option<TransactionBatch> { plan(app, label, edit) }

    fn live_source(&self, app: &mut App, entity: Entity, source: Source) {
        let Some(previous) = app.world.get::<AudioSource>(entity) else { return; };
        let source = audio_source(source, Some(previous));
        let (gain, pan) = spatial(app, entity, &source, true);
        let params = VoiceParams::from_source(&source, gain, pan);
        app.world.entity_mut(entity).insert(source);
        if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>()
            && let Some(voice) = audio.entity_voice(entity)
            && let Err(error) = audio.update_voice(voice, params) {
            tracing::warn!(?entity, %error, "failed to update AudioSource");
        }
    }

    fn voice(&self, app: &App, owner: &Owner) -> Voice {
        let Some(audio) = app.world.get_non_send::<AudioEngine>() else { return Voice::default(); };
        let telemetry = match owner {
            Owner::Runtime(entity) => audio.entity_voice_telemetry(*entity),
            _ if app.world.get_non_send::<Runtime>().and_then(|runtime| runtime.preview.as_ref()).is_some_and(|(active, _)| active == owner) => audio.preview_telemetry(),
            _ => None,
        };
        let Some(voice) = telemetry else { return Voice::default(); };
        Voice {
            playback: match voice.state { PlaybackState::Stopped => Playback::Stopped, PlaybackState::Playing => Playback::Playing, PlaybackState::Paused => Playback::Paused },
            frame: voice.cursor, frames: voice.total_frames, sample_rate: voice.sample_rate, id: (voice.state != PlaybackState::Stopped).then_some(voice.id.0),
            residency: format!("{:?}", voice.load_type), loops: voice.loop_count, underruns: voice.underrun_count,
            diagnostic: voice.error.map(|error| (matches!(error, me_audio::AudioError::VoiceLimitExceeded { .. }), error.to_string())),
        }
    }

    fn transport(&self, app: &mut App, root: &Path, owner: &Owner, action: Transport) -> Result<(), String> {
        if let Transport::Play { spatialize_preview } = action { return start_voice(app, root, owner, spatialize_preview); }
        let mut preview = app.world.get_non_send::<Runtime>().and_then(|runtime| runtime.preview.as_ref())
            .filter(|(active, _)| active == owner).map(|(_, params)| *params);
        let mut group = None;
        if let Transport::Spatial(enabled) = action && let (Owner::Source(entity), Some(params)) = (owner, &mut preview)
            && let Some(source) = app.world.get::<AudioSource>(*entity) {
            let (gain, pan) = spatial(app, *entity, source, enabled);
            *params = VoiceParams::from_source(source, gain, pan);
            group = Some(preview_group(source));
        }
        let mut audio = app.world.get_non_send_mut::<AudioEngine>().ok_or("Audio Engine unavailable")?;
        let id = match owner { Owner::Runtime(entity) => audio.entity_voice(*entity), _ if preview.is_some() => audio.preview_slot(), _ => None };
        let Some(id) = id else { return Ok(()); };
        match action {
            Transport::Pause => audio.pause_voice(id),
            Transport::Resume if !matches!(owner, Owner::Runtime(_)) || !audio.session_paused() => audio.resume_voice(id),
            Transport::Stop => {
                audio.stop_voice(id);
                if preview.is_some() { release_preview(app); }
                return Ok(());
            }
            Transport::Seek(frame) => audio.seek_voice(id, frame).map_err(|error| error.to_string())?,
            Transport::Loop(looping) => if let Some(params) = &mut preview { params.looping = looping; },
            _ => {}
        }
        if matches!(action, Transport::Spatial(_) | Transport::Loop(_)) && let Some(params) = preview {
            match group {
                Some(group) => audio.update_group_preview(id, params, &group),
                None => audio.update_voice(id, params),
            }.map_err(|error| error.to_string())?;
            if let Some(mut runtime) = app.world.get_non_send_mut::<Runtime>() {
                runtime.preview = Some((owner.clone(), params));
            }
        }
        Ok(())
    }

    fn lifecycle(&self, app: &mut App, action: Lifecycle) {
        if matches!(action, Lifecycle::SceneChanging | Lifecycle::EnterPlay | Lifecycle::ExitPlay)
            && let Some(mut runtime) = app.world.get_non_send_mut::<Runtime>()
        {
            runtime.preview = None;
        }
        if matches!(action, Lifecycle::SceneChanging | Lifecycle::ExitPlay) {
            me_audio::stop_all_scene_voices(&mut app.world);
            assets::retain_clips(&mut app.world, &[]);
        }
        let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() else { return; };
        match action {
            Lifecycle::StopPreview => {
                audio.stop_preview();
                release_preview(app);
            }
            Lifecycle::SceneChanging => audio.end_play_session(),
            Lifecycle::EnterPlay => audio.begin_play_session(),
            Lifecycle::ExitPlay => audio.end_play_session(),
            Lifecycle::Pause(true) => audio.pause_session(),
            Lifecycle::Pause(false) => audio.resume_session(),
            Lifecycle::BeforeStep => { audio.pause_session(); audio.begin_session_step(); }
            Lifecycle::AfterStep => audio.finish_session_step(),
            Lifecycle::GameMute(muted) => audio.set_editor_mute(muted),
        }
    }

    fn bus(&self, app: &App, bus: Bus) -> BusView {
        app.world.get_non_send::<AudioEngine>().map_or_else(BusView::default, |audio| {
            let view = audio.bus_telemetry(audio_bus(bus));
            BusView { gain: view.state.volume, muted: view.state.muted, voices: view.active_voices }
        })
    }

    fn set_bus(&self, app: &mut App, bus: Bus, view: BusView) {
        if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
            audio.set_bus_state(audio_bus(bus), BusState { volume: view.gain, muted: view.muted });
        }
    }

    fn device_status(&self, app: &App) -> Option<&'static str> {
        app.world.get_non_send::<AudioEngine>().map(|audio| audio.device_status().label())
    }

    fn retry_device(&self, app: &mut App) {
        if app.world.get_non_send::<Runtime>().is_some_and(|runtime| !runtime.headless)
            && let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>()
            && let Err(error) = audio.retry_audio_device() {
            tracing::warn!(%error, "Audio device retry failed");
        }
    }
}
