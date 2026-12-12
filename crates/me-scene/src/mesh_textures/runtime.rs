//! Resolve Project material references against one live renderer. A scene switch
//! can warm all maps in a scratch world and publish them only after it commits.
use super::{MeshTextureRef, MeshTextureRefs};
use me_asset::mesh_texture::{Index, Source};
use me_ecs::{Entity, World};
use me_render::{MeshRenderer, SceneRenderer};
use std::{collections::HashMap, path::{Path, PathBuf}};

/// Visit only archetypes with authored project maps. No GPU layer lookup or
/// filesystem traversal is necessary in scenes containing only built-in materials.
pub fn visit(world: &World, mut f: impl FnMut(Entity, &MeshTextureRefs, &MeshRenderer)) {
    let Some(component) = world.component_id::<MeshTextureRefs>() else { return };
    for row in world.archetypes().iter().filter(|a| a.contains(component)).flat_map(|a| a.entities()) {
        let entity = row.id();
        if let (Some(refs), Some(mesh)) = (world.get::<MeshTextureRefs>(entity), world.get::<MeshRenderer>(entity)) {
            f(entity, refs, mesh);
        }
    }
}

/// Extraction can precede a texture upload or a runtime Prefab spawn. Update only
/// project slots on that same frame, without making the app advance a second tick.
pub fn refresh_extracted_mesh_textures(world: &mut World) {
    if world.component_id::<MeshTextureRefs>().is_none() || !world.contains_resource::<me_render::ExtractedScene>() { return; }
    world.resource_scope(|world, mut scene: me_ecs::Mut<me_render::ExtractedScene>| {
        for draw in &mut scene.draws {
            let Some(refs) = world.get::<MeshTextureRefs>(draw.entity) else { continue };
            let Some(mesh) = world.get::<MeshRenderer>(draw.entity) else { continue };
            if refs.base.is_some() { draw.metallic_roughness_model[3] = mesh.albedo_tex as f32; }
            if refs.normal.is_some() { draw.emissive[3] = mesh.normal_tex as f32; }
        }
    });
}

/// Resolve content before allocating a layer. A digest hit avoids even decoding the image.
pub fn upload(renderer: &mut SceneRenderer, source: &Source, normal: bool) -> Result<u32, String> {
    if let Some(layer) = renderer.project_texture_layer(normal, source.digest) { return Ok(layer); }
    let pixels = source.decode()?;
    renderer.upload_project_texture(normal, source.digest, pixels.width(), pixels.height(), pixels.as_raw())
}

type Layers = HashMap<MeshTextureRef, [u32; 2]>;

#[derive(Default, Clone)]
pub struct Bindings {
    generation: Option<u64>,
    project: PathBuf,
    layers: Layers,
}

impl Bindings {
    fn prepare(&mut self, world: &World, renderer: &mut SceneRenderer, project: &Path, index: Option<&Index>) -> Result<(), String> {
        let generation = renderer.project_texture_generation();
        let reuse = self.generation == Some(generation) && self.project == project;
        let mut missing = HashMap::<MeshTextureRef, ([bool; 2], Entity)>::new();
        visit(world, |entity, refs, _| {
            for normal in [false, true] {
                let Some(key) = refs.get(normal) else { continue };
                let slot = normal as usize;
                if reuse && self.layers.get(key).is_some_and(|pair| pair[slot] != 0) { continue; }
                if let Some(request) = missing.get_mut(key) { request.0[slot] = true; }
                else { missing.entry(key.clone()).or_insert(([false; 2], entity)).0[slot] = true; }
            }
        });
        if missing.is_empty() {
            if !reuse { self.layers.clear(); self.generation = Some(generation); self.project = project.to_owned(); }
            return Ok(());
        }
        let disk;
        let index = if let Some(index) = index { index } else { disk = Index::scan(project)?; &disk };
        let mut pending = Vec::with_capacity(missing.len());
        for (reference, (requested, entity)) in missing {
            let source = index.resolve(reference.guid, &reference.path).map_err(|e|
                format!("MeshRenderer {entity:?} texture '{}': {e}", reference.path))?;
            let mut pair = if reuse { self.layers.get(&reference).copied().unwrap_or_default() } else { [0; 2] };
            for (channel, required) in requested.into_iter().enumerate() {
                if !required { continue; }
                let slot = if channel == 0 { "Base Map" } else { "Normal Map" };
                pair[channel] = upload(renderer, &source, channel == 1)
                    .map_err(|e| format!("MeshRenderer {entity:?} {slot} '{}': {e}", source.path))?;
            }
            pending.push((reference, pair));
        }
        // Don't publish only one channel of a material when a sibling failed to load.
        if !reuse { self.layers.clear(); }
        self.layers.extend(pending);
        self.generation = Some(generation);
        self.project = project.to_owned();
        Ok(())
    }

    pub fn stage(&mut self, world: &mut World, renderer: &mut SceneRenderer, project: &Path) -> Result<(), String> {
        self.prepare(world, renderer, project, None)
    }

    /// Called only after a successful stage. Entity IDs can differ in a scratch
    /// and a committed world, so the table is keyed by reference and channel.
    pub fn apply(&self, world: &mut World) {
        let mut edits = Vec::new();
        visit(world, |entity, refs, mesh| {
            let mut next = [mesh.albedo_tex, mesh.normal_tex];
            for (slot, value) in next.iter_mut().enumerate() {
                if let Some(key) = refs.get(slot == 1) {
                    *value = self.layers.get(key).map_or(0, |pair| pair[slot]);
                }
            }
            if [mesh.albedo_tex, mesh.normal_tex] != next { edits.push((entity, next)); }
        });
        for (entity, [base, normal]) in edits {
            if let Some(mut mesh) = world.get_mut::<MeshRenderer>(entity) {
                mesh.albedo_tex = base;
                mesh.normal_tex = normal;
            }
        }
    }

    pub fn sync(&mut self, world: &mut World, renderer: &mut SceneRenderer, project: &Path) -> Result<(), String> {
        self.stage(world, renderer, project)?;
        self.apply(world);
        Ok(())
    }

    /// Mounted packages must never fall back to the developer's source directory.
    pub fn sync_index(&mut self, world: &mut World, renderer: &mut SceneRenderer, index: &Index) -> Result<(), String> {
        self.prepare(world, renderer, Path::new(""), Some(index))?;
        self.apply(world);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_texture_bindings_use_identity_and_channel_not_scratch_entity_or_old_layer() {
        let mut world = World::new();
        let source = MeshTextureRef { guid: None, path: "assets/both.png".into() };
        let mesh = MeshRenderer { albedo_tex: 6, normal_tex: 5, ..Default::default() };
        let both = world.spawn((mesh, MeshTextureRefs { base: Some(source.clone()), normal: Some(source.clone()) })).id();
        let normal = world.spawn((MeshRenderer { albedo_tex: me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, ..mesh },
            MeshTextureRefs { base: None, normal: Some(source.clone()) })).id();
        let legacy = world.spawn(mesh).id();
        let mut bindings = Bindings::default();
        bindings.layers.insert(source, [13, 7]);
        bindings.apply(&mut world);
        let layers = |world: &World, entity| {
            let mesh = world.get::<MeshRenderer>(entity).unwrap();
            [mesh.albedo_tex, mesh.normal_tex]
        };
        assert_eq!(layers(&world, both), [13, 7]);
        assert_eq!(layers(&world, normal), [me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, 7]);
        assert_eq!(layers(&world, legacy), [6, 5]);
        bindings.layers.clear();
        bindings.apply(&mut world);
        assert_eq!(layers(&world, both), [0, 0]);
        assert_eq!(layers(&world, normal), [me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, 0]);
        assert_eq!(layers(&world, legacy), [6, 5]);
    }
}
