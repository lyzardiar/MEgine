//! Material uploads are independent of the Project thumbnail atlas. One
//! outstanding decode for meshes and decals bounds peak pixel memory
//! and one publication per redraw bounds render-thread uploads.
use crate::state::EditorState;
use me_ecs::{QueryState, World, bevy_ecs::{entity_disabling::Disabled, query::Allow, world::WorldId}};
use me_render::{DecalProjector, MeshRenderer, SceneRenderer};
use me_scene::{MaterialMap, MeshTextureRef, MeshTextureRefs, mesh_textures::runtime};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{Arc, mpsc}};
use worker::{Decoded, Digest, Worker, decode};

mod worker;

#[cfg(test)]
mod tests;

const MAPS: [MaterialMap; 2] = [MaterialMap::Base, MaterialMap::Normal];
const DECAL_MAPS: [MaterialMap; 3] = [MaterialMap::Base, MaterialMap::Normal, MaterialMap::Orm];

fn decal_path(decal: &DecalProjector, map: MaterialMap) -> &str {
    match map {
        MaterialMap::Base => decal.albedo_path.trim(),
        MaterialMap::Normal => decal.normal_path.trim(),
        MaterialMap::Orm => decal.orm_path.trim(),
        MaterialMap::Emission => "",
    }
}

fn decal_layer(decal: &DecalProjector, map: MaterialMap) -> u32 {
    match map {
        MaterialMap::Base => decal.albedo_tex,
        MaterialMap::Normal => decal.normal_tex,
        MaterialMap::Orm => decal.orm_tex,
        MaterialMap::Emission => 0,
    }
}

fn set_decal_layer(decal: &mut DecalProjector, map: MaterialMap, layer: u32) {
    match map {
        MaterialMap::Base => decal.albedo_tex = layer,
        MaterialMap::Normal => decal.normal_tex = layer,
        MaterialMap::Orm => decal.orm_tex = layer,
        MaterialMap::Emission => {}
    }
}
pub(super) type Wake = Arc<dyn Fn() + Send + Sync>;
type MeshQuery = QueryState<(&'static MeshTextureRefs, &'static mut MeshRenderer), Allow<Disabled>>;
type DecalQuery = QueryState<&'static mut DecalProjector, Allow<Disabled>>;
type Request = (MeshTextureRef, MaterialMap, u32);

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
    map: MaterialMap,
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
    query: Option<(WorldId, MeshQuery, DecalQuery)>,
    decal_sources: HashMap<String, MeshTextureRef>,
    surface_shaders: me_scene::mesh_surface_shader::Bindings,
    // A layer of zero is a diagnosed failure. Retry on the next index revision.
    resident: HashMap<MeshTextureRef, [Option<Binding>; 3]>,
    #[cfg(test)]
    decoded: usize,
}

impl ProjectMaps {
    pub(super) fn set_wake(&mut self, wake: Wake) { self.wake = Some(wake); }

    fn invalidate_removed_paths(&mut self, state: &mut EditorState) {
        let has_layer = |key: &MeshTextureRef, slots: &[Option<Binding>; 3]| key.guid.is_none() && slots.iter().flatten().any(|slot| slot.layer != 0);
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
        key: MeshTextureRef, map: MaterialMap, path: String, decoded: Decoded) {
        let slot_index = map.slot();
        let result = decoded.and_then(|(digest, mips)| {
            let layer = if let Some(mips) = mips {
                #[cfg(test)]
                { self.decoded += 1; }
                renderer.upload_project_texture_prepared_slot(slot_index, digest, &mips)?
            } else {
                renderer.project_texture_layer_slot(slot_index, digest).ok_or("Texture layer expired")?
            };
            Ok((layer, digest))
        });
        let (layer, digest) = match result {
            Ok((layer, digest)) => {
                if matches!(map, MaterialMap::Base | MaterialMap::Normal) {
                    state.remember_map(path, layer, map == MaterialMap::Normal);
                }
                (layer, Some(digest))
            }
            Err(error) => {
                let slot = match map {
                    MaterialMap::Base => "Base Map",
                    MaterialMap::Normal => "Normal Map",
                    MaterialMap::Orm => "ORM Map",
                    MaterialMap::Emission => "Emission Map",
                };
                state.log("WARN", format!("{slot} '{}': {error}", key.path));
                (0, None)
            }
        };
        self.resident.entry(key).or_default()[slot_index] = Some(Binding { layer, digest, epoch: self.epoch });
    }

    fn prepare_query(&mut self, world: &mut World) {
        let id = world.id();
        if self.query.as_ref().is_none_or(|(cached, _, _)| *cached != id) { self.query = Some((id, world.query_filtered(), world.query_filtered())); }
    }

    fn next(&mut self, world: &World) -> Option<Request> {
        self.query.as_mut().unwrap().1.iter(world).find_map(|(refs, mesh)| {
            MAPS.into_iter().find_map(|map| {
                let key = refs.get_map(map)?;
                let binding = self.resident.get(key).and_then(|slots| slots[map.slot()]);
                match binding {
                    Some(binding) if binding.epoch != self.epoch => Some((key.clone(), map, map.layer(mesh))),
                    None if owns(map, key) => Some((key.clone(), map, map.layer(mesh))),
                    _ => None,
                }
            })
        }).or_else(|| self.next_decal(world))
    }

    fn next_decal(&mut self, world: &World) -> Option<Request> {
        self.query.as_mut().unwrap().2.iter(world).find_map(|decal| {
            DECAL_MAPS.into_iter().find_map(|map| {
                let path = decal_path(decal, map);
                let key = if let Some(key) = self.decal_sources.get(path) { key } else {
                    if !crate::canvas_ops::mesh_texture_asset(Path::new(path)) { return None; }
                    self.decal_sources.entry(path.to_owned()).or_insert_with(|| MeshTextureRef { guid: None, path: path.to_owned() })
                };
                let current = self.resident.get(key).and_then(|slots| slots[map.slot()]);
                (!current.is_some_and(|binding| binding.epoch == self.epoch)).then(|| (key.clone(), map, decal_layer(decal, map)))
            })
        })
    }

    fn staged_layer(root: &Path, state: &EditorState, renderer: &SceneRenderer, key: &MeshTextureRef, map: MaterialMap, current: u32) -> Option<u32> {
        let path = state.project_map_path(key)?;
        if let Some((source, layer)) = state.project_textures.bound_layer(root, renderer, key, map) && source.path == path {
            return Some(layer);
        }
        let normal = map == MaterialMap::Normal;
        let known = state.custom_textures.iter().any(|(source, layer, kind)| *source == path && *layer == current && *kind == normal);
        (known && renderer.project_texture_digest(map.slot(), current).is_some()).then_some(current)
    }

    fn bind(&mut self, world: &mut World, mut collect_request: bool,
        initial_layer: impl Fn(&Path, &MeshTextureRef, MaterialMap, u32) -> Option<u32>) -> (bool, Option<Request>) {
        let mut changed = false;
        let mut request = None;
        // Reuse an exact source/layer match only within this scan. Published bindings cannot change here.
        let mut checked_layers = [[None::<&MeshTextureRef>; 64]; MAPS.len()];
        for (refs, mut mesh) in self.query.as_mut().unwrap().1.iter_mut(world) {
            for map in MAPS {
                let Some(key) = refs.get_map(map) else { continue };
                let slot = map.slot();
                let current = map.layer(&mesh);
                let checked = checked_layers[slot].get_mut(current as usize);
                if checked.as_ref().is_some_and(|checked| **checked == Some(key)) { continue; }
                let binding = self.resident.get(key).and_then(|slots| slots[slot].as_ref());
                if let Some(binding) = binding && binding.epoch == self.epoch {
                    if binding.layer != current {
                        map.set(&mut mesh, binding.layer);
                        changed = true;
                    } else if let Some(checked) = checked {
                        *checked = Some(key);
                    }
                    continue;
                }
                if binding.is_none() && !owns(map, key) { continue; }
                if collect_request {
                    request = Some((key.clone(), map, current));
                    collect_request = false;
                }
                // Keep the displayed layer during an index recheck.
                if binding.is_none() && let Some(layer) = initial_layer(&self.root, key, map, current) && layer != current {
                    map.set(&mut mesh, layer);
                    changed = true;
                }
            }
        }
        for mut decal in self.query.as_mut().unwrap().2.iter_mut(world) {
            for map in DECAL_MAPS {
                let layer = self.decal_sources.get(decal_path(&decal, map))
                    .and_then(|key| self.resident.get(key))
                    .and_then(|slots| slots[map.slot()])
                    .map_or(0, |binding| binding.layer);
                if layer != decal_layer(&decal, map) {
                    set_decal_layer(&mut decal, map, layer);
                    changed = true;
                }
            }
        }
        if collect_request { request = self.next_decal(world); }
        (changed, request)
    }

    fn request(&mut self, state: &mut EditorState, renderer: &mut SceneRenderer, (key, map, current): Request, blocking: bool) {
        let Some(path) = state.project_map_path(&key) else {
            self.publish(state, renderer, key, map, String::new(), Err("Missing or ambiguous texture GUID".into()));
            return;
        };
        let (base_size, normal_size, orm_size, emission_size) = renderer.material_texture_sizes();
        let size = match map {
            MaterialMap::Base => base_size,
            MaterialMap::Normal => normal_size,
            MaterialMap::Orm => orm_size,
            MaterialMap::Emission => emission_size,
        };
        let slot = map.slot();
        let previous = self.resident.get(&key).and_then(|slots| slots[slot])
            .and_then(|binding| binding.digest)
            .filter(|&digest| renderer.project_texture_layer_slot(slot, digest).is_some())
            .or_else(|| renderer.project_texture_digest(slot, current));
        if blocking {
            let data = decode(&self.root, &key, &path, previous, map, size);
            self.publish(state, renderer, key, map, path, data);
        } else {
            match self.worker.submit(&self.root, &key, &path, previous, map, size, self.wake.clone()) {
                Ok(job) => self.pending = Some(Pending { epoch: self.epoch, key, path, map, job }),
                Err(e) => self.publish(state, renderer, key, map, path, Err(e)),
            }
        }
    }

    /// Offscreen one-frame captures explicitly wait. The interactive redraw path
    /// never waits for file access, for a decoder or for a dropped project's job.
    pub(super) fn sync(&mut self, world: &mut World, state: &mut EditorState, renderer: &mut SceneRenderer, blocking: bool) {
        self.prepare_query(world);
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
                self.decal_sources.clear();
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
            let (_, meshes, decals) = self.query.as_mut().unwrap();
            let mesh_uses = matches!(pending.map, MaterialMap::Base | MaterialMap::Normal)
                && meshes.iter(world).any(|(refs, _)| refs.get_map(pending.map) == Some(&pending.key));
            let decal_uses = pending.key.guid.is_none()
                && decals.iter(world).any(|decal| decal_path(decal, pending.map) == pending.key.path);
            if pending.epoch == self.epoch && (mesh_uses || decal_uses) {
                self.publish(state, renderer, pending.key, pending.map, pending.path, data);
            }
        }
        if blocking {
            while let Some(request) = self.next(world) { self.request(state, renderer, request, true); }
        }
        let (mut changed, request) = self.bind(world, !blocking && self.pending.is_none(), |root, key, map, current| {
            reset.then(|| if allow_staged { Self::staged_layer(root, state, renderer, key, map, current).unwrap_or_default() } else { 0 })
        });
        if let Some(request) = request {
            self.request(state, renderer, request, false);
            if self.pending.is_none() {
                // A synchronous failure must reach every reference on this frame.
                let (rebound, next) = self.bind(world, self.wake.is_some(), |_, _, _, _| None);
                changed |= rebound;
                if let Some(wake) = self.wake.as_deref() && next.is_some() { wake(); }
            }
        }
        if changed { runtime::refresh_extracted_mesh_textures(world); }
        self.surface_shaders.sync(world, &state.project_root, state.asset_index_revision);
    }
}

#[cfg(test)]
#[test]
fn checked_map_layers_keep_source_slot_and_epoch_identity() {
    let old = MeshTextureRef { guid: None, path: "assets/shared.png".into() };
    let new = MeshTextureRef { guid: Some(me_base::AssetGuid([1; 16])), ..old.clone() };
    let refs = |base: &MeshTextureRef| MeshTextureRefs { base: Some(base.clone()), normal: Some(old.clone()), ..Default::default() };
    let mut maps = ProjectMaps::default();
    let binding = |layer| Some(Binding { epoch: 0, layer, digest: None });
    maps.resident.insert(old.clone(), [binding(7), binding(9), None]);
    maps.resident.insert(new.clone(), [binding(11), None, None]);

    let mut world = World::new();
    let mesh = MeshRenderer { albedo_tex: 7, normal_tex: 7, ..Default::default() };
    let source = world.spawn((mesh, refs(&old))).id();
    let reassigned = world.spawn((mesh, refs(&new))).id();
    let matching = world.spawn((mesh, refs(&old))).id();
    maps.prepare_query(&mut world);
    assert_eq!(maps.bind(&mut world, true, |_, _, _, _| None), (true, None));
    for (entity, base) in [(source, 7), (reassigned, 11), (matching, 7)] {
        let mesh = world.get::<MeshRenderer>(entity).unwrap();
        assert_eq!((mesh.albedo_tex, mesh.normal_tex), (base, 9));
    }
    assert_eq!(maps.bind(&mut world, true, |_, _, _, _| None), (false, None));

    maps.epoch = 1;
    let (changed, request) = maps.bind(&mut world, true, |_, _, _, _| None);
    assert!(!changed);
    assert!(matches!(request, Some((ref key, MaterialMap::Base, 7)) if key == &old));
    maps.resident.get_mut(&old).unwrap()[0] = Some(Binding { epoch: 1, layer: 13, digest: None });
    assert!(maps.bind(&mut world, true, |_, _, _, _| None).0);
    assert_eq!(world.get::<MeshRenderer>(source).unwrap().albedo_tex, 13);
    assert_eq!(world.get::<MeshRenderer>(matching).unwrap().albedo_tex, 13);
    assert_eq!(world.get::<MeshRenderer>(reassigned).unwrap().albedo_tex, 11);
}
