//! True asynchronous `AssetServer` running on `me_jobs::io_pool()` with handle residency states.

use crate::cooker::{cook_texture_bc7, CookCache, CookKey, CookedMesh, CookedTexture};
use crate::material::MaterialAsset;
use crate::{AssetError, CookedAudioClip, resolve_audio_backing};
use me_base::{AssetGuid, FlatSlotPool, Handle};
use me_platform::Vfs;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssetState {
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, Debug)]
pub enum LoadedAsset {
    Texture(Arc<CookedTexture>),
    Mesh(Arc<CookedMesh>),
    Material(Arc<MaterialAsset>),
    Audio(Arc<CookedAudioClip>),
    Bytes(Arc<[u8]>),
}

#[derive(Clone, Debug)]
pub enum AssetEvent {
    Loaded(Handle<AssetSlot>),
    Modified(Handle<AssetSlot>),
    Failed(Handle<AssetSlot>, String),
}

pub struct AssetSlot {
    pub guid: AssetGuid,
    pub path: String,
    pub state: AssetState,
    pub payload: Option<LoadedAsset>,
    pub error: Option<String>,
}

type CompletedMsg = (Handle<AssetSlot>, Result<LoadedAsset, String>);

pub struct AssetServer {
    vfs: Arc<Vfs>,
    cache: Arc<CookCache>,
    slots: FlatSlotPool<AssetSlot>,
    by_path: HashMap<String, Handle<AssetSlot>>,
    completed_queue: Arc<Mutex<Vec<CompletedMsg>>>,
    events: Vec<AssetEvent>,
}

impl AssetServer {
    pub fn new(vfs: Arc<Vfs>, cache: Arc<CookCache>) -> Self {
        Self {
            vfs,
            cache,
            slots: FlatSlotPool::new(),
            by_path: HashMap::new(),
            completed_queue: Arc::new(Mutex::new(Vec::new())),
            events: Vec::new(),
        }
    }

    pub fn cache(&self) -> &CookCache {
        &self.cache
    }

    /// Enqueue async texture decode + BC7 cooking on `me_jobs::io_pool()`. Returns immediately!
    pub fn load_texture_async(&mut self, rel_path: &str, srgb: bool) -> Handle<AssetSlot> {
        let norm = rel_path.replace('\\', "/");
        if let Some(&existing) = self.by_path.get(&norm) {
            return existing;
        }
        let guid = AssetGuid::from_hash(norm.as_bytes());
        let handle = self.slots.insert(AssetSlot {
            guid,
            path: norm.clone(),
            state: AssetState::Loading,
            payload: None,
            error: None,
        });
        self.by_path.insert(norm.clone(), handle);

        let vfs = Arc::clone(&self.vfs);
        let cache = Arc::clone(&self.cache);
        let queue = Arc::clone(&self.completed_queue);
        let path_owned = norm;

        me_jobs::spawn_io(async move {
            let result = (|| -> Result<LoadedAsset, AssetError> {
                let raw = vfs.read_bytes(&path_owned)?;
                let input = crate::source_image::reader(Path::new(&path_owned), &raw)?;
                let key = CookKey::compute(
                    &raw,
                    &[],
                    if srgb { b"bc7_srgb_mips" } else { b"bc7_unorm_mips" },
                );
                if cache.contains(key) {
                    let tex = crate::cooker::load_cooked_texture(&cache.path_for(key))?;
                    return Ok(LoadedAsset::Texture(Arc::new(tex)));
                }
                let img = input.decode()?.into_rgba8();
                let (w, h) = img.dimensions();
                let tex = cook_texture_bc7(&cache, key, w, h, img.as_raw(), srgb, true)?;
                Ok(LoadedAsset::Texture(Arc::new(tex)))
            })()
            .map_err(|e| e.to_string());

            queue.lock().push((handle, result));
        })
        .detach();

        handle
    }

    /// Resolve a cooked GUID on the IO pool. The returned asset carries a file region, not sample data.
    pub fn load_audio_async(&mut self, project: &Path, guid: AssetGuid) -> Handle<AssetSlot> {
        let project = project.to_owned();
        let key = format!("audio:{}:{guid}", project.display());
        let existing = self.by_path.get(&key).and_then(|&handle| self.slots.get_mut(handle).map(|slot| (handle, slot)));
        let handle = if let Some((handle, slot)) = existing {
            if slot.state != AssetState::Failed { return handle; }
            slot.state = AssetState::Loading;
            slot.error = None;
            handle
        } else {
            let handle = self.slots.insert(AssetSlot { guid, path: key.clone(), state: AssetState::Loading, payload: None, error: None });
            self.by_path.insert(key, handle);
            handle
        };
        let queue = Arc::clone(&self.completed_queue);
        me_jobs::spawn_io(async move {
            let result = resolve_audio_backing(&project, guid).map(|clip| LoadedAsset::Audio(Arc::new(clip))).map_err(|err| err.to_string());
            queue.lock().push((handle, result));
        }).detach();
        handle
    }

    /// Synchronously insert an in-memory cooked asset (procedural meshes, tests, fallback textures).
    pub fn insert_ready(&mut self, rel_path: &str, asset: LoadedAsset) -> Handle<AssetSlot> {
        let norm = rel_path.replace('\\', "/");
        if let Some(&existing) = self.by_path.get(&norm)
            && let Some(slot) = self.slots.get_mut(existing)
        {
            slot.state = AssetState::Ready;
            slot.payload = Some(asset);
            slot.error = None;
            self.events.push(AssetEvent::Modified(existing));
            return existing;
        }
        let guid = AssetGuid::from_hash(norm.as_bytes());
        let handle = self.slots.insert(AssetSlot {
            guid,
            path: norm.clone(),
            state: AssetState::Ready,
            payload: Some(asset),
            error: None,
        });
        self.by_path.insert(norm, handle);
        self.events.push(AssetEvent::Loaded(handle));
        handle
    }

    /// Atomically commit completed background loads onto the main thread.
    pub fn drain_completed(&mut self) -> usize {
        let batch: Vec<CompletedMsg> = {
            let mut q = self.completed_queue.lock();
            std::mem::take(&mut *q)
        };
        let count = batch.len();
        for (handle, outcome) in batch {
            if let Some(slot) = self.slots.get_mut(handle) {
                match outcome {
                    Ok(payload) => {
                        let was_ready = slot.state == AssetState::Ready;
                        slot.state = AssetState::Ready;
                        slot.payload = Some(payload);
                        slot.error = None;
                        self.events.push(if was_ready {
                            AssetEvent::Modified(handle)
                        } else {
                            AssetEvent::Loaded(handle)
                        });
                    }
                    Err(err) => {
                        slot.state = AssetState::Failed;
                        slot.error = Some(err.clone());
                        self.events.push(AssetEvent::Failed(handle, err));
                    }
                }
            }
        }
        count
    }

    #[inline]
    pub fn get(&self, handle: Handle<AssetSlot>) -> Option<&AssetSlot> {
        self.slots.get(handle)
    }

    #[inline]
    pub fn state(&self, handle: Handle<AssetSlot>) -> Option<AssetState> {
        self.slots.get(handle).map(|s| s.state)
    }

    pub fn take_events(&mut self) -> Vec<AssetEvent> {
        std::mem::take(&mut self.events)
    }
}
