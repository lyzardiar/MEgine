//! Rebuild derived assets from the complete mount. Never delete or replace an authored sidecar.
use super::{AssetMeta, EditorState, ImporterKind, creation};
use crate::project_panel::preview_stamp::FileStamp;
use me_asset::{CookCache, meta::{ASSET_META_SCHEMA_VERSION, compatible_importer, expected_importer, texture_meta_from_bytes}, project_scan, texture_import::cook_native_texture};
use me_base::AssetGuid;
use me_project::{open_plain_file, pin_plain_directory};
use std::{collections::HashMap, fs, io::{self, Error, ErrorKind, Read}, path::Path, sync::atomic::{AtomicBool, Ordering}};

#[derive(Default)]
pub(super) struct Report {
    imported: usize,
    indexed: usize,
    skipped: usize,
    failed: usize,
    errors: Vec<String>,
}

impl Report {
    pub(super) fn publish(self, state: &mut EditorState) {
        for error in self.errors { state.log("ERR", error); }
        state.log(if self.failed == 0 { "INFO" } else { "WARN" }, format!(
            "Reimport All: {} imported, {} indexed, {} skipped, {} failed", self.imported, self.indexed, self.skipped, self.failed
        ));
    }
}

/// Match the project verifier: accept old GUID-only sidecars without treating
/// corrupt current settings as a legacy file with default import settings.
pub(super) fn metadata(root: &Path, path: &Path) -> io::Result<Option<AssetMeta>> {
    let mut file = match open_plain_file(&AssetMeta::sidecar_path(path), false, false) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    let expected = expected_importer(path);
    if expected == Some(ImporterKind::Font) {
        return AssetMeta::read(path, &path.to_string_lossy(), ImporterKind::Font).map(Some).map_err(Error::other);
    }
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;
    let relative = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
    let meta = if expected == Some(ImporterKind::TextureColor) {
        texture_meta_from_bytes(Some(&data), &relative, true)
    } else {
        AssetMeta::parse_bytes(&data).or_else(|err| {
            let Ok(text) = std::str::from_utf8(&data) else { return Err(err) };
            if text.contains("schema_version") || text.contains("importer") { return Err(err); }
            AssetMeta::read(path, &relative, expected.unwrap_or_default())
        })
    }.map_err(Error::other)?;
    if meta.guid.is_zero() || !(1..=ASSET_META_SCHEMA_VERSION).contains(&meta.schema_version) {
        return Err(Error::other("Invalid GUID or metadata schema"));
    }
    if let Some(expected) = expected && !compatible_importer(expected, meta.importer) {
        return Err(Error::other(format!("Expected {expected:?} metadata, found {:?}", meta.importer)));
    }
    Ok(Some(meta))
}

// Reuse image identities already read by the sprite picker. A duplicate GUID
// has no owner, even when neither file has labels yet.
pub(super) fn owners(root: &Path, catalog: &project_scan::Catalog, images: &HashMap<usize, AssetGuid>, cancel: &AtomicBool) -> io::Result<HashMap<AssetGuid, Option<usize>>> {
    let mut owners = HashMap::new();
    for (index, entry) in catalog.entries.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err(ErrorKind::Interrupted.into()); }
        if entry.is_dir || !entry.path.parent().is_some_and(|p| catalog.metadata_dirs.contains(p)) { continue; }
        let guid = images.get(&index).copied().or_else(|| metadata(root, &entry.path).ok().flatten().map(|meta| meta.guid));
        if let Some(guid) = guid && !guid.is_zero() {
            owners.entry(guid).and_modify(|owner| *owner = None).or_insert(Some(index));
        }
    }
    Ok(owners)
}

pub(super) fn run(root: &Path, mount: &Path, excluded: &Path, cancel: &AtomicBool) -> io::Result<Report> {
    if mount != me_project::asset_mount(root) { return Err(Error::other("Cannot reimport an external asset mount")); }
    let _root = pin_plain_directory(root)?;
    let cancelled = || cancel.load(Ordering::Relaxed);
    let catalog = project_scan::scan(root, mount, excluded, false, cancelled)?;
    me_project::cache_paths::verify_cache_ancestors(root).map_err(Error::other)?;
    let cache_dir = root.join("Library/Cache");
    let cache = CookCache::new(&cache_dir, 2 << 30).map_err(Error::other)?;
    let _library = pin_plain_directory(&root.join("Library"))?;
    let _cache = pin_plain_directory(&cache_dir)?;
    let stage = me_project::StagingDir::new(&cache_dir).map_err(Error::other)?;
    let scratch = CookCache::new(stage.path(), 0).map_err(Error::other)?;
    let owners = owners(root, &catalog, &HashMap::new(), cancel)?;
    let importer = Importer { root, cancel, owners, cache, scratch };
    let mut report = Report::default();
    for entry in catalog.entries.iter().filter(|entry| !entry.is_dir) {
        if cancelled() { return Err(ErrorKind::Interrupted.into()); }
        let relative = entry.path.strip_prefix(root).map_err(Error::other)?;
        if relative.starts_with("ProjectSettings") || entry.ext == "meta" { continue; }
        let name = relative.to_string_lossy().replace('\\', "/");
        match importer.import(entry, relative, &name) {
            Ok(Outcome::Imported) => report.imported += 1,
            Ok(Outcome::Indexed) => report.indexed += 1,
            Ok(Outcome::Skipped) => report.skipped += 1,
            Err(error) => {
                report.failed += 1;
                if report.errors.len() < 16 { report.errors.push(format!("Reimport failed for {name}: {error}")); }
            }
        }
    }
    Ok(report)
}

enum Outcome { Imported, Indexed, Skipped }

struct Importer<'a> {
    root: &'a Path,
    cancel: &'a AtomicBool,
    owners: HashMap<AssetGuid, Option<usize>>,
    cache: CookCache,
    scratch: CookCache,
}

impl Importer<'_> {
    fn import(&self, entry: &project_scan::ProjectEntry, relative: &Path, name: &str) -> Result<Outcome, Box<dyn std::error::Error>> {
        let path = &entry.path;
        let mut pins = Vec::new();
        let mut parent = self.root.to_owned();
        for part in relative.parent().unwrap_or(Path::new("")).iter() {
            parent.push(part);
            pins.push(pin_plain_directory(&parent)?);
        }
        let file = open_plain_file(path, false, false)?;
        let stamp = FileStamp::from_open(&file);
        let unchanged = || -> io::Result<()> {
            if self.cancel.load(Ordering::Relaxed) { return Err(ErrorKind::Interrupted.into()); }
            let now = open_plain_file(path, false, false)?;
            if stamp.is_none() || stamp != FileStamp::from_open(&now) || !me_project::same_open_file(&file, &now)? {
                return Err(Error::other("Asset changed during import"));
            }
            Ok(())
        };
        let existing = metadata(self.root, path)?;
        let new = existing.is_none();
        let meta = if let Some(meta) = existing {
            if self.owners.get(&meta.guid) == Some(&None) { return Err(format!("Duplicate GUID {}", meta.guid).into()); }
            meta
        } else {
            let Some(kind) = expected_importer(path).or(creation::classify(relative)?.2) else { return Ok(Outcome::Skipped) };
            if name.ends_with(".mscene.bin") && path.with_extension("ron").is_file() { return Ok(Outcome::Skipped); }
            let mut meta = if kind == ImporterKind::TextureColor { texture_meta_from_bytes(None, name, true)? } else { AssetMeta::for_path(name, kind) };
            if kind != ImporterKind::Audio { meta.guid = AssetGuid::from_hash(me_project::unique_id()?.as_bytes()); }
            meta
        };
        let mut outcome = Outcome::Imported;
        match meta.importer {
            ImporterKind::Audio => {
                if new && self.owners.contains_key(&meta.guid) {
                    return Err("Audio import would reuse an existing GUID".into());
                }
                me_asset::cooker::audio::import_audio_cancellable(&self.cache, path, name, self.cancel, unchanged)?;
                return Ok(outcome);
            }
            ImporterKind::Font => {
                me_asset::font::read_font_for_preview(path)?;
            }
            ImporterKind::GltfMesh => { me_asset::gltf_skin::reimport_gltf_model(&self.cache, path, 0)?; }
            ImporterKind::TextureColor | ImporterKind::TextureNormal | ImporterKind::Sprite => {
                if entry.ext == "hdr" { image::open(path)?; }
                else { texture(path, &meta, &self.scratch, &self.cache)?; }
            }
            ImporterKind::StringTable => {
                me_asset::string_table::StringTableAsset::from_ron(&fs::read_to_string(path)?)?.cook_into(&self.cache)?;
            }
            ImporterKind::SpriteAtlas => { me_asset::SpriteAtlas::load(path)?; }
            ImporterKind::Tile => { me_asset::TileAsset::load(path)?; }
            ImporterKind::SpriteRig2D => { ron::from_str::<me_asset::SpriteRig2DAsset>(fs::read_to_string(path)?.trim_start_matches('\u{feff}'))?.validate()?; }
            ImporterKind::RenderTexture => { me_asset::RenderTextureAsset::parse_bytes(&fs::read(path)?)?.validate()?; }
            ImporterKind::PhysicsMaterial2D => { me_asset::physics_material_2d::load(path)?; }
            ImporterKind::Timeline => { me_anim::TimelineAsset::from_bytes(&fs::read(path)?)?; }
            ImporterKind::BehaviorTree => {
                let asset = me_ai::BehaviorTreeAsset::from_ron_bytes(&fs::read(path)?)?;
                asset.validate().map_err(|e| std::io::Error::other(e.to_string()))?;
            }
            ImporterKind::SpriteSkeleton2D => { me_asset::SpriteSkeleton2DAsset::read_draft(path)?.validate()?; }
            ImporterKind::SpriteParts2D => { me_asset::SpriteParts2DAsset::read_draft(path)?.validate_ids()?; }
            ImporterKind::Prefab => {
                let text = fs::read_to_string(path)?;
                let text = text.trim_start_matches('\u{feff}');
                match ron::from_str::<me_scene::PrefabAsset>(text) {
                    Ok(prefab) => { me_scene::prefab_instance::upgrade_prefab(prefab)?; }
                    Err(err) if me_scene::prefab_variant::PrefabVariantDocument::from_ron(text).is_err() => return Err(err.into()),
                    Err(_) => {}
                }
            }
            _ if !new => outcome = Outcome::Indexed,
            _ => {}
        }
        if new {
            unchanged()?;
            me_project::atomic_ron(&AssetMeta::sidecar_path(path), &meta, false)?;
        }
        Ok(outcome)
    }
}

// Import into an empty cache first so an existing (possibly corrupt) entry
// cannot short-circuit the cooker. Only replace the final key after success.
fn texture(path: &Path, meta: &AssetMeta, scratch: &CookCache, cache: &CookCache) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = fs::read(path)?;
    let key = if meta.importer == ImporterKind::Sprite {
        let (key, texture) = me_asset::cook_sprite_with_key_at(path, scratch, &bytes, &meta.sprite)?;
        meta.sprite.validate([texture.width, texture.height])?;
        key
    } else {
        cook_native_texture(scratch, path, &bytes, meta.texture)?.0
    };
    let target = cache.path_for(key);
    let shard = target.parent().expect("cook cache shard");
    if let Err(err) = fs::create_dir(shard) && err.kind() != ErrorKind::AlreadyExists { return Err(err.into()); }
    let _shard = pin_plain_directory(shard)?;
    fs::rename(scratch.path_for(key), target)?;
    Ok(())
}
