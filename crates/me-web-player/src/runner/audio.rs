use std::{cell::Cell, rc::Rc};

use me_ecs::World;
use me_scene::{BuiltInAudioClip, WebOneShot, WebOneShotAudio};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{AudioBuffer, AudioBufferSourceNode, AudioContext, AudioContextState, AudioScheduledSourceNode, GainNode};

const MAX_VOICES: usize = 16;

#[derive(Default)]
pub(super) struct WebAudio {
    context: Option<AudioContext>,
    unavailable: bool,
    running: bool,
    buffers: Vec<(BuiltInAudioClip, AudioBuffer)>,
    voices: Vec<Voice>,
}

impl WebAudio {
    pub(super) fn resume(&mut self) {
        if self.unavailable { return; }
        if self.context.is_none() {
            self.context = AudioContext::new().ok();
            self.unavailable = self.context.is_none();
        }
        if let Some(context) = &self.context && context.state() != AudioContextState::Running {
            ignore_rejection(context.resume());
        }
    }

    pub(super) fn prepare(&mut self, world: &mut World) {
        let Some(context) = &self.context else { return; };
        let running = context.state() == AudioContextState::Running;
        if running != self.running {
            self.running = running;
            if let Some(mut queue) = world.get_resource_mut::<WebOneShotAudio>() { queue.set_enabled(running); }
            if !running { self.voices.clear(); }
        }
        if running { self.voices.retain(|voice| !voice.ended.get()); }
    }

    pub(super) fn play_pending(&mut self, world: &mut World) {
        if !self.running { return; }
        let Some(context) = &self.context else { return; };
        let Some(mut queue) = world.get_resource_mut::<WebOneShotAudio>() else { return; };
        for shot in queue.drain() {
            if self.voices.len() == MAX_VOICES { break; }
            if !shot.gain.is_finite() || shot.gain <= 0.0 || !shot.pitch.is_finite() || shot.pitch <= 0.0 { continue; }
            if let Ok(buffer) = cached_buffer(context, &mut self.buffers, shot.clip)
                && let Ok(voice) = Voice::start(context, buffer, shot)
            {
                self.voices.push(voice);
            }
        }
    }
}

impl Drop for WebAudio {
    fn drop(&mut self) {
        self.voices.clear();
        self.buffers.clear();
        if let Some(context) = self.context.take() { ignore_rejection(context.close()); }
    }
}

fn ignore_rejection(promise: Result<js_sys::Promise, JsValue>) {
    if let Ok(promise) = promise { spawn_local(async move { let _ = JsFuture::from(promise).await; }); }
}

fn cached_buffer<'a>(context: &AudioContext, buffers: &'a mut Vec<(BuiltInAudioClip, AudioBuffer)>, clip: BuiltInAudioClip) -> Result<&'a AudioBuffer, JsValue> {
    if let Some(index) = buffers.iter().position(|(key, _)| *key == clip) { return Ok(&buffers[index].1); }
    let pcm = clip.pcm();
    let buffer = context.create_buffer(2, pcm.frames.len() as u32, pcm.sample_rate as f32)?;
    let mut channel: Vec<_> = pcm.frames.iter().map(|frame| frame.left).collect();
    buffer.copy_to_channel(&channel, 0)?;
    for (sample, frame) in channel.iter_mut().zip(pcm.frames.iter()) { *sample = frame.right; }
    buffer.copy_to_channel(&channel, 1)?;
    buffers.push((clip, buffer));
    Ok(&buffers.last().unwrap().1)
}

struct Voice {
    source: AudioBufferSourceNode,
    gain: GainNode,
    ended: Rc<Cell<bool>>,
    _on_ended: Closure<dyn FnMut()>,
}

impl Voice {
    fn start(context: &AudioContext, buffer: &AudioBuffer, shot: WebOneShot) -> Result<Self, JsValue> {
        let source = context.create_buffer_source()?;
        let gain = context.create_gain()?;
        let ended = Rc::new(Cell::new(false));
        let mark_ended = Rc::clone(&ended);
        let on_ended = Closure::<dyn FnMut()>::new(move || mark_ended.set(true));
        source.set_onended(Some(on_ended.as_ref().unchecked_ref()));
        let voice = Self { source, gain, ended, _on_ended: on_ended };
        voice.source.set_buffer(Some(buffer));
        voice.source.playback_rate().set_value(shot.pitch);
        voice.gain.gain().set_value(shot.gain);
        voice.source.connect_with_audio_node(&voice.gain)?;
        voice.gain.connect_with_audio_node(&context.destination())?;
        voice.source.start()?;
        Ok(voice)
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
    }
}
