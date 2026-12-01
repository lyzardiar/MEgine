//! Runtime asset staging shared by the desktop, Web and Android exporters.

use crate::cook::{CookSummary, cook_with_sprite_index};
use me_asset::{AssetMeta, ScriptAssetIndex, SpriteAssetIndex, SpriteAtlasCatalog, SpriteKey, is_script_asset};
use me_render::sprite_assets::SpriteReference;
use me_scene::{SceneAsset, load_scene_bin, load_scene_ron, save_scene_bin};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

mod authored_sprites;
mod particle_references;
mod sprite_atlases;
use particle_references::active_particle_sprite_references;

pub(crate) fn stage_runtime_payload(project: &Path, output: &Path) -> Result<(CookSummary, PathBuf), String> {
    let scenes = me_project::asset_mount(project).join("scenes");
    let scene_dir = scenes.strip_prefix(project).expect("asset mount is inside project");
    let (archive, mut startup, manifest) = read_scenes(project, scene_dir)?;

    // Validate authored references before the cooker can report an atlas member failure without its scene context.
    let sprites = SpriteAssetIndex::scan(project).map_err(|err| err.to_string())?;
    let (mut sprite_keys, has_motions) = archive.sprite_keys(project, &startup, &sprites)?;
    let summary = cook_with_sprite_index(project, false, &sprites, Some(&sprite_keys))?;
    sprite_keys.extend(summary.tile_dependencies.iter().map(|dep| dep.sprite));
    sprite_keys.extend(summary.rule_tile_dependencies.iter().map(|dep| dep.sprite));

    std::fs::create_dir_all(output).map_err(|err| err.to_string())?;
    for sub in [scene_dir, Path::new("scripts")] {
        let source = project.join(sub);
        if source.is_dir() { copy_dir(&source, &output.join(sub), None)?; }
    }
    let script_root = project.canonicalize().map_err(|err| err.to_string())?;
    for (relative, source) in ScriptAssetIndex::source_files(&script_root).map_err(|err| err.to_string())? {
        let relative = Path::new(&relative);
        if !relative.starts_with("scripts") { copy_script_with_meta(&script_root, &source, &output.join(relative))?; }
    }

    if !startup.starts_with(scene_dir) {
        copy_asset_with_meta(&project.join(&startup), &output.join(&startup))?;
    }
    archive.write_archives(output)?;
    if is_scene_file(&startup, ".mscene.ron") && output.join(startup.with_extension("bin")).is_file() {
        startup.set_extension("bin");
    }
    if let Some(mut manifest) = manifest {
        let entry = Path::new(&manifest.script_entry);
        if is_script_asset(entry) {
            let source = me_project::contained_file(&script_root, entry, "ScriptMissing").map_err(|err| err.to_string())?;
            copy_script_with_meta(&script_root, &source, &output.join(entry))?;
        }
        manifest.startup_scene = startup.to_string_lossy().replace('\\', "/");
        let text = ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default()).map_err(|err| err.to_string())?;
        std::fs::write(output.join(me_project::PROJECT_FILE), text).map_err(|err| err.to_string())?;
    }

    let mut sources = summary.tile_payload.clone();
    if has_motions { sources.extend(summary.motion_payload.iter().cloned()); }
    for key in &sprite_keys {
        let source = sprites.resolve(Some(key.guid), "").map_err(|err| err.to_string())?;
        sources.insert(source.relative.clone());
    }
    let catalog = sprite_atlases::extend_payload(project, output, &sprites, &sprite_keys, &summary, &mut sources)?;
    for relative in sources {
        let source = project.join(&relative);
        let destination = output.join(&relative);
        copy_file(&source, &destination)?;
        copy_file(&AssetMeta::sidecar_path(&source), &AssetMeta::sidecar_path(&destination))?;
    }
    if let Some((index, text)) = catalog {
        std::fs::write(&index, text).map_err(|err| format!("{}: {err}", index.display()))?;
    }
    Ok((summary, startup))
}

pub(crate) fn authored_sprite_keys(project: &Path, sprites: &SpriteAssetIndex) -> Result<BTreeSet<SpriteKey>, String> {
    let scenes = me_project::asset_mount(project).join("scenes");
    let scene_dir = scenes.strip_prefix(project).expect("asset mount is inside project");
    let (archive, startup, _) = read_scenes(project, scene_dir)?;
    archive.sprite_keys(project, &startup, sprites).map(|(keys, _)| keys)
}

fn read_scenes(project: &Path, scene_dir: &Path) -> Result<(SceneArchive, PathBuf, Option<me_project::ProjectManifest>), String> {
    let mut archive = SceneArchive::default();
    if project.join(scene_dir).is_dir() { archive.read_dir(project, scene_dir)?; }
    if !project.join(me_project::PROJECT_FILE).is_file() {
        return Ok((archive, scene_dir.join("Main.mscene.ron"), None));
    }
    let project = me_project::Project::open(project).map_err(|err| err.to_string())?;
    let role = if project.manifest.startup_scene.ends_with(".mscene") { me_project::Role::Editor } else { me_project::Role::Player };
    let startup = project.scene(None, role, false).map_err(|err| err.to_string())?.relative;
    if !startup.starts_with(scene_dir) { archive.read_scene(&project.root, &startup)?; }
    Ok((archive, startup, Some(project.manifest)))
}

pub(crate) fn copy_windows_cache(project: &Path, output: &Path) -> Result<(), String> {
    let cache = Path::new("Library/Cache");
    let source = project.join(cache);
    let atlas_index = SpriteAtlasCatalog::index_path(project);
    if source.is_dir() { copy_dir(&source, &output.join(cache), atlas_index.parent())?; }
    Ok(())
}

fn copy_dir(source: &Path, output: &Path, excluded: Option<&Path>) -> Result<(), String> {
    std::fs::create_dir_all(output).map_err(|err| err.to_string())?;
    for entry in std::fs::read_dir(source).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        let from = entry.path();
        if excluded == Some(from.as_path()) { continue; }
        let to = output.join(entry.file_name());
        let kind = entry.file_type().map_err(|err| err.to_string())?;
        if kind.is_dir() {
            copy_dir(&from, &to, excluded)?;
        } else if kind.is_file() {
            copy_file(&from, &to)?;
        }
    }
    Ok(())
}

fn is_scene_file(path: &Path, suffix: &str) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(suffix))
}

#[derive(Default)]
struct SceneArchive {
    scenes: Vec<(PathBuf, SceneAsset)>,
}

impl SceneArchive {
    fn read_dir(&mut self, project: &Path, relative: &Path) -> Result<(), String> {
        let mut entries = std::fs::read_dir(project.join(relative)).map_err(|err| err.to_string())?
            .collect::<std::io::Result<Vec<_>>>().map_err(|err| err.to_string())?;
        entries.sort_unstable_by_key(|entry| entry.file_name());
        for entry in entries {
            if !me_project::asset_entry_visible(&entry) { continue; }
            let path = relative.join(entry.file_name());
            // A source RON replaces any adjacent precompiled archive in the package.
            if entry.file_type().map_err(|err| err.to_string())?.is_dir() {
                self.read_dir(project, &path)?;
            } else if !(is_scene_file(&path, ".mscene.bin") && project.join(&path).with_extension("ron").is_file()) {
                self.read_scene(project, &path)?;
            }
        }
        Ok(())
    }

    fn read_scene(&mut self, project: &Path, relative: &Path) -> Result<(), String> {
        let source = project.join(relative);
        let scene = if is_scene_file(relative, ".mscene.ron") {
            load_scene_ron(&source)
        } else if is_scene_file(relative, ".mscene.bin") {
            load_scene_bin(&source)
        } else {
            return Ok(());
        }.map_err(|err| format!("{}: {err}", relative.display()))?;
        self.scenes.push((relative.to_owned(), scene));
        Ok(())
    }

    fn write_archives(&self, output: &Path) -> Result<(), String> {
        for (relative, scene) in &self.scenes {
            if is_scene_file(relative, ".mscene.ron") {
                save_scene_bin(&output.join(relative).with_extension("bin"), scene).map_err(|err| format!("{}: {err}", relative.display()))?;
            }
        }
        Ok(())
    }

    fn sprite_keys(&self, project: &Path, startup: &Path, sprites: &SpriteAssetIndex) -> Result<(BTreeSet<SpriteKey>, bool), String> {
        let mut keys = BTreeSet::new();
        let has_motions = authored_sprites::collect(project, self, startup, sprites, &mut keys)?;
        for (scene_path, scene) in &self.scenes {
            for record in &scene.entities {
                let mut validate = |reference: SpriteReference, field: &str| {
                    let key = validate_sprite(project, sprites, &reference).map_err(|err| format!(
                        "{}: entity {} ({}) {field} Sprite GUID {:?}, path {:?}, slice #{}: {err}",
                        scene_path.display(), record.stable_id, record.name, reference.guid, reference.path, reference.slice_id
                    ))?;
                    keys.insert(key);
                    Ok::<(), String>(())
                };
                if let Some(particle) = &record.particle_system_2d {
                    if let Err(err) = particle.validate() {
                        return Err(format!("{}: entity {} ({}) ParticleSystem2D: {err}", scene_path.display(), record.stable_id, record.name));
                    }
                    for (frame, reference) in active_particle_sprite_references(particle) {
                        let field = frame.map_or_else(|| "ParticleSystem2D".to_owned(), |i| format!("ParticleSystem2D frames[{i}]"));
                        validate(reference, &field)?;
                    }
                }
                if let Some(dropdown) = &record.ui_dropdown {
                    for (index, option) in dropdown.options.iter().enumerate() {
                        if option.sprite_guid.is_none() && option.sprite_path.is_empty() { continue; }
                        let reference = SpriteReference { guid: option.sprite_guid, path: option.sprite_path.clone(), slice_id: option.sprite_slice_id };
                        validate(reference, &format!("UiDropdown option {index}"))?;
                    }
                }
            }
        }
        Ok((keys, has_motions))
    }
}

fn validate_sprite(project: &Path, sprites: &SpriteAssetIndex, reference: &SpriteReference) -> Result<SpriteKey, String> {
    let source = sprites.resolve(reference.guid, &reference.path).map_err(|err| err.to_string())?;
    let guid = source.meta.guid;
    if reference.guid.is_none() {
        // A path-only reference must still resolve to a unique persistent Sprite identity in the package.
        sprites.resolve(Some(guid), "").map_err(|err| err.to_string())?;
    } else if !reference.path.is_empty() && source.relative != reference.path {
        let hint_guid = sprites.resolve(None, &reference.path).ok().map(|hint| hint.meta.guid).or_else(|| {
            let hint = me_project::relative_path(Path::new(&reference.path)).ok()?;
            let hint = project.join(hint);
            if !hint.is_file() { return None; }
            AssetMeta::read(&hint, &reference.path, me_asset::ImporterKind::Sprite).ok().map(|meta| meta.guid)
        });
        if let Some(actual) = hint_guid.filter(|&actual| actual != guid) {
            return Err(format!("identity conflict: {} has GUID {actual}, reference requires {guid}", reference.path));
        }
    }
    let size = source.dimensions().map_err(|err| err.to_string())?;
    source.meta.sprite.region(size, reference.slice_id).map_err(|err| err.to_string())?;
    Ok(SpriteKey { guid, slice_id: reference.slice_id })
}

fn copy_script_with_meta(project: &Path, source: &Path, output: &Path) -> Result<(), String> {
    let meta = AssetMeta::sidecar_path(source);
    if meta.is_file() && !meta.canonicalize().is_ok_and(|path| path.starts_with(project)) {
        return Err(format!("script sidecar resolves outside the project: {}", meta.display()));
    }
    copy_asset_with_meta(source, output)
}

fn copy_file(source: &Path, output: &Path) -> Result<(), String> {
    if let Some(parent) = output.parent() { std::fs::create_dir_all(parent).map_err(|err| err.to_string())?; }
    std::fs::copy(source, output).map_err(|err| format!("{}: {err}", source.display()))?;
    Ok(())
}

fn copy_asset_with_meta(source: &Path, output: &Path) -> Result<(), String> {
    copy_file(source, output)?;
    let meta = AssetMeta::sidecar_path(source);
    if meta.is_file() { copy_file(&meta, &AssetMeta::sidecar_path(output))?; }
    Ok(())
}
