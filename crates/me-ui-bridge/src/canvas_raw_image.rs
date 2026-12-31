//! Shared desktop Canvas residency and diagnostics for static RawImage textures.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "canvas_pixel_snap_tests.rs"]
mod pixel_snap_tests;

use bevy_ecs::prelude::*;
use me_asset::{CookCache, SpriteFilterMode, color_texture::{ColorTextureIndex, PACKAGE_INDEX, PackagedColorTexture, normalized_reference}};
use me_gpu::QuadFilter;
use me_render::SceneRenderer;
use me_scene::{RawImageTexture, SceneName, UiImage, UiRawImage};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, time::SystemTime};

#[derive(Resource, Default)]
pub struct CanvasRawImageAssets {
    project: PathBuf,
    slots: HashMap<PathBuf, Resident>,
    textures: HashMap<Entity, (u16, QuadFilter)>,
    issues: HashSet<(Entity, String)>,
}

struct Resident {
    stamp: (SystemTime, u64),
    slot: u16,
}

impl CanvasRawImageAssets {
    pub fn texture(world: &World, entity: Entity) -> Option<u16> {
        Self::binding(world, entity).map(|(texture, _)| texture)
    }

    pub(crate) fn binding(world: &World, entity: Entity) -> Option<(u16, QuadFilter)> {
        world.get_resource::<Self>()?.textures.get(&entity).copied()
    }

    pub fn sync(world: &mut World, renderer: &mut SceneRenderer, project: &Path) {
        let raw_images: Vec<_> = world.query::<(Entity, &UiRawImage, Option<&UiImage>)>().iter(world)
            .map(|(entity, raw, image)| (entity, raw.clone(), image.is_some())).collect();
        if raw_images.is_empty() && !world.contains_resource::<Self>() { return; }
        let mut assets = world.remove_resource::<Self>().unwrap_or_default();
        if assets.project != project {
            assets = Self { project: project.to_owned(), ..Self::default() };
        }
        assets.textures.clear();
        let mut issues = HashSet::new();
        let has_bindings = raw_images.iter().any(|(_, raw, conflict)| !conflict && !raw.texture.is_empty());
        let package = project.join(PACKAGE_INDEX);
        let packaged = package.is_file() || project.join("build-manifest.ron").is_file();
        let index = (has_bindings && !packaged).then(|| ColorTextureIndex::scan(project));
        let cache = (has_bindings && !packaged).then(|| CookCache::new(project.join("Library/RawImageCache"), u64::MAX));
        let manifest = (has_bindings && packaged).then(|| {
            std::fs::read_to_string(package).map_err(|error| error.to_string())
                .and_then(|text| ron::from_str::<Vec<PackagedColorTexture>>(&text).map_err(|error| error.to_string()))
        });
        for (entity, raw, conflict) in raw_images {
            if !UiRawImage::valid_uv(raw.uv_rect) { issues.insert((entity, "invalid UV Rect, preview uses full texture".into())); }
            if !UiRawImage::valid_tint(raw.tint) { issues.insert((entity, "invalid Tint, preview uses white".into())); }
            if conflict {
                issues.insert((entity, "UiImage and UiRawImage coexist, preview uses UiImage".into()));
            } else if !raw.texture.is_empty() {
                let resolved = if let Some(manifest) = &manifest {
                    manifest.as_ref().map_err(Clone::clone).and_then(|rows| assets.resolve_packaged(renderer, project, rows, &raw.texture))
                } else {
                    let index = index.as_ref().expect("source bindings have an index").as_ref().map_err(Clone::clone);
                    index.and_then(|index| {
                        let source = index.resolve(raw.texture.guid, &raw.texture.path)?;
                        let cache = cache.as_ref().expect("source bindings have a cache").as_ref().map_err(|error| error.to_string())?;
                        let slot = assets.resolve(renderer, &source.path, || source.cook(cache).map(|(_, texture)| texture))?;
                        Ok((slot, filter(source.meta.texture.raw_image_filter)))
                    })
                };
                match resolved {
                    Ok(binding) => { assets.textures.insert(entity, binding); }
                    Err(error) => { issues.insert((entity, format!("Raw Image {:?}: {error}", raw.texture))); }
                }
            }
        }
        for (entity, issue) in issues.difference(&assets.issues) {
            let name = world.get::<SceneName>(*entity).map(|name| name.0.as_str()).unwrap_or_default();
            tracing::warn!(project = %project.display(), ?entity, %name, %issue, "Canvas Raw Image");
        }
        assets.issues = issues;
        world.insert_resource(assets);
    }

    fn resolve_packaged(&mut self, renderer: &mut SceneRenderer, project: &Path, rows: &[PackagedColorTexture], texture: &RawImageTexture) -> Result<(u16, QuadFilter), String> {
        let hint = (!texture.path.is_empty()).then(|| normalized_reference(me_project::asset_mount(project) == project, &texture.path)).transpose()?;
        let row = rows.iter().find(|row| match texture.guid {
            Some(guid) => row.guid == guid,
            None => Some(row.relative.as_str()) == hint.as_deref(),
        }).ok_or("Missing Texture: no cooked Raw Image payload")?;
        let path = me_project::contained_file(project, Path::new(&row.payload), "RawImagePayloadMissing").map_err(|error| error.to_string())?;
        let slot = self.resolve(renderer, &path, || me_asset::load_cooked_texture(&path).map_err(|error| error.to_string()))?;
        Ok((slot, filter(row.raw_image_filter)))
    }

    fn resolve(&mut self, renderer: &mut SceneRenderer, path: &Path, load: impl FnOnce() -> Result<me_asset::CookedTexture, String>) -> Result<u16, String> {
        let metadata = path.metadata().map_err(|error| error.to_string())?;
        let stamp = (metadata.modified().map_err(|error| error.to_string())?, metadata.len());
        let previous = self.slots.get(path);
        if let Some(resident) = previous.filter(|resident| resident.stamp == stamp) { return Ok(resident.slot); }
        let page = renderer.upload_sprite_page(previous.map(|resident| resident.slot), &load()?)?;
        self.slots.insert(path.to_owned(), Resident { stamp, slot: page.texture });
        Ok(page.texture)
    }
}

fn filter(mode: SpriteFilterMode) -> QuadFilter {
    match mode { SpriteFilterMode::Nearest => QuadFilter::Nearest, SpriteFilterMode::Linear => QuadFilter::Linear }
}
