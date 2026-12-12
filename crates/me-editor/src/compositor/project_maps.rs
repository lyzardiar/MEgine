//! Material uploads are independent of the Project thumbnail atlas. Only references
//! on scene meshes are considered. One outstanding decode bounds peak pixel memory
//! and one publication per redraw bounds render-thread uploads.
use crate::state::EditorState;
use me_ecs::World;
use me_render::{MeshRenderer, SceneRenderer};
use me_scene::{MeshTextureRef, mesh_textures::runtime};
use std::{collections::HashMap, path::{Path, PathBuf}, thread::JoinHandle};

#[cfg(test)]
mod tests;

type Decoded = Result<([u8; 32], image::RgbaImage), String>;

fn decode(project: &Path, key: &MeshTextureRef, path: &str) -> Decoded {
    let file = me_asset::mesh_texture::read_selected(project, key.guid, path)?;
    Ok((file.digest, file.decode()?))
}

struct Pending {
    epoch: u64,
    key: MeshTextureRef,
    path: String,
    normal: bool,
    job: JoinHandle<Decoded>,
}

#[derive(Default)]
pub(super) struct ProjectMaps {
    root: PathBuf,
    mount: PathBuf,
    generation: Option<u64>,
    revision: u64,
    epoch: u64,
    pending: Option<Pending>,
    // Some(0) is a diagnosed failure. Retry on a new index, not on every redraw.
    resident: HashMap<MeshTextureRef, [Option<u32>; 2]>,
}

impl ProjectMaps {
    fn publish(&mut self, state: &mut EditorState, renderer: &mut SceneRenderer,
        key: MeshTextureRef, normal: bool, path: String, decoded: Decoded) {
        let result = decoded.and_then(|(digest, pixels)| renderer.upload_project_texture(normal, digest,
            pixels.width(), pixels.height(), pixels.as_raw()));
        let layer = match result {
            Ok(layer) => {
                state.remember_map(path, layer, normal);
                layer
            }
            Err(error) => {
                let slot = if normal { "Normal Map" } else { "Base Map" };
                state.log("WARN", format!("{slot} '{}': {error}", key.path));
                0
            }
        };
        self.resident.entry(key).or_default()[normal as usize] = Some(layer);
    }

    fn next(&self, world: &World) -> Option<(MeshTextureRef, bool)> {
        let mut request = None;
        runtime::visit(world, |_, refs, _| {
            if request.is_some() { return; }
            for normal in [false, true] {
                let Some(key) = refs.get(normal) else { continue };
                if self.resident.get(key).is_none_or(|pair| pair[normal as usize].is_none()) {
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
                    if let Some(id) = self.resident.get(key).and_then(|pair| pair[slot]) { *layer = id; }
                    else if invalidate { *layer = 0; }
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
            self.resident.clear();
        }
        if self.pending.as_ref().is_some_and(|p| blocking || p.job.is_finished()) {
            let pending = self.pending.take().unwrap();
            let mut needed = false;
            if pending.epoch == self.epoch {
                runtime::visit(world, |_, refs, _| needed |= refs.get(pending.normal) == Some(&pending.key));
            }
            if needed {
                let data = pending.job.join().unwrap_or_else(|_| Err("Texture decoder stopped".into()));
                self.publish(state, renderer, pending.key, pending.normal, pending.path, data);
            }
        }
        while self.pending.is_none() {
            let Some((key, normal)) = self.next(world) else { break };
            if let Some(path) = state.project_map_path(&key) {
                if blocking {
                    let data = decode(&self.root, &key, &path);
                    self.publish(state, renderer, key, normal, path, data);
                } else {
                    let root = self.root.clone();
                    let (source, file) = (key.clone(), path.clone());
                    match std::thread::Builder::new().name("Material map decode".into()).spawn(move || decode(&root, &source, &file)) {
                        Ok(job) => self.pending = Some(Pending { epoch: self.epoch, key, path, normal, job }),
                        Err(e) => self.publish(state, renderer, key, normal, path, Err(e.to_string())),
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
