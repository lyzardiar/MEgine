//! Resolve Project material references against one live renderer. A scene switch
//! can warm all maps in a scratch world and publish them only after it commits.
use super::{MeshTextureRef, MeshTextureRefs};
use crate::MaterialMap;
use me_asset::mesh_texture::{Index, Source};
use me_ecs::{Entity, World};
use me_render::{DecalProjector, MeshRenderer, SceneRenderer};
use std::{collections::{BTreeSet, HashMap}, path::{Path, PathBuf}};

#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub(crate) mod startup;

fn rows(world: &World) -> Option<impl Iterator<Item = (Entity, &MeshTextureRefs, &MeshRenderer)>> {
    let refs_id = world.component_id::<MeshTextureRefs>()?;
    let mesh_id = world.component_id::<MeshRenderer>()?;
    Some(world.archetypes().iter().filter(move |a| a.contains(refs_id) && a.contains(mesh_id)).flat_map(|a| a.entities()).filter_map(move |row| {
        let entity = world.get_entity(row.id()).ok()?;
        Some((row.id(), entity.get::<MeshTextureRefs>()?, entity.get::<MeshRenderer>()?))
    }))
}

/// Visit only archetypes with authored project maps. No GPU layer lookup or
/// filesystem traversal is necessary in scenes containing only built-in materials.
pub fn visit(world: &World, mut f: impl FnMut(Entity, &MeshTextureRefs, &MeshRenderer)) {
    for (entity, refs, mesh) in rows(world).into_iter().flatten() { f(entity, refs, mesh); }
}

fn decal_rows(world: &World) -> Option<impl Iterator<Item = (Entity, &DecalProjector)>> {
    let decal_id = world.component_id::<DecalProjector>()?;
    Some(world.archetypes().iter().filter(move |a| a.contains(decal_id)).flat_map(|a| a.entities()).filter_map(move |row| {
        Some((row.id(), world.get::<DecalProjector>(row.id())?))
    }))
}

/// Whether any mesh or decal needs the project texture index.
pub fn has_references(world: &World) -> bool {
    rows(world).is_some_and(|mut rows| rows.any(|(_, refs, _)| !refs.is_empty()))
        || decal_rows(world).is_some_and(|mut rows| rows.any(|(_, decal)| {
            !decal.albedo_path.trim().is_empty()
                || !decal.normal_path.trim().is_empty()
                || !decal.orm_path.trim().is_empty()
        }))
}

/// Extraction can precede a texture upload or a runtime Prefab spawn. Update only
/// project slots on that same frame, without making the app advance a second tick.
pub fn refresh_extracted_mesh_textures(world: &mut World) {
    if !world.contains_resource::<me_render::ExtractedScene>()
        || (world.component_id::<MeshTextureRefs>().is_none() && world.component_id::<DecalProjector>().is_none()) { return; }
    world.resource_scope(|world, mut scene: me_ecs::Mut<me_render::ExtractedScene>| {
        for draw in &mut scene.draws {
            let Ok(entity) = world.get_entity(draw.entity) else { continue; };
            let Some(refs) = entity.get::<MeshTextureRefs>() else { continue };
            let Some(mesh) = entity.get::<MeshRenderer>() else { continue };
            if refs.base.is_some() { draw.metallic_roughness_model[3] = mesh.albedo_tex as f32; }
            if refs.normal.is_some() { draw.emissive[3] = mesh.normal_tex as f32; }
            if refs.orm.is_some() { draw.tex_extra[0] = mesh.orm_tex as f32; }
            if refs.emission.is_some() { draw.tex_extra[1] = mesh.emissive_tex as f32; }
        }
        for draw in &mut scene.decals {
            if let Some(decal) = world.get::<DecalProjector>(draw.entity) {
                draw.albedo_tex = decal.albedo_tex;
                draw.normal_tex = decal.normal_tex;
                draw.orm_tex = decal.orm_tex;
            }
        }
    });
}

/// Resolve content before allocating a layer. A digest hit avoids even decoding the image.
pub fn upload(renderer: &mut SceneRenderer, source: &Source, normal: bool) -> Result<u32, String> {
    upload_slot(renderer, source, if normal { MaterialMap::Normal } else { MaterialMap::Base })
}

pub fn upload_slot(renderer: &mut SceneRenderer, source: &Source, map: MaterialMap) -> Result<u32, String> {
    let slot = map.slot();
    let digest = source.material_digest();
    if let Some(layer) = renderer.project_texture_layer_slot(slot, digest) { return Ok(layer); }
    let pixels = source.decode_material_pixels(matches!(map, MaterialMap::Base | MaterialMap::Emission))?;
    renderer.upload_project_texture_slot(slot, digest, pixels.width(), pixels.height(), pixels.as_raw())
}

type Layers = HashMap<MeshTextureRef, [u32; 4]>;
type Request = (MeshTextureRef, ([bool; 4], Entity));
type Missing = HashMap<MeshTextureRef, ([bool; 4], Entity)>;
type Pending = Vec<(MeshTextureRef, [u32; 4])>;

struct LoadedRequest {
    reference: MeshTextureRef,
    requested: [bool; 4],
    entity: Entity,
    source: Source,
    slots: [u32; 4],
}

impl LoadedRequest {
    fn load(index: &Index, previous: Option<&Layers>, (reference, (requested, entity)): Request) -> Result<Self, String> {
        let source = index.resolve(reference.guid, &reference.path).map_err(|e|
            format!("MeshRenderer {entity:?} texture '{}': {e}", reference.path))?;
        let slots = previous.and_then(|layers| layers.get(&reference)).copied().unwrap_or_default();
        Ok(Self { reference, requested, entity, source, slots })
    }

    fn upload(mut self, mut upload: impl FnMut(&Source, MaterialMap) -> Result<u32, String>) -> Result<(MeshTextureRef, [u32; 4]), String> {
        let labels = ["Base Map", "Normal Map", "ORM Map", "Emission Map"];
        for (channel, required) in self.requested.into_iter().enumerate() {
            if !required { continue; }
            let map = MaterialMap::ALL[channel];
            self.slots[channel] = upload(&self.source, map).map_err(|e|
                format!("MeshRenderer {:?} {} '{}': {e}", self.entity, labels[channel], self.source.path))?;
        }
        Ok((self.reference, self.slots))
    }
}

fn load_requests(renderer: &mut SceneRenderer, index: &Index, previous: Option<&Layers>, missing: Missing, _startup: bool) -> Result<Pending, String> {
    #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
    if _startup && missing.len() >= startup::BATCH && let Some(workers) = startup::workers() {
        return startup::prepare(renderer, index, previous, missing, workers);
    }
    let mut pending = Vec::with_capacity(missing.len());
    for request in missing {
        pending.push(LoadedRequest::load(index, previous, request)?.upload(|source, map| upload_slot(renderer, source, map))?);
    }
    Ok(pending)
}

#[derive(Default, Clone)]
pub struct Bindings {
    generation: Option<u64>,
    project: PathBuf,
    layers: Layers,
    // Zero records a failed optional source for this project/renderer generation.
    decal_layers: HashMap<String, u32>,
    decal_normal_layers: HashMap<String, u32>,
    decal_orm_layers: HashMap<String, u32>,
}

impl Bindings {
    fn is_current(&self, project: &Path, generation: u64) -> bool {
        self.generation == Some(generation) && self.project == project
    }

    fn decal_cache(&self, map: MaterialMap) -> &HashMap<String, u32> {
        match map {
            MaterialMap::Normal => &self.decal_normal_layers,
            MaterialMap::Orm => &self.decal_orm_layers,
            _ => &self.decal_layers,
        }
    }

    fn decal_cache_mut(&mut self, map: MaterialMap) -> &mut HashMap<String, u32> {
        match map {
            MaterialMap::Normal => &mut self.decal_normal_layers,
            MaterialMap::Orm => &mut self.decal_orm_layers,
            _ => &mut self.decal_layers,
        }
    }

    fn clear_decal_caches(&mut self) {
        self.decal_layers.clear();
        self.decal_normal_layers.clear();
        self.decal_orm_layers.clear();
    }

    fn prepare(&mut self, world: &World, renderer: &mut SceneRenderer, project: &Path, index: Option<&Index>, startup: bool) -> Result<(), String> {
        let generation = renderer.project_texture_generation();
        let reuse = self.is_current(project, generation);
        let mut missing = Missing::new();
        visit(world, |entity, refs, _| {
            for map in MaterialMap::ALL {
                let Some(key) = refs.get_map(map) else { continue };
                let slot = map.slot();
                if reuse && self.layers.get(key).is_some_and(|slots| slots[slot] != 0) { continue; }
                if let Some(request) = missing.get_mut(key) { request.0[slot] = true; }
                else { missing.entry(key.clone()).or_insert(([false; 4], entity)).0[slot] = true; }
            }
        });
        let decals: BTreeSet<_> = decal_rows(world).into_iter().flatten().flat_map(|(_, decal)| {
            [
                (MaterialMap::Base, decal.albedo_path.trim()),
                (MaterialMap::Normal, decal.normal_path.trim()),
                (MaterialMap::Orm, decal.orm_path.trim()),
            ]
        }).filter(|&(map, path)| !path.is_empty() && (!reuse || !self.decal_cache(map).contains_key(path))).collect();
        if missing.is_empty() && decals.is_empty() {
            if !reuse {
                self.layers.clear();
                self.clear_decal_caches();
                self.generation = Some(generation);
                self.project = project.to_owned();
            }
            return Ok(());
        }
        let disk;
        let index = if let Some(index) = index { Ok(index) } else { disk = Index::scan(project); disk.as_ref() };
        let pending = if missing.is_empty() { Vec::new() } else {
            load_requests(renderer, index.map_err(Clone::clone)?, reuse.then_some(&self.layers), missing, startup)?
        };
        // Don't publish only one channel of a material when a sibling failed to load.
        if !reuse { self.layers.clear(); self.clear_decal_caches(); }
        self.layers.extend(pending);
        for (map, path) in decals {
            let label = match map {
                MaterialMap::Normal => "normal",
                MaterialMap::Orm => "orm",
                _ => "albedo",
            };
            let layer = index.map_err(Clone::clone)
                .and_then(|index| index.resolve(None, path))
                .and_then(|source| upload_slot(renderer, &source, map))
                .unwrap_or_else(|error| { tracing::warn!("Decal {label} '{path}': {error}"); 0 });
            self.decal_cache_mut(map).insert(path.to_owned(), layer);
        }
        self.generation = Some(generation);
        self.project = project.to_owned();
        Ok(())
    }

    pub fn stage(&mut self, world: &mut World, renderer: &mut SceneRenderer, project: &Path) -> Result<(), String> {
        self.prepare(world, renderer, project, None, false)
    }

    /// Called only after a successful stage. Entity IDs can differ in a scratch
    /// and a committed world, so the table is keyed by reference and channel.
    pub fn apply(&self, world: &mut World) {
        self.apply_layers(world, false);
    }

    fn apply_layers(&self, world: &mut World, require_resident: bool) -> bool {
        let mut edits = Vec::new();
        for (entity, refs, mesh) in rows(world).into_iter().flatten() {
            let current = MaterialMap::ALL.map(|map| map.layer(mesh));
            let mut next = current;
            for map in MaterialMap::ALL {
                if let Some(key) = refs.get_map(map) {
                    let slot = map.slot();
                    let layer = self.layers.get(key).map_or(0, |slots| slots[slot]);
                    // A cold slot can fail to load. Publish no edits until it resolves.
                    if layer == 0 && require_resident { return false; }
                    next[slot] = layer;
                }
            }
            if current != next { edits.push((entity, next)); }
        }
        for (entity, next) in edits {
            if let Some(mut mesh) = world.get_mut::<MeshRenderer>(entity) {
                for map in MaterialMap::ALL {
                    map.set(&mut mesh, next[map.slot()]);
                }
            }
        }
        let edits: Vec<_> = decal_rows(world).into_iter().flatten().filter_map(|(entity, decal)| {
            let albedo = self.decal_layers.get(decal.albedo_path.trim()).copied().unwrap_or_default();
            let normal = self.decal_normal_layers.get(decal.normal_path.trim()).copied().unwrap_or_default();
            let orm = self.decal_orm_layers.get(decal.orm_path.trim()).copied().unwrap_or_default();
            ((albedo, normal, orm) != (decal.albedo_tex, decal.normal_tex, decal.orm_tex))
                .then_some((entity, albedo, normal, orm))
        }).collect();
        for (entity, albedo, normal, orm) in edits {
            if let Some(mut decal) = world.get_mut::<DecalProjector>(entity) {
                decal.albedo_tex = albedo;
                decal.normal_tex = normal;
                decal.orm_tex = orm;
            }
        }
        true
    }

    fn sync_with(&mut self, world: &mut World, renderer: &mut SceneRenderer, project: &Path, index: Option<&Index>, startup: bool) -> Result<(), String> {
        if self.is_current(project, renderer.project_texture_generation())
            && decal_rows(world).is_none_or(|mut rows| rows.all(|(_, decal)| {
                let cached = |map: MaterialMap, raw: &str| {
                    let path = raw.trim();
                    path.is_empty() || self.decal_cache(map).contains_key(path)
                };
                cached(MaterialMap::Base, &decal.albedo_path)
                    && cached(MaterialMap::Normal, &decal.normal_path)
                    && cached(MaterialMap::Orm, &decal.orm_path)
            }))
            && self.apply_layers(world, true) { return Ok(()); }
        self.prepare(world, renderer, project, index, startup)?;
        self.apply(world);
        Ok(())
    }

    pub fn sync(&mut self, world: &mut World, renderer: &mut SceneRenderer, project: &Path) -> Result<(), String> {
        self.sync_with(world, renderer, project, None, false)
    }

    /// Bind the initial desktop scene with bounded CPU preparation before publishing layers.
    pub fn sync_startup(&mut self, world: &mut World, renderer: &mut SceneRenderer, project: &Path) -> Result<(), String> {
        self.sync_with(world, renderer, project, None, true)
    }

    /// Mounted packages must never fall back to the developer's source directory.
    pub fn sync_index(&mut self, world: &mut World, renderer: &mut SceneRenderer, index: &Index) -> Result<(), String> {
        self.sync_with(world, renderer, Path::new(""), Some(index), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_index_requires_authored_map_on_mesh() {
        let mut world = World::new();
        let source = MeshTextureRef { guid: None, path: "assets/example.png".into() };
        let refs = MeshTextureRefs { base: Some(source), ..Default::default() };
        let entity = world.spawn(refs.clone()).id();
        assert!(!has_references(&world));
        world.entity_mut(entity).insert(MeshRenderer::default());
        assert!(has_references(&world));
        world.entity_mut(entity).insert(MeshTextureRefs::default());
        assert!(!has_references(&world));
        world.entity_mut(entity).insert(refs);
        assert!(has_references(&world));
        assert!(world.despawn(entity));
        assert!(!has_references(&world));
    }

    #[test]
    fn resident_mesh_textures_do_not_publish_partial_edits() {
        let mut world = World::new();
        let source = MeshTextureRef { guid: None, path: "assets/both.png".into() };
        let mut bindings = Bindings::default();
        bindings.layers.insert(source.clone(), [13, 0, 0, 0]);
        let first = world.spawn((MeshRenderer::default(), MeshTextureRefs { base: Some(source.clone()), ..Default::default() })).id();
        let second = world.spawn((MeshRenderer::default(), MeshTextureRefs { normal: Some(source.clone()), ..Default::default() })).id();
        let layers = |world: &World, entity| {
            let mesh = world.get::<MeshRenderer>(entity).unwrap();
            [mesh.albedo_tex, mesh.normal_tex]
        };
        let old = layers(&world, first);
        assert!(!bindings.apply_layers(&mut world, true));
        assert_eq!(layers(&world, first), old);
        assert_eq!(layers(&world, second), old);

        bindings.layers.insert(source.clone(), [13, 7, 0, 0]);
        assert!(bindings.apply_layers(&mut world, true));
        assert_eq!(layers(&world, first), [13, old[1]]);
        assert_eq!(layers(&world, second), [old[0], 7]);

        assert!(world.despawn(first));
        world.entity_mut(second).insert(MeshTextureRefs { base: Some(source), ..Default::default() });
        assert!(bindings.apply_layers(&mut world, true));
        assert_eq!(layers(&world, second), [13, 7]);
    }

    #[test]
    fn mesh_texture_bindings_use_identity_and_channel_not_scratch_entity_or_old_layer() {
        let mut world = World::new();
        let source = MeshTextureRef { guid: None, path: "assets/both.png".into() };
        let mesh = MeshRenderer { albedo_tex: 6, normal_tex: 5, orm_tex: 4, emissive_tex: 3, ..Default::default() };
        let both = world.spawn((mesh, MeshTextureRefs { base: Some(source.clone()), normal: Some(source.clone()), orm: Some(source.clone()), emission: Some(source.clone()) })).id();
        let normal = world.spawn((MeshRenderer { albedo_tex: me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, ..mesh },
            MeshTextureRefs { base: None, normal: Some(source.clone()), orm: None, emission: None })).id();
        let legacy = world.spawn(mesh).id();
        let mut bindings = Bindings::default();
        bindings.layers.insert(source, [13, 7, 11, 17]);
        bindings.apply(&mut world);
        let layers = |world: &World, entity| {
            let mesh = world.get::<MeshRenderer>(entity).unwrap();
            [mesh.albedo_tex, mesh.normal_tex, mesh.orm_tex, mesh.emissive_tex]
        };
        assert_eq!(layers(&world, both), [13, 7, 11, 17]);
        assert_eq!(layers(&world, normal), [me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, 7, 4, 3]);
        assert_eq!(layers(&world, legacy), [6, 5, 4, 3]);
        bindings.layers.clear();
        bindings.apply(&mut world);
        assert_eq!(layers(&world, both), [0, 0, 0, 0]);
        assert_eq!(layers(&world, normal), [me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, 0, 4, 3]);
        assert_eq!(layers(&world, legacy), [6, 5, 4, 3]);
    }
}
