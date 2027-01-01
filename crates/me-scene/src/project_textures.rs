//! Resolve authored project maps once per asset refresh. Only GPU layers depend on the renderer.
use crate::{MaterialMap, MaterialMaps, SceneAsset, TextureReference};
use me_asset::{AssetMeta, CookKey, ImporterKind, mesh_texture::{material_settings, prepare_material_pixels, read_selected}};
use me_base::AssetGuid;
use me_ecs::{
    Entity, QueryState, World,
    bevy_ecs::{
        archetype::ArchetypeGeneration,
        change_detection::{DetectChanges, MAX_CHANGE_AGE, Tick},
        component::ComponentId,
        entity_disabling::{DefaultQueryFilters, Disabled},
        world::{Ref, WorldId},
    },
};
use me_render::{MeshRenderer, SceneRenderer};
use std::{collections::HashMap, fs, io::Read, path::{Path, PathBuf}, sync::Weak, time::SystemTime};

#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
mod cold;

/// Matches `me-render` `textures/layout.rs` max texture array layer cap (320).
const MAX_TRACKED_LAYERS: usize = 320;

type GuidIndex = HashMap<AssetGuid, Option<PathBuf>>;
type MaterialQuery = QueryState<(Entity, &'static MaterialMaps, &'static mut MeshRenderer)>;
type MaterialProbeQuery = QueryState<(Entity, Ref<'static, MaterialMaps>, Ref<'static, MeshRenderer>)>;

fn fold_entity_fingerprint(fp: &mut (u64, u64), entity: Entity) {
    let bits = entity.to_bits();
    fp.0 ^= bits;
    fp.1 = fp.1.wrapping_add(bits.wrapping_mul(0x9e37_79b9_7f4a_7c15));
}

#[derive(Default)]
struct SyncCache {
    world: Option<WorldId>,
    arch_gen: Option<ArchetypeGeneration>,
    components: Option<(ComponentId, Option<ComponentId>)>,
    change_tick: u32,
    entity_count: usize,
    entity_fingerprint: (u64, u64),
    had_warnings: bool,
    dirty: bool,
}

#[derive(PartialEq, Eq, Clone, Copy, Hash)]
struct Stamp { guid: Option<AssetGuid>, bytes: u64, modified: Option<SystemTime>, sidecar: Option<CookKey> }

struct Source {
    file: PathBuf,
    reference: TextureReference,
    stamp: Stamp,
}

#[derive(Default)]
pub struct ProjectTextures {
    project: PathBuf,
    lifetime: Weak<()>,
    by_guid: Option<GuidIndex>,
    sources: HashMap<TextureReference, Result<Source, String>>,
    layers: [HashMap<PathBuf, (Stamp, u32)>; 4],
    bindings: [HashMap<TextureReference, u32>; 4],
    material_query: Option<((WorldId, ArchetypeGeneration), MaterialQuery)>,
    probe_query: Option<((WorldId, ArchetypeGeneration), MaterialProbeQuery)>,
    sync_cache: SyncCache,
    #[cfg(test)]
    scan_runs: usize,
}

pub fn texture_extension(ext: &str) -> bool { matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "tga") }

fn image_file(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| texture_extension(&ext.to_ascii_lowercase()))
}

fn guid(file: &Path) -> Option<AssetGuid> {
    let meta = AssetMeta::sidecar_path(file);
    if meta.canonicalize().ok()? != meta { return None; }
    let guid = AssetMeta::read(file, "", ImporterKind::TextureColor).ok()?.guid;
    (!guid.is_zero()).then_some(guid)
}

fn sidecar_bytes(file: &Path) -> Option<Vec<u8>> {
    const MAX_BYTES: u64 = 2 << 20;
    let sidecar = AssetMeta::sidecar_path(file);
    if sidecar.canonicalize().ok()? != sidecar { return None; }
    let file = fs::File::open(sidecar).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_BYTES).then_some(bytes)
}

// A lost hint may follow exactly one project texture with the recorded sidecar identity.
fn index(root: &Path) -> GuidIndex {
    let mut result = GuidIndex::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(dir) else { continue; };
        for entry in entries.flatten().filter(me_project::asset_entry_visible) {
            let path = entry.path();
            if path.is_dir() { dirs.push(path); }
            else if image_file(&path) && let Some(id) = guid(&path) {
                result.entry(id).and_modify(|value| *value = None).or_insert(Some(path));
            }
        }
    }
    result
}

fn locate(project: &Path, reference: &TextureReference, by_guid: &mut Option<GuidIndex>) -> Option<Source> {
    let relative = me_project::relative_path(Path::new(&reference.path)).ok()?;
    if !image_file(&relative) { return None; }
    let root = project.canonicalize().ok()?;
    let mount = me_project::asset_mount(&root).canonicalize().ok()?;
    if !mount.starts_with(&root) { return None; }
    let hint = me_project::contained_file(&root, &relative, "MissingTexture").ok()
        .filter(|path| path.starts_with(&mount) && image_file(path));
    let expected = reference.guid.filter(|id| !id.is_zero());
    let (file, id) = match hint.map(|path| { let id = guid(&path); (path, id) }) {
        Some((path, id)) if expected.is_none() || expected == id => (path, id),
        _ => {
            let id = expected?;
            let path = by_guid.get_or_insert_with(|| index(&mount)).get(&id)?.as_ref()?;
            let file = me_project::contained_file(&mount, path.strip_prefix(&mount).ok()?, "MissingTexture").ok()?;
            if !image_file(&file) || guid(&file) != expected { return None; }
            (file, expected)
        }
    };
    let path = file.strip_prefix(&root).ok()?.to_str()?.replace('\\', "/");
    let meta = file.metadata().ok()?;
    let sidecar = sidecar_bytes(&file).map(|bytes| CookKey::compute(&bytes, &[], b"project-material-sidecar-v1"));
    let stamp = Stamp { guid: id, bytes: meta.len(), modified: meta.modified().ok(), sidecar };
    Some(Source { file, reference: TextureReference { path, guid: id }, stamp })
}

fn locate_source(project: &Path, reference: &TextureReference, by_guid: &mut Option<GuidIndex>) -> Result<Source, String> {
    locate(project, reference, by_guid).ok_or_else(|| format!("Missing or ambiguous texture '{}'", reference.path))
}

fn upload(renderer: Option<&mut SceneRenderer>, project: &Path, source: &Source, map: MaterialMap) -> Result<u32, String> {
    let renderer = renderer.ok_or("Texture upload requires a renderer")?;
    let path = &source.file;
    if matches!(map, MaterialMap::Base | MaterialMap::Normal) && !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("tga")) {
        let encoded = read_selected(project, source.reference.guid, &source.reference.path)?;
        return crate::mesh_textures::runtime::upload_slot(renderer, &encoded, map);
    }
    let rgba = image::open(path).map_err(|err| format!("{}: {err}", path.display()))?.into_rgba8();
    let settings = material_settings(&source.reference.path, sidecar_bytes(path).as_deref())?;
    let rgba = prepare_material_pixels(rgba, settings, matches!(map, MaterialMap::Base | MaterialMap::Emission));
    let (w, h) = rgba.dimensions();
    let write = match map {
        MaterialMap::Base => SceneRenderer::upload_albedo_rgba, MaterialMap::Normal => SceneRenderer::upload_normal_rgba,
        MaterialMap::Orm => SceneRenderer::upload_orm_rgba, MaterialMap::Emission => SceneRenderer::upload_emissive_rgba,
    };
    Ok(write(renderer, w, h, rgba.as_raw()))
}

impl ProjectTextures {
    pub fn invalidate(&mut self) {
        self.sources.clear();
        self.by_guid = None;
        for bindings in &mut self.bindings { bindings.clear(); }
        self.sync_cache.dirty = true;
    }

    pub fn attach(&mut self, project: &Path, renderer: Option<&SceneRenderer>) {
        if self.project != project { *self = Self { project: project.to_owned(), ..Default::default() }; }
        let lifetime = renderer.map(SceneRenderer::material_layer_lifetime).unwrap_or_default();
        if !self.lifetime.ptr_eq(&lifetime) {
            self.lifetime = lifetime;
            for layers in &mut self.layers { layers.clear(); }
            self.invalidate();
        }
    }

    /// Refresh hints in the saved document. Inherited Prefab fields stay identical to their source.
    pub fn refresh_document_maps(project: &Path, scene: &mut SceneAsset) {
        let mut sources = HashMap::new();
        let mut by_guid = None;
        for record in scene.entities.iter_mut().filter(|record| record.prefab_link.is_none() && record.mesh.is_some()) {
            let Some(maps) = &mut record.mesh_textures else { continue; };
            for map in MaterialMap::ALL {
                let Some(reference) = maps.get_map(map) else { continue; };
                let source = sources.entry(reference.clone()).or_insert_with(|| locate(project, reference, &mut by_guid));
                if let Some(source) = source && source.reference != *reference { maps.set_map(map, Some(source.reference.clone())); }
            }
        }
    }

    pub fn resolved<'a>(&'a self, reference: &'a TextureReference) -> &'a TextureReference {
        self.sources.get(reference).and_then(|source| source.as_ref().ok()).map_or(reference, |source| &source.reference)
    }

    pub fn bound_layer(&self, project: &Path, renderer: &SceneRenderer, reference: &TextureReference, map: MaterialMap) -> Option<(&TextureReference, u32)> {
        if self.project != project || !self.lifetime.ptr_eq(&renderer.material_layer_lifetime()) { return None; }
        let layer = self.bindings[map.slot()].get(reference).copied().filter(|&layer| layer != 0)?;
        let source = self.sources.get(reference)?.as_ref().ok()?;
        Some((&source.reference, layer))
    }

    pub fn load_with(&mut self, reference: &TextureReference, map: MaterialMap, write: impl FnOnce(&Path, MaterialMap) -> Result<u32, String>) -> Result<u32, String> {
        self.load_source_with(reference, map, |source| write(&source.file, map))
    }

    fn load_source_with(&mut self, reference: &TextureReference, map: MaterialMap, write: impl FnOnce(&Source) -> Result<u32, String>) -> Result<u32, String> {
        let source = match self.sources.get(reference) {
            Some(source) => source,
            None => self.sources.entry(reference.clone()).or_insert_with(|| locate_source(&self.project, reference, &mut self.by_guid)),
        }.as_ref().map_err(Clone::clone)?;
        let layers = &mut self.layers[map as usize];
        if let Some(&(stamp, layer)) = layers.get(&source.file) && stamp == source.stamp { return Ok(layer); }
        let layer = write(source)?;
        if layer == 0 { return Err(format!("No {map:?} texture layer available for '{}'", source.reference.path)); }
        layers.insert(source.file.clone(), (source.stamp, layer));
        self.sync_cache.dirty = true;
        Ok(layer)
    }

    pub fn load(&mut self, project: &Path, reference: TextureReference, map: MaterialMap, renderer: Option<&mut SceneRenderer>) -> Result<(u32, TextureReference), String> {
        self.attach(project, renderer.as_deref());
        let layer = self.load_source_with(&reference, map, |source| upload(renderer, project, source, map))?;
        self.bindings[map as usize].insert(reference.clone(), layer);
        self.sync_cache.dirty = true;
        Ok((layer, self.resolved(&reference).clone()))
    }

    /// Only entities with project bindings participate. A failed channel stays unbound until refresh.
    pub fn sync(&mut self, world: &mut World, project: &Path, renderer: &mut SceneRenderer) -> (bool, Vec<String>) {
        self.sync_with::<false>(world, project, renderer, |_, _| true, true, true)
    }

    pub fn sync_selected(&mut self, world: &mut World, project: &Path, renderer: &mut SceneRenderer, select: impl Fn(MaterialMap, &TextureReference) -> bool) -> (bool, Vec<String>) {
        self.sync_with::<false>(world, project, renderer, select, false, false)
    }

    /// The selector must return the same result for an equal map and reference throughout one scan.
    /// Use `sync_selected` when every selector call must be observed.
    pub fn sync_selected_stable(&mut self, world: &mut World, project: &Path, renderer: &mut SceneRenderer, select: impl Fn(MaterialMap, &TextureReference) -> bool) -> (bool, Vec<String>) {
        self.sync_with::<true>(world, project, renderer, select, false, false)
    }

    fn bind_source(&mut self, reference: &TextureReference, map: MaterialMap, warnings: &mut Vec<String>, write: impl FnOnce(&Source) -> Result<u32, String>) -> u32 {
        let layer = self.load_source_with(reference, map, write).unwrap_or_else(|error| {
            if !warnings.contains(&error) { warnings.push(error); }
            0
        });
        self.bindings[map.slot()].insert(reference.clone(), layer);
        layer
    }

    fn cacheable_filters(world: &World) -> bool {
        world.get_resource::<DefaultQueryFilters>()
            .is_some_and(|filters| filters.disabling_ids().eq(world.component_id::<Disabled>()))
    }

    fn can_skip_sync(&mut self, world: &mut World) -> bool {
        if self.sync_cache.dirty || self.sync_cache.had_warnings { return false; }
        let Some(maps_id) = world.component_id::<MaterialMaps>() else { return true; };
        let mesh_id = world.component_id::<MeshRenderer>();
        let query_key = (world.id(), world.archetypes().generation());
        if self.sync_cache.world != Some(query_key.0)
            || self.sync_cache.arch_gen != Some(query_key.1)
            || self.sync_cache.components != Some((maps_id, mesh_id))
        {
            return false;
        }
        if mesh_id.is_none() { return self.sync_cache.entity_count == 0; }
        if !Self::cacheable_filters(world) { return false; }
        let this_tick = world.read_change_tick();
        if this_tick.get().wrapping_sub(self.sync_cache.change_tick) >= MAX_CHANGE_AGE { return false; }
        let last_tick = Tick::new(self.sync_cache.change_tick);
        let mut query = self.probe_query.take().filter(|(key, _)| *key == query_key)
            .map_or_else(|| world.query(), |(_, query)| query);
        let mut count = 0usize;
        let mut fp = (0u64, 0u64);
        let mut unchanged = true;
        for (entity, maps, mesh) in query.iter(world) {
            count += 1;
            fold_entity_fingerprint(&mut fp, entity);
            if maps.last_changed().is_newer_than(last_tick, this_tick)
                || mesh.last_changed().is_newer_than(last_tick, this_tick)
            {
                unchanged = false;
                break;
            }
        }
        self.probe_query = Some((query_key, query));
        unchanged && count == self.sync_cache.entity_count && fp == self.sync_cache.entity_fingerprint
    }

    fn sync_with<const STABLE_SELECTION: bool>(
        &mut self,
        world: &mut World,
        project: &Path,
        renderer: &mut SceneRenderer,
        select: impl Fn(MaterialMap, &TextureReference) -> bool,
        _prepare: bool,
        allow_fast_path: bool,
    ) -> (bool, Vec<String>) {
        if world.component_id::<MaterialMaps>().is_none() { return (false, Vec::new()); }
        self.attach(project, Some(renderer));
        if allow_fast_path && self.can_skip_sync(world) { return (false, Vec::new()); }
        let mut cold_warnings = Vec::new();
        #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
        if _prepare && self.sources.is_empty() && self.layers.iter().all(HashMap::is_empty) && self.bindings.iter().all(HashMap::is_empty) {
            cold::prepare(self, world, project, renderer, &mut cold_warnings);
        }
        let (changed, mut warnings) = self.sync_entities_with::<STABLE_SELECTION>(
            world,
            allow_fast_path,
            select,
            |source, map| upload(Some(renderer), project, source, map),
        );
        if !cold_warnings.is_empty() {
            for error in warnings {
                if !cold_warnings.contains(&error) { cold_warnings.push(error); }
            }
            warnings = cold_warnings;
            self.sync_cache.had_warnings = true;
        }
        (changed, warnings)
    }

    fn sync_entities_with<const STABLE_SELECTION: bool>(
        &mut self,
        world: &mut World,
        allow_fast_path: bool,
        select: impl Fn(MaterialMap, &TextureReference) -> bool,
        mut write_layer: impl FnMut(&Source, MaterialMap) -> Result<u32, String>,
    ) -> (bool, Vec<String>) {
        let Some(maps_id) = world.component_id::<MaterialMaps>() else { return (false, Vec::new()); };
        if allow_fast_path && self.can_skip_sync(world) { return (false, Vec::new()); }
        #[cfg(test)]
        { self.scan_runs += 1; }
        let mut changed = false;
        let mut warnings = Vec::new();
        let mesh_id = world.component_id::<MeshRenderer>();
        // Keep fresh-query order when new archetypes can change cold layer assignment.
        let query_key = (world.id(), world.archetypes().generation());
        let cacheable = Self::cacheable_filters(world);
        let mut query = self.material_query.take().filter(|(key, _)| cacheable && *key == query_key)
            .map_or_else(|| world.query(), |(_, query)| query);
        // Bindings stay valid until the next scan. Check the full reference because a layer can be shared.
        let mut checked_layers = vec![[None::<&TextureReference>; MAX_TRACKED_LAYERS]; MaterialMap::ALL.len()];
        let mut entity_count = 0usize;
        let mut entity_fingerprint = (0u64, 0u64);
        for (entity, maps, mut mesh) in query.iter_mut(world) {
            entity_count += 1;
            fold_entity_fingerprint(&mut entity_fingerprint, entity);
            for map in MaterialMap::ALL {
                let Some(reference) = maps.get_map(map) else { continue; };
                if !STABLE_SELECTION && !select(map, reference) { continue; }
                let current = map.layer(&mesh);
                let checked = checked_layers[map.slot()].get_mut(current as usize);
                if checked.as_ref().is_some_and(|checked| **checked == Some(reference)) { continue; }
                if STABLE_SELECTION && !select(map, reference) {
                    if let Some(checked) = checked { *checked = Some(reference); }
                    continue;
                }
                let layer = if let Some(&layer) = self.bindings[map.slot()].get(reference) { layer } else {
                    self.bind_source(reference, map, &mut warnings, |source| write_layer(source, map))
                };
                if current != layer {
                    map.set(&mut mesh, layer);
                    changed = true;
                } else if let Some(checked) = checked {
                    *checked = Some(reference);
                }
            }
        }
        if cacheable { self.material_query = Some((query_key, query)); }
        if allow_fast_path && cacheable {
            let prev_tick = if mesh_id.is_some() {
                world.increment_change_tick().get()
            } else {
                world.read_change_tick().get()
            };
            self.sync_cache = SyncCache {
                world: Some(query_key.0),
                arch_gen: Some(query_key.1),
                components: Some((maps_id, mesh_id)),
                change_tick: prev_tick,
                entity_count,
                entity_fingerprint,
                had_warnings: !warnings.is_empty(),
                dirty: false,
            };
        } else {
            self.sync_cache.dirty = true;
        }
        (changed, warnings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn make_ref(name: &str) -> TextureReference {
        TextureReference { path: format!("assets/textures/{name}.png"), guid: None }
    }

    #[test]
    fn sync_entities_tracks_160_layers_and_skips_unchanged_steady_state() {
        const LAYER_COUNT: usize = 160;
        let mut textures = ProjectTextures::default();
        let mut world = World::new();
        let mut entities = Vec::with_capacity(LAYER_COUNT * 2);

        // Pre-populate 160 distinct textures mapped to layers 1..=160 (> old 64-layer cap).
        for i in 1..=LAYER_COUNT {
            let reference = make_ref(&format!("tex_{i:03}"));
            let mut maps = MaterialMaps::default();
            maps.set_map(MaterialMap::Base, Some(reference.clone()));
            textures.bindings[MaterialMap::Base.slot()].insert(reference, i as u32);
            entities.push(world.spawn((maps, MeshRenderer::default())).id());
        }
        let mut calls = 0usize;
        let cold_start = Instant::now();
        let (changed, warnings) = textures.sync_entities_with::<false>(&mut world, true, |_, _| true, |_, _| {
            calls += 1;
            Err("unexpected upload".into())
        });
        let cold_us = cold_start.elapsed().as_micros();
        assert!(changed);
        assert!(warnings.is_empty());
        assert_eq!(calls, 0);
        assert_eq!(textures.scan_runs, 1);
        assert_eq!(world.get::<MeshRenderer>(entities[159]).unwrap().albedo_tex, 160);

        // Steady-state unfiltered sync skips entity scan entirely (O(1) fast path).
        let steady_start = Instant::now();
        for _ in 0..100 {
            let (changed, warnings) = textures.sync_entities_with::<false>(&mut world, true, |_, _| true, |_, _| {
                calls += 1;
                Err("unexpected upload".into())
            });
            assert!(!changed);
            assert!(warnings.is_empty());
        }
        let steady_us = steady_start.elapsed().as_micros();
        assert_eq!(textures.scan_runs, 1);
        assert_eq!(calls, 0);
        println!("ProjectTextures 160 entities: cold={cold_us}us, 100x steady={steady_us}us ({:.2}us/frame)", steady_us as f64 / 100.0);

        // Mutating one entity invalidates the fast path immediately (even without incrementing change tick).
        let extra = make_ref("tex_099");
        world.get_mut::<MaterialMaps>(entities[0]).unwrap().set_map(MaterialMap::Base, Some(extra));
        let (changed, _) = textures.sync_entities_with::<false>(&mut world, true, |_, _| true, |_, _| Err("unexpected".into()));
        assert!(changed);
        assert_eq!(textures.scan_runs, 2);
        assert_eq!(world.get::<MeshRenderer>(entities[0]).unwrap().albedo_tex, 99);

        // Filtered sync bypasses fast path and marks cache dirty for the next unfiltered sync.
        let (changed, _) = textures.sync_entities_with::<false>(&mut world, false, |_, _| true, |_, _| Err("unexpected".into()));
        assert!(!changed);
        assert_eq!(textures.scan_runs, 3);
        let (changed, _) = textures.sync_entities_with::<false>(&mut world, true, |_, _| true, |_, _| Err("unexpected".into()));
        assert!(!changed);
        assert_eq!(textures.scan_runs, 4);

        // Verify layers 64..=160 hit checked_layers cache directly when bindings are absent:
        // two entities sharing layer 160 only invoke write_layer once (for the first miss).
        let shared = make_ref("shared_layer_160");
        textures.sources.insert(shared.clone(), Ok(Source {
            file: PathBuf::from("assets/textures/shared_layer_160.png"),
            reference: shared.clone(),
            stamp: Stamp { guid: None, bytes: 1, modified: None, sidecar: None },
        }));
        textures.bindings[MaterialMap::Base.slot()].clear();
        let mut pair_maps = MaterialMaps::default();
        pair_maps.set_map(MaterialMap::Base, Some(shared));
        let pair_mesh = MeshRenderer { albedo_tex: 160, ..Default::default() };
        let e1 = world.spawn((pair_maps.clone(), pair_mesh)).id();
        let e2 = world.spawn((pair_maps, pair_mesh)).id();
        // Force a fresh scan where only e1/e2 trigger a lookup on layer 160.
        let seen = std::cell::Cell::new(0usize);
        let (changed, _) = textures.sync_entities_with::<true>(
            &mut world,
            false,
            |map, reference| {
                if map == MaterialMap::Base && reference.path.ends_with("shared_layer_160.png") {
                    seen.set(seen.get() + 1);
                    return false;
                }
                false
            },
            |_, _| Err("unused".into()),
        );
        assert!(!changed);
        assert_eq!(seen.get(), 1, "layer 160 must hit checked_layers cache for second entity ({e1:?}, {e2:?})");
    }

    #[test]
    fn sync_entities_does_not_skip_when_previous_scan_had_warnings() {
        let mut textures = ProjectTextures::default();
        let mut world = World::new();
        let missing = make_ref("missing");
        textures.sources.insert(missing.clone(), Err("missing texture".into()));
        let mut maps = MaterialMaps::default();
        maps.set_map(MaterialMap::Base, Some(missing));
        world.spawn((maps, MeshRenderer::default()));

        let (_, w1) = textures.sync_entities_with::<false>(&mut world, true, |_, _| true, |_, _| unreachable!());
        assert_eq!(w1, vec!["missing texture".to_string()]);
        assert_eq!(textures.scan_runs, 1);

        let (_, w2) = textures.sync_entities_with::<false>(&mut world, true, |_, _| true, |_, _| unreachable!());
        assert_eq!(textures.scan_runs, 2);
        assert!(w2.is_empty());

        // Once warnings cleared, subsequent steady-state frame hits the fast path.
        let (_, w3) = textures.sync_entities_with::<false>(&mut world, true, |_, _| true, |_, _| unreachable!());
        assert_eq!(textures.scan_runs, 2);
        assert!(w3.is_empty());
    }

    #[test]
    fn sync_entities_invalidates_when_disabled_swap_preserves_entity_count() {
        let mut textures = ProjectTextures::default();
        let mut world = World::new();
        let ref_a = make_ref("tex_a");
        let ref_b = make_ref("tex_b");
        textures.bindings[MaterialMap::Base.slot()].insert(ref_a.clone(), 11);
        textures.bindings[MaterialMap::Base.slot()].insert(ref_b.clone(), 22);
        let mut maps_a = MaterialMaps::default();
        maps_a.set_map(MaterialMap::Base, Some(ref_a));
        let mut maps_b = MaterialMaps::default();
        maps_b.set_map(MaterialMap::Base, Some(ref_b));

        let a = world.spawn((maps_a, MeshRenderer::default())).id();
        let b = world.spawn((maps_b, MeshRenderer::default(), Disabled)).id();
        let (changed, _) = textures.sync_entities_with::<false>(&mut world, true, |_, _| true, |_, _| unreachable!());
        assert!(changed);
        assert_eq!(textures.scan_runs, 1);
        assert_eq!(world.get::<MeshRenderer>(a).unwrap().albedo_tex, 11);
        assert_eq!(world.get::<MeshRenderer>(b).unwrap().albedo_tex, 0);

        // Swap Disabled so active entity count and archetype generation both stay identical.
        world.entity_mut(a).insert(Disabled);
        world.entity_mut(b).remove::<Disabled>();
        // Advance cached change_tick to prove the entity fingerprint alone catches the swap.
        textures.sync_cache.change_tick = world.read_change_tick().get();
        let (changed, _) = textures.sync_entities_with::<false>(&mut world, true, |_, _| true, |_, _| unreachable!());
        assert!(changed);
        assert_eq!(textures.scan_runs, 2);
        assert_eq!(world.get::<MeshRenderer>(b).unwrap().albedo_tex, 22);
    }
}
