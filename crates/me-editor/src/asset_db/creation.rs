//! Publish complete Project assets without replacing a file or an orphan sidecar.
pub(crate) mod data_asset;
pub(crate) mod os_drop;
pub(crate) mod physics_material_2d;
use super::trash::pin_asset_parents;
use me_project::rename_exclusive;
use crate::state::EditorState;
use me_asset::{AssetMeta, ImporterKind as Kind};
use me_base::AssetGuid;
use std::{fs::{self, File}, io::{self, Error, ErrorKind, Read, Result, Write}, path::{Path, PathBuf}};

#[cfg(test)]
mod tests;

const COMPOUND: &[(&str, Option<Kind>)] = &[
    (".mscene.ron", Some(Kind::Scene)), (".mscene.bin", Some(Kind::Scene)),
    (".prefab.ron", Some(Kind::Prefab)), (".mat.ron", Some(Kind::Material)), (".mmat.ron", Some(Kind::Material)),
    (".physmat.ron", Some(Kind::Raw)), (".timeline.ron", Some(Kind::Raw)), (".mtimeline.ron", Some(Kind::Timeline)),
    (".mbt.ron", Some(Kind::BehaviorTree)),
    (me_asset::physics_material_2d::PHYSICS_MATERIAL_2D_EXTENSION, Some(Kind::PhysicsMaterial2D)),
    (".anim2d.ron", Some(Kind::Animation2DClip)), (".controller.ron", Some(Kind::AnimatorController)),
    (".spriteatlas.ron", Some(Kind::SpriteAtlas)), (".spriterig.ron", Some(Kind::SpriteRig2D)),
    (".spriteskeleton.ron", Some(Kind::SpriteSkeleton2D)), (".spriteparts.ron", Some(Kind::SpriteParts2D)),
    (".tile.ron", Some(Kind::Tile)), (".ruletile.ron", Some(Kind::RuleTile)), (".ruletilevariant.ron", Some(Kind::RuleTileVariant)),
    (".loctable.ron", Some(Kind::StringTable)), (".rendertexture.ron", Some(Kind::RenderTexture)),
    (".navmesh.bin", Some(Kind::NavMesh3D)), (".sprite.json", None), (".d.ts", None),
    (me_asset::surface_shader::SUBGRAPH_EXTENSION, Some(Kind::Shader)),
];

#[cfg(test)]
pub(crate) fn classify_for_test(path: &Path) -> Result<Option<Kind>> {
    Ok(classify(path)?.2)
}

pub(super) fn classify(path: &Path) -> Result<(&str, &str, Option<Kind>)> {
    let name = path.file_name().and_then(|s| s.to_str()).ok_or_else(|| Error::other("Invalid asset name"))?;
    let lower = name.to_ascii_lowercase();
    if path.to_str().is_some_and(me_asset::project_data::typed::is_typed_path) {
        let split = name.len() - data_asset::SUFFIX.len();
        return Ok((&name[..split], &name[split..], Some(Kind::Raw)));
    }
    if let Some(&(suffix, kind)) = COMPOUND.iter().filter(|(suffix, _)| lower.ends_with(*suffix)).max_by_key(|(suffix, _)| suffix.len()) {
        return Ok((&name[..name.len() - suffix.len()], &name[name.len() - suffix.len()..], kind));
    }
    let split = lower.rfind('.').unwrap_or(name.len());
    let kind = match &lower[split..] {
        ".mscene" => Some(Kind::Scene),
        ".prefab" => Some(Kind::Prefab),
        ".mat" | ".mmat" | ".minst" => Some(Kind::Material),
        ".wgsl" | ".mshader" => Some(Kind::Shader),
        ".glb" | ".gltf" | ".obj" | ".fbx" => Some(Kind::GltfMesh),
        ".png" | ".jpg" | ".jpeg" | ".webp" | ".tga" => Some(Kind::Sprite),
        ".hdr" | ".dds" | ".ktx2" | ".bmp" | ".exr" => Some(Kind::TextureColor),
        _ if me_asset::cooker::audio::AudioSourceKind::from_path(path).is_some() => Some(Kind::Audio),
        _ if me_asset::is_font_asset(path) => Some(Kind::Font),
        _ if me_asset::is_script_asset(path) => Some(Kind::Script),
        _ => None,
    };
    Ok((&name[..split], &name[split..], kind))
}

fn occupied(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Pin the same parent chain for browsing, preflight and publication.
pub(crate) fn pin_folder(state: &EditorState, folder: &Path) -> Result<Vec<File>> {
    pin_asset_parents(state, &folder.join("new.mscene.ron"))
}

pub(crate) fn check_vacant(state: &EditorState, path: &Path) -> Result<Vec<File>> {
    let parents = pin_asset_parents(state, path)?;
    if occupied(path)? || occupied(&AssetMeta::sidecar_path(path))? {
        return Err(Error::new(ErrorKind::AlreadyExists, "Asset or .meta already exists"));
    }
    Ok(parents)
}

pub(crate) fn available(folder: &Path, stem: &str, ext: &str) -> Result<PathBuf> {
    available_except(folder, stem, ext, None)
}

pub(crate) fn available_except(folder: &Path, stem: &str, ext: &str, excluded: Option<&Path>) -> Result<PathBuf> {
    let suffix = if ext.is_empty() { String::new() } else { format!(".{ext}") };
    vacant(folder, excluded, |index| if index == 1 { format!("{stem}{suffix}") } else { format!("{stem}_{index}{suffix}") })
}

fn vacant(folder: &Path, excluded: Option<&Path>, name: impl Fn(u32) -> String) -> Result<PathBuf> {
    for index in 1..=u32::MAX {
        let name = name(index);
        if name.contains(['/', '\\', ':']) { return Err(Error::other("Expected a single asset name")); }
        let path = folder.join(name);
        if excluded.is_some_and(|other| path.as_os_str().eq_ignore_ascii_case(other.as_os_str())) { continue; }
        if !occupied(&path)? && !occupied(&AssetMeta::sidecar_path(&path))? { return Ok(path); }
    }
    Err(Error::other("No available asset name"))
}

fn fresh_guid() -> Result<AssetGuid> {
    Ok(AssetGuid::from_hash(me_project::unique_id().map_err(Error::other)?.as_bytes()))
}

fn encoded(mut meta: AssetMeta) -> Result<Vec<u8>> {
    meta.guid = fresh_guid()?;
    ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default()).map(String::into_bytes).map_err(Error::other)
}

fn duplicate_meta(state: &EditorState, source: &Path, kind: Option<Kind>) -> Result<Option<Vec<u8>>> {
    let path = AssetMeta::sidecar_path(source);
    let relative = state.rel_path(source);
    if !occupied(&path)? {
        return kind.map(|importer| encoded(AssetMeta::for_path(&relative, importer))).transpose();
    }
    let mut sidecar = me_project::open_plain_file(&path, false, false)?;
    if kind == Some(Kind::Font) {
        // The font reader also enforces the size limit, supported schema and importer.
        let meta = AssetMeta::read(source, &relative, Kind::Font).map_err(Error::other)?;
        return encoded(meta).map(Some);
    }
    let mut text = String::new();
    sidecar.read_to_string(&mut text)?;
    let text = text.trim_start_matches('\u{feff}').trim();
    let invalid = || Error::other(format!("Invalid or unsupported metadata for '{relative}'"));
    // A JSON sidecar can carry importer settings outside the native RON schema.
    // Replace its identity in place without discarding those fields.
    if text.starts_with('{') {
        let mut data: serde_json::Value = serde_json::from_str(text).map_err(|_| invalid())?;
        if data.get("schemaVersion").or_else(|| data.get("schema_version")).is_some_and(|version| version.as_u64() != Some(1)) {
            return Err(invalid());
        }
        let field = ["/guid", "/uuid", "/mengine/guid"].into_iter().find(|key| data.pointer(key).is_some()).ok_or_else(invalid)?;
        let old = data.pointer(field).and_then(|value| value.as_str()).and_then(|id| id.parse::<AssetGuid>().ok())
            .filter(|guid| !guid.is_zero()).ok_or_else(invalid)?;
        if crate::scene_document::is_scene_document(source) || super::is_prefab_asset(source) {
            // Native scene lists resolve GUIDs from RON. Only upgrade legacy identity-only
            // sidecars here, never drop settings that cannot be represented.
            let object = data.as_object().ok_or_else(invalid)?;
            if object.keys().any(|key| !matches!(key.as_str(), "guid" | "uuid" | "schemaVersion" | "schema_version" | "importer")) {
                return Err(invalid());
            }
            return encoded(AssetMeta::for_path(&relative, kind.unwrap_or_default())).map(Some);
        }
        let new = fresh_guid()?.to_string();
        for field in ["/guid", "/uuid", "/mengine/guid"] {
            if let Some(value) = data.pointer_mut(field) && value.as_str().and_then(|id| id.parse::<AssetGuid>().ok()) == Some(old) {
                *value = serde_json::Value::String(new.clone());
            }
        }
        return serde_json::to_vec_pretty(&data).map(Some).map_err(Error::other);
    }
    let mut meta = if let Some(guid) = text.strip_prefix("guid:") {
        let guid = guid.trim().trim_matches('"').parse::<AssetGuid>().map_err(|_| invalid())?;
        AssetMeta { guid, ..AssetMeta::for_path(&relative, kind.unwrap_or_default()) }
    } else {
        ron::from_str::<AssetMeta>(text).map_err(|_| invalid())?
    };
    if meta.guid.is_zero() || !(1..=me_asset::meta::ASSET_META_SCHEMA_VERSION).contains(&meta.schema_version) {
        return Err(invalid());
    }
    if let Some(expected @ (Kind::Prefab | Kind::Scene)) = kind {
        if meta.importer != Kind::Raw && meta.importer != expected { return Err(invalid()); }
        meta.importer = expected;
    }
    encoded(meta).map(Some)
}

// Move the public name aside before inspecting it. Another writer may have
// replaced it between our two exclusive renames, even with identical bytes.
fn rollback_sidecar(path: &Path, recovery: &Path, owner: &File, expected: &[u8]) -> Result<()> {
    match rename_exclusive(path, recovery) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    let ours = (|| -> Result<bool> {
        let file = me_project::open_plain_file(recovery, false, false)?;
        if !me_project::same_open_file(owner, &file)? { return Ok(false); }
        let mut bytes = Vec::new();
        file.take(expected.len() as u64 + 1).read_to_end(&mut bytes)?;
        Ok(bytes == expected)
    })();
    if matches!(ours, Ok(true)) {
        return fs::remove_file(recovery).map_err(|error| Error::other(format!(
            "Cannot remove rolled-back sidecar at {}: {error}", recovery.display()
        )));
    }
    // If the public name is occupied again, keep the displaced file outside
    // the auto-cleaned stage and include its recovery path in the diagnostic.
    rename_exclusive(recovery, path).map_err(|error| Error::other(format!(
        "Cannot restore external sidecar {}: {error}. Its contents remain at {}", path.display(), recovery.display()
    )))
}

fn publish(path: &Path, mut source: impl Read, meta: Option<&[u8]>) -> Result<()> {
    let sidecar = AssetMeta::sidecar_path(path);
    if occupied(path)? || occupied(&sidecar)? {
        return Err(Error::new(ErrorKind::AlreadyExists, "Asset or .meta already exists"));
    }
    let folder = path.parent().ok_or_else(|| Error::other("Missing asset directory"))?;
    let stage = me_project::StagingDir::new(folder).map_err(Error::other)?;
    let staged = stage.path().join("asset");
    let mut file = File::create_new(&staged)?;
    io::copy(&mut source, &mut file)?;
    file.sync_all()?;
    drop(file);
    let Some(bytes) = meta else { return rename_exclusive(&staged, path) };
    let staged_meta = AssetMeta::sidecar_path(&staged);
    let mut owner = File::create_new(&staged_meta)?;
    owner.write_all(bytes)?;
    owner.sync_all()?;
    rename_exclusive(&staged_meta, &sidecar)?;
    if let Err(error) = rename_exclusive(&staged, path) {
        rollback_sidecar(&sidecar, &stage.path().with_extension("recovery"), &owner, bytes)
            .map_err(|rollback| Error::other(format!("Asset publication failed ({error}); sidecar rollback failed: {rollback}")))?;
        return Err(error);
    }
    Ok(())
}

pub(super) fn duplicate(state: &EditorState, source: &Path) -> Result<PathBuf> {
    let relative = state.rel_path(source);
    if data_asset::native_mount(state) && me_asset::project_data::typed::is_typed_path(&relative) && !source.is_dir() { return data_asset::duplicate(state, source, &relative); }
    let _parents = pin_asset_parents(state, source)?;
    let file = me_project::open_plain_file(source, false, false)?;
    let (stem, suffix, kind) = classify(source)?;
    let folder = source.parent().ok_or_else(|| Error::other("Missing source directory"))?;
    let path = vacant(folder, None, |index| format!("{stem}_Copy{index}{suffix}"))?;
    let meta = duplicate_meta(state, source, kind)?;
    publish(&path, file, meta.as_deref())?;
    Ok(path)
}

pub(crate) fn create(state: &EditorState, path: &Path, content: &[u8], kind: Kind) -> Result<()> {
    let _parents = pin_asset_parents(state, path)?;
    let meta = encoded(AssetMeta::for_path(&state.rel_path(path), kind))?;
    publish(path, content, Some(&meta))
}

/// An explicit first export can be outside Assets. Keep the asset and its new
/// sidecar in the same exclusive publication path as Project creations.
pub(crate) fn export_new_scene(path: &Path, relative: &str, bytes: &[u8]) -> Result<()> {
    let meta = encoded(AssetMeta::for_path(relative, Kind::Scene))?;
    publish(path, bytes, Some(&meta))
}

/// A named export directory directly below the native or legacy project asset root.
/// Pin each parent before creating the next directory. Recheck the path on publication.
pub(crate) fn export_folder(state: &EditorState, name: &str) -> Result<PathBuf> {
    let relative = me_project::relative_path(Path::new(name)).map_err(Error::other)?;
    if relative.components().count() != 1 || name.starts_with('.') || relative != Path::new(name) {
        return Err(Error::other("Expected a single export directory name"));
    }
    if state.assets_root != state.project_root && state.assets_root != state.project_root.join("assets") {
        return Err(Error::other("Cannot export to an external asset mount"));
    }
    let mut path = state.project_root.clone();
    let mut pins = vec![me_project::pin_plain_directory(&path)?];
    for part in state.assets_root.strip_prefix(&state.project_root).map_err(Error::other)?.iter().chain(relative.iter()) {
        path.push(part);
        match fs::create_dir(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        pins.push(me_project::pin_plain_directory(&path)?);
    }
    Ok(path)
}

pub(super) fn template(state: &EditorState, folder: &Path, stem: &str, ext: &str, content: &str) -> Result<PathBuf> {
    let path = available(folder, stem, ext)?;
    let _parents = pin_asset_parents(state, &path)?;
    let (name, _, kind) = classify(&path)?;
    let version = me_scene::SCENE_SCHEMA_VERSION;
    match kind {
        None if ext.is_empty() => fs::create_dir(&path)?,
        Some(Kind::Prefab) => {
            let content = format!(r#"(
    schema_version: {version}, name: "{name}",
    entities: [(stable_id: 1, name: "{name}", tag: "",
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))],
)"#);
            me_asset::create_prefab_asset(&state.project_root, &state.rel_path(&path), content.as_bytes()).map_err(Error::other)?;
        }
        Some(Kind::Scene) => {
            let content = format!("(schema_version: {version}, name: \"{name}\", entities: [])\n");
            create(state, &path, content.as_bytes(), Kind::Scene)?;
        }
        Some(kind) => create(state, &path, content.as_bytes(), kind)?,
        None => return Err(Error::other("Unknown asset template")),
    }
    Ok(path)
}
