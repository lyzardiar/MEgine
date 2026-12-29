use js_sys::Uint8Array;
use me_base::AssetGuid;
use me_platform::Vfs;
use me_project::web_bundle::audio::WebAudioClip;
use me_scene::{BuiltInAudioClip, WebClipId};
use std::{cell::RefCell, collections::{BTreeMap, HashMap, HashSet, VecDeque}, rc::Rc, sync::Arc};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{AudioBuffer, AudioContext};

const DECODE_CONCURRENCY: usize = 2;
const CACHE_BYTES: usize = 32 * 1024 * 1024;

type DecodeResult = (WebClipId, Result<AudioBuffer, JsValue>);

pub(super) enum BufferState { Ready(AudioBuffer, u32, u64), Loading, Failed }

pub(super) struct Buffers {
    clips: BTreeMap<AssetGuid, WebAudioClip>,
    vfs: Arc<Vfs>,
    pending: HashSet<WebClipId>,
    failed: HashSet<WebClipId>,
    ready: VecDeque<(WebClipId, AudioBuffer)>,
    decoded_this_frame: HashMap<WebClipId, AudioBuffer>,
    completed: Rc<RefCell<Vec<DecodeResult>>>,
    bytes: usize,
}

impl Buffers {
    pub(super) fn new(clips: BTreeMap<AssetGuid, WebAudioClip>, vfs: Arc<Vfs>) -> Self {
        Self { clips, vfs, pending: HashSet::new(), failed: HashSet::new(), ready: VecDeque::new(), decoded_this_frame: HashMap::new(), completed: Default::default(), bytes: 0 }
    }

    pub(super) fn collect(&mut self) {
        self.decoded_this_frame.clear();
        let completed = std::mem::take(&mut *self.completed.borrow_mut());
        for (clip, result) in completed {
            self.pending.remove(&clip);
            match result {
                Ok(buffer) => {
                    self.decoded_this_frame.insert(clip, buffer.clone());
                    self.cache(clip, buffer);
                }
                Err(error) => { self.failed.insert(clip); web_sys::console::warn_2(&JsValue::from_str(&format!("Audio decode failed for {clip:?}")), &error); }
            }
        }
    }

    pub(super) fn get(&mut self, context: &AudioContext, clip: WebClipId) -> BufferState {
        if let Some(index) = self.ready.iter().position(|(key, _)| *key == clip) {
            let entry = self.ready.remove(index).unwrap();
            let buffer = entry.1.clone();
            self.ready.push_back(entry);
            return self.ready_buffer(clip, buffer);
        }
        if let Some(buffer) = self.decoded_this_frame.get(&clip) { return self.ready_buffer(clip, buffer.clone()); }
        if self.failed.contains(&clip) { return BufferState::Failed; }
        match clip {
            WebClipId::BuiltIn(builtin) => match built_in(context, builtin) {
                Ok(buffer) => {
                    let result = BufferState::Ready(buffer.clone(), buffer.sample_rate() as u32, u64::from(buffer.length()));
                    self.cache(clip, buffer);
                    result
                }
                Err(_) => { self.failed.insert(clip); BufferState::Failed }
            },
            WebClipId::Asset(guid) => {
                let Some(metadata) = self.clips.get(&guid) else { return BufferState::Failed; };
                if self.pending.len() >= DECODE_CONCURRENCY || self.pending.contains(&clip) { return BufferState::Loading; }
                let path = metadata.path(guid);
                let result = self.vfs.read_shared_bytes(&path).map_err(|error| JsValue::from_str(&error.to_string()))
                    .and_then(|bytes| context.decode_audio_data(&Uint8Array::from(bytes.as_ref()).buffer()));
                match result {
                    Ok(promise) => {
                        self.pending.insert(clip);
                        let completed = Rc::clone(&self.completed);
                        spawn_local(async move {
                            let result = JsFuture::from(promise).await.and_then(|value| value.dyn_into::<AudioBuffer>());
                            completed.borrow_mut().push((clip, result));
                        });
                        BufferState::Loading
                    }
                    Err(error) => {
                        self.failed.insert(clip);
                        web_sys::console::warn_2(&JsValue::from_str(&format!("Audio decode failed for {path}")), &error);
                        BufferState::Failed
                    }
                }
            }
        }
    }

    fn ready_buffer(&self, clip: WebClipId, buffer: AudioBuffer) -> BufferState {
        let (rate, frames) = match clip {
            WebClipId::BuiltIn(_) => (buffer.sample_rate() as u32, u64::from(buffer.length())),
            WebClipId::Asset(guid) => (self.clips[&guid].sample_rate, self.clips[&guid].frames),
        };
        BufferState::Ready(buffer, rate, frames)
    }

    fn cache(&mut self, clip: WebClipId, buffer: AudioBuffer) {
        let size = bytes(&buffer);
        if size > CACHE_BYTES { return; }
        while self.bytes + size > CACHE_BYTES {
            let Some((_, old)) = self.ready.pop_front() else { break; };
            self.bytes -= bytes(&old);
        }
        self.bytes += size;
        self.ready.push_back((clip, buffer));
    }
}

fn bytes(buffer: &AudioBuffer) -> usize { (buffer.length() as usize).saturating_mul(buffer.number_of_channels() as usize).saturating_mul(4) }

fn built_in(context: &AudioContext, clip: BuiltInAudioClip) -> Result<AudioBuffer, JsValue> {
    let pcm = clip.pcm();
    let buffer = context.create_buffer(2, pcm.frames.len() as u32, pcm.sample_rate as f32)?;
    let mut channel: Vec<_> = pcm.frames.iter().map(|frame| frame.left).collect();
    buffer.copy_to_channel(&channel, 0)?;
    for (sample, frame) in channel.iter_mut().zip(pcm.frames.iter()) { *sample = frame.right; }
    buffer.copy_to_channel(&channel, 1)?;
    Ok(buffer)
}
