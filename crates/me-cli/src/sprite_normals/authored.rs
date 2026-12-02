//! Authored Sprite dependencies shared by all runtime packages.

mod motions;
mod particles;

use crate::{build_cmd::BuildError, web_manifest::SceneSettings};
use me_asset::{AnimationAssetIndex, ImporterKind, SpriteAssetIndex, SpriteKey};
use me_base::AssetGuid;
use me_ecs::World;
use me_render::sprite_assets::SpriteReference;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D};
use me_scene::{load_scene_bin, load_scene_ron};
use std::{collections::BTreeSet, path::{Path, PathBuf}};

#[derive(Clone, Copy)]
enum Collection<'a> { Legacy, Windows(Option<&'a BTreeSet<PathBuf>>), Web }

pub(crate) struct AuthoredSprites {
    pub(crate) scene_dir: PathBuf,
    pub(crate) startup: PathBuf,
    pub(crate) extra_scenes: BTreeSet<PathBuf>,
    pub(super) keys: BTreeSet<SpriteKey>,
    pub(super) motions: BTreeSet<String>,
    pub(crate) animation_sources: BTreeSet<String>,
    pub(crate) required: BTreeSet<AssetGuid>,
}

impl AuthoredSprites {
    pub(crate) fn animation_payload_files(&self) -> Vec<String> {
        self.motions.iter().flat_map(|path| [path.clone(), format!("{path}.meta")]).collect()
    }

    pub(crate) fn collect(project: &Path, sprites: &SpriteAssetIndex) -> Result<Self, String> {
        Self::collect_impl(project, sprites, true, false).map_err(String::from)
    }

    pub(crate) fn collect_for_cook(project: &Path, sprites: &SpriteAssetIndex) -> Result<Self, String> {
        Self::collect_impl(project, sprites, false, false).map_err(String::from)
    }

    pub(crate) fn collect_for_windows(project: &Path, sprites: &SpriteAssetIndex) -> Result<Self, BuildError> {
        Self::collect_impl(project, sprites, true, true)
    }

    fn collect_impl(project: &Path, sprites: &SpriteAssetIndex, require_startup_scene: bool, windows: bool) -> Result<Self, BuildError> {
        let scenes = me_project::asset_mount(project).join("scenes");
        let scene_dir = scenes.strip_prefix(project).expect("asset mount is inside project").to_path_buf();
        let mut startup = scene_dir.join("Main.mscene.ron");
        if project.join(me_project::PROJECT_FILE).is_file() {
            let manifest = me_project::Project::open(project).map_err(|err| err.to_string())?;
            let role = if manifest.manifest.startup_scene.ends_with(".mscene") { me_project::Role::Editor } else { me_project::Role::Player };
            match manifest.scene(None, role, false) {
                Ok(scene) => startup = scene.relative,
                Err(err) if !require_startup_scene && err.code == "StartupSceneMissing" => {
                    startup = me_project::relative_path(Path::new(&manifest.manifest.startup_scene)).map_err(|err| err.to_string())?;
                }
                Err(err) => return Err(err.to_string().into()),
            }
        } else if !project.join(&startup).is_file() && project.join(startup.with_extension("bin")).is_file() {
            startup.set_extension("bin");
        }
        let mut paths = BTreeSet::new();
        scene_paths(project, &scene_dir, &mut paths)?;
        let mut extra_scenes = BTreeSet::new();
        if !startup.starts_with(&scene_dir) && (is_scene(&startup, ".mscene.ron") || is_scene(&startup, ".mscene.bin"))
            && (require_startup_scene || project.join(&startup).is_file())
        {
            paths.insert(startup.clone());
            extra_scenes.insert(startup.clone());
        }
        let enabled = if windows { enabled_scene_paths(project).map_err(BuildError::AnimationPreflight)? } else { None };
        if let Some(enabled) = &enabled {
            for path in enabled {
                if paths.insert(path.clone()) { extra_scenes.insert(path.clone()); }
            }
        }
        let mode = if windows { Collection::Windows(enabled.as_ref()) } else { Collection::Legacy };
        let mut authored = Self::collect_from(project, sprites, scene_dir, startup, paths, mode)?;
        authored.extra_scenes = extra_scenes;
        Ok(authored)
    }

    pub(crate) fn collect_for_web(project: &Path, sprites: &SpriteAssetIndex, startup: &Path, paths: &[PathBuf]) -> Result<Self, String> {
        let mount = me_project::asset_mount(project);
        let scene_dir = mount.strip_prefix(project).expect("asset mount inside project").join("scenes");
        Self::collect_from(project, sprites, scene_dir, startup.into(), paths.iter().cloned(), Collection::Web).map_err(String::from)
    }

    fn collect_from(project: &Path, sprites: &SpriteAssetIndex, scene_dir: PathBuf, startup: PathBuf, paths: impl IntoIterator<Item = PathBuf>, mode: Collection<'_>) -> Result<Self, BuildError> {
        let mut authored = Self { scene_dir, startup, extra_scenes: BTreeSet::new(), keys: BTreeSet::new(), motions: BTreeSet::new(), animation_sources: BTreeSet::new(), required: BTreeSet::new() };
        let web = matches!(mode, Collection::Web);
        let mut world = World::new();
        let mut drivers = Vec::new();
        for path in paths {
            let absolute = project.join(&path);
            let scene = if is_scene(&path, ".mscene.ron") { load_scene_ron(&absolute) } else { load_scene_bin(&absolute) }
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let is_startup = path == authored.startup || (is_scene(&path, ".mscene.ron") && path.with_extension("bin") == authored.startup);
            let include_motions = match mode {
                Collection::Windows(Some(enabled)) => is_startup || enabled.contains(&path),
                _ => true,
            };
            for record in &scene.entities {
                let context = |component, error| format!("{}: entity {} ({}) {component}: {error}", path.display(), record.stable_id, record.name);
                if let Some(sprite) = &record.sprite {
                    authored.collect_reference(sprites, sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id, web || is_startup)
                        .map_err(|error| context("SpriteRenderer", error))
                        .map_err(|error| if matches!(mode, Collection::Windows(_)) { BuildError::AnimationPreflight(error) } else { error.into() })?;
                }
                if web && let Some(image) = &record.ui_image {
                    authored.collect_reference(sprites, image.sprite_guid, &image.sprite_path, image.sprite_slice_id, true)
                        .map_err(|error| context("UiImage", error))?;
                }
                if include_motions && let Some(player) = &record.animation_player_2d && player.driver != AnimationDriver2D::Unassigned {
                    world.spawn(player.resolve(|_| None));
                    drivers.push(player.driver.clone());
                }
                authored.collect_particle(project, sprites, &path, record)?;
                if let Some(dropdown) = &record.ui_dropdown {
                    for option in &dropdown.options { authored.protect(sprites, option.sprite_guid, &option.sprite_path); }
                }
            }
        }
        if !drivers.is_empty() {
            match mode {
                Collection::Legacy => authored.collect_motions(project, sprites, &mut world, &drivers)?,
                Collection::Windows(_) => authored.collect_strict_motions(project, sprites, &mut world, &drivers).map_err(BuildError::AnimationPreflight)?,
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

    fn collect_reference(&mut self, index: &SpriteAssetIndex, guid: Option<AssetGuid>, path: &str, slice: u32, required: bool) -> Result<(), String> {
        let reference = SpriteReference { guid, path: path.into(), slice_id: slice };
        if reference.is_empty() { return Ok(()); }
        match index.resolve(guid, path) {
            Ok(source) => self.add(index, source, slice),
            Err(error) if required => Err(error.to_string()),
            Err(_) => Ok(()), // Secondary desktop legacy archives can carry external references.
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

fn enabled_scene_paths(project: &Path) -> Result<Option<BTreeSet<PathBuf>>, String> {
    let manifest = project.join(me_project::PROJECT_FILE);
    if !manifest.is_file() { return Ok(None); }
    let text = std::fs::read_to_string(&manifest).map_err(|error| format!("{}: {error}", manifest.display()))?;
    let settings: SceneSettings = ron::from_str(&text).map_err(|error| format!("{}: {error}", manifest.display()))?;
    settings.scenes.map(|scenes| scenes.into_iter().filter(|scene| scene.enabled).map(|scene| {
        let path = me_project::relative_path(Path::new(&scene.path)).map_err(|error| error.to_string())?;
        if !is_scene(&path, ".mscene.ron") && !is_scene(&path, ".mscene.bin") {
            return Err(format!("unsupported enabled scene: {}", path.display()));
        }
        me_project::contained_file(project, &path, "EnabledSceneMissing").map_err(|error| error.to_string())?;
        Ok(path)
    }).collect()).transpose()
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
