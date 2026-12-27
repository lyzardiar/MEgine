//! Material uploads are independent of the Project thumbnail atlas. Only references
//! on scene meshes are considered. One outstanding decode bounds peak pixel memory
//! and one publication per redraw bounds render-thread uploads.
use crate::state::EditorState;
use me_ecs::World;
use me_render::{MeshRenderer, SceneRenderer};
use me_scene::{MaterialMap, MeshTextureRef, mesh_textures::runtime};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{Arc, mpsc}};
use worker::{Decoded, Digest, Worker, decode};

mod worker;

#[cfg(test)]
mod tests;

const MAPS: [MaterialMap; 2] = [MaterialMap::Base, MaterialMap::Normal];
pub(super) type Wake = Arc<dyn Fn() + Send + Sync>;

pub(super) fn owns(map: MaterialMap, source: &MeshTextureRef) -> bool {
    matches!(map, MaterialMap::Base | MaterialMap::Normal) && crate::canvas_ops::mesh_texture_asset(Path::new(&source.path))
}

fn path_key(path: &str) -> String {
    let path = path.replace('\\', "/");
    if cfg!(windows) { path.to_lowercase() } else { path }
}

#[derive(Clone, Copy)]
struct Binding {
    epoch: u64,
    layer: u32,
    digest: Option<Digest>,
}

struct Pending {
    epoch: u64,
    key: MeshTextureRef,
    path: String,
    normal: bool,
    job: mpsc::Receiver<Decoded>,
}

#[derive(Default)]
pub(super) struct ProjectMaps {
    root: PathBuf,
    mount: PathBuf,
    generation: Option<u64>,
    revision: u64,
    epoch: u64,
    pending: Option<Pending>,
    worker: Worker,
    wake: Option<Wake>,
    // A layer of zero is a diagnosed failure. Retry on the next index revision.
    resident: HashMap<MeshTextureRef, [Option<Binding>; 2]>,
    #[cfg(test)]
    decoded: usize,
}

impl ProjectMaps {
    pub(super) fn set_wake(&mut self, wake: Wake) { self.wake = Some(wake); }

    fn invalidate_removed_paths(&mut self, state: &mut EditorState) {
        let has_layer = |key: &MeshTextureRef, slots: &[Option<Binding>; 2]| key.guid.is_none() && slots.iter().flatten().any(|slot| slot.layer != 0);
        if !state.project_asset_index_is_current() || !self.resident.iter().any(|(key, slots)| has_layer(key, slots)) { return; }
        let Ok(mount) = state.assets_root.strip_prefix(&state.project_root) else { return };
        let mut prefix = path_key(&mount.to_string_lossy());
        if !prefix.is_empty() { prefix.push('/'); }
        let indexed: HashSet<_> = state.asset_index.iter().filter(|entry| !entry.is_dir && crate::canvas_ops::mesh_texture_asset(&entry.path))
            .map(|entry| path_key(&state.rel_path(&entry.path))).collect();
        let mut removed = HashSet::new();
        for (key, slots) in &mut self.resident {
            if !has_layer(key, slots) { continue; }
            let path = path_key(&key.path);
            let Some(relative) = path.strip_prefix(&prefix) else { continue };
            // The Project browser omits reserved folders that the texture loader can still read.
            if relative.split('/').any(|part| part.starts_with('.') || part.ends_with(".meta") || part.eq_ignore_ascii_case("Library") || matches!(part, "tmp" | "target" | me_project::PROJECT_FILE)) { continue; }
            if indexed.contains(&path) { continue; }
            for slot in slots.iter_mut().flatten() { *slot = Binding { layer: 0, digest: None, epoch: self.epoch }; }
            removed.insert(path);
        }
        if !removed.is_empty() { state.custom_textures.retain(|(path, _, _)| !removed.contains(&path_key(path))); }
    }

    fn publish(&mut self, state: &mut EditorState, renderer: &mut SceneRenderer,
        key: MeshTextureRef, normal: bool, path: String, decoded: Decoded) {
        let result = decoded.and_then(|(digest, mips)| {
            let layer = if let Some(mips) = mips {
                #[cfg(test)]
                { self.decoded += 1; }
                renderer.upload_project_texture_prepared(normal, digest, &mips)?
            } else {
                renderer.project_texture_layer(normal, digest).ok_or("Texture layer expired")?
            };
            Ok((layer, digest))
        });
        let (layer, digest) = match result {
            Ok((layer, digest)) => {
                state.remember_map(path, layer, normal);
                (layer, Some(digest))
            }
            Err(error) => {
                let slot = if normal { "Normal Map" } else { "Base Map" };
                state.log("WARN", format!("{slot} '{}': {error}", key.path));
                (0, None)
            }
        };
        self.resident.entry(key).or_default()[normal as usize] = Some(Binding { layer, digest, epoch: self.epoch });
    }

    fn next(&self, world: &World) -> Option<(MeshTextureRef, MaterialMap, u32)> {
        let mut request = None;
        runtime::visit(world, |_, refs, mesh| {
            if request.is_some() { return; }
            for map in MAPS {
                let Some(key) = refs.get_map(map).filter(|key| owns(map, key)) else { continue };
                if self.resident.get(key).and_then(|pair| pair[map.slot()])
                    .is_none_or(|binding| binding.epoch != self.epoch) {
                    request = Some((key.clone(), map, map.layer(mesh)));
                    break;
                }
            }
        });
        request
    }

    fn staged_layer(&self, state: &EditorState, renderer: &SceneRenderer, key: &MeshTextureRef, map: MaterialMap, current: u32) -> Option<u32> {
        let path = state.project_map_path(key)?;
        if let Some((source, layer)) = state.project_textures.bound_layer(&self.root, renderer, key, map) && source.path == path {
            return Some(layer);
        }
        let normal = map == MaterialMap::Normal;
        let known = state.custom_textures.iter().any(|(source, layer, kind)| *source == path && *layer == current && *kind == normal);
        (known && renderer.project_texture_digest(map.slot(), current).is_some()).then_some(current)
    }

    fn bind(&self, world: &mut World, state: &EditorState, renderer: &SceneRenderer, invalidate: bool, allow_staged: bool) {
        let mut edits = Vec::new();
        runtime::visit(world, |entity, refs, mesh| {
            let mut next = [mesh.albedo_tex, mesh.normal_tex];
            for (slot, layer) in next.iter_mut().enumerate() {
                let map = MAPS[slot];
                if let Some(key) = refs.get_map(map).filter(|key| owns(map, key)) {
                    match self.resident.get(key).and_then(|pair| pair[slot]) {
                        Some(binding) if binding.epoch == self.epoch => *layer = binding.layer,
                        // During a recheck keep what's already displayed. Never
                        // transfer a stale layer to a newly loaded scene.
                        Some(_) => {}
                        None if invalidate => *layer = if allow_staged { self.staged_layer(state, renderer, key, map, *layer).unwrap_or_default() } else { 0 },
                        None => {}
                    }
                }
            }
            if next != [mesh.albedo_tex, mesh.normal_tex] { edits.push((entity, next)); }
        });
        if edits.is_empty() { return; }
        for (entity, [base, normal]) in edits {
            if let Some(mut mesh) = world.get_mut::<MeshRenderer>(entity) {
                mesh.albedo_tex = base;
                mesh.normal_tex = normal;
            }
        }
        runtime::refresh_extracted_mesh_textures(world);
    }

    /// Offscreen one-frame captures explicitly wait. The interactive redraw path
    /// never waits for file access, for a decoder or for a dropped project's job.
    pub(super) fn sync(&mut self, world: &mut World, state: &mut EditorState, renderer: &mut SceneRenderer, blocking: bool) {
        let generation = renderer.project_texture_generation();
        let allow_staged = self.generation.is_none() || self.root != state.project_root || self.mount == state.assets_root;
        let replaced = self.generation != Some(generation) || self.root != state.project_root || self.mount != state.assets_root;
        let reset = replaced || state.asset_index_revision != self.revision;
        if reset {
            if self.generation.is_some() && replaced { state.custom_textures.clear(); }
            self.epoch = self.epoch.wrapping_add(1);
            self.generation = Some(generation);
            self.root.clone_from(&state.project_root);
            self.mount.clone_from(&state.assets_root);
            self.revision = state.asset_index_revision;
            if replaced {
                self.resident.clear();
            } else {
                // Sources missing from the new GUID index (including conflicts)
                // must disappear immediately. Valid bindings remain visible until
                // their new digest has been verified on the worker.
                self.resident.retain(|key, _| state.project_map_path(key).is_some());
                self.invalidate_removed_paths(state);
            }
        }
        let arrival = self.pending.as_ref().and_then(|p| {
            let disconnected = || Err("Texture decoder stopped".to_owned());
            if blocking { return Some(p.job.recv().unwrap_or_else(|_| disconnected())); }
            match p.job.try_recv() {
                Ok(data) => Some(data),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(disconnected()),
            }
        });
        if let Some(data) = arrival {
            let pending = self.pending.take().unwrap();
            let mut needed = false;
            if pending.epoch == self.epoch {
                runtime::visit(world, |_, refs, _| needed |= refs.get(pending.normal) == Some(&pending.key));
            }
            if needed {
                self.publish(state, renderer, pending.key, pending.normal, pending.path, data);
            }
        }
        while self.pending.is_none() {
            let Some((key, map, current_layer)) = self.next(world) else { break };
            let normal = map == MaterialMap::Normal;
            if let Some(path) = state.project_map_path(&key) {
                let (base_size, normal_size, _, _) = renderer.material_texture_sizes();
                let size = if normal { normal_size } else { base_size };
                let previous = self.resident.get(&key).and_then(|pair| pair[normal as usize])
                    .and_then(|binding| binding.digest)
                    .filter(|&digest| renderer.project_texture_layer(normal, digest).is_some())
                    .or_else(|| renderer.project_texture_digest(map.slot(), current_layer));
                if blocking {
                    let data = decode(&self.root, &key, &path, previous, normal, size);
                    self.publish(state, renderer, key, normal, path, data);
                } else {
                    match self.worker.submit(&self.root, &key, &path, previous, normal, size, self.wake.clone()) {
                        Ok(job) => self.pending = Some(Pending { epoch: self.epoch, key, path, normal, job }),
                        Err(e) => self.publish(state, renderer, key, normal, path, Err(e)),
                    }
                }
            } else {
                self.publish(state, renderer, key, normal, String::new(), Err("Missing or ambiguous texture GUID".into()));
            }
            if !blocking {
                // A synchronous failure has no worker completion to schedule the next redraw.
                if let Some(wake) = self.wake.as_deref() && self.pending.is_none() && self.next(world).is_some() { wake(); }
                break;
            }
        }
        self.bind(world, state, renderer, reset, allow_staged);
    }
}
