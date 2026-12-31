//! Publish a completed desktop or Web package from a sibling staging directory.

use crate::cook::CookSummary;
use crate::build_cmd::windows_package::{valid_native_payload_path, valid_program_name};
use crate::font_pack::{is_loose_font, regular_source, reparse};
use me_project::{PROJECT_FONT_SETTINGS_REL_PATH, StagingDir, relative_path};
use serde::Deserialize;
use std::{collections::{BTreeMap, BTreeSet}, fs, io::ErrorKind, path::{Path, PathBuf}};

pub(crate) fn stage_package(output: &Path, publish: impl FnOnce(&Path) -> Result<(CookSummary, PathBuf), String>) -> Result<(CookSummary, PathBuf), String> {
    assemble(output, publish, false)
}

pub(crate) fn stage_web_package<E: From<String>>(output: &Path, publish: impl FnOnce(&Path) -> Result<(CookSummary, PathBuf), E>) -> Result<(CookSummary, PathBuf), E> {
    assemble(output, publish, true)
}

pub(crate) fn stage_android_package<E: From<String>>(output: &Path, assemble: impl FnOnce(&Path) -> Result<PathBuf, E>) -> Result<PathBuf, E> {
    #[derive(Deserialize)]
    struct PreviousAndroid { target: String, apk_file: String }
    let parent = output.parent().expect("resolved output has a parent");
    let at_output = |error: std::io::Error| format!("{}: {error}", output.display());
    fs::create_dir_all(parent).map_err(at_output)?;
    let stage = StagingDir::new(parent).map_err(|error| error.to_string())?;
    let manifest = assemble(stage.path())?;
    let relative = manifest.strip_prefix(stage.path()).map_err(|error| error.to_string())?.to_owned();
    match fs::symlink_metadata(output) {
        Err(error) if error.kind() == ErrorKind::NotFound => stage.publish(output).map_err(|error| error.to_string())?,
        Err(error) => return Err(at_output(error).into()),
        Ok(meta) if meta.is_dir() && !reparse(&meta) => {
            if fs::read_dir(output).map_err(at_output)?.next().is_some() {
                let existing = regular_source(output, &relative)?.ok_or_else(|| format!("{}: expected an existing Android package", output.display()))?;
                let old: PreviousAndroid = serde_json::from_slice(&fs::read(existing).map_err(at_output)?).map_err(|error| error.to_string())?;
                let apk = relative_path(Path::new(&old.apk_file)).map_err(|error| error.to_string())?;
                if old.target != "android-apk" || apk.components().count() != 1 || apk.extension().is_none_or(|ext| ext != "apk") {
                    return Err(format!("{}: invalid previous Android package manifest", output.display()).into());
                }
                preserve_web_files(output, output, stage.path(), &std::collections::BTreeSet::from([apk, relative.clone()]))?;
            }
            replace_output(output, parent, stage)?;
        }
        Ok(_) => return Err(format!("{}: expected a regular package output directory", output.display()).into()),
    }
    Ok(output.join(relative))
}

#[cfg(test)]
#[test]
fn android_package_replaces_only_previous_package_after_assembly_succeeds() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&base).unwrap();
    let root = StagingDir::new(&base).unwrap();
    let out = root.path().join("APK");
    fs::create_dir(&out).unwrap();
    let manifest = "mengine-android-manifest.json";
    fs::write(out.join(manifest), r#"{"target":"android-apk","apk_file":"old.apk"}"#).unwrap();
    fs::write(out.join("old.apk"), b"previous APK").unwrap();
    fs::write(out.join("keep.txt"), b"unrelated file").unwrap();
    let failed: Result<_, String> = stage_android_package(&out, |stage| {
        fs::write(stage.join("broken.apk"), b"unsigned").unwrap();
        Err("failed signing".into())
    });
    assert_eq!(failed.unwrap_err(), "failed signing");
    assert_eq!(fs::read(out.join("old.apk")).unwrap(), b"previous APK");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    let published = stage_android_package(&out, |stage| -> Result<_, String> {
        fs::write(stage.join("new.apk"), b"signed APK").unwrap();
        let path = stage.join(manifest);
        fs::write(&path, r#"{"target":"android-apk","apk_file":"new.apk"}"#).unwrap();
        Ok(path)
    }).unwrap();
    assert_eq!(published, out.join(manifest));
    assert_eq!(fs::read(out.join("new.apk")).unwrap(), b"signed APK");
    assert_eq!(fs::read(out.join("keep.txt")).unwrap(), b"unrelated file");
    assert!(!out.join("old.apk").exists());
}

fn assemble<E: From<String>>(output: &Path, publish: impl FnOnce(&Path) -> Result<(CookSummary, PathBuf), E>, replace_web: bool) -> Result<(CookSummary, PathBuf), E> {
    let parent = output.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    let stage = StagingDir::new(parent).map_err(|error| error.to_string())?;
    let (summary, manifest) = publish(stage.path())?;
    crate::physics_material_pack::reject_loose_sources(stage.path())?;
    let relative = manifest.strip_prefix(stage.path()).expect("build manifest is in the staging directory");
    let destination = output.join(relative);
    match fs::symlink_metadata(output) {
        Err(error) if error.kind() == ErrorKind::NotFound => stage.publish(output).map_err(|error| error.to_string())?,
        Err(error) => return Err(format!("{}: {error}", output.display()).into()),
        Ok(meta) if meta.is_dir() && !reparse(&meta) && replace_web => replace_web_output(output, parent, relative, stage)?,
        Ok(meta) if meta.is_dir() && !reparse(&meta) => {
            crate::physics_material_pack::reject_loose_sources(output)?;
            let changes = package_changes(output, stage.path(), relative, true)?;
            merge_files(stage.path(), output, &manifest, &changes.new_probe_files)?;
            for (path, expected) in changes.obsolete {
                let relative = path.strip_prefix(output).map_err(|e| e.to_string())?;
                let Some(path) = regular_source(output, relative)? else { continue };
                if hash_payload_file(&path)? != expected {
                    return Err(format!("Package file changed before cleanup: {}", path.display()).into());
                }
                fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            }
            fs::rename(&manifest, &destination).map_err(|error| format!("{}: {error}", destination.display()))?;
        }
        Ok(_) => return Err(format!("{}: expected a regular package output directory", output.display()).into()),
    }
    Ok((summary, destination))
}

// Existing exports are moved aside and restored if the complete staged directory cannot be published.
fn replace_web_output(output: &Path, parent: &Path, manifest: &Path, stage: StagingDir) -> Result<(), String> {
    let at_output = |error: std::io::Error| format!("{}: {error}", output.display());
    if fs::read_dir(output).map_err(at_output)?.next().is_some() {
        let previous = regular_source(output, manifest)?.ok_or_else(|| format!("{}: expected an empty directory or an existing Web package", output.display()))?;
        let parsed: PreviousWeb = serde_json::from_slice(&fs::read(&previous).map_err(at_output)?).map_err(|error| format!("{}: {error}", previous.display()))?;
        if parsed.target != "web-wasm" { return Err(format!("{}: expected a Web package manifest", previous.display())); }
        let mut files = std::collections::BTreeSet::from([manifest.to_owned(), PathBuf::from("index.html"), PathBuf::from("mengine-web-host.js")]);
        for entry in parsed.files {
            let relative = relative_path(Path::new(&entry.path)).map_err(|error| error.to_string())?;
            let tracked = if crate::mesh_texture_pkg::is_map(&relative) { Some("texture") }
                else if me_asset::project_data::is_payload_path(&entry.path) { Some("data") } else { None };
            if let Some(kind) = tracked
                && let Some(path) = regular_source(output, &relative)?
                && entry.blake3.as_deref() != Some(hash_payload_file(&path)?.as_str())
            {
                return Err(format!("Web {kind} package file changed: {}", path.display()));
            }
            files.insert(relative);
        }
        package_changes(output, stage.path(), manifest, false)?;
        preserve_web_files(output, output, stage.path(), &files)?;
        crate::physics_material_pack::reject_loose_sources(stage.path())?;
    }
    replace_output(output, parent, stage)
}

fn replace_output(output: &Path, parent: &Path, stage: StagingDir) -> Result<(), String> {
    let at_output = |error: std::io::Error| format!("{}: {error}", output.display());
    let backup = StagingDir::new(parent).map_err(|error| error.to_string())?;
    let previous = backup.path().join("previous");
    fs::rename(output, &previous).map_err(at_output)?;
    if let Err(error) = stage.publish(output) {
        if let Err(rollback) = fs::rename(&previous, output) {
            std::mem::forget(backup); // Preserve the original directory if another writer blocks rollback.
            return Err(format!("{error}; restore {} to {}: {rollback}", previous.display(), output.display()));
        }
        return Err(error.to_string());
    }
    Ok(())
}

fn preserve_web_files(root: &Path, directory: &Path, stage: &Path, files: &std::collections::BTreeSet<PathBuf>) -> Result<(), String> {
    let at_directory = |error: std::io::Error| format!("{}: {error}", directory.display());
    for entry in fs::read_dir(directory).map_err(at_directory)? {
        let path = entry.map_err(at_directory)?.path();
        let metadata = fs::symlink_metadata(&path).map_err(at_directory)?;
        if reparse(&metadata) { return Err(format!("{}: package output crosses a reparse point", path.display())); }
        if metadata.is_dir() {
            preserve_web_files(root, &path, stage, files)?;
            continue;
        }
        let relative = path.strip_prefix(root).expect("inside the output directory");
        if files.contains(relative) { continue; }
        let preserved = stage.join(relative);
        if !metadata.is_file() || preserved.exists() {
            return Err(format!("{}: Web package would replace an unrelated output file", path.display()));
        }
        fs::create_dir_all(preserved.parent().expect("inside the staging directory")).map_err(at_directory)?;
        fs::copy(&path, &preserved).map_err(at_directory)?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct PreviousWeb { target: String, files: Vec<PreviousWebFile> }

#[derive(Deserialize)]
struct PreviousWebFile { path: String, blake3: Option<String> }

#[derive(Default, Deserialize)]
struct PreviousPayload {
    #[serde(default)]
    player_binary: String,
    #[serde(default)]
    player_payload: BTreeMap<String, String>,
    #[serde(default)]
    native_asset_payload: BTreeMap<String, String>,
    #[serde(default)]
    mesh_texture_payload: BTreeMap<String, String>,
    #[serde(default)]
    texture_cache_payload: BTreeMap<String, String>,
    #[serde(default)]
    raw_image_payload: BTreeMap<String, String>,
    #[serde(default)]
    font_payload: BTreeMap<String, String>,
    #[serde(default)]
    rule_tile_payload: BTreeMap<String, String>,
    #[serde(default)]
    shared_sprite_payload: BTreeMap<String, String>,
    #[serde(default)]
    navmesh_payload: BTreeMap<String, String>,
    #[serde(default)]
    localization_payload: BTreeMap<String, String>,
    #[serde(default)]
    audio_mixer_hash: Option<String>,
    #[serde(default)]
    input_actions_hash: Option<String>,
    #[serde(default)]
    frame_pacing_hash: Option<String>,
    #[serde(default)]
    player_settings_hash: Option<String>,
    #[serde(default)]
    window_icon_hash: Option<String>,
    #[serde(default)]
    physics_layers_hash: Option<String>,
    #[serde(default)]
    quality_settings_hash: Option<String>,
    #[serde(default)]
    script_order_hash: Option<String>,
}

#[derive(Clone, Copy)]
enum PayloadKind { Font, RuleTile, SharedSprite, Localization, Navigation }

// The output directory may contain user files. Validate both retained and
// retired maps before the desktop merge can replace anything.
fn check_mesh_outputs(output: &Path, stage: &Path, old: &PreviousPayload, new: &PreviousPayload,
    obsolete: &mut BTreeMap<PathBuf, String>) -> Result<(), String> {
    let previous = &old.mesh_texture_payload;
    for (path, hash) in previous {
        let relative = relative_path(Path::new(path)).map_err(|e| e.to_string())?;
        if !crate::mesh_texture_pkg::is_map(&relative)
            || path.contains('\\') || path.split('/').any(|part| part.starts_with('.'))
            || ["Library", "ProjectSettings", "tmp", "target"].iter().any(|name| path.split('/').next().unwrap_or("").eq_ignore_ascii_case(name))
            || path.strip_suffix(".meta").is_some_and(|image| !previous.contains_key(image))
        {
            return Err(format!("Invalid mesh texture payload path {path:?}"));
        }
        let Some(file) = regular_source(output, &relative)? else { continue };
        if hash_payload_file(&file)? != *hash {
            return Err(format!("MeshTexturePackageFileChanged: {}", file.display()));
        }
        if regular_source(stage, &relative)?.is_none() { obsolete.insert(file, hash.clone()); }
    }
    for path in new.mesh_texture_payload.keys().filter(|key| !key.ends_with(".meta")) {
        for candidate in [path.clone(), format!("{path}.meta")] {
            let relative = relative_path(Path::new(&candidate)).map_err(|e| e.to_string())?;
            if previous.contains_key(&candidate) { continue; }
            if let Some(file) = regular_source(output, &relative)? {
                // The same source may have been staged by another tracked payload.
                let owned = old.shared_sprite_payload.get(&candidate).or_else(|| old.rule_tile_payload.get(&candidate));
                if !new.mesh_texture_payload.contains_key(&candidate)
                    || owned != Some(&hash_payload_file(&file)?)
                {
                    return Err(format!("Refusing to replace unrelated mesh texture file {}", file.display()));
                }
            }
        }
    }
    Ok(())
}

fn check_windows_outputs(output: &Path, stage: &Path, old: &PreviousPayload, new: &PreviousPayload,
    changes: &mut PackageChanges) -> Result<(), String> {
    for (files, validate) in [(&old.native_asset_payload, valid_native_payload_path as fn(&str) -> bool), (&old.player_payload, valid_program_name)] {
        for (relative, expected) in files {
            if !validate(relative) { return Err(format!("Invalid previous Windows package payload path {relative:?}")); }
            let path = Path::new(relative);
            let Some(file) = regular_source(output, path)? else { continue; };
            if hash_payload_file(&file)? != *expected { return Err(format!("WindowsPackageFileChanged: {}", file.display())); }
            if regular_source(stage, path)?.is_none() { changes.obsolete.insert(file, expected.clone()); }
        }
    }
    for name in new.player_payload.keys() {
        if old.player_payload.keys().any(|old| old.eq_ignore_ascii_case(name)) { continue; }
        // Previous versions recorded the default Player name without a content hash.
        if matches!(old.player_binary.as_str(), "me-player.exe" | "me-player") && old.player_binary.eq_ignore_ascii_case(name) { continue; }
        if let Some(file) = regular_source(output, Path::new(name))? {
            return Err(format!("Refusing to replace unrelated Windows program file {}", file.display()));
        }
    }
    for (relative, expected) in &new.native_asset_payload {
        if old.native_asset_payload.contains_key(relative) { continue; }
        // Check new destinations before the merge can write any files.
        let relative_path = Path::new(relative);
        let probe = crate::package_scenes::is_reflection_probe_payload(relative_path);
        if let Some(path) = regular_source(output, relative_path)?
            && (relative == crate::scaffold::SAMPLE_NOTICE || me_asset::project_data::is_payload_path(relative)
                || (probe || me_asset::is_script_asset(Path::new(relative.strip_suffix(".meta").unwrap_or(relative)))) && hash_payload_file(&path)? != *expected)
        {
            return Err(format!("Refusing to replace unrelated Windows data file {}", path.display()));
        }
        if probe { changes.new_probe_files.insert(output.join(relative_path)); }
    }
    Ok(())
}

// Old manifests did not own scripts. A retained sidecar must not shadow a
// staged script GUID when the Player indexes the merged package.
fn check_script_order_output(output: &Path, stage: &Path, changes: &PackageChanges) -> Result<(), String> {
    use me_asset::{AssetMeta, ImporterKind, ScriptAssetIndex};
    let order = me_project::script_order::ProjectScriptOrder::load(stage).map_err(|e| e.to_string())?;
    if order.entries.is_empty() { return Ok(()); }
    let ordered: BTreeSet<_> = order.entries.iter().map(|entry| entry.guid).collect();
    let flat = me_project::asset_mount(stage) == stage;
    if flat && !matches!(fs::symlink_metadata(output.join("assets")), Err(err) if err.kind() == ErrorKind::NotFound) {
        return Err(format!("ScriptOrderPackageConflict: {} would hide the flat script directory. Choose an empty output directory.", output.join("assets").display()));
    }
    for relative in ScriptAssetIndex::sidecar_sources(output, flat).map_err(|e| e.to_string())? {
        let source = Path::new(&relative);
        let sidecar = AssetMeta::sidecar_path(source);
        if stage.join(&sidecar).is_file() || changes.obsolete.contains_key(&output.join(&sidecar)) { continue; }
        if !stage.join(source).is_file() && (changes.obsolete.contains_key(&output.join(source)) || regular_source(output, source)?.is_none()) { continue; }
        if regular_source(output, &sidecar)?.is_none() { continue; }
        if let Ok(meta) = AssetMeta::read(&output.join(source), &relative, ImporterKind::Script)
            && ordered.contains(&meta.guid)
        {
            return Err(format!("ScriptOrderPackageConflict: {} would duplicate script GUID {}. Choose an empty output directory.", output.join(sidecar).display(), meta.guid));
        }
    }
    Ok(())
}

#[derive(Default)]
struct PackageChanges {
    obsolete: BTreeMap<PathBuf, String>,
    new_probe_files: BTreeSet<PathBuf>,
}

fn package_changes(output: &Path, stage: &Path, manifest: &Path, desktop: bool) -> Result<PackageChanges, String> {
    let error = |detail: String| format!("{}: cannot read previous package payload: {detail}", output.join(manifest).display());
    let old: PreviousPayload = if let Some(previous) = regular_source(output, manifest)? {
        let text = fs::read_to_string(&previous).map_err(|err| error(err.to_string()))?;
        if manifest.extension().is_some_and(|ext| ext == "json") {
            serde_json::from_str(&text).map_err(|err| error(err.to_string()))?
        } else {
            ron::from_str(&text).map_err(|err| error(err.to_string()))?
        }
    } else { PreviousPayload::default() };
    let mut changes = PackageChanges::default();
    if desktop {
        let text = fs::read_to_string(stage.join(manifest)).map_err(|e| e.to_string())?;
        let new: PreviousPayload = ron::from_str(&text).map_err(|e| e.to_string())?;
        check_mesh_outputs(output, stage, &old, &new, &mut changes.obsolete)?;
        crate::build_cmd::texture_cache::check_output(output, &old.texture_cache_payload, &new.texture_cache_payload, &mut changes.obsolete)?;
        crate::raw_image_pkg::check_output(output, &old.raw_image_payload, &new.raw_image_payload, &mut changes.obsolete)?;
        check_windows_outputs(output, stage, &old, &new, &mut changes)?;
        if new.script_order_hash.is_some() { check_script_order_output(output, stage, &changes)?; }
        for (hash, relative, code) in [
            (&old.frame_pacing_hash, me_project::frame_pacing::FRAME_PACING_PATH, "FramePacingPackageFileChanged"),
            (&old.player_settings_hash, me_project::player_settings::PLAYER_SETTINGS_PATH, "PlayerSettingsPackageFileChanged"),
            (&old.window_icon_hash, me_asset::window_icon::PACKAGE_PATH, "WindowIconPackageFileChanged"),
            (&old.physics_layers_hash, me_project::physics_layers::PHYSICS_LAYERS_PATH, "PhysicsLayersPackageFileChanged"),
            (&old.quality_settings_hash, me_project::quality_settings::QUALITY_SETTINGS_PATH, "QualitySettingsPackageFileChanged"),
            (&old.script_order_hash, me_project::script_order::SCRIPT_ORDER_PATH, "ScriptOrderPackageFileChanged"),
        ] {
            let relative = Path::new(relative);
            let Some(path) = regular_source(output, relative)? else { continue };
            let actual = hash_payload_file(&path)?;
            if hash.as_ref() != Some(&actual) { return Err(format!("{code}: {}", path.display())); }
            if !stage.join(relative).is_file() { changes.obsolete.insert(path, actual); }
        }
    }
    for (hash, relative, error_code) in [
        (old.audio_mixer_hash.filter(|_| desktop), me_project::audio_mixer::PROJECT_AUDIO_MIXER_REL_PATH, "AudioMixerPackageFileChanged"),
        (old.input_actions_hash, me_platform::action_model::INPUT_ACTIONS_PATH, "InputActionsPackageFileChanged"),
    ] {
        let Some(hash) = hash else { continue; };
        let relative = Path::new(relative);
        if !stage.join(relative).is_file() && let Some(path) = regular_source(output, relative)? {
            if hash_payload_file(&path)? != hash {
                return Err(format!("{error_code}: {}", path.display()));
            }
            changes.obsolete.insert(path, hash);
        }
    }
    let fonts = old.font_payload.into_iter().map(|entry| (entry, PayloadKind::Font));
    let rules = old.rule_tile_payload.into_iter().filter(|_| desktop).map(|entry| (entry, PayloadKind::RuleTile));
    let shared = old.shared_sprite_payload.into_iter().filter(|_| desktop).map(|entry| (entry, PayloadKind::SharedSprite));
    let localization = old.localization_payload.into_iter().filter(|_| desktop).map(|entry| (entry, PayloadKind::Localization));
    let navigation = old.navmesh_payload.into_iter().filter(|_| desktop).map(|entry| (entry, PayloadKind::Navigation));
    for ((path, hash), kind) in fonts.chain(rules).chain(shared).chain(localization).chain(navigation) {
        let relative = relative_path(Path::new(&path)).map_err(|err| error(err.to_string()))?;
        let source = Path::new(path.strip_suffix(".meta").unwrap_or(&path));
        let is_sprite = || source.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "tga" | "webp"));
        let (valid, label, code) = match kind {
            PayloadKind::Font => (path == PROJECT_FONT_SETTINGS_REL_PATH || is_loose_font(&relative), "font", "FontPackageFileChanged"),
            PayloadKind::RuleTile => (relative.starts_with("assets") &&
                (me_asset::RuleTileAsset::is_asset_path(source) || me_asset::RuleTileVariantAsset::is_asset_path(source) || is_sprite()), "RuleTile", "RuleTilePackageFileChanged"),
            PayloadKind::SharedSprite => (me_asset::SpriteSkeleton2DAsset::is_asset_path(source) ||
                me_asset::SpriteParts2DAsset::is_asset_path(source) || is_sprite(), "shared Sprite", "SharedSpritePackageFileChanged"),
            PayloadKind::Localization => (path == me_project::localization_settings::PROJECT_LOCALIZATION_REL_PATH ||
                source.to_str().is_some_and(me_asset::string_table::is_string_table), "localization", "LocalizationPackageFileChanged"),
            PayloadKind::Navigation => (source.to_str().is_some_and(|source| me_asset::navmesh::normalized_navmesh_path(source).is_ok()),
                "navigation", "NavMeshPackageFileChanged"),
        };
        if !valid { return Err(error(format!("unexpected {label} payload path {path:?}"))); }
        if stage.join(&relative).is_file() { continue; }
        let Some(path) = regular_source(output, &relative)? else { continue; };
        if hash_payload_file(&path)? != hash { return Err(format!("{code}: {}", path.display())); }
        changes.obsolete.insert(path, hash);
    }
    Ok(changes)
}

pub(crate) fn hash_payload_file(path: &Path) -> Result<String, String> {
    let error = |err| format!("{}: {err}", path.display());
    let file = fs::File::open(path).map_err(error)?;
    let mut hash = blake3::Hasher::new();
    hash.update_reader(file).map_err(error)?;
    Ok(hash.finalize().to_hex().to_string())
}

fn merge_files(source: &Path, output: &Path, manifest: &Path, new_probe_files: &BTreeSet<PathBuf>) -> Result<(), String> {
    let local_error = |error| format!("{}: {error}", output.display());
    for entry in fs::read_dir(source).map_err(local_error)? {
        let entry = entry.map_err(local_error)?;
        let from = entry.path();
        if from == manifest { continue; }
        let target = output.join(entry.file_name());
        let kind = entry.file_type().map_err(local_error)?;
        if fs::symlink_metadata(&target).is_ok_and(|meta| reparse(&meta)) {
            return Err(format!("{}: package output crosses a reparse point", target.display()));
        }
        if kind.is_dir() {
            fs::create_dir_all(&target).map_err(local_error)?;
            merge_files(&from, &target, manifest, new_probe_files)?;
        } else if new_probe_files.contains(&target) {
            merge_new_probe_file(&from, &target)?;
        } else {
            fs::rename(&from, &target).map_err(local_error)?;
        }
    }
    Ok(())
}

fn merge_new_probe_file(source: &Path, target: &Path) -> Result<(), String> {
    let Err(error) = me_project::rename_exclusive(source, target) else { return Ok(()); };
    match fs::symlink_metadata(target) {
        Ok(meta) if meta.is_file() && !reparse(&meta) && hash_payload_file(source)? == hash_payload_file(target)? => Ok(()),
        Ok(_) => Err(format!("Refusing to replace unrelated Windows data file {}", target.display())),
        Err(_) => Err(format!("{}: {error}", target.display())),
    }
}
