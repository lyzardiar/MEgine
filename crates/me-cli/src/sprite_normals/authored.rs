//! Authored Sprite dependencies shared by all runtime packages.

mod inline_sprites;
mod motions;
mod particles;
mod script_sprites;
mod shared_sprite_parts;
mod sprite_masks;

use crate::build_cmd::BuildError;
use me_asset::{AnimationAssetIndex, ImporterKind, SpriteAssetIndex, SpriteKey};
use me_base::AssetGuid;
use me_ecs::World;
use me_render::sprite_assets::SpriteReference;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D, reachable_clips};
use me_scene::{EntityRecord, PrefabSourceRef, PrefabSourceRegistry, SceneAsset};
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

#[derive(Clone, Copy)]
pub(crate) enum Collection { Legacy, Windows, Web }

#[derive(Default)]
pub(crate) struct AuthoredSprites {
    pub(super) keys: BTreeSet<SpriteKey>,
    pub(crate) shared_sprite_assets: BTreeSet<String>,
    pub(super) motions: BTreeSet<String>,
    pub(crate) animation_sources: BTreeSet<String>,
    pub(crate) required: BTreeSet<AssetGuid>,
    pub(crate) tiles: BTreeMap<(AssetGuid, String), String>,
}

impl AuthoredSprites {
    pub(crate) fn animation_payload_files(&self) -> Vec<String> {
        self.motions.iter().flat_map(|path| [path.clone(), format!("{path}.meta")]).collect()
    }

    pub(crate) fn collect<'a>(project: &Path, sprites: &SpriteAssetIndex, startup: &Path, scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>, mode: Collection) -> Result<Self, BuildError> {
        let mut authored = Self::default();
        let mut shared_parts = shared_sprite_parts::SharedParts::default();
        let web = matches!(mode, Collection::Web);
        if !web { script_sprites::collect(project, sprites, &mut authored)?; }
        let mut world = World::new();
        let mut drivers = Vec::new();
        for (path, scene) in scenes {
            shared_parts.collect(project, sprites, path, &scene.entities, &mut authored)?;
            let is_startup = path == startup;
            for record in &scene.entities {
                authored.collect_tiles(path, record);
                let context = |component, error| format!("{}: entity {} ({}) {component}: {error}", path.display(), record.stable_id, record.name);
                if let Some(sprite) = &record.sprite {
                    authored.collect_reference(sprites, sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id, web || is_startup)
                        .map_err(|error| context("SpriteRenderer", error))
                        .map_err(|error| if matches!(mode, Collection::Windows) { BuildError::AnimationPreflight(error) } else { error.into() })?;
                }
                if let Some(image) = &record.ui_image {
                    authored.collect_reference(sprites, image.sprite_guid, &image.sprite_path, image.sprite_slice_id, web)
                        .map_err(|error| context("UiImage", error))?;
                }
                authored.collect_sprite_mask(sprites, path, record)?;
                authored.collect_inline_sprites(sprites, path, record)?;
                authored.collect_sprite_swaps(sprites, path, record);
                if let Some(player) = &record.animation_player_2d && player.driver != AnimationDriver2D::Unassigned {
                    world.spawn(player.resolve(|_| None));
                    drivers.push(player.driver.clone());
                }
                authored.collect_particle(project, sprites, path, record)?;
                if let Some(particle) = &record.particle_system_3d {
                    particle.validate().map_err(|error| context("ParticleSystem3D", error.to_string()))?;
                    authored.collect_reference(sprites, particle.sprite_guid, &particle.sprite_path, particle.sprite_slice_id, true)
                        .map_err(|error| context("ParticleSystem3D", error))?;
                    if let Some(modules) = &record.particle_modules_3d {
                        modules.validate().map_err(|error| context("ParticleSystem3D", error.to_string()))?;
                        if modules.flipbook.is_active() {
                            for frame in &modules.flipbook.frames {
                                authored.collect_reference(sprites, frame.sprite_guid, &frame.sprite_path, frame.sprite_slice_id, true)
                                    .map_err(|error| context("ParticleSystem3D Flipbook", error))?;
                            }
                        }
                    }
                }
                if let Some(dropdown) = &record.ui_dropdown {
                    for (index, option) in dropdown.options.iter().enumerate() {
                        authored.collect_reference(sprites, option.sprite_guid, &option.sprite_path, option.sprite_slice_id, false)
                            .map_err(|error| context("UiDropdown", format!("option {index} Sprite: {error}")))?;
                    }
                }
            }
        }
        let prefabs = if matches!(mode, Collection::Windows) { BTreeSet::new() } else { crate::package_scenes::prefab_files(&me_project::asset_mount(project))? };
        if !prefabs.is_empty() {
            let mut registry = PrefabSourceRegistry::scan(project).map_err(|error| error.to_string())?;
            for path in prefabs {
                let relative = path.strip_prefix(project).expect("Prefab is inside the project");
                let source = PrefabSourceRef { guid: None, path: relative.to_string_lossy().replace('\\', "/") };
                if let Some(template) = &registry.register(&source).template {
                    shared_parts.collect(project, sprites, relative, &template.entities, &mut authored)?;
                    for record in &template.entities {
                        authored.collect_sprite_mask(sprites, relative, record)?;
                        authored.collect_inline_sprites(sprites, relative, record)?;
                        authored.collect_sprite_swaps(sprites, relative, record);
                        authored.collect_tiles(relative, record);
                    }
                }
            }
        }
        if !drivers.is_empty() {
            match mode {
                Collection::Legacy => authored.collect_motions(project, sprites, &mut world, &drivers)?,
                Collection::Windows => authored.collect_strict_motions(project, sprites, &mut world, &drivers).map_err(BuildError::AnimationPreflight)?,
                Collection::Web => authored.collect_strict_motions(project, sprites, &mut world, &drivers)
                    .map_err(|error| format!("AnimationAssetPreflightFailed: {error}"))?,
            }
        }
        Ok(authored)
    }

    pub(super) fn validate_pixels(&self, sprites: &SpriteAssetIndex) -> Result<(), String> {
        for &guid in &self.required {
            let source = sprites.resolve(Some(guid), "").map_err(|error| error.to_string())?;
            if !self.animation_sources.contains(&source.relative) {
                motions::validate_pixels(&source.path).map_err(|error| format!("{}: {error}", source.relative))?;
            }
        }
        Ok(())
    }

    fn collect_tiles(&mut self, path: &Path, record: &EntityRecord) {
        let Some(map) = &record.tilemap else { return; };
        for chunk in &map.chunks {
            for cell in &chunk.cells {
                let tile = &map.tiles[cell.tile_index as usize];
                self.tiles.entry((tile.tile_guid, tile.tile_path.clone())).or_insert_with(|| {
                    let cell = me_ecs::tilemap::CellCoord::from_chunk_index(chunk.coord, cell.index).expect("validated Tilemap cell");
                    format!("{}: Tilemap entity {} ({}) cell ({},{})", path.display(), record.stable_id, record.name, cell.x, cell.y)
                });
            }
        }
    }

    fn collect_sprite_swaps(&mut self, sprites: &SpriteAssetIndex, scene: &Path, record: &EntityRecord) {
        let button = record.ui_button.iter().flat_map(|button| button.sprites.references());
        let toggle = record.ui_toggle.iter().flat_map(|toggle| toggle.sprites.references().chain(toggle.on_sprites.references()));
        for slot in button.chain(toggle) {
            if SpriteReference::from(slot).is_empty() { continue; }
            let result = sprites.resolve(slot.guid, &slot.path).map_err(|error| error.to_string())
                .and_then(|source| self.add(sprites, source, slot.slice_id));
            if let Err(error) = result {
                tracing::warn!(scene = %scene.display(), entity = record.stable_id, path = %slot.path, slice = slot.slice_id, %error, "Canvas SpriteSwap uses its same-state fallback");
            }
        }
    }

    fn collect_reference(&mut self, index: &SpriteAssetIndex, guid: Option<AssetGuid>, path: &str, slice: u32, required: bool) -> Result<(), String> {
        let reference = SpriteReference { guid, path: path.into(), slice_id: slice };
        if reference.is_empty() { return Ok(()); }
        match index.resolve(guid, path) {
            Ok(source) => self.add(index, source, slice),
            Err(error) if required => Err(error.to_string()),
            Err(_) => Ok(()), // Optional references may use the runtime fallback.
        }
    }

    fn add(&mut self, index: &SpriteAssetIndex, source: &me_asset::SpriteAssetSource, slice_id: u32) -> Result<(), String> {
        let guid = source.meta.guid;
        index.resolve(Some(guid), "").map_err(|error| error.to_string())?;
        let size = source.dimensions().map_err(|error| format!("{}: {error}", source.relative))?;
        source.meta.sprite.region(size, slice_id).map_err(|error| format!("{}: {error}", source.relative))?;
        self.keys.insert(SpriteKey { guid, slice_id });
        self.required.insert(guid);
        Ok(())
    }

    fn collect_motions(&mut self, project: &Path, sprites: &SpriteAssetIndex, world: &mut World, drivers: &[AnimationDriver2D]) -> Result<(), String> {
        let animations = AnimationAssets2D::load(world, project)?;
        let index = AnimationAssetIndex::scan(project)?;
        let mut include = |guid, hint: &str, importer| {
            if let Ok(path) = index.resolve(guid, hint, importer) && let Ok(relative) = path.strip_prefix(project) {
                self.motions.insert(relative.to_string_lossy().replace('\\', "/"));
            }
        };
        for driver in drivers {
            match driver {
                AnimationDriver2D::Unassigned => {}
                AnimationDriver2D::Timeline(clip) => include(clip.guid, &clip.path, ImporterKind::Animation2DClip),
                AnimationDriver2D::Animator(controller) => {
                    include(controller.guid, &controller.path, ImporterKind::AnimatorController);
                    if let Ok(graph) = animations.controller(controller) {
                        animations.validate_controller_blend_trees(controller.guid, graph)?;
                        animations.validate_override_layer(controller.guid, graph)?;
                        for clip in reachable_clips(graph).into_iter().filter(|clip| animations.clip(clip).is_ok()) {
                            include(clip.guid, &clip.path, ImporterKind::Animation2DClip);
                        }
                    }
                }
            }
        }
        self.collect_motion_sprites(sprites, &animations)
    }
}
