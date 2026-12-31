//! Asynchronous asset loading on the IO pool, with main-thread publication.

use crate::cooker::{CookCache, CookedMesh, CookedTexture, cook_sprite_with_key_at};
use crate::material::MaterialAsset;
use crate::{AssetError, AudioClipHeader, CookedAudioClip, CookedTextureFormat, ImporterKind, meta::texture_meta_from_bytes, resolve_audio_backing, texture_import::cook_native_texture};
use me_base::{AssetGuid, FlatSlotPool, Handle};
use me_platform::{Vfs, VfsError, vfs::normalize_virtual_path};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::mem::size_of_val;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

#[cfg(feature = "ron-format")]
mod texture_package;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssetState {
    Loading,
    Ready,
    Failed,
}

/// File-backed audio metadata shared with its playback reader.
#[derive(Clone, Debug)]
pub struct SharedAudioClip {
    pub header: Arc<AudioClipHeader>,
    pub path: PathBuf,
    pub payload_offset: u64,
}

#[derive(Clone, Debug)]
pub enum LoadedAsset {
    Texture(Arc<CookedTexture>),
    Mesh(Arc<CookedMesh>),
    Material(Arc<MaterialAsset>),
    Audio(Arc<CookedAudioClip>),
    SharedAudio(Arc<SharedAudioClip>),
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

/// Owning reference to a slot in the server that issued it. Cloning adds a lease.
/// Dropping the last lease makes the slot eligible for [AssetServer::collect_unused].
#[derive(Clone, Debug)]
pub struct AssetLease {
    handle: Handle<AssetSlot>,
    _owner: Arc<()>,
}

impl AssetLease {
    /// The borrowed identifier does not extend the slot's lifetime.
    pub fn handle(&self) -> Handle<AssetSlot> { self.handle }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AssetServerStats {
    pub slots: usize,
    pub resident_slots: usize,
    pub pinned_slots: usize,
    pub live_leases: usize,
    pub pending_slots: usize,
    /// Submitted jobs not yet drained, including jobs for retired slots.
    pub pending_jobs: usize,
    /// Bytes in unique resident payload buffers. Excludes allocator overhead, spare
    /// capacity, queued results, and the on-disk audio sample region.
    pub resident_payload_bytes: usize,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum AssetKind { Texture(bool), Mesh, Material, Audio, Bytes }

#[derive(Clone, Eq, Hash, PartialEq)]
enum AssetKey {
    File(String, AssetKind),
    CookedAudio(PathBuf, AssetGuid),
}

struct Entry {
    handle: Handle<AssetSlot>,
    pinned: bool,
    owner: Weak<()>,
    job: Option<u64>,
    was_ready: bool,
}

impl Entry {
    fn pin(&mut self) -> Handle<AssetSlot> {
        self.pinned = true;
        self.handle
    }

    fn lease(&mut self) -> AssetLease {
        let owner = self.owner.upgrade().unwrap_or_else(|| {
            let owner = Arc::new(());
            self.owner = Arc::downgrade(&owner);
            owner
        });
        AssetLease { handle: self.handle, _owner: owner }
    }
}

struct Completion {
    key: AssetKey,
    job: u64,
    outcome: Result<LoadedAsset, String>,
}

pub struct AssetServer {
    vfs: Arc<Vfs>,
    cache: Arc<CookCache>,
    #[cfg(feature = "ron-format")]
    packaged_textures: Arc<texture_package::Index>,
    ready: ReadyAssetServer,
    completed_queue: Arc<Mutex<Vec<Completion>>>,
    pending_jobs: usize,
    next_job: u64,
}

/// Asset residency for already-loaded payloads. Requires no VFS, cache or IO pool.
pub struct ReadyAssetServer {
    slots: FlatSlotPool<AssetSlot>,
    entries: HashMap<AssetKey, Entry>,
    events: Vec<AssetEvent>,
}

impl AssetServer {
    pub fn new(vfs: Arc<Vfs>, cache: Arc<CookCache>) -> Self {
        Self {
            vfs, cache, ready: Self::ready_only(),
            #[cfg(feature = "ron-format")]
            packaged_textures: Arc::default(),
            completed_queue: Arc::new(Mutex::new(Vec::new())), pending_jobs: 0, next_job: 0,
        }
    }

    pub fn cache(&self) -> &CookCache { &self.cache }

    pub fn ready_only() -> ReadyAssetServer {
        ReadyAssetServer { slots: FlatSlotPool::new(), entries: HashMap::new(), events: Vec::new() }
    }

    pub fn insert_ready(&mut self, rel_path: &str, asset: LoadedAsset) -> Handle<AssetSlot> { self.ready.insert_ready(rel_path, asset) }
    pub fn lease_ready(&mut self, rel_path: &str, asset: LoadedAsset) -> AssetLease { self.ready.lease_ready(rel_path, asset) }
    pub fn lease_audio_ready(&mut self, project: &Path, clip: Arc<SharedAudioClip>) -> AssetLease { self.ready.lease_audio_ready(project, clip) }
    pub fn collect_unused(&mut self) -> usize { self.ready.collect_unused() }
    pub fn get(&self, handle: Handle<AssetSlot>) -> Option<&AssetSlot> { self.ready.get(handle) }
    pub fn state(&self, handle: Handle<AssetSlot>) -> Option<AssetState> { self.ready.state(handle) }
    pub fn take_events(&mut self) -> Vec<AssetEvent> { self.ready.take_events() }

    pub fn stats(&self) -> AssetServerStats {
        AssetServerStats { pending_jobs: self.pending_jobs, ..self.ready.stats() }
    }

    /// Read raw bytes through the VFS on the IO pool. A failed request can be retried.
    pub fn load_bytes_async(&mut self, rel_path: &str) -> AssetLease {
        let path = asset_path(rel_path);
        let key = AssetKey::File(path.clone(), AssetKind::Bytes);
        let vfs = Arc::clone(&self.vfs);
        self.request(key, true, move || Ok(LoadedAsset::Bytes(vfs.read_shared_bytes(&path)?))).lease()
    }

    /// Enqueue texture cooking and pin its slot until the server is dropped.
    pub fn load_texture_async(&mut self, rel_path: &str, srgb: bool) -> Handle<AssetSlot> {
        self.request_texture(rel_path, srgb, false).pin()
    }

    /// Enqueue texture cooking with an owning lease. A failed request can be retried.
    pub fn lease_texture_async(&mut self, rel_path: &str, srgb: bool) -> AssetLease {
        self.request_texture(rel_path, srgb, true).lease()
    }

    /// Discard resident source textures and restart their jobs without retiring handles or leases.
    pub fn reload_texture(&mut self, rel_path: &str) {
        let path = asset_path(rel_path);
        #[cfg(feature = "ron-format")]
        { self.packaged_textures = Arc::default(); }
        for srgb in [false, true] {
            let key = AssetKey::File(path.clone(), AssetKind::Texture(srgb));
            let Some(entry) = self.ready.entries.get_mut(&key) else { continue; };
            entry.job = None;
            let slot = self.ready.slots.get_mut(entry.handle).expect("indexed asset slot");
            slot.state = AssetState::Loading;
            slot.payload = None;
            self.request_texture(&path, srgb, true);
        }
    }

    fn request_texture(&mut self, rel_path: &str, srgb: bool, retry_failed: bool) -> &mut Entry {
        let path = asset_path(rel_path);
        let key = AssetKey::File(path.clone(), AssetKind::Texture(srgb));
        let vfs = Arc::clone(&self.vfs);
        let cache = Arc::clone(&self.cache);
        #[cfg(feature = "ron-format")]
        let packaged = Arc::clone(&self.packaged_textures);
        self.request(key, retry_failed, move || {
            let raw = match vfs.read_shared_bytes(&path) {
                Ok(raw) => raw,
                #[cfg(feature = "ron-format")]
                Err(VfsError::NotFound(_)) => return packaged.load(&vfs, &path).map(|tex| LoadedAsset::Texture(Arc::new(tex))),
                Err(error) => return Err(error.into()),
            };
            let sidecar = format!("{path}.meta");
            let bytes = match vfs.read_shared_bytes(&sidecar) {
                Ok(bytes) => Some(bytes),
                Err(VfsError::NotFound(_)) => None,
                Err(error) => return Err(AssetError::InvalidMeta(format!("{sidecar}: {error}"))),
            };
            let meta = texture_meta_from_bytes(bytes.as_deref(), &path, srgb)?;
            let source = Path::new(&path);
            let tex = if meta.importer == ImporterKind::Sprite {
                let (_, texture) = cook_sprite_with_key_at(source, &cache, &raw, &meta.sprite)?;
                meta.sprite.validate_slices([texture.width, texture.height])?;
                texture
            } else {
                cook_native_texture(&cache, source, &raw, meta.texture)?.1
            };
            Ok(LoadedAsset::Texture(Arc::new(tex)))
        })
    }

    /// Resolve a cooked GUID and pin its metadata slot until the server is dropped.
    pub fn load_audio_async(&mut self, project: &Path, guid: AssetGuid) -> Handle<AssetSlot> {
        self.request_audio(project, guid).pin()
    }

    /// Resolve a cooked GUID with an owning lease. The asset holds a file region.
    pub fn lease_audio_async(&mut self, project: &Path, guid: AssetGuid) -> AssetLease {
        self.request_audio(project, guid).lease()
    }

    fn request_audio(&mut self, project: &Path, guid: AssetGuid) -> &mut Entry {
        let project = project.to_owned();
        let key = AssetKey::CookedAudio(project.clone(), guid);
        self.request(key, true, move || resolve_audio_backing(&project, guid).map(|clip| LoadedAsset::Audio(Arc::new(clip))))
    }

    fn request(&mut self, key: AssetKey, retry_failed: bool, work: impl FnOnce() -> Result<LoadedAsset, AssetError> + Send + 'static) -> &mut Entry {
        let entry = entry_for(&mut self.ready.entries, &mut self.ready.slots, key.clone());
        let slot = self.ready.slots.get_mut(entry.handle).expect("indexed asset slot");
        if entry.job.is_none() && (slot.state == AssetState::Loading || retry_failed && slot.state == AssetState::Failed) {
            slot.state = AssetState::Loading;
            slot.error = None;
            self.next_job = self.next_job.checked_add(1).expect("asset job IDs exhausted");
            let job = self.next_job;
            entry.job = Some(job);
            self.pending_jobs += 1;
            let queue = Arc::clone(&self.completed_queue);
            me_jobs::spawn_io(async move {
                let outcome = work().map_err(|error| error.to_string());
                queue.lock().push(Completion { key, job, outcome });
            }).detach();
        }
        entry
    }

    /// Commit results for current jobs. Returns the number of results drained.
    pub fn drain_completed(&mut self) -> usize {
        let batch = std::mem::take(&mut *self.completed_queue.lock());
        let count = batch.len();
        self.pending_jobs -= count;
        for completion in batch { self.ready.publish_completion(completion); }
        count
    }

}

impl Default for ReadyAssetServer {
    fn default() -> Self { AssetServer::ready_only() }
}

impl ReadyAssetServer {
    /// Insert an in-memory asset and pin its typed slot until the server is dropped.
    pub fn insert_ready(&mut self, rel_path: &str, asset: LoadedAsset) -> Handle<AssetSlot> {
        self.publish_ready(AssetKey::File(asset_path(rel_path), asset.kind()), asset).pin()
    }

    /// Insert an in-memory asset into a typed slot with an owning lease.
    pub fn lease_ready(&mut self, rel_path: &str, asset: LoadedAsset) -> AssetLease {
        self.publish_ready(AssetKey::File(asset_path(rel_path), asset.kind()), asset).lease()
    }

    /// Publish the same file region that the playback reader uses.
    pub fn lease_audio_ready(&mut self, project: &Path, clip: Arc<SharedAudioClip>) -> AssetLease {
        let key = AssetKey::CookedAudio(project.to_owned(), clip.header.guid);
        self.publish_ready(key, LoadedAsset::SharedAudio(clip)).lease()
    }

    fn publish_ready(&mut self, key: AssetKey, asset: LoadedAsset) -> &mut Entry {
        let was_present = self.entries.contains_key(&key);
        let entry = entry_for(&mut self.entries, &mut self.slots, key);
        entry.job = None;
        entry.was_ready = true;
        let slot = self.slots.get_mut(entry.handle).expect("indexed asset slot");
        slot.state = AssetState::Ready;
        slot.payload = Some(asset);
        slot.error = None;
        self.events.push(if was_present { AssetEvent::Modified(entry.handle) } else { AssetEvent::Loaded(entry.handle) });
        entry
    }

    fn publish_completion(&mut self, Completion { key, job, outcome }: Completion) {
        let Some(entry) = self.entries.get_mut(&key) else { return; };
        if entry.job != Some(job) { return; }
        entry.job = None;
        let handle = entry.handle;
        let slot = self.slots.get_mut(handle).expect("indexed asset slot");
        let event = match outcome {
            Ok(payload) => {
                slot.state = AssetState::Ready;
                slot.payload = Some(payload);
                let was_ready = std::mem::replace(&mut entry.was_ready, true);
                if was_ready { AssetEvent::Modified(handle) } else { AssetEvent::Loaded(handle) }
            }
            Err(error) => {
                slot.state = AssetState::Failed;
                slot.error = Some(error.clone());
                AssetEvent::Failed(handle, error)
            }
        };
        self.events.push(event);
    }

    /// Reclaim unpinned slots with no owning leases. Any outstanding jobs lose
    /// permission to publish, and their results are discarded by [AssetServer::drain_completed].
    pub fn collect_unused(&mut self) -> usize {
        let before = self.slots.len();
        self.entries.retain(|_, entry| {
            if entry.pinned || entry.owner.strong_count() != 0 { return true; }
            self.slots.remove(entry.handle);
            false
        });
        let removed = before - self.slots.len();
        if removed != 0 {
            self.events.retain(|event| {
                let handle = match event { AssetEvent::Loaded(h) | AssetEvent::Modified(h) | AssetEvent::Failed(h, _) => *h };
                self.slots.contains(handle)
            });
        }
        removed
    }

    /// Snapshot slots, owning references, outstanding jobs, and known payload bytes.
    pub fn stats(&self) -> AssetServerStats {
        let mut stats = AssetServerStats { slots: self.slots.len(), ..Default::default() };
        for entry in self.entries.values() {
            stats.pinned_slots += usize::from(entry.pinned);
            stats.live_leases += entry.owner.strong_count();
            stats.pending_slots += usize::from(entry.job.is_some());
        }
        let mut allocations = HashSet::new();
        for (_, slot) in self.slots.iter() {
            if let Some(payload) = &slot.payload {
                stats.resident_slots += 1;
                stats.resident_payload_bytes += payload.unique_bytes(&mut allocations);
            }
        }
        stats
    }

    #[inline]
    pub fn get(&self, handle: Handle<AssetSlot>) -> Option<&AssetSlot> { self.slots.get(handle) }

    #[inline]
    pub fn state(&self, handle: Handle<AssetSlot>) -> Option<AssetState> { self.get(handle).map(|slot| slot.state) }

    pub fn take_events(&mut self) -> Vec<AssetEvent> { std::mem::take(&mut self.events) }
}

fn asset_path(path: &str) -> String {
    normalize_virtual_path(path).unwrap_or_else(|_| path.replace('\\', "/"))
}

fn entry_for<'a>(entries: &'a mut HashMap<AssetKey, Entry>, slots: &mut FlatSlotPool<AssetSlot>, key: AssetKey) -> &'a mut Entry {
    entries.entry(key).or_insert_with_key(|key| {
        let (guid, path) = match key {
            AssetKey::File(path, _) => (AssetGuid::from_hash(path.as_bytes()), path.clone()),
            AssetKey::CookedAudio(project, guid) => (*guid, format!("audio:{}:{guid}", project.display())),
        };
        let handle = slots.insert(AssetSlot { guid, path, state: AssetState::Loading, payload: None, error: None });
        Entry { handle, pinned: false, owner: Weak::new(), job: None, was_ready: false }
    })
}

impl LoadedAsset {
    fn kind(&self) -> AssetKind {
        match self {
            Self::Texture(texture) => AssetKind::Texture(matches!(texture.format, CookedTextureFormat::Bc7RgbaSrgb
                | CookedTextureFormat::Rgba8Srgb | CookedTextureFormat::Etc2Rgba8Srgb | CookedTextureFormat::Astc4x4RgbaSrgb)),
            Self::Mesh(_) => AssetKind::Mesh,
            Self::Material(_) => AssetKind::Material,
            Self::Audio(_) | Self::SharedAudio(_) => AssetKind::Audio,
            Self::Bytes(_) => AssetKind::Bytes,
        }
    }

    fn unique_bytes(&self, allocations: &mut HashSet<*const ()>) -> usize {
        let mut add = |id, bytes| if allocations.insert(id) { bytes } else { 0 };
        match self {
            Self::Texture(texture) => add(Arc::as_ptr(texture).cast(), texture.data.len() + size_of_val(texture.mips.as_slice())),
            Self::Mesh(mesh) => add(Arc::as_ptr(mesh).cast(), size_of_val(mesh.vertices.as_slice()) + size_of_val(mesh.indices.as_slice())),
            Self::Material(material) => add(Arc::as_ptr(material).cast(), material.surface_shader.as_ref().map_or(0, String::len)),
            Self::Audio(audio) => add(Arc::as_ptr(audio).cast(), size_of_val(audio.header.seek_table.as_slice())),
            Self::SharedAudio(audio) => add(Arc::as_ptr(audio).cast(), audio.path.as_os_str().as_encoded_bytes().len())
                + add(Arc::as_ptr(&audio.header).cast(), size_of_val(audio.header.seek_table.as_slice())),
            Self::Bytes(bytes) => add(Arc::as_ptr(bytes).cast(), bytes.len()),
        }
    }
}

#[cfg(test)]
mod tests;
