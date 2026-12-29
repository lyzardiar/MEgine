use super::mixer::Mixer;
use me_audio::{AudioBus, MixerGroupId};
use me_ecs::Entity;
use me_scene::WebClipId;
use std::{cell::Cell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{AudioBuffer, AudioBufferSourceNode, AudioContext, AudioScheduledSourceNode, GainNode, StereoPannerNode};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Play {
    pub entity: Option<Entity>,
    pub clip: WebClipId,
    pub gain: f32,
    pub pan: f32,
    pub pitch: f32,
    pub bus: AudioBus,
    pub group: Option<MixerGroupId>,
    pub looping: bool,
    pub loop_region: Option<[u64; 2]>,
}

pub(super) struct Voice {
    pub request: Play,
    source: AudioBufferSourceNode,
    gain: GainNode,
    pan: StereoPannerNode,
    ended: Rc<Cell<bool>>,
    _on_ended: Closure<dyn FnMut()>,
    source_rate: u32,
    frames: u64,
}

impl Voice {
    pub(super) fn start(context: &AudioContext, mixer: &Mixer, buffer: &AudioBuffer, rate: u32, frames: u64, request: Play) -> Result<Self, JsValue> {
        let source = context.create_buffer_source()?;
        let gain = context.create_gain()?;
        let pan = context.create_stereo_panner()?;
        let ended = Rc::new(Cell::new(false));
        let mark_ended = Rc::clone(&ended);
        let on_ended = Closure::<dyn FnMut()>::new(move || mark_ended.set(true));
        source.set_onended(Some(on_ended.as_ref().unchecked_ref()));
        let voice = Self { request, source, gain, pan, ended, _on_ended: on_ended, source_rate: rate, frames };
        voice.source.set_buffer(Some(buffer));
        voice.apply(request);
        voice.source.connect_with_audio_node(&voice.gain)?;
        voice.gain.connect_with_audio_node(&voice.pan)?;
        voice.pan.connect_with_audio_node(mixer.input(request.bus, request.group))?;
        voice.source.start()?;
        Ok(voice)
    }

    pub(super) fn ended(&self) -> bool { self.ended.get() }

    pub(super) fn update(&mut self, mixer: &Mixer, request: Play) -> Result<(), JsValue> {
        if self.request == request { return Ok(()); }
        self.apply(request);
        if self.request.bus != request.bus || self.request.group != request.group {
            self.pan.disconnect()?;
            self.pan.connect_with_audio_node(mixer.input(request.bus, request.group))?;
        }
        self.request = request;
        Ok(())
    }

    fn apply(&self, request: Play) {
        self.gain.gain().set_value(request.gain);
        self.pan.pan().set_value(request.pan);
        self.source.playback_rate().set_value(request.pitch);
        self.source.set_loop(request.looping);
        if request.looping {
            let [start, end] = request.loop_region.unwrap_or([0, self.frames]);
            let end = end.min(self.frames);
            let (start, end) = if start < end { (start, end) } else { (0, self.frames) };
            self.source.set_loop_start(start as f64 / f64::from(self.source_rate));
            self.source.set_loop_end(end as f64 / f64::from(self.source_rate));
        }
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.source.set_onended(None);
        if !self.ended.get() {
            let source: &AudioScheduledSourceNode = self.source.as_ref();
            let _ = source.stop();
        }
        let _ = self.source.disconnect();
        let _ = self.gain.disconnect();
        let _ = self.pan.disconnect();
    }
}
