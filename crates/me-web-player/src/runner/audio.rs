mod buffers;
mod mixer;
mod voice;

use self::{buffers::{BufferState, Buffers}, mixer::Mixer, voice::{Play, Voice}};
use super::BootFailure;
use me_audio::{AudioSource, sanitize_pitch};
use me_base::Vec3;
use me_ecs::{Entity, Query, SceneHierarchy, World, WorldTransform, bevy_ecs::system::SystemState};
use me_platform::Vfs;
use me_project::{audio_mixer::AudioMixerAsset, web_bundle::{audio::{WEB_AUDIO_PACK, WebAudioPack}, manifest::WebFileEntry}};
use me_scene::{SceneStartupSnapshot, WebClipId, WebMixer, WebOneShotAudio, resolve_scene_audio_listener};
use std::{collections::HashSet, sync::Arc};
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{AudioContext, AudioContextState};

const MAX_VOICES: usize = 16;

type Sources = Query<'static, 'static, (Entity, Option<&'static WorldTransform>, &'static mut AudioSource)>;

pub(super) struct WebAudio {
    context: Option<AudioContext>,
    unavailable: bool,
    running: bool,
    buffers: Buffers,
    mixer: Option<Mixer>,
    sources: SystemState<(Sources, SceneHierarchy<'static, 'static>)>,
    awake: HashSet<Entity>,
    pending: Vec<Play>,
    voices: Vec<Voice>,
}

impl WebAudio {
    pub(super) fn load(world: &mut World, vfs: Arc<Vfs>, files: &[WebFileEntry]) -> Result<Option<Self>, BootFailure> {
        let entry = files.iter().find(|file| file.path == WEB_AUDIO_PACK);
        let pack = if let Some(entry) = entry {
            let error = |message: String| BootFailure::new("InvalidWebAudioPack", "asset_preload", message).asset(WEB_AUDIO_PACK);
            if !entry.required || !entry.vfs { return Err(error("Audio index must be a required VFS entry".into())); }
            let bytes = vfs.read_shared_bytes(WEB_AUDIO_PACK).map_err(|reason| error(reason.to_string()))?;
            let pack: WebAudioPack = serde_json::from_slice(&bytes).map_err(|reason| error(reason.to_string()))?;
            pack.validate().map_err(error)?;
            for (guid, clip) in &pack.clips {
                let path = clip.path(*guid);
                if !files.iter().any(|file| file.path == path && file.required && file.vfs && file.bytes > 0) || !vfs.exists(&path) {
                    return Err(BootFailure::new("AssetMissing", "asset_preload", "Packaged audio clip is missing from the required VFS").asset(&path));
                }
            }
            pack
        } else { WebAudioPack { mixer: AudioMixerAsset::builtin_default(), clips: Default::default() } };
        let present = WebOneShotAudio::install_with_assets(world, pack.clips.keys().copied());
        if !present && entry.is_none() { return Ok(None); }
        let startup_snapshot = world.get_resource::<SceneStartupSnapshot>().map(|snapshot| snapshot.0);
        world.insert_resource(WebMixer::new(pack.mixer, startup_snapshot));
        Ok(Some(Self {
            context: None, unavailable: false, running: false, buffers: Buffers::new(pack.clips, vfs), mixer: None,
            sources: SystemState::new(world), awake: HashSet::new(), pending: Vec::new(), voices: Vec::new(),
        }))
    }

    pub(super) fn resume(&mut self) {
        if self.unavailable { return; }
        if self.context.is_none() {
            self.context = AudioContext::new().ok();
            self.unavailable = self.context.is_none();
        }
        if let Some(context) = &self.context && context.state() != AudioContextState::Running { ignore_rejection(context.resume()); }
    }

    pub(super) fn prepare(&mut self, world: &mut World) {
        let Some(context) = &self.context else { return; };
        let running = context.state() == AudioContextState::Running;
        if let Some(mut state) = world.get_resource_mut::<WebMixer>() {
            state.flush(context.current_time());
            if running && self.mixer.is_none() && !self.unavailable {
                match Mixer::new(context, &state) {
                    Ok(mixer) => self.mixer = Some(mixer),
                    Err(error) => { self.unavailable = true; web_sys::console::warn_2(&JsValue::from_str("Audio Mixer initialization failed"), &error); }
                }
            }
        }
        let running = running && self.mixer.is_some();
        if running != self.running {
            self.running = running;
            if let Some(mut queue) = world.get_resource_mut::<WebOneShotAudio>() { queue.set_enabled(running); }
            if !running { self.pending.retain(|play| play.entity.is_some()); }
        }
        if running { self.voices.retain(|voice| !voice.ended()); }
    }

    pub(super) fn play_pending(&mut self, world: &mut World) {
        if let Some(mut state) = world.get_resource_mut::<WebMixer>() {
            let now = self.context.as_ref().map_or(0.0, |context| context.current_time());
            state.flush(now);
            if let Some(mixer) = &mut self.mixer && let Err(error) = mixer.sync_gains(&state, now) {
                web_sys::console::warn_2(&JsValue::from_str("Audio Mixer fader update failed"), &error);
            }
        }
        if !self.running { return; }
        let (Some(context), Some(mixer)) = (&self.context, &self.mixer) else { return; };
        let listener = resolve_scene_audio_listener(world);
        let (mut sources, hierarchy) = self.sources.get_mut(world).expect("audio system state contains only queries");
        let active = |entity| hierarchy.is_active(entity) && sources.get(entity).is_ok();
        self.voices.retain(|voice| voice.request.entity.is_none_or(active));
        self.pending.retain(|request| request.entity.is_none_or(active));
        self.awake.retain(|&entity| active(entity));
        for (entity, transform, mut source) in &mut sources {
            let requested = source.play_requested;
            if requested { source.play_requested = false; }
            if !hierarchy.is_active(entity) { continue; }
            let first = self.awake.insert(entity);
            let Some(clip) = WebClipId::from_source(&source) else { continue; };
            let (gain, pan) = source.effective_gain_pan(&listener, transform.map_or(Vec3::ZERO, WorldTransform::translation));
            let play = Play { entity: Some(entity), clip, gain, pan, pitch: sanitize_pitch(source.pitch) as f32,
                bus: source.bus, group: source.output_group.as_ref().map(|group| group.id), looping: source.looping, loop_region: source.loop_region };
            if requested || (first && source.play_on_awake) {
                self.voices.retain(|voice| voice.request.entity != Some(entity));
                self.pending.retain(|request| request.entity != Some(entity));
                if self.pending.len() + self.voices.len() < MAX_VOICES { self.pending.push(play); }
            } else if let Some(request) = self.pending.iter_mut().find(|request| request.entity == Some(entity)) {
                *request = play;
            } else if let Some(voice) = self.voices.iter_mut().find(|voice| voice.request.entity == Some(entity)) {
                if voice.request.clip == play.clip { let _ = voice.update(mixer, play); }
            }
        }
        if let Some(mut queue) = world.get_resource_mut::<WebOneShotAudio>() {
            let room = MAX_VOICES.saturating_sub(self.voices.len() + self.pending.len());
            self.pending.extend(queue.drain().take(room).map(|shot| Play { entity: None, clip: shot.clip, gain: shot.gain, pan: 0.0,
                pitch: shot.pitch, bus: shot.bus, group: shot.group, looping: false, loop_region: None }));
        }
        self.buffers.collect();
        self.pending.retain(|play| match self.buffers.get(context, play.clip) {
            BufferState::Loading => true,
            BufferState::Failed => false,
            BufferState::Ready(buffer, rate, frames) => {
                match Voice::start(context, mixer, &buffer, rate, frames, *play) {
                    Ok(voice) => self.voices.push(voice),
                    Err(error) => web_sys::console::warn_2(&JsValue::from_str("Audio Source playback failed"), &error),
                }
                false
            }
        });
    }
}

impl Drop for WebAudio {
    fn drop(&mut self) {
        self.voices.clear();
        self.mixer.take();
        if let Some(context) = self.context.take() { ignore_rejection(context.close()); }
    }
}

fn ignore_rejection(promise: Result<js_sys::Promise, JsValue>) {
    if let Ok(promise) = promise { spawn_local(async move { let _ = JsFuture::from(promise).await; }); }
}
