//! Material uploads are independent of the Project thumbnail atlas. Only references
//! on scene meshes are considered. One outstanding decode bounds peak pixel memory
//! and one publication per redraw bounds render-thread uploads.
use crate::state::EditorState;
use me_ecs::World;
use me_render::{MeshRenderer, SceneRenderer};
use me_scene::{MeshTextureRef, mesh_textures::runtime};
use std::{collections::HashMap, path::PathBuf, sync::mpsc};
use worker::{Decoded, Digest, Worker, decode};

mod worker;

#[cfg(test)]
mod tests;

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
    // A layer of zero is a diagnosed failure. Retry on the next index revision.
    resident: HashMap<MeshTextureRef, [Option<Binding>; 2]>,
    #[cfg(test)]
    decoded: usize,
}

impl ProjectMaps {
    fn publish(&mut self, state: &mut EditorState, renderer: &mut SceneRenderer,
        key: MeshTextureRef, normal: bool, path: String, decoded: Decoded) {
        let result = decoded.and_then(|(digest, pixels)| {
            let layer = if let Some(pixels) = pixels {
                #[cfg(test)]
                { self.decoded += 1; }
                renderer.upload_project_texture(normal, digest, pixels.width(), pixels.height(), pixels.as_raw())?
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

    fn next(&self, world: &World) -> Option<(MeshTextureRef, bool)> {
        let mut request = None;
        runtime::visit(world, |_, refs, _| {
            if request.is_some() { return; }
            for normal in [false, true] {
                let Some(key) = refs.get(normal) else { continue };
                if self.resident.get(key).and_then(|pair| pair[normal as usize])
                    .is_none_or(|binding| binding.epoch != self.epoch) {
                    request = Some((key.clone(), normal));
                    break;
                }
            }
        });
        request
    }

    fn bind(&self, world: &mut World, invalidate: bool) {
        let mut edits = Vec::new();
        runtime::visit(world, |entity, refs, mesh| {
            let mut next = [mesh.albedo_tex, mesh.normal_tex];
            for (slot, layer) in next.iter_mut().enumerate() {
                if let Some(key) = refs.get(slot == 1) {
                    match self.resident.get(key).and_then(|pair| pair[slot]) {
                        Some(binding) if binding.epoch == self.epoch => *layer = binding.layer,
                        // During a recheck keep what's already displayed. Never
                        // transfer a stale layer to a newly loaded scene.
                        Some(_) => {}
                        None if invalidate => *layer = 0,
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
            let Some((key, normal)) = self.next(world) else { break };
            if let Some(path) = state.project_map_path(&key) {
                let previous = self.resident.get(&key).and_then(|pair| pair[normal as usize])
                    .and_then(|binding| binding.digest)
                    .filter(|&digest| renderer.project_texture_layer(normal, digest).is_some());
                if blocking {
                    let data = decode(&self.root, &key, &path, previous);
                    self.publish(state, renderer, key, normal, path, data);
                } else {
                    match self.worker.submit(&self.root, &key, &path, previous) {
                        Ok(job) => self.pending = Some(Pending { epoch: self.epoch, key, path, normal, job }),
                        Err(e) => self.publish(state, renderer, key, normal, path, Err(e)),
                    }
                }
            } else {
                self.publish(state, renderer, key, normal, String::new(), Err("Missing or ambiguous texture GUID".into()));
            }
            if !blocking { break; }
        }
        self.bind(world, reset);
    }
}
