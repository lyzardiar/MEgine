//! Authored world Sprites and reachable 2D animation frames used by Player.

use me_asset::{AnimationAssetIndex, ImporterKind, SpriteAssetIndex, SpriteKey};
use me_base::AssetGuid;
use me_ecs::World;
use me_render::particle_2d_assets::particle_sprite_reference;
use me_render::sprite_assets::SpriteReference;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D};
use me_scene::{load_scene_bin, load_scene_ron};
use std::{collections::BTreeSet, path::{Path, PathBuf}};

pub(crate) struct AuthoredSprites {
    pub(crate) scene_dir: PathBuf,
    pub(crate) startup: PathBuf,
    pub(super) keys: BTreeSet<SpriteKey>,
    pub(super) motions: BTreeSet<String>,
    pub(crate) required: BTreeSet<AssetGuid>,
}

impl AuthoredSprites {
    pub(crate) fn collect(project: &Path, sprites: &SpriteAssetIndex) -> Result<Self, String> {
        let scenes = me_project::asset_mount(project).join("scenes");
        let scene_dir = scenes.strip_prefix(project).expect("asset mount is inside project").to_path_buf();
        let mut startup = scene_dir.join("Main.mscene.ron");
        if project.join(me_project::PROJECT_FILE).is_file() {
            let manifest = me_project::Project::open(project).map_err(|err| err.to_string())?;
            let role = if manifest.manifest.startup_scene.ends_with(".mscene") { me_project::Role::Editor } else { me_project::Role::Player };
            startup = manifest.scene(None, role, false).map_err(|err| err.to_string())?.relative;
        } else if !project.join(&startup).is_file() && project.join(startup.with_extension("bin")).is_file() {
            startup.set_extension("bin");
        }
        let mut paths = BTreeSet::new();
        scene_paths(project, &scene_dir, &mut paths)?;
        if !startup.starts_with(&scene_dir) && (is_scene(&startup, ".mscene.ron") || is_scene(&startup, ".mscene.bin")) { paths.insert(startup.clone()); }
        let mut authored = Self { scene_dir, startup, keys: BTreeSet::new(), motions: BTreeSet::new(), required: BTreeSet::new() };
        let mut world = World::new();
        let mut drivers = Vec::new();
        for path in paths {
            let absolute = project.join(&path);
            let scene = if is_scene(&path, ".mscene.ron") { load_scene_ron(&absolute) } else { load_scene_bin(&absolute) }
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let is_startup = path == authored.startup || (is_scene(&path, ".mscene.ron") && path.with_extension("bin") == authored.startup);
            for record in &scene.entities {
                if let Some(sprite) = &record.sprite {
                    let reference = SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id };
                    if !reference.is_empty() {
                        let result = sprites.resolve(reference.guid, &reference.path);
                        let context = |error| format!("{}: entity {} ({}) SpriteRenderer: {error}", path.display(), record.stable_id, record.name);
                        match result {
                            Ok(source) => authored.add(sprites, source, reference.slice_id).map_err(context)?,
                            Err(error) if is_startup => return Err(context(error.to_string())),
                            Err(_) => {} // Secondary legacy archives can carry external references.
                        }
                    }
                }
                if let Some(player) = &record.animation_player_2d && player.driver != AnimationDriver2D::Unassigned {
                    world.spawn(player.resolve(|_| None));
                    drivers.push(player.driver.clone());
                }
                if let Some(particle) = &record.particle_system_2d && particle.validate().is_ok() {
                    let reference = particle_sprite_reference(particle);
                    authored.protect(sprites, reference.guid, &reference.path);
                }
                if let Some(dropdown) = &record.ui_dropdown {
                    for option in &dropdown.options { authored.protect(sprites, option.sprite_guid, &option.sprite_path); }
                }
            }
        }
        if !drivers.is_empty() { authored.collect_motions(project, sprites, &mut world, &drivers)?; }
        Ok(authored)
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

    fn protect(&mut self, index: &SpriteAssetIndex, guid: Option<AssetGuid>, path: &str) {
        if (guid.is_some() || !path.is_empty()) && let Ok(source) = index.resolve(guid, path) { self.required.insert(source.meta.guid); }
    }

    fn collect_motions(&mut self, project: &Path, sprites: &SpriteAssetIndex, world: &mut World, drivers: &[AnimationDriver2D]) -> Result<(), String> {
        let animations = AnimationAssets2D::load(world, project)?;
        for reference in animations.sprite_references() {
            let context = |error| format!("2D animation Sprite {:?} #{} ({}): {error}", reference.guid, reference.slice_id, reference.path);
            let source = sprites.resolve(reference.guid, &reference.path).map_err(|error| context(error.to_string()))?;
            self.add(sprites, source, reference.slice_id).map_err(context)?;
        }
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
                    if let Ok(controller) = animations.controller(controller) {
                        for clip in controller.states.iter().filter_map(|state| state.motion_2d.as_ref()).filter(|clip| animations.clip(clip).is_ok()) {
                            include(clip.guid, &clip.path, ImporterKind::Animation2DClip);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn scene_paths(project: &Path, dir: &Path, paths: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    if !project.join(dir).is_dir() { return Ok(()); }
    for entry in std::fs::read_dir(project.join(dir)).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        if !me_project::asset_entry_visible(&entry) { continue; }
        let path = dir.join(entry.file_name());
        if entry.file_type().map_err(|err| err.to_string())?.is_dir() {
            scene_paths(project, &path, paths)?;
        } else if is_scene(&path, ".mscene.ron") || (is_scene(&path, ".mscene.bin") && !project.join(path.with_extension("ron")).is_file()) {
            paths.insert(path);
        }
    }
    Ok(())
}

fn is_scene(path: &Path, suffix: &str) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(suffix))
}
