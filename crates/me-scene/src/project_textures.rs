//! Resolve authored project maps once per asset refresh. Only GPU layers depend on the renderer.
use crate::{MaterialMap, MaterialMaps, SceneAsset, TextureReference};
use me_asset::{AssetMeta, CookKey, ImporterKind, mesh_texture::{material_settings, prepare_material_pixels, read_selected}};
use me_base::AssetGuid;
use me_ecs::{QueryState, World, bevy_ecs::{archetype::ArchetypeGeneration, entity_disabling::{DefaultQueryFilters, Disabled}, world::WorldId}};
use me_render::{MeshRenderer, SceneRenderer};
use std::{collections::HashMap, fs, io::Read, path::{Path, PathBuf}, sync::Weak, time::SystemTime};

#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
mod cold;

type GuidIndex = HashMap<AssetGuid, Option<PathBuf>>;
type MaterialQuery = QueryState<(&'static MaterialMaps, &'static mut MeshRenderer)>;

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
        Ok(layer)
    }

    pub fn load(&mut self, project: &Path, reference: TextureReference, map: MaterialMap, renderer: Option<&mut SceneRenderer>) -> Result<(u32, TextureReference), String> {
        self.attach(project, renderer.as_deref());
        let layer = self.load_source_with(&reference, map, |source| upload(renderer, project, source, map))?;
        self.bindings[map as usize].insert(reference.clone(), layer);
        Ok((layer, self.resolved(&reference).clone()))
    }

    /// Only entities with project bindings participate. A failed channel stays unbound until refresh.
    pub fn sync(&mut self, world: &mut World, project: &Path, renderer: &mut SceneRenderer) -> (bool, Vec<String>) {
        self.sync_with::<false>(world, project, renderer, |_, _| true, true)
    }

    pub fn sync_selected(&mut self, world: &mut World, project: &Path, renderer: &mut SceneRenderer, select: impl Fn(MaterialMap, &TextureReference) -> bool) -> (bool, Vec<String>) {
        self.sync_with::<false>(world, project, renderer, select, false)
    }

    /// The selector must return the same result for an equal map and reference throughout one scan.
    /// Use `sync_selected` when every selector call must be observed.
    pub fn sync_selected_stable(&mut self, world: &mut World, project: &Path, renderer: &mut SceneRenderer, select: impl Fn(MaterialMap, &TextureReference) -> bool) -> (bool, Vec<String>) {
        self.sync_with::<true>(world, project, renderer, select, false)
    }

    fn bind_source(&mut self, reference: &TextureReference, map: MaterialMap, warnings: &mut Vec<String>, write: impl FnOnce(&Source) -> Result<u32, String>) -> u32 {
        let layer = self.load_source_with(reference, map, write).unwrap_or_else(|error| {
            if !warnings.contains(&error) { warnings.push(error); }
            0
        });
        self.bindings[map.slot()].insert(reference.clone(), layer);
        layer
    }

    fn sync_with<const STABLE_SELECTION: bool>(&mut self, world: &mut World, project: &Path, renderer: &mut SceneRenderer, select: impl Fn(MaterialMap, &TextureReference) -> bool, _prepare: bool) -> (bool, Vec<String>) {
        if world.component_id::<MaterialMaps>().is_none() { return (false, Vec::new()); }
        self.attach(project, Some(renderer));
        let mut changed = false;
        let mut warnings = Vec::new();
        #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
        if _prepare && self.sources.is_empty() && self.layers.iter().all(HashMap::is_empty) && self.bindings.iter().all(HashMap::is_empty) {
            cold::prepare(self, world, project, renderer, &mut warnings);
        }
        // Keep fresh-query order when new archetypes can change cold layer assignment.
        let query_key = (world.id(), world.archetypes().generation());
        let cacheable = world.get_resource::<DefaultQueryFilters>()
            .is_some_and(|filters| filters.disabling_ids().eq(world.component_id::<Disabled>()));
        let mut query = self.material_query.take().filter(|(key, _)| cacheable && *key == query_key)
            .map_or_else(|| world.query(), |(_, query)| query);
        // Bindings stay valid until the next scan. Check the full reference because a layer can be shared.
        let mut checked_layers = [[None::<&TextureReference>; 64]; MaterialMap::ALL.len()];
        for (maps, mut mesh) in query.iter_mut(world) {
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
                    self.bind_source(reference, map, &mut warnings, |source| upload(Some(renderer), project, source, map))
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
        (changed, warnings)
    }
}
