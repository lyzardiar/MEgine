//! Sprite, rig, mesh texture, and Canvas mask asset management for `Presentation`.

use super::{
    AnimationAssets2D, AnimationRuntime2D, App, BTreeSet, CanvasInlineSpriteAssets,
    CanvasMaskAssets, CanvasScreenPresentation, ExtractedScene, HashMap, LoadedSprite, Path,
    PlayerScreenPlan, Presentation, PresentationEnvironment, ProjectEnvironment, SceneName,
    SceneSprites, SpriteAssets, SpriteMaskAssets, SpritePartRuntime2D, SpriteReference,
    SpriteRenderer, SpriteRigAssets2D, SpriteSample, SpriteShape2D, StagedPresentation,
    TileAssets, UiImage, UiMask, authored_tile_references, has_component, needs_render_textures,
    particles, scene_revision, sprite_normals, sync_reflection_probe,
};
use me_base::AssetGuid;
use me_render::SceneRenderer;
use me_scene::mesh_textures::runtime::refresh_extracted_mesh_textures;

pub(crate) fn prepare_shared_sprite_parts(
    world: &mut me_ecs::World,
    project: &Path,
) -> Result<(), String> {
    if !has_component::<me_render::sprite_skin::SharedSpriteSkeleton2D>(world)
        && !has_component::<me_render::SpriteSkin2D>(world)
        && !world
            .get_resource::<SpritePartRuntime2D>()
            .is_some_and(|runtime| !runtime.is_empty())
    {
        world.insert_resource(SpritePartRuntime2D::default());
        return Ok(());
    }
    SpritePartRuntime2D::prepare(world, project);
    let faults = world.resource::<SpritePartRuntime2D>().binding_faults();
    if faults.is_empty() {
        return Ok(());
    }
    let details = serde_json::json!({ "code": "SpritePartPreflightFailed", "diagnostics": faults });
    Err(format!("shared Sprite preflight failed: {details}"))
}

impl Presentation {
    pub(super) fn load_scene_assets(
        app: &mut App,
        renderer: &mut SceneRenderer,
        assets: &mut Option<Result<SpriteAssets, String>>,
        project: &Path,
        headless: bool,
    ) -> Result<SceneSprites, String> {
        me_scene::skinning_3d::preflight_skinning_3d(&mut app.world, project, Some(renderer))
            .map_err(|error| error.to_string())?;
        if has_component::<me_render::SpriteSkin2D>(&app.world) {
            SpriteRigAssets2D::prepare_player(&mut app.world, project, me_scene::scene_record_id)
                .map_err(|faults| {
                    let details = serde_json::json!({ "code": "SpriteSkinPreflightFailed", "diagnostics": faults });
                    format!("SpriteSkin2D preflight failed: {details}")
                })?;
        } else {
            app.world.insert_resource(SpriteRigAssets2D::default());
        }
        Self::load_scene_2d_assets(&mut app.world, renderer, assets, project, headless)
    }

    pub(super) fn load_scene_2d_assets(
        world: &mut me_ecs::World,
        renderer: &mut SceneRenderer,
        assets: &mut Option<Result<SpriteAssets, String>>,
        project: &Path,
        headless: bool,
    ) -> Result<SceneSprites, String> {
        Self::preflight_sprite_shapes(world, renderer, assets, project)?;
        if !world.contains_resource::<SpritePartRuntime2D>() {
            prepare_shared_sprite_parts(world, project)?;
        }
        let part_runtime = world.resource::<SpritePartRuntime2D>();
        let part_refs = part_runtime.sprite_references();
        let author_part_refs = part_runtime.author_sprite_references();
        let shared_members: std::collections::HashSet<_> = part_runtime.active_members().collect();
        let world_sprites: BTreeSet<_> = world
            .query::<(me_ecs::Entity, &SpriteRenderer)>()
            .iter(world)
            .filter(|(entity, _)| !shared_members.contains(entity))
            .map(|(_, sprite)| SpriteReference {
                guid: sprite.sprite_guid,
                path: sprite.sprite_path.clone(),
                slice_id: sprite.sprite_slice_id,
            })
            .collect();
        let mask_images: BTreeSet<_> = world
            .query::<(&UiMask, &UiImage)>()
            .iter(world)
            .filter(|(mask, _)| mask.enabled)
            .map(|(_, image)| SpriteReference {
                guid: image.sprite_guid,
                path: image.sprite_path.clone(),
                slice_id: image.sprite_slice_id,
            })
            .collect();
        let mut authored = world_sprites.clone();
        authored.extend(world.query::<&UiImage>().iter(world).map(|image| SpriteReference {
            guid: image.sprite_guid,
            path: image.sprite_path.clone(),
            slice_id: image.sprite_slice_id,
        }));
        authored.retain(|reference| !reference.is_empty());
        let (animation_refs, animations) =
            match me_scene::scene_switch::take_checked_animation_sprites(world, project) {
                Some(frames) => (frames, None),
                None => {
                    let animations = AnimationAssets2D::load(world, project)?;
                    (animations.scene_sprite_references(world), Some(animations))
                }
            };
        authored.extend(part_refs.iter().cloned());
        authored.extend(animation_refs.iter().cloned());
        let mut sprites = SceneSprites::new();
        let used_tiles = authored_tile_references(world);
        let mut normal_keys = BTreeSet::new();
        if !authored.is_empty() || !used_tiles.is_empty() {
            let assets = assets.get_or_insert_with(|| SpriteAssets::open(project));
            if !used_tiles.is_empty() {
                let mut tiles = TileAssets::default();
                tiles.sync(project, renderer, assets, &used_tiles);
                tiles.preflight(&used_tiles)?;
                for reference in used_tiles.keys() {
                    sprite_normals::add_tile_keys(&mut normal_keys, &tiles, reference);
                }
                #[cfg(any(test, feature = "qa-harness"))]
                if headless {
                    crate::tilemap_capture::report(&tiles, &used_tiles);
                }
                #[cfg(not(any(test, feature = "qa-harness")))]
                let _ = headless;
            }
            let mut path_guids = HashMap::new();
            for reference in authored {
                let animation = animation_refs.contains(&reference);
                let world_sprite = world_sprites.contains(&reference);
                let part = part_refs.contains(&reference);
                let result = assets
                    .as_mut()
                    .map_err(|error| error.clone())
                    .and_then(|assets| assets.resolve_with_binding(renderer, &reference));
                let (sprite, atlas) = match result {
                    Ok(sample) => sample,
                    Err(error) if animation => {
                        return Err(format!(
                            "2D animation Sprite preflight: {:?} slice #{} ({}): {error}",
                            reference.guid, reference.slice_id, reference.path
                        ));
                    }
                    Err(error) if world_sprite => return Err(error),
                    Err(error) if author_part_refs.contains(&reference) => {
                        return Err(format!("shared Sprite part source {reference:?}: {error}"));
                    }
                    Err(error) if part => {
                        world
                            .resource_mut::<SpritePartRuntime2D>()
                            .reject_unavailable_source(&reference, error);
                        continue;
                    }
                    Err(_) if mask_images.contains(&reference) => continue,
                    Err(error) => {
                        tracing::warn!(
                            path = %reference.path,
                            slice = reference.slice_id,
                            %error,
                            "Canvas Image uses its missing-source checkerboard"
                        );
                        continue;
                    }
                };
                renderer.bind_sprite_asset(sprite);
                if world_sprite || animation || part {
                    normal_keys.insert(sprite.key);
                }
                if reference.guid.is_none() {
                    path_guids.insert(reference.path.clone(), sprite.key.guid);
                }
                sprites
                    .entry((reference.guid, reference.slice_id))
                    .or_default()
                    .insert(reference.path, SpriteSample { sprite, atlas });
            }
            for mut sprite in world.query::<&mut SpriteRenderer>().iter_mut(world) {
                if sprite.sprite_guid.is_none()
                    && let Some(&guid) = path_guids.get(&sprite.sprite_path)
                {
                    sprite.sprite_guid = Some(guid);
                }
            }
        }
        CanvasInlineSpriteAssets::sync(world, renderer, assets, project, None);
        me_ui_bridge::CanvasRawImageAssets::sync(world, renderer, project);
        CanvasMaskAssets::sync(world, renderer, assets, project);
        me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::sync(
            world, renderer, assets, project, None,
        );
        particles::preflight(world, renderer, assets, project)?;
        if let Some(Ok(assets)) = assets.as_mut() {
            sprite_normals::preflight(renderer, assets, normal_keys);
        }
        if let Some(animations) = animations
            && !world.contains_resource::<AnimationRuntime2D>()
        {
            AnimationRuntime2D::begin(world, animations);
        }
        Ok(sprites)
    }

    fn preflight_sprite_shapes(
        world: &mut me_ecs::World,
        renderer: &mut SceneRenderer,
        assets: &mut Option<Result<SpriteAssets, String>>,
        project: &Path,
    ) -> Result<(), String> {
        for (entity, name, shape) in
            world.query::<(me_ecs::Entity, Option<&SceneName>, &SpriteShape2D)>().iter(world)
        {
            for (channel, reference) in shape.sprite_references() {
                let (sprite, _) = assets
                    .get_or_insert_with(|| SpriteAssets::open(project))
                    .as_mut()
                    .map_err(|error| error.clone())
                    .and_then(|assets| assets.resolve_with_binding(renderer, &reference))
                    .map_err(|error| {
                        let name = name.map_or("<unnamed>", |name| name.0.as_str());
                        format!(
                            "SpriteShape2D preflight failed for {name:?} ({entity:?}), channel {channel:?}, GUID {:?}, path {:?}, slice_id {}: {error}",
                            reference.guid, reference.path, reference.slice_id
                        )
                    })?;
                renderer.bind_sprite_asset(sprite);
            }
        }
        Ok(())
    }

    pub fn sprite_sample(
        &self,
        guid: Option<AssetGuid>,
        path: &str,
        slice_id: u32,
    ) -> Option<&SpriteSample> {
        self.sprites.get(&(guid, slice_id)).and_then(|paths| paths.get(path))
    }

    pub(super) fn cache_sprite_reference(
        &mut self,
        reference: &SpriteReference,
    ) -> Result<LoadedSprite, String> {
        if let Some(sample) = self.sprite_sample(reference.guid, &reference.path, reference.slice_id)
        {
            return Ok(sample.sprite);
        }
        let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&self.project));
        let (sprite, atlas) = assets
            .as_mut()
            .map_err(|error| error.clone())?
            .resolve_with_binding(&mut self.renderer, reference)?;
        self.renderer.bind_sprite_asset(sprite);
        self.sprites
            .entry((reference.guid, reference.slice_id))
            .or_default()
            .insert(reference.path.clone(), SpriteSample { sprite, atlas });
        Ok(sprite)
    }

    pub(super) fn sync_runtime_prefab_assets(&mut self, app: &mut App) -> bool {
        let world = &mut app.world;
        let Some(mut pending) =
            world.get_resource_mut::<me_scene::scene_switch::RuntimePrefabRenderChanges>()
        else {
            return false;
        };
        let mut entities = Vec::new();
        let mut sprite_refs = BTreeSet::new();
        for (mut added, sprites) in std::mem::take(&mut pending.0) {
            added.retain(|&entity| world.get_entity(entity).is_ok());
            if added.is_empty() {
                continue;
            }
            entities.extend(added);
            sprite_refs.extend(sprites);
        }
        if entities.is_empty() {
            return false;
        }
        let has_sprite_skin =
            entities.iter().any(|&entity| world.get::<me_render::SpriteSkin2D>(entity).is_some());
        if has_sprite_skin {
            SpriteRigAssets2D::sync_with_ids(world, &self.project, me_scene::scene_record_id);
            if let Some(parts) = world.get_resource::<SpritePartRuntime2D>() {
                sprite_refs.extend(parts.sprite_references());
            }
        }
        let mut refresh = has_sprite_skin;
        if entities.iter().any(|&entity| {
            world.get::<me_render::SkinnedMesh3D>(entity).is_some()
                || world.get::<me_scene::skinning_3d::StaticMesh3D>(entity).is_some()
        }) {
            refresh |= me_scene::skinning_3d::sync_skinning_3d(
                world,
                &self.project,
                Some(&mut self.renderer),
            );
        }
        let mut normal_keys = BTreeSet::new();
        if entities.iter().any(|&entity| world.get::<me_ecs::tilemap::Tilemap>(entity).is_some()) {
            let used_tiles = authored_tile_references(world);
            let assets = self.assets.get_or_insert_with(|| SpriteAssets::open(&self.project));
            let mut tiles = TileAssets::default();
            tiles.sync(&self.project, &mut self.renderer, assets, &used_tiles);
            for reference in used_tiles.keys() {
                sprite_normals::add_tile_keys(&mut normal_keys, &tiles, reference);
            }
        }
        for entity in entities {
            if let Some(image) = world.get::<UiImage>(entity) {
                self.cache_image_sprite(image);
            }
            let Some(sprite) = world.get::<SpriteRenderer>(entity) else {
                continue;
            };
            let reference = SpriteReference {
                guid: sprite.sprite_guid,
                path: sprite.sprite_path.clone(),
                slice_id: sprite.sprite_slice_id,
            };
            if reference.is_empty() {
                continue;
            }
            match self.cache_sprite_reference(&reference) {
                Ok(sprite) => {
                    normal_keys.insert(sprite.key);
                    if reference.guid.is_none() {
                        world.get_mut::<SpriteRenderer>(entity).expect("spawned SpriteRenderer").sprite_guid =
                            Some(sprite.key.guid);
                        refresh = true;
                    }
                }
                Err(error) => {
                    tracing::warn!(path = %reference.path, %error, "runtime Prefab Sprite is unavailable");
                }
            }
        }
        for reference in sprite_refs {
            match self.cache_sprite_reference(&reference) {
                Ok(sprite) => {
                    normal_keys.insert(sprite.key);
                }
                Err(error) => {
                    tracing::warn!(path = %reference.path, %error, "runtime Prefab animation or Sprite part is unavailable");
                }
            }
        }
        if let Some(Ok(assets)) = self.assets.as_mut() {
            sprite_normals::preflight(&mut self.renderer, assets, normal_keys);
        }
        if refresh {
            app.tick_edit_only();
            let target = app
                .world
                .get_resource::<PlayerScreenPlan>()
                .and_then(|plan| plan.0.as_ref())
                .map(|screen| screen.plan.target());
            if let Some(target) = target {
                let screen = app.world.resource_scope(|world, scene: me_ecs::Mut<ExtractedScene>| {
                    CanvasScreenPresentation::build(world, &scene, target)
                });
                app.world.insert_resource(PlayerScreenPlan(screen));
            }
        }
        true
    }

    fn cache_image_sprite(&mut self, image: &UiImage) {
        let reference = SpriteReference {
            guid: image.sprite_guid,
            path: image.sprite_path.clone(),
            slice_id: image.sprite_slice_id,
        };
        if !reference.is_empty()
            && let Err(error) = self.cache_sprite_reference(&reference)
        {
            tracing::warn!(
                path = %reference.path,
                slice = reference.slice_id,
                %error,
                "script Canvas Image uses its missing-source checkerboard"
            );
        }
    }

    fn sync_script_image_sprites(&mut self, world: &mut me_ecs::World) {
        let Some(mut pending) = world.get_resource_mut::<me_scene::ScriptImageSpriteChanges>()
        else {
            return;
        };
        if pending.0.is_empty() {
            return;
        }
        // Resolve only the final reference for each changed entity, after callback commit.
        for entity in std::mem::take(&mut pending.0) {
            if let Some(image) = world.get::<UiImage>(entity) {
                self.cache_image_sprite(image);
            }
        }
    }

    pub(crate) fn sync_canvas_mask_assets(&mut self, app: &mut App) -> bool {
        self.sync_script_image_sprites(&mut app.world);
        // Inline and state Sprites change paint only. The return value requests a mask layout rebuild.
        CanvasInlineSpriteAssets::sync(&mut app.world, &mut self.renderer, &mut self.assets, &self.project, None);
        me_ui_bridge::CanvasRawImageAssets::sync(&mut app.world, &mut self.renderer, &self.project);
        let masks_changed =
            CanvasMaskAssets::sync(&mut app.world, &mut self.renderer, &mut self.assets, &self.project);
        me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::sync(
            &mut app.world, &mut self.renderer, &mut self.assets, &self.project, None,
        );
        masks_changed
    }

    pub(crate) fn advance_scene(&mut self, app: &mut App) -> Result<bool, String> {
        self.advance_scene_with(app, || Ok(()))
    }

    pub(crate) fn advance_scene_with(
        &mut self,
        app: &mut App,
        after_warmup: impl FnOnce() -> Result<(), String>,
    ) -> Result<bool, String> {
        let main_environment = app.world.resource::<ExtractedScene>().env;
        let mut prepared = None;
        let change = crate::scene_switch::advance_with(&mut app.world, |scratch, project| {
            let staged = self.stage_scene(scratch, project)?;
            after_warmup()?;
            prepared = Some(staged);
            Ok(())
        });
        let Some(kind) = change else {
            return Ok(false);
        };
        self.commit_scene(app, prepared.expect("scene resources prepared before commit"));
        if kind == me_scene::scene_switch::SceneChangeKind::Single {
            self.restore_project_environment(app);
            sync_reflection_probe(app, &mut self.renderer, &self.project);
            me_scene::skinning_3d::preflight_skinning_3d(&mut app.world, &self.project, Some(&mut self.renderer))
                .map_err(|error| error.to_string())?;
            crate::wave11_runtime::on_scene_loaded(&mut app.world, &mut self.renderer, &self.project);
            crate::wave12_runtime::on_scene_loaded(&mut app.world, &self.project);
            crate::wave13_runtime::on_scene_loaded_with_mode(&mut app.world, &self.project, false);
        } else {
            // Additive unload clears the extracted snapshot along with the removed draws.
            app.world.resource_mut::<ExtractedScene>().env = main_environment;
            me_scene::skinning_3d::sync_skinning_3d(&mut app.world, &self.project, Some(&mut self.renderer));
            crate::wave11_runtime::sync_terrain_colliders(&mut app.world);
            crate::wave12_runtime::on_scene_loaded(&mut app.world, &self.project);
            crate::wave13_runtime::on_scene_loaded_with_mode(&mut app.world, &self.project, true);
        }
        self.mesh_textures.apply(&mut app.world);
        refresh_mesh_textures(&mut app.world);
        self.surface_shaders.sync(&mut app.world, &self.project, 0);
        self.invalidate_render_textures();
        Ok(true)
    }

    pub(super) fn stage_scene(&mut self, scratch: &mut me_ecs::World, project: &Path) -> Result<StagedPresentation, String> {
        let needs_rt = needs_render_textures(scratch);
        if needs_rt && !self.render_texture_index_scanned {
            self.render_texture_index =
                me_asset::RenderTextureAssetIndex::scan(project).map_err(|error| error.to_string())?;
            self.render_texture_index_scanned = true;
        }
        if needs_rt {
            me_ui_bridge::render_texture::validate_player(scratch, &self.render_texture_index)?;
        }
        let mut mesh_textures = self.mesh_textures.clone();
        mesh_textures.stage(scratch, &mut self.renderer, project)?;
        let mut sprites = None;
        let checked = me_scene::scene_switch::take_checked_sprite_assets(scratch, project);
        let textures = self.renderer.stage_sprite_scene_with_assets(
            project,
            self.assets.as_ref().and_then(|assets| assets.as_ref().ok()),
            checked,
            |renderer, assets| {
                sprites = Some(Self::load_scene_2d_assets(scratch, renderer, assets, project, false)?);
                me_ui_bridge::scene_sprite_warmup::prepare_world_masks(scratch, renderer, assets);
                Ok(())
            },
        )?;
        let rigs = scratch
            .remove_resource::<SpriteRigAssets2D>()
            .expect("preflight prepared Sprite rigs");
        Ok(StagedPresentation {
            textures,
            sprites: sprites.expect("prepared scene sprites"),
            rigs,
            mesh_textures,
        })
    }

    pub(super) fn commit_scene(&mut self, app: &mut App, staged: StagedPresentation) {
        self.end_window_particle_gpu(app, "Scene changed");
        let StagedPresentation { textures, sprites, rigs, mesh_textures } = staged;
        rigs.install_prepared(&mut app.world, me_scene::scene_record_id);
        mesh_textures.apply(&mut app.world);
        self.mesh_textures = mesh_textures;
        for mut sprite in app.world.query::<&mut SpriteRenderer>().iter_mut(&mut app.world) {
            if sprite.sprite_guid.is_none()
                && let Some(sample) = sprites
                    .get(&(None, sprite.sprite_slice_id))
                    .and_then(|paths| paths.get(&sprite.sprite_path))
            {
                sprite.sprite_guid = Some(sample.sprite.key.guid);
            }
        }
        self.assets = self.renderer.commit_sprite_scene(textures);
        self.sprites = sprites;
        self.clear_scene_mask_bindings(app);
        self.render_textures.invalidate();
        self.invalidate_render_textures();
        self.scene_revision = scene_revision(app);
        self.sync_canvas_mask_assets(app);
    }

    fn restore_project_environment(&mut self, app: &mut App) {
        if let PresentationEnvironment::Legacy { restore_project } = self.environment {
            let env = if restore_project {
                ProjectEnvironment::load(&self.project).install(&mut app.world, &mut self.renderer, true)
            } else {
                self.renderer.reset_default_environment();
                None
            };
            self.environment = PresentationEnvironment::Project(env);
        }
        if let PresentationEnvironment::Project(Some(env)) = self.environment {
            app.world.resource_mut::<ExtractedScene>().env = env;
            ProjectEnvironment::reapply_quality_environment(&mut app.world);
        }
    }

    fn clear_scene_mask_bindings(&mut self, app: &mut App) {
        self.sprite_masks = SpriteMaskAssets::default();
        app.world.remove_resource::<CanvasInlineSpriteAssets>();
        app.world.remove_resource::<CanvasMaskAssets>();
        app.world.remove_resource::<me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets>();
    }

    pub(crate) fn sync_replaced_scene(&mut self, app: &mut App) -> Result<bool, String> {
        let revision = scene_revision(app);
        if self.scene_revision == revision {
            return Ok(false);
        }
        self.end_window_particle_gpu(app, "Scene changed");
        self.renderer.reset_sprite_assets();
        self.assets = None;
        self.clear_scene_mask_bindings(app);
        self.sprites = Self::load_scene_assets(app, &mut self.renderer, &mut self.assets, &self.project, false)?;
        let mut mesh_textures = self.mesh_textures.clone();
        mesh_textures.stage(&mut app.world, &mut self.renderer, &self.project)?;
        mesh_textures.apply(&mut app.world);
        self.mesh_textures = mesh_textures;
        refresh_mesh_textures(&mut app.world);
        self.surface_shaders.sync(&mut app.world, &self.project, 0);
        self.restore_project_environment(app);
        sync_reflection_probe(app, &mut self.renderer, &self.project);
        crate::wave11_runtime::on_scene_loaded(&mut app.world, &mut self.renderer, &self.project);
        crate::wave12_runtime::on_scene_loaded(&mut app.world, &self.project);
        crate::wave13_runtime::on_scene_loaded(&mut app.world, &self.project);
        self.scene_revision = revision;
        self.invalidate_render_textures();
        Ok(true)
    }
}

/// Re-export for existing callers (`presentation::refresh_extracted_mesh_textures`).
pub(super) fn refresh_mesh_textures(world: &mut me_ecs::World) {
    refresh_extracted_mesh_textures(world);
}
